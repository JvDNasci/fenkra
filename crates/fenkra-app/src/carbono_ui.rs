// SPDX-License-Identifier: LGPL-2.1-or-later
//! B147: quadro "Pegada de carbono do material" nas propriedades da peça.

use crate::i18n::tr;
use eframe::egui::{self, RichText};
use fenkra_core::carbono::{definir, pegada, FatorCarbono};
use fenkra_core::{Document, Id};

pub static TEXTOS: &[(&str, &str)] = &[
    ("Pegada de carbono do material", "Material carbon footprint"),
    ("Massa vezes o fator de cada material. Só o material: fabricação, transporte e uso não entram.", "Mass times each material's factor. Material only: manufacturing, transport and use are not included."),
    ("kg de CO₂ equivalente por kg de material. Digite o número da sua fonte; o programa não sugere nenhum.", "kg of CO₂ equivalent per kg of material. Type the number from your source; the program does not suggest one."),
    ("Fonte do fator", "Factor source"),
    ("sem fator", "no factor"),
    ("sem fonte informada", "no source given"),
    ("Total do material", "Material total"),
    ("Conta incompleta: falta fator ou densidade de algum material.", "Incomplete: a material is missing its factor or density."),
];

/// Quadro dentro das propriedades da peça. `corpos`: coletor e volume em mm³.
pub fn quadro(ui: &mut egui::Ui, doc: &mut Document, corpos: &[(Id, f64)]) {
    ui.label(RichText::new(tr("Massa vezes o fator de cada material. Só o material: fabricação, transporte e uso não entram.")).weak().small());
    let p = pegada(doc, corpos);
    for (i, l) in p.linhas.iter().enumerate() {
        let atual = doc.carbono.iter().find(|f| f.material == l.material).cloned();
        let mut f = atual.clone().unwrap_or_else(|| FatorCarbono { material: l.material.clone(), ..Default::default() });
        ui.push_id(("carbono", i), |ui| {
            let conta = l.kg_co2e.map_or_else(|| tr("sem fator").to_string(), |c| crate::app::loc(format!("{c:.3} kg CO₂e")));
            ui.label(format!("{}: {} · {conta}", l.material, crate::app::loc(format!("{:.3} kg", l.massa_kg))));
            ui.horizontal(|ui| {
                let r = ui.add(crate::ui_ext::dv(&mut f.fator).range(0.0..=10000.).speed(0.05).suffix(" kg CO₂e/kg"));
                crate::ui_ext::wheel(ui, &r, &mut f.fator);
                r.on_hover_text(tr("kg de CO₂ equivalente por kg de material. Digite o número da sua fonte; o programa não sugere nenhum."));
                ui.add(egui::TextEdit::singleline(&mut f.fonte).desired_width(140.).hint_text(tr("Fonte do fator")));
            });
            if l.kg_co2e.is_some() && f.fonte.trim().is_empty() {
                ui.label(RichText::new(tr("sem fonte informada")).weak().small());
            }
        });
        if atual.as_ref() != Some(&f) {
            definir(doc, f);
        }
    }
    if p.linhas.is_empty() {
        ui.label(RichText::new(tr("sem corpos")).weak());
        return;
    }
    ui.label(RichText::new(format!("{}: {}", tr("Total do material"), crate::app::loc(format!("{:.3} kg CO₂e", p.total())))).strong());
    if !p.completa() {
        ui.label(RichText::new(tr("Conta incompleta: falta fator ou densidade de algum material.")).color(crate::theme::st_warn()).small());
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn quadro_desenha_sem_mudar_a_peca_e_textos_tem_traducao() {
        let mut doc = Document::new("p");
        let c = doc.add_collector("A");
        let antes = doc.to_json();
        let ctx = egui::Context::default();
        let mut saida = ctx.run_ui(egui::RawInput::default(), |ui| quadro(ui, &mut doc, &[(c, 1e6)]));
        saida.textures_delta.clear();
        assert_eq!(doc.to_json(), antes, "só olhar não grava fator");
        assert!(TEXTOS.iter().all(|(pt, en)| !pt.is_empty() && !en.is_empty()));
    }
}
