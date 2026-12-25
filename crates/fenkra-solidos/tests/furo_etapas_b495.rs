// SPDX-License-Identifier: LGPL-2.1-or-later
//! B495: furo por norma em três posições: troca de tamanho e de ajuste recalcula os três.
//!
//! Placa de 100 x 40 x 20; três furos com rebaixo para cabeça sextavada, passantes. Volume retirado
//! de cada furo = π·(d/2)²·20 (furo) + π·((D/2)² − (d/2)²)·p (anel do rebaixo).
//! M6 normal: d 6,6; D 18; p 4,4. M8 normal: d 9; D 24; p 5,9. M8 fino: d 8,4. M8 folgado: d 10.

mod common;

use common::*;
use fenkra_core::*;
use fenkra_solidos::furo_norma::{aplicar_norma, ler_escolha};
use fenkra_solidos::{recompute, Status};
use std::f64::consts::PI;

const XY: PlaneRef = PlaneRef::Origin(OriginPlane::XY);

fn retirado(d: f64, boca: f64, p: f64) -> f64 {
    3. * PI * (d * d / 4. * 20. + (boca * boca - d * d) / 4. * p)
}

#[test]
fn b495_trocar_m6_por_m8_e_o_ajuste_recalcula_as_tres_posicoes() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("furos");
    let base = sk_rect(&mut d, XY, [0., 0.], [100., 40.]);
    d.add_feature(ext(base, BoolOp::Add, "20"));
    let pontos = sk_pontos(&mut d, XY, &[[20., 20.], [50., 20.], [80., 20.]]);
    let mut h = Hole { sketch: pontos, kind: HoleKind::Simples, diameter: "1".into(), depth: Extent::ThroughAll, thread: None, thread_modeled: false, standard: None, points: vec![], dir: None, reverse: false, tip: None, taper: "0".into(), left_hand: false, extra: Default::default() };
    let escolha = |t: &str, folga: &str| {
        let mut e = ler_escolha(None);
        (e.tamanho, e.folga, e.sextavada) = (t.into(), folga.into(), true);
        e
    };
    assert!(aplicar_norma(&mut h, &escolha("M6x1", "normal"), 1, false));
    // o sketch dos pontos está no plano de baixo: o furo sobe pela placa
    h.reverse = true;
    let id = d.add_feature(FeatureKind::Hole(h.clone()));
    for (t, folga, dia, boca, p) in [("M6x1", "normal", 6.6, 18., 4.4), ("M8x1.25", "normal", 9., 24., 5.9), ("M8x1.25", "fino", 8.4, 24., 5.9), ("M8x1.25", "folgado", 10., 24., 5.9)] {
        assert!(aplicar_norma(&mut h, &escolha(t, folga), 1, false));
        d.feature_mut(id).unwrap().kind = FeatureKind::Hole(h.clone());
        let r = recompute(&d);
        assert_eq!(r.status[&id], Status::Ok, "{:?}", r.status[&id]);
        let esperado = 80000. - retirado(dia, boca, p);
        let v = volume_total(&r);
        assert!((v - esperado).abs() < 1e-3, "{t} {folga}: {v} != {esperado}");
    }
    // a escolha volta inteira do texto gravado
    assert_eq!(ler_escolha(h.standard.as_deref()), escolha("M8x1.25", "folgado"));
}
