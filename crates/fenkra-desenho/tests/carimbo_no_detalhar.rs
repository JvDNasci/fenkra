// SPDX-License-Identifier: LGPL-2.1-or-later
//! B602: o detalhamento com carimbo importado reserva a área dele. O DXF é montado aqui mesmo.

use fenkra_core::sketch::Curve;
use fenkra_core::*;
use fenkra_desenho::arranjo::{self, Tipo};
use fenkra_desenho::carimbo::{importar, Opcoes};
use fenkra_desenho::detalhar::{detalhar, Detalhado, Pedido, Vista};
use fenkra_desenho::modelo_folha::ModeloFolha;
use fenkra_desenho::source::Models;
use fenkra_desenho::*;

/// Folha A3 (420 x 297) com moldura 20/10 e um carimbo de 40 mm de altura de `x0` até a moldura
/// direita, com divisórias a cada 10 mm.
fn folha(x0: f64) -> ModeloFolha {
    let mut s = String::new();
    let mut par = |c: i32, v: &str| s.push_str(&format!("{c}\n{v}\n"));
    for (c, v) in [(0, "SECTION"), (2, "HEADER"), (9, "$INSUNITS"), (70, "4"), (0, "ENDSEC"), (0, "SECTION"), (2, "ENTITIES")] {
        par(c, v);
    }
    let mut linhas = vec![];
    for (a, b) in [([0., 0.], [420., 297.]), ([20., 10.], [410., 287.])] {
        linhas.extend([[a[0], a[1], b[0], a[1]], [b[0], a[1], b[0], b[1]], [b[0], b[1], a[0], b[1]], [a[0], b[1], a[0], a[1]]]);
    }
    linhas.extend([20., 30., 40., 50.].map(|y| [x0, y, 410., y]));
    linhas.push([x0, 10., x0, 50.]);
    linhas.push([320., 10., 320., 50.]);
    for l in linhas {
        par(0, "LINE");
        par(8, "BORDA");
        for (c, v) in [10, 20, 11, 21].into_iter().zip(l) {
            par(c, &v.to_string());
        }
    }
    for (y, t) in [(43., "{{descricao}}"), (23., "{{cliente}}")] {
        for (c, v) in [(0, "TEXT"), (8, "TEXTO"), (10, "325"), (40, "3")] {
            par(c, v);
        }
        par(20, &y.to_string());
        par(1, t);
    }
    par(0, "ENDSEC");
    par(0, "EOF");
    importar(s.as_bytes(), "oficina", &Opcoes::default()).unwrap().modelo
}

fn peca() -> Document {
    let mut d = Document::new("Placa");
    let mut data = SketchData::default();
    let mut n = 16_000_000u64;
    let mut al = move || {
        n += 1;
        Id(n)
    };
    let ids: Vec<Id> = [[0., 0.], [250., 0.], [250., 130.], [0., 130.]].iter().map(|p| data.add_point(&mut al, p[0], p[1])).collect();
    for i in 0..4 {
        data.add_curve(&mut al, Curve::Line { a: ids[i], b: ids[(i + 1) % 4] }, false);
    }
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind("20".into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    d
}

fn gerar(nome: &str, p: Pedido) -> Result<(Detalhado, Models), String> {
    let pasta = std::env::temp_dir().join(format!("fenkra_carimbo_{nome}_{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(pasta.join("p.fkp"), peca().to_json()).unwrap();
    let src = Source { path: "p.fkp".into(), display_state: String::new(), hidden: vec![] };
    let mut m = Models::new(Some(pasta));
    detalhar(&src, &mut m, &p).map(|d| (d, m))
}

fn pedido(modelo: ModeloFolha) -> Pedido {
    let vistas = vec![Vista::Frente, Vista::Superior, Vista::Lateral, Vista::Isometrica];
    Pedido { nome: "Placa".into(), vistas, cotas: true, modelo: Some(modelo), ..Default::default() }
}

/// Nenhuma vista (com cotas), tabela ou nota entra na caixa do carimbo.
fn fora_do_carimbo(det: &Detalhado, m: &mut Models, caixa: ([f64; 2], [f64; 2])) {
    let blocos = arranjo::blocos(&det.desenho, m);
    assert!(blocos.iter().any(|b| b.tipo == Tipo::Vista));
    for b in blocos.iter().filter(|b| b.tipo != Tipo::Legenda) {
        let cruza = b.lo[0] < caixa.1[0] && caixa.0[0] < b.hi[0] && b.lo[1] < caixa.1[1] && caixa.0[1] < b.hi[1];
        assert!(!cruza, "{b:?} em cima do carimbo {caixa:?}");
    }
}

#[test]
fn carimbo_no_canto_fica_livre_e_campo_sem_valor_vira_pendencia() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let modelo = folha(230.);
    let caixa = modelo.caixa_do_bloco([420., 297.]);
    assert_eq!(caixa, ([230., 10.], [410., 50.]));
    let (det, mut m) = gerar("canto", pedido(modelo.clone())).unwrap();
    assert_eq!(det.formato, Format::A3);
    fora_do_carimbo(&det, &mut m, caixa);
    // a peça não diz quem é o cliente
    assert!(det.pendencias.iter().any(|p| p.contains("cliente") && p.contains("sem valor")), "{:?}", det.pendencias);
    assert!(!det.pendencias.iter().any(|p| p.contains("descricao")), "{:?}", det.pendencias);

    let campos = vec![("Cliente".to_string(), "Oficina Modelo".to_string())];
    let (det, mut m) = gerar("canto_campo", Pedido { campos, ..pedido(modelo.clone()) }).unwrap();
    assert!(det.pendencias.is_empty(), "{:?}", det.pendencias);
    let folha = det.desenho.sheets[0].id;
    let escrito = fenkra_desenho::layout::sheet(&det.desenho, folha, &mut m).iter().any(|i| matches!(&i.prim, fenkra_desenho::layout::Prim::Text { text, .. } if text == "Oficina Modelo"));
    assert!(escrito);

    let campos = vec![("obra".to_string(), "x".to_string())];
    let e = gerar("campo_errado", Pedido { campos, ..pedido(modelo.clone()) }).err().unwrap();
    assert!(e.contains("obra") && e.contains("cliente"), "{e}");
    let e = gerar("formato_errado", Pedido { formato: Some(Format::A1), ..pedido(modelo) }).err().unwrap();
    assert!(e.contains("A3"), "{e}");
}

#[test]
fn carimbo_de_largura_inteira_fica_livre() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let modelo = folha(20.);
    // as divisórias do carimbo não viram margem da folha
    assert_eq!((modelo.margens.baixo, modelo.margens.cima, modelo.margens.esquerda, modelo.margens.direita), (10., 10., 20., 10.));
    let caixa = modelo.caixa_do_bloco([420., 297.]);
    assert_eq!(caixa, ([20., 10.], [410., 50.]));
    let (det, mut m) = gerar("inteira", pedido(modelo)).unwrap();
    fora_do_carimbo(&det, &mut m, caixa);
}
