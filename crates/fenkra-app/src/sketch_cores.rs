// SPDX-License-Identifier: LGPL-2.1-or-later
//! Cores do esboço em edição, calculadas do tema e do fundo real da vista. Nenhuma é fixa: livre,
//! escolhido, erro e construção saem do texto, do destaque e do erro do tema, clareados ou escurecidos
//! só o necessário para ler sobre o fundo, e separados entre si (`ESPACO`), para o que está solto nunca
//! se confundir com o que está escolhido. Laranja fica para o aviso, então nenhum papel daqui cai nele.

use crate::acessibilidade::delta_e;
use crate::estilo::{self, Cena, Rgb};
use crate::theme::ThemeDef;
use eframe::egui::Color32;

/// Distância mínima (Lab) entre o livre e os outros papéis, para o olho separar.
const ESPACO: f32 = 28.;

/// As cores do esboço em uso.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tinta {
    /// ainda se move: curvas e pontos sub-restritos, prévia e dica de instrução
    pub livre: Color32,
    /// escolhido ou com o mouse em cima
    pub escolhido: Color32,
    /// restrição em conflito, valor inválido
    pub erro: Color32,
    /// geometria de construção (também tracejada)
    pub construcao: Color32,
    /// totalmente restrito, e o número da cota
    pub definido: Color32,
}

/// Os cinco papéis para um tema sobre uma cena, na ordem dos campos de [`Tinta`].
fn papeis(def: &ThemeDef, cena: &Cena) -> [Rgb; 5] {
    let fundo = [cena.fundo_alto, cena.fundo_baixo];
    let pior = |c: Rgb| fundo.iter().map(|f| estilo::contraste(c, *f)).fold(f32::MAX, f32::min);
    let definido = if pior(def.text) >= 4.5 {
        def.text
    } else if pior([255; 3]) > pior([0; 3]) {
        [255; 3]
    } else {
        [0; 3]
    };
    let claro = estilo::contraste(definido, [0; 3]) > estilo::contraste(definido, [255; 3]);
    let escolhido = estilo::ajustado(estilo::tom_base(def), &fundo).cor;
    let erro = estilo::ajustado(crate::acessibilidade::cor_estado(crate::acessibilidade::Estado::Erro, claro, crate::acessibilidade::paleta_segura()), &fundo).cor;
    let construcao = estilo::ajustado(estilo::mistura(definido, cena.fundo_alto, 0.45), &fundo).cor;
    // o azul de sempre, ou o tom vizinho quando o destaque do tema já é azul
    let mut melhor = (f32::MIN, definido);
    for matiz in [212., 190., 160., 268., 290., 140.] {
        let c = estilo::ajustado(estilo::de_hsv(matiz, 0.72, if claro { 1. } else { 0.8 }), &fundo).cor;
        let d = [escolhido, erro, definido].iter().map(|x| delta_e(c, *x)).fold(f32::MAX, f32::min);
        if d > melhor.0 {
            melhor = (d, c);
        }
        if d >= ESPACO {
            break;
        }
    }
    [melhor.1, escolhido, erro, construcao, definido]
}

/// As cores do tema em uso sobre a cena em uso. Chame uma vez por função de desenho.
pub fn atuais() -> Tinta {
    let [livre, escolhido, erro, construcao, definido] = papeis(&estilo::tema_atual(), &estilo::cena_atual()).map(estilo::cor32);
    Tinta { livre, escolhido, erro, construcao, definido }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cena(d: &ThemeDef) -> Cena {
        Cena { fundo_alto: d.bg_top, fundo_baixo: d.bg_bottom, peca: d.peca.unwrap_or(crate::theme::PECA_PADRAO), intensidade: 1. }
    }

    /// Em todo tema pronto cada papel lê sobre o fundo e nenhum se confunde com outro.
    #[test]
    fn papeis_leem_e_se_separam_em_todos_os_temas() {
        for d in crate::theme::builtin() {
            let c = cena(&d);
            let p = papeis(&d, &c);
            for (i, cor) in p.iter().enumerate() {
                for f in [c.fundo_alto, c.fundo_baixo] {
                    assert!(estilo::contraste(*cor, f) >= 2.95, "{}: papel {i} {cor:?} some no fundo {f:?}", d.name);
                }
                for (j, outra) in p.iter().enumerate().skip(i + 1) {
                    assert!(delta_e(*cor, *outra) >= 15., "{}: papéis {i} e {j} iguais à vista: {cor:?} {outra:?}", d.name);
                }
            }
            // laranja só para aviso
            assert!([p[0], p[1]].iter().all(|x| !estilo::e_quente(*x)), "{}: {p:?}", d.name);
        }
    }

    /// Fundo escolhido pela pessoa contra o tema: as cores seguem o fundo, não o nome do tema.
    #[test]
    fn segue_o_fundo_escolhido_pela_pessoa() {
        let d = crate::theme::default_def();
        for fundo in [[255u8; 3], [0; 3]] {
            let c = Cena { fundo_alto: fundo, fundo_baixo: fundo, ..cena(&d) };
            for cor in papeis(&d, &c) {
                assert!(estilo::contraste(cor, fundo) >= 2.95, "{cor:?} sobre {fundo:?}");
            }
        }
    }

    #[test]
    fn o_esboco_nao_guarda_cor_fixa_propria() {
        let fonte = include_str!("sketch_ui.rs");
        for nome in ["FREE", "SEL", "BAD", "CONSTR"] {
            assert!(!fonte.contains(&format!("const {nome}: Color32")), "{nome} voltou a ser cor fixa");
        }
    }
}
