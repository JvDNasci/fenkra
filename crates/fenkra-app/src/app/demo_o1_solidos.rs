// SPDX-License-Identifier: LGPL-2.1-or-later
//! Cenas para a foto de B493 (`FENKRA_DEMO_JANELA=regioes`) e B495 (`furo_tipo`, `furo_posicoes`).

use super::*;
use fenkra_core::{Document, Extent, FeatureKind, PlaneRef, OriginPlane, PointRef};

impl App {
    pub(super) fn demo_o1_solidos(&mut self, ctx: &egui::Context, nome: &str) -> bool {
        if !matches!(nome, "regioes" | "furo_tipo" | "furo_posicoes") {
            return false;
        }
        let mut d = Document::new("Peça");
        let mut sk = fenkra_core::SketchData::default();
        let xy = PlaneRef::Origin(OriginPlane::XY);
        let extrusao = |sketch, alto: &str, regioes| fenkra_core::Extrude { sketch, op: fenkra_core::BoolOp::Add, extent: Extent::Blind(alto.into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: fenkra_core::ExtrudeEnds { regioes, ..Default::default() } };
        let f = if nome == "regioes" {
            let mut al = || d.alloc();
            sk.add_rect(&mut al, [-20., -10.], [20., 10.], false);
            let c = sk.add_point(&mut al, 20., 10.);
            sk.add_curve(&mut al, fenkra_core::sketch::Curve::Circle { c, r: 10. }, false);
            let s = d.add_feature(FeatureKind::Sketch(fenkra_core::Sketch { plane: xy, data: sk }));
            d.add_feature(FeatureKind::Extrude(extrusao(s, "10", vec![fenkra_core::RegiaoEsboco { ponto: [-5., 0.], curvas: vec![] }])))
        } else {
            sk.add_rect(&mut || d.alloc(), [-50., -20.], [50., 20.], false);
            let s = d.add_feature(FeatureKind::Sketch(fenkra_core::Sketch { plane: xy, data: sk }));
            d.add_feature(FeatureKind::Extrude(extrusao(s, "20", vec![])));
            let mut h = fenkra_core::Hole { sketch: fenkra_core::Id(0), kind: fenkra_core::HoleKind::Simples, diameter: "6.6".into(), depth: Extent::ThroughAll, thread: None, thread_modeled: false, standard: None, points: [-30., 0., 30.].map(|x| PointRef::Fixed([x, 0., 20.])).to_vec(), dir: None, reverse: false, tip: None, taper: "0".into(), left_hand: false, extra: Default::default() };
            let mut e = fenkra_solidos::furo_norma::ler_escolha(None);
            e.sextavada = true;
            fenkra_solidos::furo_norma::aplicar_norma(&mut h, &e, 1, false);
            d.add_feature(FeatureKind::Hole(h))
        };
        if nome == "furo_posicoes" {
            let idx = d.features.len() - 1;
            ctx.data_mut(|m| m.insert_temp(egui::Id::new(("etapa_do_furo", idx)), crate::furo_etapas::Etapa::Posicoes));
        }
        self.open.doc = d;
        self.sent_doc = None;
        self.scene_dirty = true;
        self.request_recompute();
        self.start_session(f, false, None);
        true
    }
}
