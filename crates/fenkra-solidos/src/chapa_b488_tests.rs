// SPDX-License-Identifier: LGPL-2.1-or-later
//! B488: várias dobras em cadeia (aba sobre aba sobre aba, aba na lateral de aba, furo na segunda aba):
//! volume, caixa e linhas de dobra, dobrada e planificada. Base 100 x 50 x 2, raio 2, fator K 0,44.

use super::*;
use std::f64::consts::PI;

fn s(x: &str) -> String {
    x.to_string()
}

fn base() -> Document {
    let mut d = Document::new("chapa");
    d.sheet = Some(SheetParams::default());
    let mut data = SketchData::default();
    let mut n = 7_900_000u64;
    let mut al = || {
        n += 1;
        Id(n)
    };
    data.add_rect(&mut al, [0., 0.], [100., 50.], false);
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    d.add_feature(FeatureKind::SmWall(SmWall { sketch: sk, reverse: false, offset: String::new(), mid: false, surface: None }));
    d
}

fn aba(d: &mut Document, edge: [f64; 3], comprimento: &str) {
    d.add_feature(FeatureKind::SmFlange(SmFlange { edge, length: s(comprimento), angle: s("90"), radius: None, off1: s("0"), off2: s("0"), flip: false, relief: None, relief_kind: 0, side: 0, miter: false, min_gap: true, edge_key: None }));
}

/// Volume de uma aba a 90° de largura `w` e trecho reto `l`: arco (raios 2 e 4) mais a parede.
fn vol_aba(l: f64, w: f64) -> f64 {
    PI / 4. * 12. * w + l * 2. * w
}

fn confere(d: &Document, volume: f64, lo: [f64; 3], hi: [f64; 3]) -> RecomputeResult {
    let r = recompute(d);
    assert!(d.features.iter().all(|f| matches!(r.status.get(&f.id), Some(Status::Ok | Status::Warning(_)))), "{:?}", r.status);
    assert_eq!(r.bodies.len(), 1);
    let v = r.bodies[0].mass.volume;
    assert!((v - volume).abs() < 1e-3 * volume, "volume {v}, esperado {volume}");
    let (a, b) = final_shape(d).expect("corpo").bbox().expect("caixa");
    for i in 0..3 {
        assert!((a[i] - lo[i]).abs() < 0.05 && (b[i] - hi[i]).abs() < 0.05, "caixa {a:?} {b:?}, esperada {lo:?} {hi:?}");
    }
    r
}

fn planificada(d: &mut Document) {
    d.sheet.as_mut().unwrap().flat = true;
}

/// Três abas em cadeia: sobe 20 em x = 100, volta 15 sobre a base (z 26 a 28) e desce 10.
#[test]
fn tres_abas_em_cadeia_dobram_e_planificam() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = base();
    aba(&mut d, [100., 25., 2.], "20");
    aba(&mut d, [102., 25., 24.], "15");
    aba(&mut d, [85., 25., 26.], "10");
    let v = 10_000. + vol_aba(20., 50.) + vol_aba(15., 50.) + vol_aba(10., 50.);
    confere(&d, v, [0., 0., 0.], [104., 50., 28.]);
    // planificada: uma tira de 100 + 3 compensações + 20 + 15 + 10
    let ba = chapa::compensacao(2., 2., 90., 0.44).ba;
    planificada(&mut d);
    let x = 100. + 3. * ba + 45.;
    let r = confere(&d, 2. * 50. * x, [0., 0., 0.], [x, 50., 2.]);
    let inicios: Vec<f64> = r.bend_lines.iter().map(|b| b.start[0][0]).collect();
    assert_eq!(inicios.len(), 3);
    for (a, e) in inicios.iter().zip([100., 100. + ba + 20., 100. + 2. * ba + 35.]) {
        assert!((a - e).abs() < 0.01, "linhas de dobra em {inicios:?}");
    }
}

/// Furo de raio 3 feito na dobrada, na segunda aba: na planificada ele aparece na tira, a
/// 100 + compensação + 20 + compensação + 7,5 da origem.
#[test]
fn furo_na_segunda_aba_vai_junto_para_a_planificada() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = base();
    aba(&mut d, [100., 25., 2.], "20");
    aba(&mut d, [102., 25., 24.], "15");
    let plano = PlaneRef::Datum(d.add_face_plane([0., 0., 30.], [1., 0., 0.], [0., 0., 1.], None));
    let mut data = SketchData::default();
    let mut n = 7_950_000u64;
    let mut al = || {
        n += 1;
        Id(n)
    };
    let c = data.add_point(&mut al, 92.5, 25.);
    data.add_curve(&mut al, fenkra_core::sketch::Curve::Circle { c, r: 3. }, false);
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: plano, data }));
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Cut, extent: Extent::Blind(s("5")), reverse: true, taper: s("0"), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    let furo = PI * 9. * 2.;
    confere(&d, 10_000. + vol_aba(20., 50.) + vol_aba(15., 50.) - furo, [0., 0., 0.], [104., 50., 28.]);
    let ba = chapa::compensacao(2., 2., 90., 0.44).ba;
    planificada(&mut d);
    let x = 100. + 2. * ba + 35.;
    confere(&d, 2. * 50. * x - furo, [0., 0., 0.], [x, 50., 2.]);
    // o centro do furo não tem material
    let corpo = final_shape(&d).unwrap();
    let cx = 100. + 2. * ba + 20. + 7.5;
    let (q, _) = corpo.surface_near([cx, 25., 2.]).unwrap();
    assert!((geo3d::dist(q, [cx, 25., 2.]) - 3.).abs() < 0.05, "a borda do furo fica a 3 do centro: {q:?}");
}

/// Aba na aresta lateral da primeira aba: sai para y negativo; planificada, é um braço ao lado dela.
#[test]
fn aba_na_lateral_de_aba_dobra_e_planifica() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = base();
    aba(&mut d, [100., 25., 2.], "20");
    aba(&mut d, [102., 0.0001, 14.], "10");
    confere(&d, 10_000. + vol_aba(20., 50.) + vol_aba(10., 20.), [0., -4., 0.], [104., 50., 24.]);
    let ba = chapa::compensacao(2., 2., 90., 0.44).ba;
    planificada(&mut d);
    let v = 10_000. + 2. * 50. * (ba + 20.) + 2. * 20. * (ba + 10.);
    confere(&d, v, [0., -(ba + 10.), 0.], [100. + ba + 20., 50., 2.]);
}
