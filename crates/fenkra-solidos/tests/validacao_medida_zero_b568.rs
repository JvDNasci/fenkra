// SPDX-License-Identifier: LGPL-2.1-or-later
//! B568: medida zero nos comandos sem prévia leve dá erro com o painel aberto e não mexe no corpo.
//! Bloco de 40 × 30 × 20 (24000 mm³).

mod common;

use common::*;
use fenkra_core::*;
use fenkra_solidos::{recompute, Status};

const XY: PlaneRef = PlaneRef::Origin(OriginPlane::XY);

#[test]
fn medida_zero_da_erro_e_guarda_o_corpo() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("zero");
    let base = sk_rect(&mut d, XY, [-20., -15.], [20., 15.]);
    d.add_feature(ext(base, BoolOp::Add, "20"));
    let perfil = sk_rect(&mut d, XY, [30., 0.], [35., 5.]);
    let casos = [
        ext(perfil, BoolOp::Add, "0"),
        FeatureKind::Primitive(Primitive { kind: PrimKind::Caixa, plane: XY, a: "10".into(), b: "0".into(), c: "10".into(), d: "0".into(), op: BoolOp::Add }),
        FeatureKind::Fillet(EdgeOp { value: "0".into(), edges: EdgeSel::Edges(vec![[0., -15., 20.]]), mode: EdgeMode::Constant, prop: Default::default(), keys: vec![], extra: Default::default() }),
    ];
    for k in casos {
        let mut d = d.clone();
        let id = d.add_feature(k);
        let r = recompute(&d);
        assert!(matches!(&r.status[&id], Status::Error(m) if !m.is_empty()), "{:?}", r.status[&id]);
        assert!((volume_total(&r) - 24000.).abs() < 1e-3, "{}", volume_total(&r));
    }
}
