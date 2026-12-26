// SPDX-License-Identifier: LGPL-2.1-or-later
//! Programas externos (B211): onde está o LibreDWG, que lê e grava DWG.
//!
//! O LibreDWG é GPL e fica fora do executável (ADR 0090). A pasta escolhida aqui vai para a variável
//! `FENKRA_LIBREDWG`, que o conversor lê no próprio processo e o processo filho herda.

use crate::ajuste_ui as ui_a;
use crate::i18n::tr;
use crate::settings::Settings;
use eframe::egui::{self, RichText};
use fenkra_conversor::dwg;

/// Passa a pasta escolhida ao conversor. Vazia: o conversor procura no PATH e nas pastas de costume.
pub fn aplicar(s: &Settings) {
    let atual = std::env::var(dwg::VARIAVEL).unwrap_or_default();
    if atual == s.libredwg.trim() {
        return;
    }
    if s.libredwg.trim().is_empty() {
        std::env::remove_var(dwg::VARIAVEL);
    } else {
        std::env::set_var(dwg::VARIAVEL, s.libredwg.trim());
    }
}

/// Pasta do programa, o que foi achado nela e como instalar.
pub fn libredwg(ui: &mut egui::Ui, s: &mut Settings, nome: &str, ajuda: &str) {
    ui_a::bloco(ui, nome, ajuda, |ui| {
        ui.horizontal_wrapped(|ui| {
            let largura = (ui.available_width() - 110.).clamp(160., 380.);
            ui.add(egui::TextEdit::singleline(&mut s.libredwg).desired_width(largura).min_size(egui::vec2(0., ui_a::ALTURA)).align(egui::Align2::LEFT_CENTER).hint_text(tr("vazio: procura no PATH"))).on_hover_text(tr("Pasta com dwg2dxf e dxf2dwg. Vazia, o Fenkra procura no PATH e nas pastas de instalação de costume."));
            if ui_a::botao(ui, tr("Escolher…"), false).on_hover_text(tr("Escolhe a pasta do LibreDWG.")).clicked() {
                if let Some(p) = crate::dialogo_dono::novo().pasta_de_leitura() {
                    s.libredwg = p.to_string_lossy().into();
                }
            }
        });
        aplicar(s);
        let (ler, gravar) = (dwg::programa("dwg2dxf"), dwg::programa("dxf2dwg"));
        let pronto = ler.is_some() && gravar.is_some();
        let (texto, cor) = if pronto { (format!("✔ {}", tr("LibreDWG instalado")), crate::theme::st_ok()) } else { (tr("LibreDWG não instalado").to_string(), ui_a::cores(ui).fraco) };
        ui.label(RichText::new(texto).color(crate::theme::readable(cor, ui.visuals())));
        egui::CollapsingHeader::new(tr("Detalhes")).id_salt("libredwg_detalhes").show(ui, |ui| {
            for (nome, achado) in [("dwg2dxf", &ler), ("dxf2dwg", &gravar)] {
                let texto = match achado {
                    Some(p) => format!("{nome}: {}", p.display()),
                    None => format!("{nome}: {}", tr("não encontrado")),
                };
                ui.add(egui::Label::new(RichText::new(texto).small()).wrap());
            }
            if !pronto {
                ui_a::nota(ui, tr("Para instalar: baixe o pacote do LibreDWG para Windows no site do projeto GNU, descompacte e escolha aqui a pasta que tem os dois programas."));
            }
        });
    });
}
