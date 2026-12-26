// SPDX-License-Identifier: LGPL-2.1-or-later
//! 3MF com treliça de vigas (B177), pela extensão Beam Lattice 1.2.0 do 3MF Consortium: cada viga é um
//! eixo e um raio, em vez de milhares de triângulos. A peça vai como malha de recorte, e a casca oca como
//! outro objeto. Nem todo programa lê a extensão: por isso a malha triangulada continua no 3MF comum.

use crate::tmf::{transformacao, RELACOES, TIPOS};
use crate::{norma, sub, xml, zip, Erro, Malha, V3};
use std::collections::HashMap;
use std::fmt::Write as _;

const ESPACO: &str = "http://schemas.microsoft.com/3dmanufacturing/beamlattice/2017/02";
/// Viga mais curta que isto não vai para o arquivo, em mm.
const MINIMO: f64 = 0.001;

pub struct PecaDeVigas<'a> {
    pub nome: &'a str,
    /// a peça maciça: recorta as vigas que passam para fora
    pub corpo: &'a Malha,
    pub oca: Option<&'a Malha>,
    pub vigas: &'a [[V3; 2]],
    pub raio: f64,
    pub posicao: [f64; 12],
}

fn malha(t: &mut String, id: usize, nome: &str, m: &Malha) {
    let m = m.soldada();
    let _ = write!(t, r#"<object id="{id}" type="model" name="{}"><mesh><vertices>"#, xml(nome));
    for p in &m.pos {
        let _ = write!(t, r#"<vertex x="{}" y="{}" z="{}"/>"#, p[0], p[1], p[2]);
    }
    t.push_str("</vertices><triangles>");
    for v in &m.tris {
        let _ = write!(t, r#"<triangle v1="{}" v2="{}" v3="{}"/>"#, v[0], v[1], v[2]);
    }
    t.push_str("</triangles></mesh></object>\n");
}

pub fn gravar(pecas: &[PecaDeVigas], titulo: &str) -> Result<Vec<u8>, Erro> {
    let (mut t, mut itens, mut id) = (String::new(), String::new(), 0);
    for p in pecas {
        let mut nos: HashMap<[u64; 3], usize> = HashMap::new();
        let mut pos: Vec<V3> = Vec::new();
        let mut vigas = String::new();
        for [a, b] in p.vigas.iter().filter(|[a, b]| norma(sub(*b, *a)) >= MINIMO) {
            let [i, j] = [*a, *b].map(|q| {
                *nos.entry(q.map(|x| (x + 0.).to_bits())).or_insert_with(|| {
                    pos.push(q);
                    pos.len() - 1
                })
            });
            let _ = write!(vigas, r#"<b:beam v1="{i}" v2="{j}"/>"#);
        }
        if pos.is_empty() || p.raio <= 0. {
            return Err(Erro::Operacao("a peça não tem vigas para gravar: escolha um miolo de vigas".into()));
        }
        // a malha de recorte precisa vir antes de quem a usa
        let recorte = id + 1;
        let trelica = id + 2;
        id += 2;
        malha(&mut t, recorte, p.nome, p.corpo);
        let _ = write!(t, r#"<object id="{trelica}" type="model" name="{}"><mesh><vertices>"#, xml(p.nome));
        for q in &pos {
            let _ = write!(t, r#"<vertex x="{}" y="{}" z="{}"/>"#, q[0], q[1], q[2]);
        }
        let _ = writeln!(t, r#"</vertices><b:beamlattice minlength="{MINIMO}" radius="{}" clippingmode="inside" clippingmesh="{recorte}"><b:beams>{vigas}</b:beams></b:beamlattice></mesh></object>"#, p.raio);
        let mut alvo = trelica;
        if let Some(oca) = p.oca {
            malha(&mut t, id + 1, p.nome, oca);
            let _ = writeln!(t, r#"<object id="{}" type="model" name="{}"><components><component objectid="{}"/><component objectid="{trelica}"/></components></object>"#, id + 2, xml(p.nome), id + 1);
            id += 2;
            alvo = id;
        }
        let _ = write!(itens, r#"<item objectid="{alvo}" transform="{}"/>"#, transformacao(&p.posicao, 1.));
    }
    let modelo = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"pt-BR\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\" xmlns:b=\"{ESPACO}\" requiredextensions=\"b\"><metadata name=\"Title\">{}</metadata>\n<resources>\n{t}</resources><build>{itens}</build></model>\n",
        xml(titulo)
    );
    zip::gravar(&[("[Content_Types].xml", TIPOS.as_bytes()), ("_rels/.rels", RELACOES.as_bytes()), ("3D/3dmodel.model", modelo.as_bytes())], false)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::implicito::{preencher, Celula, OpcoesMiolo};
    use crate::teste::caixa;
    use crate::{Andamento, IDENTIDADE};

    /// Cubo de 20 com 8 células de 10: 64 meias diagonais de 5·√3, ligadas em 27 cantos e 8 centros.
    #[test]
    fn arquivo_tem_as_vigas_o_recorte_e_a_casca() {
        let c = caixa([20.; 3]);
        let o = OpcoesMiolo { celula: Celula::CorpoCentrado, tamanho: 10., fracao: 0.2, casca: 1., resolucao: 10 };
        let r = preencher(&c, &o, &Andamento::default()).unwrap();
        let p = PecaDeVigas { nome: "Cubo", corpo: &c, oca: r.oca.as_ref(), vigas: &r.vigas, raio: r.espessura / 2., posicao: IDENTIDADE };
        let b = gravar(&[p], "Cubo").unwrap();
        let t = String::from_utf8(zip::abrir(&b, |n| n == "3D/3dmodel.model").unwrap().unwrap()).unwrap();
        let d = roxmltree::Document::parse(&t).unwrap();
        let de = |n: &str| d.descendants().filter(|x| x.tag_name().name() == n).collect::<Vec<_>>();
        assert_eq!((de("object").len(), de("beam").len(), de("item").len()), (4, 64, 1));
        let v = de("beamlattice")[0];
        assert_eq!((v.tag_name().namespace(), v.attribute("clippingmode"), v.attribute("clippingmesh")), (Some(ESPACO), Some("inside"), Some("1")));
        assert_eq!(v.parent().unwrap().descendants().filter(|x| x.tag_name().name() == "vertex").count(), 35);
        assert_eq!(d.root_element().attribute("requiredextensions"), Some("b"));
        let total: f64 = r.vigas.iter().map(|[a, b]| norma(sub(*b, *a))).sum();
        assert!((total - 64. * 5. * 3f64.sqrt()).abs() < 1e-9);
        assert!(gravar(&[PecaDeVigas { nome: "x", corpo: &c, oca: None, vigas: &[], raio: 1., posicao: IDENTIDADE }], "x").is_err());
    }
}
