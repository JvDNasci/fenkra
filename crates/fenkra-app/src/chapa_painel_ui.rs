// SPDX-License-Identifier: LGPL-2.1-or-later
//! B625: os campos dos furos flangeados em série e da passagem de reforçador, dentro dos painéis do
//! furo flangeado e do recorte.

use crate::editor::{check, expr};
use crate::i18n::tr;
use eframe::egui::{self, RichText};
use fenkra_core::{PassagemReforcador, SerieFlangeada, SmCut, SmFlangedHole};
use std::collections::HashMap;

/// O modo do recorte que faz a passagem de reforçador.
pub const PASSAGEM: u8 = 3;

/// A caixa "em série" e os campos dela. Devolve se a série está ligada (o diâmetro sai da altura da
/// alma, então o campo do diâmetro some).
pub fn serie(ui: &mut egui::Ui, h: &mut SmFlangedHole, vars: &HashMap<String, f64>) -> bool {
    let mut ligada = h.serie.is_some();
    if check(ui, &mut ligada, "em série, com o diâmetro seguindo a altura da alma").changed() {
        // valores de partida, para ajustar na peça
        h.serie = ligada.then(|| SerieFlangeada { quantidade: "5".into(), margem: "20".into(), maximo: String::new() });
    }
    let Some(s) = &mut h.serie else { return false };
    expr(ui, "Quantidade", &mut s.quantidade, vars, "");
    expr(ui, "Margem até a borda", &mut s.margem, vars, "mm");
    let mut limite = !s.maximo.is_empty();
    if check(ui, &mut limite, "limitar o diâmetro").changed() {
        s.maximo = if limite { "50".into() } else { String::new() };
    }
    if limite {
        expr(ui, "Diâmetro máximo", &mut s.maximo, vars, "mm");
    }
    expr(ui, "Altura do colar", &mut h.height, vars, "mm");
    ui.label(RichText::new(tr("Desenhe uma linha ao longo da alma. Cada furo fica no meio da altura; o diâmetro é a altura ali menos duas margens. Na planificada sai o pré-furo, estimado por volume constante.")).weak().small());
    true
}

/// Entrar ou sair do modo de passagem cria ou tira os campos dela.
pub fn acerta_modo(c: &mut SmCut) {
    if c.mode == PASSAGEM {
        // valores de partida, para ajustar na peça
        c.passagem.get_or_insert_with(|| PassagemReforcador { largura: "20".into(), altura: "15".into(), alivio: "4".into() });
    } else {
        c.passagem = None;
    }
}

pub fn passagem(ui: &mut egui::Ui, c: &mut SmCut, vars: &HashMap<String, f64>) {
    let Some(p) = &mut c.passagem else { return };
    expr(ui, "Largura da passagem", &mut p.largura, vars, "mm");
    expr(ui, "Altura na alma", &mut p.altura, vars, "mm");
    expr(ui, "Alívio dos cantos", &mut p.alivio, vars, "mm");
    ui.label(RichText::new(tr("Um ponto do esboço para cada reforçador, perto da borda da alma. O rebaixo atravessa a dobra e a aba e vale na dobrada e na planificada.")).weak().small());
}

#[cfg(test)]
mod tests {
    use super::*;
    use fenkra_core::Id;

    #[test]
    fn trocar_o_modo_cria_e_tira_os_campos_da_passagem() {
        let mut c = SmCut { sketch: Id(1), mode: PASSAGEM, offset: String::new(), draft: "5".into(), height: "4".into(), flip: false, normal_face: false, passagem: None };
        acerta_modo(&mut c);
        c.passagem.as_mut().unwrap().largura = "33".into();
        acerta_modo(&mut c);
        assert_eq!(c.passagem.as_ref().unwrap().largura, "33", "abrir o painel de novo não perde o valor");
        c.mode = 0;
        acerta_modo(&mut c);
        assert!(c.passagem.is_none());
    }
}
