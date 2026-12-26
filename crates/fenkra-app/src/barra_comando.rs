// SPDX-License-Identifier: LGPL-2.1-or-later
//! B601: a barra de um comando aberto, sempre na mesma ordem: Concluir em destaque, Cancelar em
//! contorno, Excluir separado na outra ponta; "Aplicar e continuar" na linha de baixo, para não
//! empurrar os outros.

use crate::i18n::tr;
use eframe::egui::{self, Color32, RichText, Stroke};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Acao {
    Concluir,
    Cancelar,
    Excluir,
    Continuar,
}

/// A ordem em que os botões aparecem e recebem o Tab.
pub fn ordem(cancela: bool, exclui: bool, continua: bool) -> Vec<Acao> {
    [(Acao::Concluir, true), (Acao::Cancelar, cancela), (Acao::Excluir, exclui), (Acao::Continuar, continua)].into_iter().filter(|x| x.1).map(|x| x.0).collect()
}

/// Cor do botão principal e do texto dele: o destaque do tema, com preto ou branco para ler (4,5:1).
pub fn principal(destaque: [u8; 3]) -> ([u8; 3], [u8; 3]) {
    use crate::estilo::{contraste, mistura};
    let (branco, preto) = ([255; 3], [0; 3]);
    let texto = if contraste(branco, destaque) >= contraste(preto, destaque) { branco } else { preto };
    let longe = if texto == branco { preto } else { branco };
    let fundo = (0..=10).map(|i| mistura(destaque, longe, i as f32 / 10.)).find(|c| contraste(*c, texto) >= 4.5).unwrap_or(longe);
    (fundo, texto)
}

/// O botão preenchido da ação principal.
pub fn botao_principal(ui: &mut egui::Ui, texto: String, largura: f32) -> egui::Response {
    let d = crate::theme::cor_principal(ui.visuals());
    let (f, t) = principal([d.r(), d.g(), d.b()]);
    let cor = crate::theme::cor_de;
    ui.add(egui::Button::new(RichText::new(texto).strong().color(cor(t))).fill(cor(f)).min_size(egui::vec2(largura, 28.)))
}

pub(crate) fn discreto(ui: &mut egui::Ui, texto: String, largura: f32) -> egui::Response {
    let s = Stroke::new(1., ui.visuals().widgets.noninteractive.fg_stroke.color.gamma_multiply(0.35));
    ui.add(egui::Button::new(texto).fill(Color32::TRANSPARENT).stroke(s).min_size(egui::vec2(largura, 28.)))
}

/// O Concluir de todo comando: desligado enquanto há `motivo`, que aparece na dica (ADR 0158).
pub fn concluir(ui: &mut egui::Ui, motivo: Option<&str>, dica: &str) -> bool {
    let r = ui.add_enabled_ui(motivo.is_none(), |ui| botao_principal(ui, tr("✔ Concluir").to_string(), 100.)).inner;
    r.on_hover_text(dica).on_disabled_hover_text(motivo.unwrap_or_default()).clicked()
}

/// `motivo` = por que ainda não dá para concluir.
pub fn desenhar(ui: &mut egui::Ui, cancela: bool, continua: bool, motivo: Option<&str>) -> Option<Acao> {
    let mut acao = None;
    egui::Frame::NONE.fill(ui.visuals().faint_bg_color).inner_margin(6.).corner_radius(ui.visuals().widgets.noninteractive.corner_radius).show(ui, |ui| {
        ui.set_width(ui.available_width());
        // coluna estreita: o Excluir desce para a linha dele, em vez de quebrar letra a letra
        let cabe = ui.available_width() >= 280.;
        let excluir = |ui: &mut egui::Ui, acao: &mut Option<Acao>| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if discreto(ui, tr("🗑 Excluir").to_string(), 0.).on_hover_text(tr("Del")).clicked() {
                    *acao = Some(Acao::Excluir);
                }
            });
        };
        ui.horizontal(|ui| {
            if concluir(ui, motivo, tr("Enter")) {
                acao = Some(Acao::Concluir);
            }
            if cancela && discreto(ui, tr("✖ Cancelar").to_string(), 88.).on_hover_text(tr("Esc")).clicked() {
                acao = Some(Acao::Cancelar);
            }
            if cabe {
                excluir(ui, &mut acao);
            }
        });
        if !cabe {
            ui.horizontal(|ui| excluir(ui, &mut acao));
        }
        // B20: repete o comando com os mesmos valores para a próxima escolha
        if continua {
            let r = ui.add_enabled_ui(motivo.is_none(), |ui| discreto(ui, tr("↻ Aplicar e continuar").to_string(), 90.)).inner;
            let r = r.on_hover_text(tr("Conclui este comando e abre outro igual, com os mesmos valores, para a próxima escolha.  Ctrl+Enter"));
            if r.on_disabled_hover_text(motivo.unwrap_or_default()).clicked() {
                acao = Some(Acao::Continuar);
            }
        }
    });
    acao
}

#[cfg(test)]
mod testes {
    use super::*;
    use Acao::*;

    #[test]
    fn a_ordem_nao_muda_entre_comandos() {
        assert_eq!(ordem(true, true, true), vec![Concluir, Cancelar, Excluir, Continuar]);
        assert_eq!(ordem(true, true, false), vec![Concluir, Cancelar, Excluir]);
        assert_eq!(ordem(false, true, false), vec![Concluir, Excluir]);
    }

    #[test]
    fn botao_principal_le_em_todos_os_temas() {
        for t in crate::theme::builtin() {
            let (f, x) = principal(t.principal.unwrap_or(t.accent));
            assert!(crate::estilo::contraste(f, x) >= 4.5, "{}", t.name);
        }
    }
}
