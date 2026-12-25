// SPDX-License-Identifier: LGPL-2.1-or-later
//! Botão direito em qualquer comando da barra (B597): esconder, mover, adicionar a uma caixa ou aba.

use crate::barras_layout::ChaveBarra;
use crate::i18n::tr;
use crate::personaliza::IdAba;
use crate::settings::{Group, Settings};
use crate::toolbar::{self, Act};
use eframe::egui::{self, RichText};

/// Onde o pedido de "Personalizar…" deixa o grupo a abrir na janela.
pub(super) fn id_pedido() -> egui::Id {
    egui::Id::unique("personalizar_grupo_pedido")
}

/// `g`: grupo do programa do botão; sem ele, o botão é da caixa própria chamada `caixa`.
pub fn menu_do_comando(r: &egui::Response, s: &mut Settings, chave: &str, g: Option<Group>, caixa: &str, acts: &mut Vec<Act>) {
    r.context_menu(|ui| {
        let aqui = g.map_or_else(|| ChaveBarra::Minha(caixa.to_string()), ChaveBarra::Grupo);
        let nome = toolbar::all_entries().iter().find(|e| toolbar::entry_key(e) == chave).map(|e| tr(toolbar::entry_title(e).1).to_string()).unwrap_or_default();
        ui.label(RichText::new(nome).strong());
        ui.label(RichText::new(s.nome_da_chave(&aqui)).weak().small());
        ui.separator();
        if ui.button(tr("Esconder da barra")).on_hover_text(tr("Continua na busca (Ctrl+K), na roleta e no atalho.")).clicked() {
            s.ocultar_comando(chave, true);
            ui.close();
        }
        if g.is_none() && ui.button(tr("Tirar desta caixa")).clicked() {
            s.tirar_da_caixa_propria(caixa, chave);
            ui.close();
        }
        let aba = s.aba_ativa();
        let sketch = g.is_some_and(Group::sketch_only);
        ui.menu_button(tr("Mover para"), |ui| {
            egui::ScrollArea::vertical().max_height(360.).show(ui, |ui| {
                for destino in s.grupos_em_uso(sketch, &aba) {
                    if destino != aqui && ui.button(s.nome_da_chave(&destino)).clicked() {
                        s.mover_comando(chave, Some(&aqui), &destino, None);
                        ui.close();
                    }
                }
            });
        });
        ui.menu_button(tr("Adicionar a uma caixa"), |ui| {
            let caixas: Vec<String> = s.custom.groups.iter().map(|c| c.name.clone()).collect();
            for n in caixas {
                if ui.button(&n).clicked() {
                    s.mover_comando(chave, None, &ChaveBarra::Minha(n), None);
                    ui.close();
                }
            }
            if ui.button(tr("Nova caixa com este comando")).clicked() {
                let n = s.criar_caixa(tr("Meu grupo"), sketch);
                s.mover_comando(chave, None, &ChaveBarra::Minha(n), None);
                ui.close();
            }
        });
        let abas: Vec<String> = s.custom.abas.minhas.iter().map(|m| m.nome.clone()).collect();
        ui.add_enabled_ui(!abas.is_empty(), |ui| {
            ui.menu_button(tr("Adicionar a uma aba sua"), |ui| {
                for n in &abas {
                    if ui.add_enabled(aba != IdAba::Minha(n.clone()), egui::Button::new(n)).clicked() {
                        s.adicionar_a_aba(n, chave);
                        ui.close();
                    }
                }
            });
        });
        if ui.button(tr("Subir")).clicked() {
            s.andar_comando(chave, &aqui, -1);
            ui.close();
        }
        if ui.button(tr("Descer")).clicked() {
            s.andar_comando(chave, &aqui, 1);
            ui.close();
        }
        ui.separator();
        if ui.button(tr("⚙ Personalizar comandos…")).clicked() {
            ui.ctx().data_mut(|d| d.insert_temp(id_pedido(), aqui.clone()));
            acts.push(Act::Customize);
            ui.close();
        }
    });
}
