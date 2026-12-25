// SPDX-License-Identifier: LGPL-2.1-or-later
//! B570: escolha do material da chapa no painel, com busca e a origem do raio mínimo.

use crate::i18n::tr;
use eframe::egui::{self, RichText};

/// Campo de busca da biblioteca; devolve o texto (guardado enquanto o programa está aberto).
pub fn busca(ui: &mut egui::Ui) -> String {
    let id = egui::Id::new("chapa_material_busca");
    let mut texto: String = ui.data_mut(|d| d.get_temp(id).unwrap_or_default());
    ui.horizontal(|ui| {
        ui.label(tr("Buscar material"));
        ui.add(egui::TextEdit::singleline(&mut texto).desired_width(180.)).on_hover_text(tr("Filtra pelo nome ou pela família, por exemplo: aeronáutico, inox, 2024."));
    });
    ui.data_mut(|d| d.insert_temp(id, texto.clone()));
    texto
}

/// Lista dos materiais que passam na busca, separados por família.
pub fn lista(ui: &mut egui::Ui, busca: &str, material: &mut String) {
    let atual = if material.is_empty() { tr("(à mão)").to_string() } else { material.clone() };
    egui::ComboBox::from_id_salt("chapa_material").selected_text(atual).width(260.).show_ui(ui, |ui| {
        ui.selectable_value(material, String::new(), tr("(à mão)"));
        let achados = fenkra_core::chapa_materiais::busca_materiais(busca);
        if achados.is_empty() {
            ui.label(tr("nenhum material com esse nome"));
        }
        let mut familia = "";
        for m in achados {
            if m.familia != familia {
                familia = m.familia;
                ui.label(RichText::new(tr(familia)).weak().small());
            }
            ui.selectable_value(material, m.nome.to_string(), m.nome);
        }
    });
}

/// Diz se o raio mínimo do material tem publicação ou é só sugestão.
pub fn procedencia(ui: &mut egui::Ui, material: &str) {
    let Some(m) = fenkra_core::chapa_materiais::material_de_chapa(material) else { return };
    match m.fonte_raio {
        Some(f) => {
            ui.label(RichText::new(format!("{} {f}. {}", tr("raio mínimo conforme"), tr("Fator K e joggle são sugestão de partida."))).weak().small());
        }
        None => {
            let cor = ui.visuals().warn_fg_color;
            ui.label(RichText::new(tr("Sugestão sem fonte: confira o raio e o fator K na ficha do material antes de fabricar.")).color(cor).small());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busca_lista_e_origem_desenham() {
        let ctx = egui::Context::default();
        let mut material = "Alumínio 6061-T6".to_string();
        let mut saida = ctx.run_ui(Default::default(), |ui| {
            let b = busca(ui);
            lista(ui, &b, &mut material);
            procedencia(ui, &material);
            procedencia(ui, "Alumínio aeronáutico 7075-T6");
        });
        saida.textures_delta.clear();
        assert_eq!(material, "Alumínio 6061-T6");
    }
}
