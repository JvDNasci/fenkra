// SPDX-License-Identifier: LGPL-2.1-or-later
//! Zoom pela roda do mouse: imediato por padrão, suavizado só para quem ligar.
//!
//! A biblioteca de interface espalha cada clique da roda por vários quadros. Numa lista isso
//! é agradável; na vista 3D e na folha vira atraso. Aqui o clique inteiro vale no quadro em
//! que chega, com a mesma soma que a versão suavizada daria.

use crate::settings::Settings;
use eframe::egui;

pub const FAIXA: std::ops::RangeInclusive<f32> = 0.25..=3.0;

/// Fator de velocidade vindo do arquivo de configuração, que pode ter sido editado à mão.
pub fn fator(v: f32) -> f32 {
    if v.is_finite() { v.clamp(*FAIXA.start(), *FAIXA.end()) } else { 1. }
}

/// Soma dos cliques da roda neste quadro, em pontos. Ctrl e Shift têm outro uso e não contam.
fn direta(eventos: &[egui::Event], ponto_por_linha: f32, altura: f32) -> f32 {
    eventos
        .iter()
        .map(|e| match e {
            egui::Event::MouseWheel { unit, delta, modifiers, .. } if !modifiers.command && !modifiers.shift => match unit {
                egui::MouseWheelUnit::Point => delta.y,
                egui::MouseWheelUnit::Line => delta.y * ponto_por_linha,
                egui::MouseWheelUnit::Page => delta.y * altura,
            },
            _ => 0.,
        })
        .sum()
}

/// Quanto a roda andou para a vista, já com a velocidade escolhida.
pub fn ler(ctx: &egui::Context, s: &Settings) -> f32 {
    let linha = ctx.options(|o| o.input_options.line_scroll_speed);
    let bruto = ctx.input(|i| {
        let suave = i.smooth_scroll_delta.y;
        // zerada: um campo sob o ponteiro já usou a roda neste quadro
        if s.zoom_suave || suave == 0. { suave } else { direta(&i.raw.events, linha, i.viewport_rect().height()) }
    });
    bruto * fator(s.zoom_velocidade)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clique(y: f32, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0., y), phase: egui::TouchPhase::Move, modifiers, source: egui::MouseWheelSource::Unknown }
    }

    /// Zoom em cada quadro depois de um clique só da roda.
    fn quadros(s: &Settings) -> Vec<f32> {
        let ctx = egui::Context::default();
        (0..40)
            .map(|n| {
                let events = if n == 1 { vec![clique(1., Default::default())] } else { vec![] };
                let mut v = 0.;
                let mut saida = ctx.run_ui(egui::RawInput { events, time: Some(n as f64 / 60.), ..Default::default() }, |ui| v = ler(ui.ctx(), s));
                saida.textures_delta.clear();
                v
            })
            .collect()
    }

    #[test]
    fn zoom_imediato_acaba_no_quadro_do_clique_e_o_suave_se_espalha() {
        let direto = quadros(&Settings { zoom_suave: false, ..Default::default() });
        assert!(direto[1] > 0. && direto.iter().filter(|v| **v != 0.).count() == 1, "{direto:?}");
        let suave = quadros(&Settings { zoom_suave: true, ..Default::default() });
        assert!(suave.iter().filter(|v| **v != 0.).count() > 3, "{suave:?}");
        // mesma distância no fim: só o atraso muda
        assert!((direto.iter().sum::<f32>() - suave.iter().sum::<f32>()).abs() < 0.5, "{direto:?} {suave:?}");
    }

    #[test]
    fn padrao_e_imediato_e_a_velocidade_multiplica() {
        assert!(!Settings::default().zoom_suave);
        let (um, dois) = (quadros(&Settings::default())[1], quadros(&Settings { zoom_velocidade: 2., ..Default::default() })[1]);
        assert!((dois - 2. * um).abs() < 1e-3);
        assert_eq!((fator(f32::NAN), fator(99.), fator(0.)), (1., 3., 0.25));
    }

    #[test]
    fn ctrl_e_shift_nao_viram_zoom() {
        let e = [clique(1., egui::Modifiers::COMMAND), clique(1., egui::Modifiers::SHIFT), clique(-2., Default::default())];
        assert_eq!(direta(&e, 40., 800.), -80.);
    }
}
