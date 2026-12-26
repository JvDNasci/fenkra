// SPDX-License-Identifier: LGPL-2.1-or-later
//! Seção "Plano de corte das barras" da lista de corte. O cálculo está em
//! `fenkra_solidos::st_plano_corte`.

use crate::app::App;
use crate::i18n::tr;
use crate::theme;
use eframe::egui::{self, RichText};
use fenkra_solidos::st_plano_corte::{csv, planejar, Ajustes, PlanoDoPerfil};
use fenkra_solidos::CutRow;

pub fn secao(app: &mut App, ui: &mut egui::Ui, linhas: &[CutRow]) {
    egui::CollapsingHeader::new(tr("Plano de corte das barras")).id_salt("st_plano_corte").show(ui, |ui| {
        let id = egui::Id::new("st_plano_ajustes");
        let padrao = app.open.doc.props.stock_length.trim().parse::<f64>().ok().filter(|v| *v > 0.).unwrap_or(6000.);
        let mut aj = ui.data(|d| d.get_temp::<Ajustes>(id)).unwrap_or(Ajustes { barra: padrao, serra: 3., sobra_minima: 300. });
        ui.horizontal(|ui| {
            ui.label(tr("Barra"));
            ui.add(crate::ui_ext::dv(&mut aj.barra).speed(10.0).range(1.0..=100_000.0).suffix(" mm").dica(tr("Comprimento da barra comercial, por exemplo 6000 ou 12000.")));
            ui.label(tr("Serra"));
            ui.add(crate::ui_ext::dv(&mut aj.serra).speed(0.1).range(0.0..=50.0).suffix(" mm").dica(tr("Largura do corte, perdida entre uma peça e a seguinte.")));
            ui.label(tr("Sobra mínima"));
            ui.add(crate::ui_ext::dv(&mut aj.sobra_minima).speed(5.0).range(0.0..=100_000.0).suffix(" mm").dica(tr("Retalho deste tamanho para cima volta ao estoque e não conta como perda.")));
        });
        ui.data_mut(|d| d.insert_temp(id, aj));
        match planejar(linhas, aj) {
            Ok(planos) => {
                for p in &planos {
                    perfil(ui, p, aj);
                }
                if ui.button(tr("Exportar plano em CSV…")).on_hover_text(tr("Uma linha por peça, na ordem de corte de cada barra.")).clicked() {
                    if let Some(caminho) = crate::dialogo_dono::novo().add_filter("CSV", &["csv"]).set_file_name("plano_de_corte.csv").save_file() {
                        match std::fs::write(&caminho, csv(&planos)) {
                            Ok(()) => app.toast(tr("Plano de corte exportado"), false),
                            Err(e) => app.toast(format!("{}: {e}", tr("Falha ao salvar:")), true),
                        }
                    }
                }
            }
            Err(e) => {
                ui.colored_label(theme::st_warn(), tr(&e));
            }
        }
    });
}

fn perfil(ui: &mut egui::Ui, p: &PlanoDoPerfil, aj: Ajustes) {
    ui.label(RichText::new(format!("{} · {} · {} {} · {} {:.1}%", p.perfil, p.material, p.barras.len(), tr("barra(s)"), tr("perda"), p.perda)).strong());
    if !p.minimo {
        ui.label(RichText::new(tr("Muitas peças: o plano é bom, mas não há garantia de que use o mínimo de barras.")).weak().small());
    }
    for (item, len) in &p.fora {
        ui.colored_label(theme::st_warn(), format!("{} {item}: {len:.1} mm {}", tr("Item"), tr("é maior que a barra e precisa de emenda")));
    }
    let (traco, fundo, texto) = (ui.visuals().widgets.noninteractive.fg_stroke.color, ui.visuals().extreme_bg_color, ui.visuals().text_color());
    let cheio = theme::accent(ui.visuals()).gamma_multiply(0.35);
    for (i, b) in p.barras.iter().enumerate() {
        let largura = ui.available_width().max(120.);
        let (r, resp) = ui.allocate_exact_size(egui::vec2(largura, 18.), egui::Sense::hover());
        let pintor = ui.painter_at(r);
        pintor.rect_filled(r, 0., fundo);
        let escala = r.width() / aj.barra as f32;
        let mut x = r.left();
        for (item, len) in &b.pecas {
            let w = *len as f32 * escala;
            let q = egui::Rect::from_min_size(egui::pos2(x, r.top()), egui::vec2(w, r.height()));
            pintor.rect_filled(q.shrink(0.5), 0., cheio);
            if w > 46. {
                pintor.text(q.center(), egui::Align2::CENTER_CENTER, format!("{item}: {len:.0}"), egui::FontId::proportional(11.), texto);
            }
            x += w + aj.serra as f32 * escala;
        }
        pintor.line_segment([r.left_bottom(), r.right_bottom()], egui::Stroke::new(1., traco));
        let lista = b.pecas.iter().map(|(n, l)| format!("{n}: {l:.1}")).collect::<Vec<_>>().join(" · ");
        resp.on_hover_text(format!("{} {}: {lista} · {} {:.1} mm", tr("Barra"), i + 1, tr("sobra"), b.sobra));
    }
}
