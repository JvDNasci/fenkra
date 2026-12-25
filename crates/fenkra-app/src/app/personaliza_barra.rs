// SPDX-License-Identifier: LGPL-2.1-or-later
//! Modo personalizar na própria barra (B597): a lateral direita mostra os grupos da aba com nome e
//! comandos; arrasta-se entre eles e renomeia-se ali. Sair pelo botão Concluir ou Esc.

use super::*;
use crate::barras_layout::ChaveBarra;
use crate::i18n::tr;
use personaliza_janela::campo_nome;

impl App {
    pub(super) fn barra_em_personalizacao(&mut self, root: &mut egui::Ui) {
        let sketch = self.sketch.is_some();
        self.personaliza.sketch = sketch;
        let aba = self.settings.aba_ativa();
        let fundo = root.visuals().panel_fill;
        egui::Panel::right("barra_personaliza").resizable(false).exact_size(250.).frame(egui::Frame::new().fill(fundo).inner_margin(egui::Margin::symmetric(8, 6))).show(root, |ui| {
            let cor = crate::theme::accent(ui.visuals());
            ui.label(RichText::new(tr("Personalizando a barra")).strong().color(cor));
            // quebra a linha: numa só, os botões passavam dos 250 px e o painel saía cortado
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr("✔ Concluir")).clicked() {
                    self.personaliza.na_barra = false;
                    self.settings.save();
                }
                if ui.add_enabled(self.personaliza.hist.pode_desfazer(), egui::Button::new("↩")).on_hover_text(tr("↩ Desfazer")).clicked() {
                    self.desfazer_personalizacao(ui.ctx(), false);
                }
                if ui.add_enabled(self.personaliza.hist.pode_refazer(), egui::Button::new("↪")).on_hover_text(tr("↪ Refazer")).clicked() {
                    self.desfazer_personalizacao(ui.ctx(), true);
                }
                if ui.button(tr("Buscar comandos…")).clicked() {
                    self.abrir_personalizar(None);
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().id_salt("barra_pers_rolagem").auto_shrink([false, false]).show(ui, |ui| {
                for g in self.settings.grupos_em_uso(sketch, &aba) {
                    let nome = self.settings.nome_da_chave(&g);
                    let linha = ui.horizontal(|ui| {
                        let largura = ui.available_width();
                        if let Some(n) = campo_nome(ui, egui::Id::unique(("barra_nome", format!("{g:?}"))), &nome, largura) {
                            match &g {
                                ChaveBarra::Grupo(x) => self.settings.renomear_grupo(*x, &n),
                                ChaveBarra::Minha(x) => {
                                    self.settings.renomear_caixa(x, &n);
                                }
                            }
                        }
                    });
                    self.soltar_no_grupo(ui, linha.response.rect, &g);
                    self.lista_do_grupo(ui, &g);
                    ui.add_space(4.);
                }
            });
        });
        if root.input(|i| i.key_pressed(egui::Key::Escape)) && !root.ctx().egui_wants_keyboard_input() && !self.customize_open {
            self.personaliza.na_barra = false;
            self.settings.save();
        }
    }
}
