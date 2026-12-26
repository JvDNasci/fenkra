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
    // o plano está em z = 30, acima da aba (26 a 28), e o recorte entra contra a normal dele: para baixo
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Cut, extent: Extent::Blind(s("5")), reverse: false, taper: s("0"), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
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

fn aba_com_recuo(d: &mut Document, edge: [f64; 3], comprimento: &str, recuo: &str) {
    d.add_feature(FeatureKind::SmFlange(SmFlange { edge, length: s(comprimento), angle: s("90"), radius: None, off1: s(recuo), off2: s(recuo), flip: false, relief: None, relief_kind: 0, side: 0, miter: false, min_gap: true, edge_key: None }));
}

/// Base com quatro abas de 20 e os quatro cantos com alívio de 4 mm (redondo = 1, quadrado = 2).
fn caixa_de_quatro_abas(alivio: u8) -> Document {
    let mut d = base();
    for e in [[100., 25., 2.], [50., 50., 2.], [0., 25., 2.], [50., 0., 2.]] {
        aba(&mut d, e, "20");
    }
    d.add_feature(FeatureKind::SmCornerClose(SmCornerClose { at: [100., 50., 2.], kind: 3, gap: s("0.5"), ratio: s("1"), narrow: false, propagate: true, invert: false, relief_kind: alivio, relief_size: s("4") }));
    d
}

/// Volume a menos de `tol` mm³ (mais apertado que `confere`: os alívios somam só uns 80 mm³).
fn volume_justo(r: &RecomputeResult, volume: f64, tol: f64) {
    let v = r.bodies[0].mass.volume;
    assert!((v - volume).abs() < tol, "volume {v}, esperado {volume}");
}

/// Aceite do B488: caixa de quatro abas com alívio nos quatro cantos, dobrada e planificada.
///
/// À mão, com alívio de lado ou diâmetro 4 centrado no vértice: três dos quatro quadrantes têm chapa
/// (a base e a tira de cada aba). Área de um quadrante `q`: redondo π·2²/4 = 3,1416; quadrado 2·2 = 4.
/// Planificada tira `3·q·2` por canto. Dobrada, a parte que cai na dobra acompanha o arco: cada mm²
/// da tira vale `(π/4·12) / ba` mm³ (volume da dobra por mm de largura sobre o desenvolvido).
#[test]
fn caixa_de_quatro_abas_com_alivio_nos_cantos_dobra_e_planifica() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let ba = chapa::compensacao(2., 2., 90., 0.44).ba;
    // ba = π/2 · (2 + 0,44·2) = 4,5239
    assert!((ba - 4.5239).abs() < 1e-3);
    for (alivio, q) in [(1u8, PI), (2, 4.)] {
        let mut d = caixa_de_quatro_abas(alivio);
        let na_dobra = PI / 4. * 12. / ba;
        let canto = q * 2. + 2. * q * na_dobra;
        let v = 10_000. + vol_aba(20., 300.) - 4. * canto;
        let r = confere(&d, v, [-4., -4., 0.], [104., 54., 24.]);
        volume_justo(&r, v, 4.);
        assert_eq!(r.bend_lines.len(), 4, "uma linha de dobra por aba");

        planificada(&mut d);
        let p = ba + 20.;
        let v = 10_000. + 2. * p * 300. - 4. * 3. * q * 2.;
        let r = confere(&d, v, [-p, -p, 0.], [100. + p, 50. + p, 2.]);
        volume_justo(&r, v, 0.5);
    }
}

/// Nove paredes na mesma peça: a base, quatro abas e um retorno de 10 para dentro em cada uma, com
/// recuo de 15 nas pontas para não se encontrarem.
#[test]
fn caixa_com_retornos_nas_quatro_abas_dobra_e_planifica() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = caixa_de_quatro_abas(2);
    for e in [[102., 25., 24.], [50., 52., 24.], [-2., 25., 24.], [50., -2., 24.]] {
        aba_com_recuo(&mut d, e, "10", "15");
    }
    let ba = chapa::compensacao(2., 2., 90., 0.44).ba;
    let na_dobra = PI / 4. * 12. / ba;
    // larguras dos retornos: 20 + 70 + 20 + 70 = 180
    let v = 10_000. + vol_aba(20., 300.) + vol_aba(10., 180.) - 4. * (8. + 8. * na_dobra);
    let r = confere(&d, v, [-4., -4., 0.], [104., 54., 28.]);
    assert_eq!(r.bend_lines.len(), 8);
    planificada(&mut d);
    let p = 2. * ba + 30.;
    let v = 10_000. + 2. * (ba + 20.) * 300. + 2. * (ba + 10.) * 180. - 96.;
    confere(&d, v, [-p, -p, 0.], [100. + p, 50. + p, 2.]);
}

/// Fechar o canto com alívio junto, nos dois estados: um corpo só, válido, e o alívio aparece.
#[test]
fn canto_fechado_com_alivio_continua_um_corpo_nos_dois_estados() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    for plana in [false, true] {
        let mut volumes = vec![];
        for alivio in [0u8, 1] {
            let mut d = caixa_de_quatro_abas(1);
            if let FeatureKind::SmCornerClose(c) = &mut d.features.last_mut().unwrap().kind {
                (c.kind, c.relief_kind) = (0, alivio);
            }
            d.sheet.as_mut().unwrap().flat = plana;
            let r = recompute(&d);
            let id = d.features.last().unwrap().id;
            assert!(matches!(r.status.get(&id), Some(Status::Ok)), "plana {plana}: {:?}", r.status.get(&id));
            assert_eq!(r.bodies.len(), 1);
            assert!(final_shape(&d).unwrap().is_valid());
            volumes.push(r.bodies[0].mass.volume);
        }
        // quatro cantos de três quadrantes: perto de 75 mm³ em qualquer estado
        let tirou = volumes[0] - volumes[1];
        assert!((tirou - 76.).abs() < 6., "plana {plana}: o alívio tirou {tirou}");
    }
}
