// SPDX-License-Identifier: LGPL-2.1-or-later
//! B128: conexões postas numa rota e o isométrico em folha.
//!
//! Como funciona: o isométrico é um esquema. Cada ponto do eixo vira `u = (x − y)·cos 30°` e
//! `v = z + (x + y)·sen 30°`, e o conjunto encolhe até caber na folha; por isso a folha diz "sem escala" e
//! as medidas escritas são as do modelo, nunca as do papel. Ao lado vão a lista de material e a tabela de
//! dobras, tiradas da mesma rota.
//!
//! As conexões ficam guardadas nas propriedades da peça (rota, ponto e medidas). O comprimento do tubo
//! na lista é o desenvolvido da rota inteira: o desconto do encaixe de cada conexão é da pessoa, e a folha
//! diz isso.

use crate::conexoes::Conexao;
use crate::folha_rotulos::{escrever, tabela};
use crate::rota_tubo::{ler, ParamRota};
use crate::st_dobra_corte::{Camada, Desenho};
use fenkra_core::{Document, Id};
use serde::{Deserialize, Serialize};

const CHAVE: &str = "Fenkra: conexões das rotas";

/// Uma conexão num ponto da rota (0 = primeira ponta).
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ConexaoNaRota {
    pub rota: Id,
    pub ponto: usize,
    pub conexao: Conexao,
}

/// Conexões guardadas na peça.
pub fn conexoes(doc: &Document) -> Vec<ConexaoNaRota> {
    doc.props.custom.iter().find(|(k, _)| k == CHAVE).and_then(|(_, v)| serde_json::from_str(v).ok()).unwrap_or_default()
}

/// Guarda as conexões; a lista vazia apaga a propriedade.
pub fn gravar_conexoes(doc: &mut Document, v: &[ConexaoNaRota]) -> Result<(), String> {
    for c in v {
        c.conexao.validar()?;
        let rota = ler(doc, c.rota).ok_or("a conexão aponta para uma rota que não existe mais")?;
        if c.ponto >= rota.pontos.len() {
            return Err(format!("a rota «{}» tem {} pontos; não há ponto {}", rota.nome, rota.pontos.len(), c.ponto + 1));
        }
    }
    let texto = serde_json::to_string(v).map_err(|e| e.to_string())?;
    doc.props.custom.retain(|(k, _)| k != CHAVE);
    if !v.is_empty() {
        doc.props.custom.push((CHAVE.into(), texto));
    }
    Ok(())
}

/// Uma linha da lista de material.
#[derive(Clone, PartialEq, Debug)]
pub struct ItemMaterial {
    pub item: usize,
    pub quantidade: usize,
    pub descricao: String,
}

/// Lista de material da rota: o tubo e as conexões, com as iguais juntas.
pub fn lista_de_material(rota: &ParamRota, conexoes: &[&ConexaoNaRota]) -> Result<Vec<ItemMaterial>, String> {
    let t = rota.tabela()?;
    let material = if rota.material.trim().is_empty() { String::new() } else { format!(" · {}", rota.material.trim()) };
    let mut out = vec![ItemMaterial { item: 1, quantidade: 1, descricao: format!("Tubo {}x{}{material} · {:.1} mm", crate::rota_tubo::num(rota.diametro), crate::rota_tubo::num(rota.parede), t.desenvolvido()) }];
    for c in conexoes {
        let d = c.conexao.descricao();
        match out[1..].iter_mut().find(|i| i.descricao == d) {
            Some(i) => i.quantidade += 1,
            None => out.push(ItemMaterial { item: out.len() + 1, quantidade: 1, descricao: d }),
        }
    }
    Ok(out)
}

/// Ponto do espaço no papel isométrico, antes de encolher.
pub fn projetar(p: [f64; 3]) -> [f64; 2] {
    let (s, c) = 30f64.to_radians().sin_cos();
    [(p[0] - p[1]) * c, p[2] + (p[0] + p[1]) * s]
}

/// Folha A4 deitada do isométrico de uma rota.
pub fn isometrico(doc: &Document, rota: Id) -> Result<Desenho, String> {
    let p = ler(doc, rota).ok_or("escolha uma rota por pontos")?;
    let todas = conexoes(doc);
    let mut minhas: Vec<&ConexaoNaRota> = todas.iter().filter(|c| c.rota == rota && c.ponto < p.pontos.len()).collect();
    minhas.sort_by_key(|c| c.ponto);
    folha(&doc.name, &p, &minhas)
}

const FOLHA: [f64; 2] = [270., 176.];
/// Largura da área do desenho; o resto é das tabelas.
const VISTA: f64 = 166.;

fn folha(peca: &str, p: &ParamRota, minhas: &[&ConexaoNaRota]) -> Result<Desenho, String> {
    let t = p.tabela()?;
    let lista = lista_de_material(p, minhas)?;
    let mut d = Desenho { titulo: format!("Isométrico · {}", p.nome), ..Default::default() };
    d.retangulo(Camada::Contorno, 0., 0., FOLHA[0], FOLHA[1]);
    d.linha(Camada::Contorno, [VISTA, 0.], [VISTA, FOLHA[1]], false);
    d.texto(Camada::Cota, [4., FOLHA[1] - 7.], 3.5, format!("Isométrico · {peca} · {}", p.nome));
    d.texto(Camada::Cota, [4., FOLHA[1] - 12.], 2.2, "Sem escala. Medidas em mm, do modelo, de ponto a ponto do eixo.");

    // eixos de referência, no canto de baixo
    let o = [22., 10.];
    for (v, nome) in [([1., 0., 0.], "X"), ([0., 1., 0.], "Y"), ([0., 0., 1.], "Z")] {
        let q = projetar(v);
        d.linha(Camada::Marcacao, o, [o[0] + 9. * q[0], o[1] + 9. * q[1]], false);
        d.texto(Camada::Cota, [o[0] + 11.5 * q[0] - 0.7, o[1] + 11.5 * q[1] - 1.1], 2.2, nome);
    }

    // encaixa a rota na área livre, com sobra para os textos
    let (x0, x1, y0, y1) = (24., VISTA - 24., 38., FOLHA[1] - 30.);
    let eixo: Vec<[f64; 2]> = p.eixo()?.into_iter().map(projetar).collect();
    let nos: Vec<[f64; 2]> = p.pontos.iter().map(|q| projetar(*q)).collect();
    let (lo, hi) = eixo.iter().chain(&nos).fold(([f64::MAX; 2], [f64::MIN; 2]), |(l, h), q| ([l[0].min(q[0]), l[1].min(q[1])], [h[0].max(q[0]), h[1].max(q[1])]));
    let esc = ((x1 - x0) / (hi[0] - lo[0]).max(1e-6)).min((y1 - y0) / (hi[1] - lo[1]).max(1e-6));
    let no_papel = |q: &[f64; 2]| [(x0 + x1) / 2. + (q[0] - (lo[0] + hi[0]) / 2.) * esc, (y0 + y1) / 2. + (q[1] - (lo[1] + hi[1]) / 2.) * esc];
    d.poli(Camada::Corte, eixo.iter().map(no_papel).collect(), false);
    let nos: Vec<[f64; 2]> = nos.iter().map(no_papel).collect();
    for w in nos.windows(2) {
        d.linha(Camada::Marcacao, w[0], w[1], true);
    }
    // símbolo da conexão: um losango no ponto
    for c in minhas {
        let q = nos[c.ponto];
        d.poli(Camada::Dobra, vec![[q[0] - 2.2, q[1]], [q[0], q[1] - 2.2], [q[0] + 2.2, q[1]], [q[0], q[1] + 2.2]], true);
    }
    let mut livres = true;
    for (k, q) in nos.iter().enumerate() {
        livres &= escrever(&mut d, *q, 2.2, &format!("P{}", k + 1));
    }
    for c in minhas {
        let desc = c.conexao.descricao();
        let item = lista.iter().find(|i| i.item > 1 && i.descricao == desc).map_or(0, |i| i.item);
        livres &= escrever(&mut d, nos[c.ponto], 2.5, &format!("item {item}"));
    }
    for (k, w) in p.pontos.windows(2).enumerate() {
        let meio = [(nos[k][0] + nos[k + 1][0]) / 2., (nos[k][1] + nos[k + 1][1]) / 2.];
        livres &= escrever(&mut d, meio, 2.5, &format!("{:.1}", crate::geo3d::dist(w[0], w[1])));
    }

    let x = VISTA + 4.;
    let mut y = FOLHA[1] - 7.;
    let secao = |d: &mut Desenho, y: &mut f64, titulo: &str, larguras: &[f64], cab: &[&str], linhas: Vec<Vec<String>>| {
        d.texto(Camada::Cota, [x, *y], 2.8, titulo);
        *y = tabela(d, x, *y - 2.5, larguras, cab, &linhas) - 8.;
    };
    secao(&mut d, &mut y, "Lista de material", &[10., 10., 76.], &["Item", "Qtd", "Descrição"], lista.iter().map(|i| vec![i.item.to_string(), i.quantidade.to_string(), i.descricao.clone()]).collect());
    let mut dobras: Vec<Vec<String>> = t.dobras.iter().enumerate().map(|(k, b)| vec![(k + 1).to_string(), format!("{:.1}", t.retos[k]), format!("{:.1}", b.rotacao), format!("{:.1}", b.angulo), format!("{:.1}", b.raio)]).collect();
    dobras.push(vec!["fim".into(), format!("{:.1}", t.retos.last().copied().unwrap_or(0.)), "-".into(), "-".into(), "-".into()]);
    secao(&mut d, &mut y, "Tabela de dobras", &[12., 21., 21., 21., 21.], &["Dobra", "Avanço", "Giro (°)", "Ângulo (°)", "Raio"], dobras);
    let mut notas = vec!["Comprimento do tubo: desenvolvido da rota inteira, sem descontar o encaixe das conexões.".to_string()];
    notas.extend(p.avisos().into_iter().map(|a| format!("Atenção: {a}.")));
    if !livres {
        notas.push("Rota apertada: algum texto pode encostar em linha.".into());
    }
    for l in notas.iter().flat_map(|n| crate::folha_rotulos::quebrar(n, 74)) {
        d.texto(Camada::Cota, [x, y], 2.2, l);
        y -= 3.6;
    }
    Ok(d)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::conexoes::Familia;
    use crate::folha_rotulos::encostados;
    use crate::rota_tubo::criar;

    fn doc() -> (Document, Id) {
        let mut d = Document::new("linha de óleo");
        let id = criar(&mut d, &ParamRota::default()).unwrap();
        let na = |ponto, f| ConexaoNaRota { rota: id, ponto, conexao: Conexao::nova(f, 25.) };
        gravar_conexoes(&mut d, &[na(0, Familia::Flange), na(3, Familia::Flange), na(1, Familia::Luva)]).unwrap();
        (d, id)
    }

    #[test]
    fn projecao_isometrica() {
        // os três eixos ficam a 120° e com o mesmo tamanho
        let e = [projetar([1., 0., 0.]), projetar([0., 1., 0.]), projetar([0., 0., 1.])];
        for i in 0..3 {
            assert!((e[i][0].hypot(e[i][1]) - 1.).abs() < 1e-12);
            let j = (i + 1) % 3;
            let c = e[i][0] * e[j][0] + e[i][1] * e[j][1];
            assert!((c.abs() - 0.5).abs() < 1e-12, "{c}");
        }
    }

    #[test]
    fn folha_traz_medidas_do_modelo_lista_e_dobras() {
        let (d, id) = doc();
        let f = isometrico(&d, id).unwrap();
        let tem = |t: &str| f.rotulos.iter().any(|r| r.texto.contains(t));
        // trechos de ponto a ponto 300, 200 e 250; tubo desenvolvido 707,1
        for t in ["300.0", "200.0", "250.0", "707.1", "Sem escala", "Flange", "Luva"] {
            assert!(tem(t), "falta {t}");
        }
        let (lo, hi) = f.caixa();
        assert!(lo[0] > -1e-9 && lo[1] > -1e-9 && hi[0] < 270.01 && hi[1] < 176.01, "{lo:?} {hi:?}");
        assert_eq!(crate::st_dobra_saida::folhas(&f), (1, 1, false));
        assert!(encostados(&f, 0.2).is_empty(), "{:?}", encostados(&f, 0.2));
    }

    #[test]
    fn conexoes_iguais_somam_e_sobrevivem_ao_arquivo() {
        let (d, id) = doc();
        let volta = Document::from_json(&d.to_json()).unwrap();
        let c = conexoes(&volta);
        assert_eq!(c.len(), 3);
        let l = lista_de_material(&ler(&volta, id).unwrap(), &c.iter().collect::<Vec<_>>()).unwrap();
        assert_eq!(l.iter().map(|i| i.quantidade).collect::<Vec<_>>(), vec![1, 2, 1]);
        let mut e = volta.clone();
        assert!(gravar_conexoes(&mut e, &[ConexaoNaRota { ponto: 9, ..c[0].clone() }]).is_err());
        assert_eq!(e, volta);
        gravar_conexoes(&mut e, &[]).unwrap();
        assert!(conexoes(&e).is_empty());
    }
}
