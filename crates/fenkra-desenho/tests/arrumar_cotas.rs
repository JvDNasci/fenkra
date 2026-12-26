// SPDX-License-Identifier: LGPL-2.1-or-later
//! Empilhar e alinhar cotas: linhas a passo fixo, a menor mais perto da peça.

use fenkra_core::sketch::Curve;
use fenkra_core::*;
use fenkra_desenho::arrumar::{alinhar, empilhar};
use fenkra_desenho::layout::{to_sheet, view_rect};
use fenkra_desenho::source::Models;
use fenkra_desenho::*;

fn placa() -> Document {
    let mut d = Document::new("Placa");
    let mut data = SketchData::default();
    let mut n = 19_000_000u64;
    let mut al = move || {
        n += 1;
        Id(n)
    };
    let ids: Vec<Id> = [[0., 0.], [100., 0.], [100., 60.], [0., 60.]].iter().map(|p| data.add_point(&mut al, p[0], p[1])).collect();
    for i in 0..4 {
        data.add_curve(&mut al, Curve::Line { a: ids[i], b: ids[(i + 1) % 4] }, false);
    }
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind("10".into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    d
}

/// Superior de 100 × 60 a 1:1: a borda de cima da caixa da vista é a borda da peça + 2 mm. Com passo
/// 8, a cota de 30 fica na linha borda+8 e a de 100 na borda+16.
#[test]
fn empilha_a_menor_por_dentro_e_alinha_na_base() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = std::env::temp_dir().join(format!("fenkra_arrumar_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("p.fkp"), placa().to_json()).unwrap();
    let mut m = Models::new(Some(dir));
    let mut d = Drawing::new("arrumar", Format::A4);
    let folha = d.sheets[0].id;
    let fonte = Source { path: "p.fkp".into(), display_state: String::new(), hidden: vec![] };
    let v = d.add_view(folha, fonte, ViewKind::Standard(Dir::Topo), [150., 100.], 1.);
    let mut nova = |d: &mut Drawing, a: [f64; 3], b: [f64; 3], offset: f64| {
        let id = d.alloc();
        d.dims.push(Dim { id, view: v, kind: DimKind::Horizontal, anchors: vec![a, b], offset, ..Default::default() });
        id
    };
    let grande = nova(&mut d, [0., 60., 10.], [100., 60., 10.], 3.);
    let pequena = nova(&mut d, [0., 60., 10.], [30., 60., 10.], 40.);
    assert_eq!(empilhar(&mut d, &mut m, v, 8.), 2);
    let p = m.proj(&d, v);
    let vw = d.view(v).unwrap().clone();
    let borda = view_rect(&vw, &p).1[1];
    let topo_da_peca = to_sheet(&vw, &p, p.hi)[1];
    let linha = |d: &Drawing, id: Id| topo_da_peca + d.dims.iter().find(|x| x.id == id).unwrap().offset;
    assert!((linha(&d, pequena) - (borda + 8.)).abs() < 0.01, "{}", linha(&d, pequena));
    assert!((linha(&d, grande) - (borda + 16.)).abs() < 0.01, "{}", linha(&d, grande));
    assert_eq!(alinhar(&mut d, &mut m, grande), 1);
    assert!((linha(&d, pequena) - linha(&d, grande)).abs() < 0.01);
}
