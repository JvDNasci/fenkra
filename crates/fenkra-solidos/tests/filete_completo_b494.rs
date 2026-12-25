// SPDX-License-Identifier: LGPL-2.1-or-later
//! B494: arredondamento completo. Parede de 10 (X) x 40 (Y) x 30 (Z). No topo, a meia-cana de raio 5
//! tira a área 10·5 − π·5²/2 = 10,7301 da seção; vezes 40 de comprimento = 429,2037.
//! Volume final = 12000 − 429,2037 = 11570,7963. O topo continua em z = 30.

mod common;

use common::*;
use fenkra_core::*;
use fenkra_solidos::{recompute, Status};
use std::f64::consts::PI;

const XY: PlaneRef = PlaneRef::Origin(OriginPlane::XY);
const MEIO: [f64; 3] = [5., 20., 30.];
const LADO_A: [f64; 3] = [0., 20., 15.];
const LADO_B: [f64; 3] = [10., 20., 15.];

fn parede(mid: [f64; 3], a: [f64; 3], b: [f64; 3]) -> (Document, Id) {
    let mut d = Document::new("parede");
    let sk = sk_rect(&mut d, XY, [0., 0.], [10., 40.]);
    d.add_feature(ext(sk, BoolOp::Add, "30"));
    let id = d.add_feature(FeatureKind::Fillet(EdgeOp { value: "1".into(), edges: EdgeSel::AllOfBody, mode: EdgeMode::FullRound { mid, a, b }, prop: Default::default(), keys: vec![], extra: Default::default() }));
    (d, id)
}

#[test]
fn b494_parede_de_10_vira_meia_cana() {
    if !kernel_disponivel() {
        return;
    }
    let (d, id) = parede(MEIO, LADO_A, LADO_B);
    let r = recompute(&d);
    assert_eq!(r.status[&id], Status::Ok, "{:?}", r.status[&id]);
    let esperado = 12000. - (50. - PI * 12.5) * 40.;
    let v = volume_total(&r);
    assert!((v - esperado).abs() < 0.01, "{v} != {esperado}");
    let (lo, hi) = caixa_envolvente(&d);
    assert!((hi[2] - 30.).abs() < 1e-3 && lo[2].abs() < 1e-6, "{lo:?} {hi:?}");
}

#[test]
fn b494_ordem_errada_das_faces_da_erro_claro() {
    if !kernel_disponivel() {
        return;
    }
    // a lateral no lugar do meio
    let (d, id) = parede(LADO_A, MEIO, LADO_B);
    let r = recompute(&d);
    match &r.status[&id] {
        Status::Error(m) => assert!(m.contains("nesta ordem") || m.contains("laterais planas"), "{m}"),
        x => panic!("{x:?}"),
    }
    assert!((volume_total(&r) - 12000.).abs() < 1e-6);
}
