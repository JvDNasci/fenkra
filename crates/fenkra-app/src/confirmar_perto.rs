// SPDX-License-Identifier: LGPL-2.1-or-later
//! B601: depois de arrastar uma alça, o Concluir aparece ali perto, sem atravessar a tela até o
//! painel. Some quando o comando fecha.

use crate::app::App;
use crate::i18n::tr;
use eframe::egui::{self, Rect};

fn chave() -> egui::Id {
    egui::Id::unique("b601_confirmar_perto")
}

/// `viewport` é o id do fundo da vista: arrastar a câmera não conta.
pub fn mostrar(app: &mut App, ui: &mut egui::Ui, rect: Rect, viewport: egui::Id) {
    let ctx = ui.ctx().clone();
    let Some(id) = app.session.as_ref().map(|s| s.id.0) else {
        ctx.data_mut(|d| d.remove::<(u64, egui::Pos2)>(chave()));
        return;
    };
    let borda = rect.left() + app.settings.coluna_largura;
    if ctx.dragged_id().is_some_and(|d| d != viewport) {
        if let Some(p) = ctx.input(|i| i.pointer.latest_pos()).filter(|p| rect.contains(*p) && p.x > borda) {
            ctx.data_mut(|d| d.insert_temp(chave(), (id, p)));
        }
        return;
    }
    let Some((de, p)) = ctx.data(|d| d.get_temp::<(u64, egui::Pos2)>(chave())) else { return };
    if de != id {
        return;
    }
    let lado = egui::vec2(28., 28.);
    let onde = Rect::from_min_size((p + egui::vec2(20., 16.)).clamp(rect.min, rect.max - lado), lado);
    let d = crate::theme::cor_principal(ui.visuals());
    let (f, t) = crate::barra_comando::principal([d.r(), d.g(), d.b()]);
    let cor = crate::theme::cor_de;
    let botao = egui::Button::new(egui::RichText::new("✔").strong().color(cor(t))).fill(cor(f));
    let motivo = app.andamento_do_comando(&crate::campos::caixas(&ctx, id)).0;
    let r = ui.add_enabled_ui(motivo.is_none(), |ui| ui.put(onde, botao)).inner;
    if r.on_hover_text(tr("Concluir")).on_disabled_hover_text(motivo.unwrap_or_default()).clicked() {
        app.confirmar_sessao();
    }
}
