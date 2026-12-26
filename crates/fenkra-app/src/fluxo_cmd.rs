// SPDX-License-Identifier: LGPL-2.1-or-later
//! ADR 0158: o padrão único do painel de comando. Um comando não escreve nada disto: basta usar a caixa
//! de seleção comum e declarar as entradas (ADR 0107). Daqui saem:
//!
//! - o número de cada caixa, na ordem de uso (a mesma do Tab, do Enter e do avanço sozinho);
//! - a linha curta que diz o que fazer agora;
//! - o motivo que mantém o Concluir desligado, igual no botão, no Enter e no ✔ perto da alça.
//!
//! O Enter e o Esc continuam com os donos de sempre: a janela de espera do Concluir (`App::confirmando`),
//! a pergunta de salvar (`App::perguntando_salvar`) e, sem elas, o comando aberto.

use crate::contrato::{salt_bate, FeatureSpec};
use crate::entradas::Espera;
use crate::i18n::tr;
use eframe::egui::{self, RichText};

/// Uma caixa de seleção do painel, na ordem de uso (`campos::caixas`).
#[derive(Clone, Debug, PartialEq)]
pub struct CaixaVista {
    /// começa em 1
    pub numero: usize,
    pub salt: String,
    /// já traduzido
    pub rotulo: String,
    pub vazia: bool,
    pub varios: bool,
    pub ativa: bool,
}

/// O que se sabe do comando aberto neste quadro.
#[derive(Clone, Copy, Default)]
pub struct Situacao<'a> {
    pub spec: Option<&'a FeatureSpec>,
    pub caixas: &'a [CaixaVista],
    /// o cálculo está em dia e o comando deu certo: nada falta, mesmo que o descritor espere mais
    pub valeu: bool,
    /// mensagem do erro do próprio comando, com o cálculo em dia
    pub falha: Option<&'a str>,
}

/// A entrada que falta: o nome dela (com o número da caixa, se estiver na tela) e o que clicar.
fn falta(s: &Situacao) -> Option<(String, Espera)> {
    if s.valeu {
        return None;
    }
    let e = s.spec?.ativa()?;
    let caixa = match e.declarada {
        true => s.caixas.iter().find(|c| salt_bate(&c.salt, e.id)),
        // o marcador não diz de que caixa é: vale a primeira vazia do painel
        false => s.caixas.iter().find(|c| c.vazia),
    };
    let nome = match caixa {
        Some(c) => format!("{} · {}", c.numero, c.rotulo),
        None => tr(e.rotulo).to_string(),
    };
    Some((nome, e.tipo.espera()))
}

/// Por que o Concluir está desligado (`None` = pode concluir).
pub fn impedimento(s: &Situacao) -> Option<String> {
    if let Some((nome, _)) = falta(s) {
        return Some(format!("{}: {nome}", tr("Falta escolher")));
    }
    s.falha.map(|m| tr(m).to_string())
}

/// A linha do que fazer agora.
pub fn agora(s: &Situacao) -> String {
    if let Some((nome, e)) = falta(s) {
        return format!("{nome}: {}", tr(e.dica()));
    }
    if s.falha.is_some() {
        return tr("Corrija o que a mensagem diz, ou cancele com Esc.").to_string();
    }
    match s.caixas.iter().find(|c| c.ativa && c.varios) {
        Some(c) => format!("{} {} · {}.", tr("Enter conclui. Para somar mais, clique no 3D:"), c.numero, c.rotulo),
        None => tr("Confira a prévia. Enter conclui, Esc cancela.").to_string(),
    }
}

/// Desenha a linha do que fazer agora, abaixo dos botões do comando.
pub fn linha(ui: &mut egui::Ui, texto: &str) {
    ui.add(egui::Label::new(RichText::new(texto).small()).wrap());
    ui.add_space(2.);
}

/// O número da caixa: cheio na ativa, só o contorno nas outras.
pub fn selo(ui: &mut egui::Ui, numero: usize, ativa: bool) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(18., 18.), egui::Sense::hover());
    let (fundo, texto) = if ativa {
        let d = crate::theme::cor_principal(ui.visuals());
        let (f, t) = crate::barra_comando::principal([d.r(), d.g(), d.b()]);
        (crate::theme::cor_de(f), crate::theme::cor_de(t))
    } else {
        (egui::Color32::TRANSPARENT, ui.visuals().text_color())
    };
    let borda = if ativa { fundo } else { ui.visuals().widgets.noninteractive.fg_stroke.color.gamma_multiply(0.6) };
    ui.painter().circle(r.center(), 8., fundo, egui::Stroke::new(1., borda));
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, numero.to_string(), egui::FontId::proportional(11.), texto);
}

#[cfg(test)]
#[path = "fluxo_cmd_testes.rs"]
mod testes;
