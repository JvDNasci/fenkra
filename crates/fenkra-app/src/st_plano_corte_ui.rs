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
        let padrao = app.doc().props.stock_length.trim().parse::<f64>().ok().filter(|v| *v > 0.).unwrap_or(6000.);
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
                ui.colored_label(theme::st_warn(), crate::i18n::tr_msg(&e).to_string());
            }
        }
    });
}

fn perfil(ui: &mut egui::Ui, p: &PlanoDoPerfil, aj: Ajustes) {
    ui.label(RichText::new(crate::app::loc(format!("{} · {} · {} {} · {} {:.1}%", p.perfil, p.material, p.barras.len(), tr("barra(s)"), tr("perda"), p.perda))).strong());
    if !p.minimo {
        ui.label(RichText::new(tr("Muitas peças: o plano é bom, mas não há garantia de que use o mínimo de barras.")).weak().small());
    }
    for (item, len) in &p.fora {
        ui.colored_label(theme::st_warn(), crate::app::loc(format!("{} {item}: {len:.1} mm {}", tr("Item"), tr("é maior que a barra e precisa de emenda"))));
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
        resp.on_hover_text(crate::app::loc(format!("{} {}: {lista} · {} {:.1} mm", tr("Barra"), i + 1, tr("sobra"), b.sobra)));
    }
}

type Cordoes = std::sync::Arc<(fenkra_core::Document, Vec<fenkra_solidos::CordaoCalculado>)>;

/// Seção "Resumo de solda" da lista de corte.
pub fn resumo_de_solda(app: &App, ui: &mut egui::Ui) {
    egui::CollapsingHeader::new(tr("Resumo de solda")).id_salt("st_resumo_solda").show(ui, |ui| {
        let (id_taxa, id_cache) = (egui::Id::new("st_solda_taxa"), egui::Id::new("st_solda_resumo"));
        let mut taxa = ui.data(|d| d.get_temp::<f64>(id_taxa)).unwrap_or(1.5);
        ui.horizontal(|ui| {
            ui.label(tr("Taxa de deposição"));
            ui.add(crate::ui_ext::dv(&mut taxa).speed(0.05).range(0.01..=50.0).suffix(" kg/h").dica(tr("Quanto metal o processo deposita por hora de arco aberto. Digite o valor do seu processo; 1,5 é só um ponto de partida.")));
        });
        ui.data_mut(|d| d.insert_temp(id_taxa, taxa));
        let guardado = ui.data(|d| d.get_temp::<Cordoes>(id_cache)).filter(|c| &c.0 == app.doc());
        let cordoes = guardado.unwrap_or_else(|| {
            let novo = std::sync::Arc::new((app.doc().clone(), fenkra_solidos::weld_beads(app.doc())));
            ui.data_mut(|d| d.insert_temp(id_cache, novo.clone()));
            novo
        });
        let densidade = fenkra_core::materiais::densidade(&app.doc().props.material);
        let linhas = fenkra_solidos::st_resumo_solda::resumo(&cordoes.1, densidade, taxa);
        if linhas.is_empty() {
            ui.label(RichText::new(tr("Nenhum cordão de solda na peça.")).weak());
            return;
        }
        egui::Grid::new("st_resumo_solda_tabela").striped(true).num_columns(4).show(ui, |ui| {
            for h in ["Perna", "Comprimento", "Metal depositado", "Tempo de arco"] {
                ui.label(RichText::new(tr(h)).strong());
            }
            ui.end_row();
            for l in &linhas {
                ui.label(format!("z{}", fenkra_solidos::st_solda::num_curto(l.perna)));
                ui.label(format!("{:.0} mm", l.comprimento));
                ui.label(crate::app::loc(format!("{:.3} kg", l.massa)));
                ui.label(crate::app::loc(format!("{:.1} min", l.minutos)));
                ui.end_row();
            }
        });
        ui.label(RichText::new(tr("Massa pela seção do filete plano (perna² / 2), sem reforço nem perda de consumível.")).weak().small());
    });
}

/// Botão dos desenhos de fabricação por item (B50).
pub fn desenhos_dos_membros(app: &mut App, ui: &mut egui::Ui) {
    if !ui.button(tr("Desenhos dos membros…")).on_hover_text(tr("Um DXF e um SVG por item da lista de corte: faces abertas, furos cotados desde a ponta e ângulos dos cortes.")).clicked() {
        return;
    }
    let Some(pasta) = crate::dialogo_dono::novo().pick_folder() else { return };
    let pecas = fenkra_solidos::st_dstv::pecas_nc(app.doc());
    match fenkra_solidos::st_desenho_membro::gravar(&pecas, &pasta) {
        Ok(v) => app.toast(format!("{}: {} {}", tr("Desenhos gravados"), v.len(), tr("arquivos")), false),
        Err(e) => app.toast(crate::i18n::tr_msg(&e).to_string(), true),
    }
}

type Conferencia = std::sync::Arc<(fenkra_core::Document, Result<Vec<fenkra_solidos::st_pares::Par>, String>)>;

/// Interferência entre todos os pares de membros (B574): só calcula quando a pessoa pede.
pub fn conferencia_de_pares(app: &App, ui: &mut egui::Ui) {
    let id = egui::Id::new("st_conferencia_pares");
    if ui.button(tr("Conferir interferência nos nós")).on_hover_text(tr("Mede, par a par, o volume que um membro invade do outro, inclusive entre os que não têm canto definido entre si.")).clicked() {
        let r = fenkra_solidos::st_pares::conferir(&fenkra_solidos::structural_members(app.doc()));
        ui.data_mut(|d| d.insert_temp(id, Conferencia::new((app.doc().clone(), r))));
    }
    // resultado de antes de uma mudança na peça não vale mais
    let Some(c) = ui.data(|d| d.get_temp::<Conferencia>(id)).filter(|c| &c.0 == app.doc()) else { return };
    match &c.1 {
        Ok(p) if p.is_empty() => {
            ui.label(tr("Nenhum membro invade outro."));
        }
        Ok(p) => {
            for x in p {
                ui.colored_label(theme::st_warn(), format!("{} ({}) × {} ({}): {:.0} mm³", x.nomes.0, x.a.1 + 1, x.nomes.1, x.b.1 + 1, x.volume));
            }
        }
        Err(e) => {
            ui.colored_label(theme::st_warn(), crate::i18n::tr_msg(&e).to_string());
        }
    }
}
