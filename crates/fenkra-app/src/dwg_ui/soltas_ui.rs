// SPDX-License-Identifier: LGPL-2.1-or-later
//! Faixa "N cotas perderam a referência": leva a cada uma, na folha certa, para religar.

use super::*;
use fenkra_desenho::soltas;

/// Mostra a faixa e leva à próxima (botão ou Enter). Chamar depois que as caixas da folha existem.
pub(super) fn faixa(ctx: &egui::Context, st: &mut DwgState, rect: Rect, altura_da_folha: f32) {
    // o destino escolhido no quadro anterior: agora as caixas são as da folha dele
    if let Some(id) = st.ir_para {
        if let Some((_, lo, hi)) = st.boxes.iter().find(|b| b.0 == id).copied() {
            let (x, y) = (((lo[0] + hi[0]) / 2.) as f32, ((lo[1] + hi[1]) / 2.) as f32);
            st.origin = Some(rect.center().to_vec2() - Vec2::new(x, altura_da_folha - y) * st.zoom);
            st.ir_para = None;
            ctx.request_repaint();
        }
    }
    if st.soltas.is_empty() || st.tool.is_some() || st.reassign.is_some() {
        return;
    }
    let enter = !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Enter));
    let mut ir = enter && st.sel.is_some_and(|s| st.soltas.iter().any(|x| x.id == s));
    egui::Area::new(egui::Id::new("dwg_cotas_soltas")).order(egui::Order::Foreground).fixed_pos(egui::pos2(rect.center().x - 180., rect.top() + 8.)).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.colored_label(ui.visuals().warn_fg_color, format!("{} {}", st.soltas.len(), tr("cotas ou anotações perderam a referência")));
                ir |= ui.button(tr("Próxima (Enter)")).on_hover_text(tr("Vai até a próxima; use Reatribuir para religar")).clicked();
            });
        });
    });
    if ir {
        let Some(s) = soltas::proxima(&st.soltas, st.sel) else { return };
        if st.sheet != s.folha {
            st.sheet = s.folha;
            st.items = None;
            st.boxes.clear();
            st.refresh_broken();
        }
        st.sel = Some(s.id);
        st.props_open = false;
        st.ir_para = Some(s.id);
        ctx.request_repaint();
    }
}
