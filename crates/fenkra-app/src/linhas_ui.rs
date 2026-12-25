// SPDX-License-Identifier: LGPL-2.1-or-later
//! Painel das linhas do 3D (B599): estilo pronto e ajuste por classe, com a própria peça de prévia.

use crate::app::App;
use crate::i18n::tr;
use eframe::egui::{self, Rect};
use fenkra_core::linhas_cfg::{ClasseLinha, ModoTangente, PredefinidoLinhas, ESPESSURA_MAX, ESPESSURA_MIN};
use std::cell::Cell;

thread_local! {
    static ABERTO: Cell<bool> = const { Cell::new(false) };
    static DEMO: Cell<bool> = const { Cell::new(false) };
}

const LARGURA: f32 = 300.;

/// Botão que abre o painel (fica nas configurações de exibição).
pub fn atalho(ui: &mut egui::Ui) {
    if ui.button(tr("Linhas do 3D: espessura e estilo")).on_hover_text(tr("Escolhe a aparência das arestas e ajusta cada tipo de linha, vendo na própria peça.")).clicked() {
        ABERTO.set(true);
    }
}

/// `FENKRA_DEMO_LINHAS=<0 a 4>` escolhe o estilo pronto (para as capturas);
/// `FENKRA_DEMO_LINHAS_PAINEL=1` abre o painel.
fn demo(app: &mut App) {
    if DEMO.replace(true) {
        return;
    }
    if let Some(p) = std::env::var("FENKRA_DEMO_LINHAS").ok().and_then(|v| v.parse::<usize>().ok()).and_then(|i| PredefinidoLinhas::TODOS.get(i)) {
        app.settings.linhas = p.estilo();
        app.scene_dirty = true;
    }
    if std::env::var_os("FENKRA_DEMO_LINHAS_PAINEL").is_some() {
        ABERTO.set(true);
    }
}

pub fn painel(app: &mut App, ctx: &egui::Context, area: Rect) {
    use crate::paineis::{self, Encaixe, Painel};
    demo(app);
    if !ABERTO.get() {
        return;
    }
    let cfg = Painel { nome: "linhas".into(), titulo: tr("Linhas do 3D").to_string(), padrao: paineis::abaixo_do_cubo(area, LARGURA), largura: LARGURA, redimensiona: false };
    let posicao = app.settings.painel("linhas", Encaixe::Direita);
    let antes = app.settings.linhas;
    let mut e = antes;
    let mut fechar = false;
    let saida = paineis::mostrar(ctx, area, &cfg, posicao, |ui| {
        egui::ScrollArea::vertical().max_height(area.height() - 90.).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for p in PredefinidoLinhas::TODOS {
                    if ui.selectable_label(PredefinidoLinhas::de(&e) == Some(p), tr(p.nome())).clicked() {
                        e = p.estilo();
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label(tr("Arestas tangentes")).on_hover_text(tr("A linha onde um filete termina. Oculta deixa a peça como na vida real; suave ajuda a ler o raio."));
                for (m, n) in [(ModoTangente::Oculta, "Oculta"), (ModoTangente::Suave, "Suave"), (ModoTangente::Cheia, "Cheia")] {
                    ui.selectable_value(&mut e.tangentes, m, tr(n));
                }
            });
            ui.add(crate::ui_ext::slider(&mut e.luz, 0.7..=1.5).text(tr("Contraste das faces"))).on_hover_text(tr("Quanto uma face se separa da vizinha pela luz. Exemplo: 1,15."));
            for c in ClasseLinha::TODAS {
                egui::CollapsingHeader::new(tr(c.nome())).id_salt(("linha", c.nome())).show(ui, |ui| {
                    let t = e.traco_mut(c);
                    ui.add(crate::ui_ext::slider(&mut t.espessura, ESPESSURA_MIN..=ESPESSURA_MAX).text(tr("Espessura"))).on_hover_text(tr("Em pixels da tela, igual em qualquer zoom. Exemplo: 1,3."));
                    ui.add(crate::ui_ext::slider(&mut t.opacidade, 0.0..=1.0).text(tr("Opacidade"))).on_hover_text(tr("Zero esconde este tipo de linha."));
                    ui.horizontal(|ui| {
                        let mut auto = t.cor.is_none();
                        if ui.checkbox(&mut auto, tr("Cor automática")).on_hover_text(tr("A cor sai da cor da peça, legível no claro e no escuro.")).changed() {
                            t.cor = (!auto).then_some([30, 32, 36]);
                        }
                        if let Some(cor) = &mut t.cor {
                            ui.color_edit_button_srgb(cor);
                        }
                    });
                });
            }
            egui::CollapsingHeader::new(tr("Fundo")).id_salt("linha_fundo").show(ui, |ui| {
                let mut tema = e.fundo_topo.is_none() && e.fundo_base.is_none();
                if ui.checkbox(&mut tema, tr("Fundo do tema")).changed() {
                    e.fundo_topo = (!tema).then_some(app.settings.bg_top);
                    e.fundo_base = (!tema).then_some(app.settings.bg_bottom);
                }
                ui.horizontal(|ui| {
                    if let Some(c) = &mut e.fundo_topo {
                        ui.color_edit_button_srgb(c);
                    }
                    if let Some(c) = &mut e.fundo_base {
                        ui.color_edit_button_srgb(c);
                    }
                });
            });
        });
        fechar = ui.button(tr("Fechar")).clicked();
    });
    if let Some(p) = saida.movido {
        app.settings.guardar_painel("linhas", p);
    }
    if e != antes {
        app.settings.linhas = e;
        // o modo das tangentes e a espessura das referências mudam a cena
        app.scene_dirty |= e.tangentes != antes.tangentes || e.referencia.espessura != antes.referencia.espessura;
        app.settings.save();
    }
    if fechar {
        ABERTO.set(false);
    }
}
