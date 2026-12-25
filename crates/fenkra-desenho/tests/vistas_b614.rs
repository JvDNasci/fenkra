// SPDX-License-Identifier: LGPL-2.1-or-later
//! B614: vista interrompida, corte local, vista auxiliar e cotas em lote, com os aceites do item.

use fenkra_core::sketch::Curve;
use fenkra_core::*;
use fenkra_desenho::layout::{dim_text, dim_value, sheet_impressa, view_rect, Item, Prim, Style};
use fenkra_desenho::lote::{self, Modo};
use fenkra_desenho::source::Models;
use fenkra_desenho::vistas::{self, CorteLocal};
use fenkra_desenho::*;
use std::path::PathBuf;

/// Perfil fechado no plano, extrudado; `furos` são círculos (x, y, r).
fn prisma(plano: OriginPlane, pts: &[[f64; 2]], furos: &[[f64; 3]], altura: f64) -> Document {
    let mut d = Document::new("Peça");
    let mut data = SketchData::default();
    let mut n = 12_000_000u64;
    let mut al = move || {
        n += 1;
        Id(n)
    };
    let ids: Vec<Id> = pts.iter().map(|p| data.add_point(&mut al, p[0], p[1])).collect();
    for i in 0..ids.len() {
        data.add_curve(&mut al, Curve::Line { a: ids[i], b: ids[(i + 1) % ids.len()] }, false);
    }
    for f in furos {
        let c = data.add_point(&mut al, f[0], f[1]);
        data.add_curve(&mut al, Curve::Circle { c, r: f[2] }, false);
    }
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(plano), data }));
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind(altura.to_string()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    d
}

fn retangulo(w: f64, h: f64) -> [[f64; 2]; 4] {
    [[0., 0.], [w, 0.], [w, h], [0., h]]
}

fn montar(nome: &str, doc: &Document, dir: Dir, escala: f64) -> (Drawing, Models, Id, PathBuf) {
    let pasta = std::env::temp_dir().join(format!("fenkra_b614_{nome}_{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(pasta.join("p.fkp"), doc.to_json()).unwrap();
    let src = Source { path: "p.fkp".into(), display_state: String::new(), hidden: vec![] };
    let mut d = Drawing::new(nome, Format::A3);
    let s = d.sheets[0].id;
    let v = d.add_view(s, src, ViewKind::Standard(dir), [210., 160.], escala);
    let m = Models::new(Some(pasta.clone()));
    (d, m, v, pasta)
}

fn valores(d: &Drawing, m: &mut Models, ids: &[Id]) -> Vec<f64> {
    ids.iter()
        .map(|id| {
            let c = d.dims.iter().find(|x| x.id == *id).unwrap();
            let v = d.view(c.view).unwrap().clone();
            let p = m.proj(d, c.view);
            (dim_value(c, &v, &p).unwrap().0 * 1000.).round() / 1000.
        })
        .collect()
}

fn linhas(itens: &[Item], dono: Id, estilo: Style) -> Vec<Vec<[f64; 2]>> {
    itens.iter().filter(|i| i.owner == Some(dono)).filter_map(|i| match &i.prim { Prim::Line { pts, style } if *style == estilo => Some(pts.clone()), _ => None }).collect()
}

/// As vistas novas saem nos quatro formatos; o DWG é relido com a mesma contagem do DXF.
fn exporta(d: &Drawing, m: &mut Models, pasta: &std::path::Path) {
    let s = d.sheets[0].id;
    for ext in ["pdf", "svg", "dxf"] {
        let f = pasta.join(format!("f.{ext}"));
        export::save(d, s, m, f.to_str().unwrap()).unwrap();
        assert!(std::fs::metadata(&f).unwrap().len() > 500, "{ext}");
    }
}

#[test]
fn perfil_de_3_metros_em_a3_sai_curto_com_cota_de_3000() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let doc = prisma(OriginPlane::XY, &retangulo(3000., 40.), &[], 40.);
    let (mut d, mut m, v, pasta) = montar("perfil", &doc, Dir::Frente, 0.5);
    let p = m.proj(&d, v);
    // inteiro na escala 1:2 são 1500 mm: não cabe nos 420 da folha
    let q = vistas::sugerir(&p, 0.5).expect("há trecho sem detalhe");
    assert!(!q.vertical);
    // ficam 60 mm de papel = 120 mm da peça de cada lado
    assert!((q.de - p.lo[0] - 120.).abs() < 1e-6 && (p.hi[0] - q.ate - 120.).abs() < 1e-6, "{q:?}");
    d.views[0].quebras.push(q);
    let vista = d.views[0].clone();
    let (lo, hi) = view_rect(&vista, &p);
    // 60 + 5 de vão + 60 = 125 mm, mais 2 de folga de cada lado
    assert!((hi[0] - lo[0] - 129.).abs() < 1e-6, "{lo:?} {hi:?}");
    let ids = lote::gerar(&mut d, &mut m, v, &[], Modo::Cadeia, false, 1.);
    assert_eq!(valores(&d, &mut m, &ids), vec![3000.]);
    let c = d.dims[0].clone();
    assert_eq!(dim_text(&d, &c, 3000.), "3000");
    // ida e volta entre folha e vista continua exata fora da faixa tirada
    for x in [p.lo[0], p.lo[0] + 100., p.hi[0]] {
        let s = fenkra_desenho::layout::to_sheet(&vista, &p, [x, 0.]);
        assert!((fenkra_desenho::layout::from_sheet(&vista, &p, s)[0] - x).abs() < 1e-6);
    }
    // nenhuma aresta visível atravessa o vão, e os dois traços de ruptura são finos
    let itens = sheet_impressa(&d, d.sheets[0].id, &mut m);
    let meio = (lo[0] + hi[0]) / 2.;
    assert!(linhas(&itens, v, Style::Visible).iter().all(|l| l.windows(2).all(|w| (w[0][0] - meio) * (w[1][0] - meio) > 0.)), "aresta cruzando o vão");
    assert_eq!(linhas(&itens, v, Style::Thin).iter().filter(|l| l.len() == 6).count(), 2);
    exporta(&d, &mut m, &pasta);
    assert_eq!(Drawing::from_json(&d.to_json()).unwrap(), d);
    let _ = std::fs::remove_dir_all(pasta);
}

#[test]
fn face_inclinada_aparece_em_verdadeira_grandeza() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // cunha 40 × 30: a face inclinada mede 50; profundidade 25
    let doc = prisma(OriginPlane::XZ, &[[0., 0.], [40., 0.], [0., 30.]], &[], 25.);
    let (mut d, mut m, v, pasta) = montar("cunha", &doc, Dir::Frente, 1.);
    let p = m.proj(&d, v);
    let (a, b) = vistas::aresta_inclinada(&p).expect("há aresta inclinada");
    assert!(((b[0] - a[0]).hypot(b[1] - a[1]) - 50.).abs() < 1e-6);
    // cursor abaixo e à esquerda: no 1º diedro olha-se a face pelo lado de fora dela
    let aux = vistas::criar_auxiliar(&mut d, &mut m, v, a, b, [120., 60.]).unwrap();
    let pa = m.proj(&d, aux);
    assert!(pa.error.is_none(), "{:?}", pa.error);
    let ax = pa.axes.unwrap();
    // a aresta, projetada na auxiliar, tem os 50 de verdade e o mesmo ângulo da mãe
    let par = m.proj(&d, v).axes.unwrap();
    let (qa, qb) = (ax.project(par.unproject(a)), ax.project(par.unproject(b)));
    assert!(((qb[0] - qa[0]).hypot(qb[1] - qa[1]) - 50.).abs() < 1e-6);
    assert!(((qb[1] - qa[1]).atan2(qb[0] - qa[0]) - (b[1] - a[1]).atan2(b[0] - a[0])).abs() < 1e-6);
    // há uma linha visível de 50 (a borda da face) e uma de 25 (a largura)
    for l in [50., 25.] {
        assert!(pa.lines.iter().any(|(pl, k)| *k != 3 && pl.windows(2).any(|w| ((w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) - l).abs() < 1e-3)), "sem aresta de {l}");
    }
    assert_eq!(d.view(aux).unwrap().name, "Vista A");
    let itens = sheet_impressa(&d, d.sheets[0].id, &mut m);
    assert!(itens.iter().any(|i| matches!(&i.prim, Prim::Text { text, .. } if text == "VISTA A (1:1)")));
    exporta(&d, &mut m, &pasta);
    // apagar a mãe leva a auxiliar
    d.delete(v);
    assert!(d.views.is_empty());
    let _ = std::fs::remove_dir_all(pasta);
}

#[test]
fn cinco_pontos_viram_cadeia_base_e_ordenada_e_acompanham_a_peca() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // placa 120 com furos em x = 20, 50 e 90: pontas + 3 centros = 5 pontos
    let placa = |w: f64, x3: f64| prisma(OriginPlane::XY, &retangulo(w, 40.), &[[20., 20., 4.], [50., 20., 4.], [x3, 20., 4.]], 8.);
    let (mut d, mut m, v, pasta) = montar("placa", &placa(120., 90.), Dir::Topo, 1.);
    let cadeia = lote::gerar(&mut d, &mut m, v, &[], Modo::Cadeia, false, 1.);
    assert_eq!(valores(&d, &mut m, &cadeia), vec![20., 30., 40., 30.]);
    let base = lote::gerar(&mut d, &mut m, v, &[], Modo::Base, false, -1.);
    assert_eq!(valores(&d, &mut m, &base), vec![20., 50., 90., 120.]);
    let ord = lote::gerar(&mut d, &mut m, v, &[], Modo::Ordenada, true, 1.);
    // vertical: as pontas (0 e 40) e o eixo dos furos (20)
    assert_eq!(valores(&d, &mut m, &ord), vec![0., 20., 40.]);
    // a cadeia fica numa linha só
    let p = m.proj(&d, v);
    let vista = d.views[0].clone();
    let niveis: Vec<f64> = d.dims.iter().filter(|x| cadeia.contains(&x.id)).map(|x| {
        let pts = dim_value(x, &vista, &p).unwrap().1;
        pts[0][1].max(pts[1][1]) + x.offset
    }).collect();
    assert!(niveis.windows(2).all(|w| (w[0] - w[1]).abs() < 1e-6), "{niveis:?}");
    // a peça cresce: os mesmos vértices, a mesma cadeia com os valores novos
    std::fs::write(pasta.join("p.fkp"), placa(150., 110.).to_json()).unwrap();
    let mut m = Models::new(Some(pasta.clone()));
    assert_eq!(valores(&d, &mut m, &cadeia), vec![20., 30., 60., 40.]);
    let p = m.proj(&d, v);
    assert!(d.dims.iter().all(|x| fenkra_desenho::layout::dim_anchors_ok(x, &p).iter().all(|b| *b)));
    exporta(&d, &mut m, &pasta);
    let _ = std::fs::remove_dir_all(pasta);
}

#[test]
fn corte_local_mostra_o_furo_com_borda_fina() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // bloco 60 × 40 × 30 com furo passante vertical de raio 8 no centro
    let doc = prisma(OriginPlane::XY, &retangulo(60., 40.), &[[30., 20., 8.]], 30.);
    let (mut d, mut m, v, pasta) = montar("rasgo", &doc, Dir::Frente, 1.);
    let antes = m.proj(&d, v);
    assert!(antes.hatch.is_empty());
    let (cx, cy) = ((antes.lo[0] + antes.hi[0]) / 2., (antes.lo[1] + antes.hi[1]) / 2.);
    // contorno de 36 × 20 sobre o furo; fundo no meio da profundidade (eixo do furo)
    let contorno = vec![[cx - 18., cy - 10.], [cx + 18., cy - 10.], [cx + 18., cy + 10.], [cx - 18., cy + 10.]];
    assert!(vistas::cortar_local(&mut d, v, contorno.clone(), 20.));
    let p = m.proj(&d, v);
    assert!(p.error.is_none(), "{:?}", p.error);
    // o furo (16 de largura) parte a face cortada em duas
    assert_eq!(p.hatch.len(), 2, "{:?}", p.hatch);
    // dentro do rasgo aparecem as geratrizes do furo, a ±8 do centro, como aresta visível
    for x in [cx - 8., cx + 8.] {
        assert!(p.lines.iter().any(|(pl, k)| *k != 3 && pl.windows(2).any(|w| (w[0][0] - x).abs() < 1e-3 && (w[1][0] - x).abs() < 1e-3)), "sem geratriz em {x}");
    }
    // nenhuma aresta grossa em cima do contorno: lá só o traço fino (tipo 6)
    let poly = vistas::suavizar(&contorno);
    let no_contorno = |q: [f64; 2]| poly.iter().any(|c| (c[0] - q[0]).hypot(c[1] - q[1]) < 0.01);
    assert!(p.lines.iter().filter(|(_, k)| *k != 6).all(|(pl, _)| !(pl.len() > 3 && pl.iter().all(|q| no_contorno(*q)))));
    assert!(p.lines.iter().any(|(_, k)| *k == 6));
    exporta(&d, &mut m, &pasta);
    d.views[0].locais = vec![CorteLocal { contorno: vec![[0., 0.], [1., 1.]], profundidade: 0. }];
    assert!(m.proj(&d, v).hatch.is_empty(), "contorno sem três pontos não corta");
    let _ = std::fs::remove_dir_all(pasta);
}
