// SPDX-License-Identifier: LGPL-2.1-or-later
//! Término da revolução e da ranhura no painel: por ângulo, até o próximo, até a face e até o vértice, com os
//! mesmos nomes e ícones do término da extrusão.

use crate::feat_ui::icon_choice;
use crate::geo_ui::{self, Seed};
use crate::i18n::tr;
use eframe::egui::{self, RichText};
use fenkra_core::*;

pub fn termino(ui: &mut egui::Ui, doc: &Document, me: Id, r: &mut Revolve, seed: &Seed) {
    ui.label(RichText::new(tr("Término")).weak());
    let cur = match r.end {
        None => 0,
        Some(RevolveEnd::Next) => 1,
        Some(RevolveEnd::Face(_)) => 2,
        Some(RevolveEnd::Vertex(_)) => 3,
    };
    let opts = [
        ("ext_cego", "Ângulo", "Gira o ângulo digitado", cur == 0),
        ("ext_ate_face", "Até o próximo", "Para na primeira parede do corpo nesse sentido", cur == 1),
        ("ext_ate_superficie", "Até a superfície", "Termina numa superfície ou face", cur == 2),
        ("ponto_coord", "Até o vértice", "Para no meio plano que passa pelo eixo e pelo ponto", cur == 3),
    ];
    if let Some(i) = icon_choice(ui, &opts).filter(|i| *i != cur) {
        r.end = match i {
            1 => Some(RevolveEnd::Next),
            2 => Some(RevolveEnd::Face(seed.surface.unwrap_or_else(crate::slots::surf))),
            3 => Some(RevolveEnd::Vertex(seed.points.first().cloned().unwrap_or_else(crate::slots::point))),
            _ => None,
        };
        if r.end.is_some() {
            // o término vale para um lado só
            r.symmetric = false;
            r.angle2 = None;
        }
    }
    match &mut r.end {
        Some(RevolveEnd::Face(s)) => geo_ui::surf_slot(ui, "rv_ate", "Até a superfície", doc, me, s, seed),
        Some(RevolveEnd::Vertex(p)) => geo_ui::point_slot(ui, "rv_vert", "Até o vértice", doc, me, p, seed),
        _ => {}
    }
}
