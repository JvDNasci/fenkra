// SPDX-License-Identifier: LGPL-2.1-or-later
//! Corte por multi-seções: muitas seções próximas cortam, e o que não corta diz por quê.
//! Bloco de 40 × 40 × 10 (16000 mm³), z de 0 a 10; seções quadradas de 10 × 10.

mod common;

use common::*;
use fenkra_core::*;
use fenkra_solidos::{corte_secoes, recompute, Status};

const XY: PlaneRef = PlaneRef::Origin(OriginPlane::XY);

/// `n` seções de z = -1 a z = 11, com o centro em (x, 0).
fn peca(n: usize, x: f64) -> (Document, Id) {
    let mut d = Document::new("corte");
    let base = sk_rect(&mut d, XY, [-20., -20.], [20., 20.]);
    d.add_feature(ext(base, BoolOp::Add, "10"));
    let mut sections = vec![];
    for i in 0..n {
        let z = -1. + 12. * i as f64 / (n - 1) as f64;
        let pl = d.add_offset_plane(XY, &format!("{z}"));
        sections.push(sk_rect(&mut d, PlaneRef::Datum(pl), [x - 5., -5.], [x + 5., 5.]));
    }
    let id = d.add_feature(FeatureKind::Loft(Loft { sections, ruled: false, closed: false, op: BoolOp::Cut, torcao: vec![], inicio: Default::default(), fim: Default::default() }));
    (d, id)
}

/// Saem 10 × 10 × 10 = 1000, com 2 ou com 41 seções (a cada 0,3 mm), por qualquer dos caminhos.
#[test]
fn muitas_secoes_proximas_cortam_o_mesmo_que_duas() {
    if !kernel_disponivel() {
        return;
    }
    for n in [2, 41] {
        let (d, id) = peca(n, 0.);
        let r = recompute(&d);
        assert!(matches!(&r.status[&id], Status::Ok | Status::Warning(_)), "{n}: {:?}", r.status[&id]);
        assert!((volume_total(&r) - 15000.).abs() < 0.01, "{n}: {}", volume_total(&r));
        let volta = Document::from_json(&d.to_json()).unwrap();
        assert!((volume_total(&recompute(&volta)) - 15000.).abs() < 0.01);
    }
}

#[test]
fn corte_que_passa_fora_do_corpo_avisa_e_nao_muda_nada() {
    if !kernel_disponivel() {
        return;
    }
    let (d, id) = peca(3, 200.);
    let r = recompute(&d);
    assert_eq!(r.status[&id], Status::Warning(corte_secoes::NAO_ALCANCA.into()));
    assert!((volume_total(&r) - 16000.).abs() < 1e-6);
}
