// SPDX-License-Identifier: LGPL-2.1-or-later
//! Painel dos furos de alívio em série no furo flangeado (B582, ADR 0151).

use crate::editor::{check, expr, Vars};
use crate::i18n::tr;
use eframe::egui::{self, RichText};
use fenkra_core::alivio_serie::SerieAlivio;
use fenkra_core::SmFlangedHole;

/// A opção da série e, com ela ligada, os campos. Diz se está ligada: a tabela e o diâmetro único não valem mais.
pub fn painel(ui: &mut egui::Ui, h: &mut SmFlangedHole, vars: &Vars) -> bool {
    let mut ligada = h.serie.is_some();
    let dica = tr("Clique uma vez na alma da nervura: os furos se repartem no comprimento dela, no meio da altura, e cada um tem o diâmetro proporcional à altura naquele lugar.");
    if check(ui, &mut ligada, "Distribuir na alma pela altura").on_hover_text(dica).changed() {
        h.serie = ligada.then(SerieAlivio::default);
    }
    let Some(s) = &mut h.serie else { return false };
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut s.por_passo, false, tr("Quantidade")).on_hover_text(tr("Cada furo fica no meio da sua parte do comprimento."));
        ui.selectable_value(&mut s.por_passo, true, tr("Passo")).on_hover_text(tr("Distância fixa entre centros, com a fileira centrada na alma."));
    });
    if s.por_passo {
        expr(ui, "Passo", &mut s.passo, vars, "mm");
    } else {
        expr(ui, "Quantidade", &mut s.n, vars, "");
    }
    expr(ui, "Furo ÷ altura da alma", &mut s.proporcao, vars, "");
    expr(ui, "Margem livre", &mut s.margem, vars, "mm");
    expr(ui, "Menor diâmetro", &mut s.d_min, vars, "mm");
    let mut teto = s.d_max.is_some();
    if check(ui, &mut teto, "Limitar o maior diâmetro").changed() {
        s.d_max = teto.then(|| "50".to_string());
    }
    if let Some(d) = &mut s.d_max {
        expr(ui, "Maior diâmetro", d, vars, "mm");
    }
    expr(ui, "Altura do colar", &mut h.height, vars, "mm");
    if h.points.is_empty() {
        ui.label(RichText::new(tr("Pelo sketch: uma linha reta ao longo da alma diz onde a série começa e acaba.")).weak().small());
    }
    ui.label(RichText::new(tr("O furo diminui até o colar deixar a margem livre até a borda, a dobra e os outros furos. Os valores de partida são sugestões, não norma.")).weak().small());
    true
}

pub static TEXTOS: &[(&str, &str)] = &[
    ("Pelo sketch: uma linha reta ao longo da alma diz onde a série começa e acaba.", "From the sketch: a straight line along the web sets where the series starts and ends."),
    ("Clique uma vez na alma da nervura: os furos se repartem no comprimento dela, no meio da altura, e cada um tem o diâmetro proporcional à altura naquele lugar.", "Click the rib web once: the holes are spread along its length, at mid height, and each one gets a diameter proportional to the height at that place."),
    ("Distribuir na alma pela altura", "Distribute on the web by height"),
    ("Cada furo fica no meio da sua parte do comprimento.", "Each hole sits in the middle of its share of the length."),
    ("Distância fixa entre centros, com a fileira centrada na alma.", "Fixed distance between centers, with the row centered on the web."),
    ("Furo ÷ altura da alma", "Hole ÷ web height"),
    ("Margem livre", "Clear margin"),
    ("Menor diâmetro", "Smallest diameter"),
    ("Limitar o maior diâmetro", "Limit the largest diameter"),
    ("Maior diâmetro", "Largest diameter"),
    ("O furo diminui até o colar deixar a margem livre até a borda, a dobra e os outros furos. Os valores de partida são sugestões, não norma.", "The hole shrinks until the collar leaves the clear margin to the edge, the bend and the other holes. The starting values are suggestions, not a standard."),
    ("A primeira aresta é do", "The first edge belongs to the"),
    ("A aba sai só das arestas da lista. Para levar ao contorno todo, ligue o laço da face inteira.", "The flange comes only from the listed edges. To take it to the whole contour, turn on the whole-face loop."),
    ("Sem trecho vermelho até", "No red stretch up to"),
    ("Maior comprimento reto de aba que tira o pior ponto da faixa vermelha, com o mesmo raio e a mesma chapa. É estimativa do modelo de conformação.", "Longest straight flange length that takes the worst point out of the red band, with the same radius and sheet. It is an estimate from the forming model."),
];

#[cfg(test)]
mod tests {
    use super::*;
    use fenkra_core::Id;

    #[test]
    fn painel_desenha_com_e_sem_a_serie() {
        let ctx = egui::Context::default();
        let mut h = SmFlangedHole { sketch: Id(u64::MAX - 14), diameter: "8".into(), height: "4".into(), flip: false, points: vec![[1., 2., 3.]], standard: String::new(), serie: None };
        for (serie, quer) in [(None, false), (Some(SerieAlivio::default()), true), (Some(SerieAlivio { por_passo: true, d_max: Some("40".into()), ..Default::default() }), true)] {
            h.serie = serie.clone();
            let mut veio = !quer;
            let mut saida = ctx.run_ui(egui::RawInput::default(), |ui| veio = painel(ui, &mut h, &Vars::default()));
            saida.textures_delta.clear();
            assert_eq!(veio, quer);
            assert_eq!(h.serie, serie, "desenhar não muda a regra");
        }
    }
}
