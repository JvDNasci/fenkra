// SPDX-License-Identifier: LGPL-2.1-or-later
//! B616: opções do texto gravado ou em relevo, dentro do painel da extrusão.

use crate::editor::{expr, Vars};
use crate::i18n::tr;
use eframe::egui;
use fenkra_core::{Extrude, TextoPerfil};
use fenkra_solidos::texto_perfil::FONTES;

pub fn secao(ui: &mut egui::Ui, e: &mut Extrude, vars: &Vars) {
    let mut ligado = e.ends.texto.is_some();
    if crate::editor::check(ui, &mut ligado, "Texto no lugar do perfil")
        .on_hover_text(tr("Grava o texto na peça (operação Remover) ou faz relevo (Adicionar). O sketch dá o plano: use um sketch na face plana onde o texto vai. A distância é a profundidade ou a altura."))
        .changed()
    {
        e.ends.texto = ligado.then(TextoPerfil::default);
        e.ends.regioes.clear();
    }
    let Some(t) = &mut e.ends.texto else { return };
    crate::editor::section(ui, "Texto");
    let campo = ui.add(egui::TextEdit::singleline(&mut t.texto).desired_width((crate::ui_ext::sobra(ui) - 8.).clamp(70., 220.))).on_hover_text(tr("Palavra ou frase de uma linha. Exemplo: FENKRA 01."));
    crate::campos::numero(ui.ctx(), &campo);
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Fonte da letra"));
        let atual = FONTES.iter().find(|f| f.0 == t.fonte).map_or("", |f| f.1);
        egui::ComboBox::from_id_salt("fonte_do_texto").width(crate::ui_ext::largura_lista(ui, 160.)).selected_text(tr(atual)).show_ui(ui, |ui| {
            for (id, nome) in FONTES {
                ui.selectable_value(&mut t.fonte, id.to_string(), tr(nome));
            }
        });
    });
    expr(ui, "Altura da letra", &mut t.altura, vars, "mm");
    expr(ui, "Posição U do texto", &mut t.u, vars, "mm");
    expr(ui, "Posição V do texto", &mut t.v, vars, "mm");
    expr(ui, "Giro do texto", &mut t.angulo, vars, "°");
}
