// SPDX-License-Identifier: LGPL-2.1-or-later
//! B601: uma faixa só no alto da vista, com uma mensagem por vez: o que foi escolhido, o próximo
//! passo e a tecla. Quem tem algo a dizer propõe; no fim do quadro sai a de maior prioridade.

use crate::i18n::tr;
use eframe::egui::{self, Color32, Rect};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Prioridade {
    Calculando,
    Instrucao,
    Atencao,
    Erro,
}

#[derive(Clone)]
pub struct Mensagem {
    pub prioridade: Prioridade,
    pub texto: String,
    pub cor: Option<Color32>,
}

fn chave() -> egui::Id {
    egui::Id::new("faixa_instrucao")
}

/// A que fica: a de maior prioridade; no empate, a primeira que chegou.
fn melhor(atual: Option<Mensagem>, nova: Mensagem) -> Mensagem {
    match atual {
        Some(a) if a.prioridade >= nova.prioridade => a,
        _ => nova,
    }
}

pub fn propor(ctx: &egui::Context, prioridade: Prioridade, texto: impl Into<String>, cor: Option<Color32>) {
    let passada = ctx.cumulative_pass_nr();
    let nova = Mensagem { prioridade, texto: texto.into(), cor };
    ctx.data_mut(|d| {
        let atual = d.get_temp::<(u64, Mensagem)>(chave()).filter(|x| x.0 == passada).map(|x| x.1);
        d.insert_temp(chave(), (passada, melhor(atual, nova)));
    });
}

/// Textos novos (inglês), somados à tabela de `i18n.rs`.
pub static TEXTOS: &[(&str, &str)] = &[
    ("Nenhuma aresta escolhida", "No edge chosen"),
    ("Clique numa aresta, ou numa face para todas as dela", "Click an edge, or a face for all of its edges"),
    ("aresta escolhida", "edge chosen"),
    ("arestas escolhidas", "edges chosen"),
    ("Clique para pôr ou tirar", "Click to add or remove"),
    ("Nenhuma face escolhida", "No face chosen"),
    ("Clique numa face da peça", "Click a face of the part"),
    ("face escolhida", "face chosen"),
    ("faces escolhidas", "faces chosen"),
    ("Clique para acrescentar", "Click to add"),
    ("✔ Criar e continuar", "✔ Create and continue"),
    ("✔ Criar e fechar", "✔ Create and close"),
    ("Força do realce da seleção", "Selection highlight strength"),
    ("= furo − folga", "= hole − relief"),
    ("automático =", "automatic ="),
    ("Mais ações", "More actions"),
];

/// Arestas do filete e do chanfro abertos.
pub fn arestas(n: usize) -> String {
    if n == 0 {
        format!("{} · {} · {}", tr("Nenhuma aresta escolhida"), tr("Clique numa aresta, ou numa face para todas as dela"), tr("Esc cancela"))
    } else {
        format!("{n} {} · {} · {}", tr(if n == 1 { "aresta escolhida" } else { "arestas escolhidas" }), tr("Clique para pôr ou tirar"), tr("Enter conclui"))
    }
}

/// Ligação estrutural: conta pontas de membro, não faces soltas.
pub fn ligacao(l: &fenkra_core::ligacao::Ligacao) -> String {
    let falta = if l.a.membro.0 == 0 {
        "Clique na face da ponta do membro · Esc cancela"
    } else if l.tipo.precisa_de_dois() && l.b.is_none() {
        "Primeira ponta escolhida · Clique na face do segundo membro"
    } else {
        "Pontas escolhidas · Enter conclui"
    };
    tr(falta).to_string()
}

/// Faces da casca, saída, espessura e afins.
pub fn faces(n: usize) -> String {
    if n == 0 {
        format!("{} · {} · {}", tr("Nenhuma face escolhida"), tr("Clique numa face da peça"), tr("Esc cancela"))
    } else {
        format!("{n} {} · {} · {}", tr(if n == 1 { "face escolhida" } else { "faces escolhidas" }), tr("Clique para acrescentar"), tr("Enter conclui"))
    }
}

/// Desenha a mensagem da passada, no alto e no meio, sem invadir o canto do cubo de vistas.
pub fn mostrar(ui: &egui::Ui, rect: Rect) {
    let passada = ui.ctx().cumulative_pass_nr();
    let Some((_, m)) = ui.ctx().data(|d| d.get_temp::<(u64, Mensagem)>(chave())).filter(|x| x.0 == passada) else { return };
    let cor = m.cor.unwrap_or(ui.visuals().text_color());
    let painter = ui.painter_at(rect);
    let g = painter.layout(m.texto, egui::FontId::proportional(crate::acessibilidade::fonte_3d(13.)), cor, (rect.width() - 260.).clamp(200., 760.));
    let caixa = Rect::from_center_size(rect.center_top() + egui::vec2(0., 12. + g.size().y / 2. + 4.), g.size() + egui::vec2(20., 8.));
    let e = crate::estilo::etiqueta_atual(crate::estilo::atual().selecao.cor);
    painter.rect_filled(caixa, ui.visuals().widgets.noninteractive.corner_radius, e.fundo);
    painter.rect_stroke(caixa, ui.visuals().widgets.noninteractive.corner_radius, egui::Stroke::new(1., m.cor.unwrap_or(e.borda)), egui::StrokeKind::Inside);
    painter.galley(caixa.min + egui::vec2(10., 4.), g, cor);
}

#[cfg(test)]
mod testes {
    use super::*;

    fn m(p: Prioridade, t: &str) -> Mensagem {
        Mensagem { prioridade: p, texto: t.into(), cor: None }
    }

    #[test]
    fn so_uma_mensagem_e_o_erro_vence() {
        let a = melhor(None, m(Prioridade::Instrucao, "faces"));
        let b = melhor(Some(a), m(Prioridade::Instrucao, "arestas"));
        assert_eq!(b.texto, "faces", "no empate fica a primeira");
        let c = melhor(Some(b), m(Prioridade::Erro, "falhou"));
        assert_eq!(c.texto, "falhou");
        assert_eq!(melhor(Some(c), m(Prioridade::Calculando, "x")).texto, "falhou");
    }
}
