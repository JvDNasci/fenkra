// SPDX-License-Identifier: LGPL-2.1-or-later
//! Movimento curto do ícone quando o mouse entra ou o teclado chega nele (B595).
//!
//! Sem quadros gravados: o ícone é separado em duas camadas, BASE (a peça) e RES (o que o comando
//! faz), cada uma rasterizada uma vez, e só a camada RES se move, por `DURACAO` segundos. Parado, o
//! desenho é o SVG inteiro de sempre e nada pede repintura.

use eframe::egui::{self, Color32, Pos2, Rect};
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};

/// Duração do movimento, em segundos.
pub const DURACAO: f64 = 0.45;

static LIGADA: AtomicBool = AtomicBool::new(true);

/// Publica a cada quadro se os ícones podem se mover.
pub fn definir(ligada: bool) {
    LIGADA.store(ligada, Ordering::Relaxed);
}

/// A animação é resposta ao gesto, como o giro das miniaturas (B508): vale enquanto a opção
/// explícita do usuário deixar. O pedido do Windows só conta se a pessoa marcar para segui-lo.
pub fn permitida(animar: bool, reduzir_movimento: bool, seguir_sistema: bool, sistema_reduz: bool) -> bool {
    animar && !reduzir_movimento && !(seguir_sistema && sistema_reduz)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Movimento {
    /// a ação sobe para o lugar
    Subir,
    /// a ação desce para o lugar (furar, inserir, projetar)
    Descer,
    /// entra pela esquerda
    Deslizar,
    /// gira até o lugar
    Girar,
    /// aparece ao longo do traço, da esquerda para a direita
    Surgir,
    /// cresce a partir de baixo
    Crescer,
    /// dá um pulso
    Pulsar,
}

/// Exceções por ícone; o resto vai pela família.
const EXCECOES: &[(&str, Movimento)] = &[
    ("espessura", Movimento::Crescer),
    ("hib_engrossar", Movimento::Crescer),
    ("sup_extrudada", Movimento::Crescer),
    ("exportar_arquivo", Movimento::Subir),
    ("importar_arquivo", Movimento::Descer),
    ("salvar", Movimento::Descer),
    ("des_salvar", Movimento::Descer),
    ("sk_projetar", Movimento::Descer),
    ("sk_mover", Movimento::Deslizar),
    ("sk_copiar", Movimento::Deslizar),
    ("sk_girar", Movimento::Girar),
    ("sk_escalar", Movimento::Crescer),
    ("sk_padrao_linear", Movimento::Deslizar),
    ("sk_padrao_circular", Movimento::Girar),
    ("config", Movimento::Girar),
    ("navegacao", Movimento::Girar),
    ("rest_atualizar", Movimento::Girar),
    ("rest_engrenagem", Movimento::Girar),
    ("padrao_circular", Movimento::Girar),
    ("padrao_linear", Movimento::Deslizar),
    ("padrao_curva", Movimento::Deslizar),
    ("xf_girar", Movimento::Girar),
    ("xf_mover", Movimento::Deslizar),
    ("edit_mover_face", Movimento::Deslizar),
    ("edit_substituir_face", Movimento::Deslizar),
    ("st_membro", Movimento::Surgir),
    ("junta_prismatica", Movimento::Deslizar),
    ("asm_inserir", Movimento::Descer),
    ("asm_furo_pecas", Movimento::Descer),
];

/// Famílias, pelo começo do nome; a primeira que casar vale.
const FAMILIAS: &[(&str, Movimento)] = &[
    ("ext_", Movimento::Crescer),
    ("extru", Movimento::Crescer),
    ("furo", Movimento::Descer),
    ("recorte", Movimento::Descer),
    ("ponto_proj", Movimento::Descer),
    ("curva_proj", Movimento::Descer),
    ("revolucao", Movimento::Girar),
    ("sup_revolucao", Movimento::Girar),
    ("junta_", Movimento::Girar),
    ("sm_estampo", Movimento::Crescer),
    ("sm_", Movimento::Subir),
    ("extrair", Movimento::Subir),
    ("plano", Movimento::Subir),
    ("sk_", Movimento::Surgir),
    ("cota_", Movimento::Surgir),
    ("des_", Movimento::Surgir),
    ("pmi_", Movimento::Surgir),
    ("linha_", Movimento::Surgir),
    ("curva_", Movimento::Surgir),
    ("spline", Movimento::Surgir),
    ("helice", Movimento::Surgir),
    ("espiral", Movimento::Surgir),
    ("sup_", Movimento::Surgir),
    ("sweep_", Movimento::Surgir),
    ("hib_", Movimento::Surgir),
    ("op_", Movimento::Surgir),
    ("asm_", Movimento::Deslizar),
    ("st_", Movimento::Deslizar),
];

pub fn movimento(nome: &str) -> Movimento {
    EXCECOES
        .iter()
        .find(|(n, _)| *n == nome)
        .or_else(|| FAMILIAS.iter().find(|(p, _)| nome.starts_with(p)))
        .map_or(Movimento::Pulsar, |(_, m)| *m)
}

/// Como a camada RES é desenhada num instante. Deslocamento em fração do lado do ícone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quadro {
    pub desloca: [f32; 2],
    pub escala: [f32; 2],
    pub angulo: f32,
    /// quanto da largura já apareceu
    pub mostra: f32,
    pub alfa: f32,
}

pub const PARADO: Quadro = Quadro { desloca: [0., 0.], escala: [1., 1.], angulo: 0., mostra: 1., alfa: 1. };

/// Quadro de `m` no progresso `t` (0 no começo, 1 no desenho final).
pub fn quadro(m: Movimento, t: f32) -> Quadro {
    let t = t.clamp(0., 1.);
    if t >= 1. {
        return PARADO;
    }
    // desaceleração cúbica: rápido no começo, assenta no fim
    let k = 1. - (1. - t).powi(3);
    let falta = 1. - k;
    let alfa = 0.25 + 0.75 * k;
    match m {
        Movimento::Subir => Quadro { desloca: [0., 0.2 * falta], alfa, ..PARADO },
        Movimento::Descer => Quadro { desloca: [0., -0.2 * falta], alfa, ..PARADO },
        Movimento::Deslizar => Quadro { desloca: [-0.2 * falta, 0.], alfa, ..PARADO },
        Movimento::Girar => Quadro { angulo: -1.9 * falta, alfa, ..PARADO },
        Movimento::Surgir => Quadro { mostra: k, ..PARADO },
        Movimento::Crescer => Quadro { escala: [1., 0.25 + 0.75 * k], alfa, ..PARADO },
        Movimento::Pulsar => {
            let e = 1. + 0.18 * (PI * t).sin();
            Quadro { escala: [e, e], ..PARADO }
        }
    }
}

/// Progresso do movimento deste gesto, ou `None` quando o desenho é o parado. Enquanto corre, pede o
/// próximo quadro; depois de terminar não pede mais, até o mouse ou o foco saírem e voltarem.
pub fn progresso(ctx: &egui::Context, id: egui::Id, engajado: bool) -> Option<f32> {
    let chave = id.with("icone_anim");
    if !engajado || !LIGADA.load(Ordering::Relaxed) {
        ctx.data_mut(|d| d.remove::<f64>(chave));
        return None;
    }
    let agora = ctx.input(|i| i.time);
    let inicio = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(chave, || agora));
    let t = (agora - inicio) / DURACAO;
    if t >= 1. {
        return None;
    }
    ctx.request_repaint();
    Some(t as f32)
}

/// Desenha uma camada já rasterizada, movida conforme o quadro.
pub fn pintar_camada(ui: &egui::Ui, textura: egui::TextureId, rect: Rect, q: Quadro) {
    let lado = rect.size();
    let ancora = Pos2::new(rect.center().x, rect.center().y);
    // o crescimento é preso na base da peça; o resto, no centro
    let base = if q.escala[0] == 1. { rect.bottom() - 0.15 * lado.y } else { ancora.y };
    let preso = Pos2::new(ancora.x, base);
    let escala = |p: Pos2| Pos2::new(preso.x + (p.x - preso.x) * q.escala[0], preso.y + (p.y - preso.y) * q.escala[1]);
    let desloca = egui::vec2(q.desloca[0] * lado.x, q.desloca[1] * lado.y);
    let dst = Rect::from_min_max(escala(rect.min), escala(rect.max)).translate(desloca);
    let mut malha = egui::Mesh::with_texture(textura);
    malha.add_rect_with_uv(dst, Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)), Color32::WHITE.gamma_multiply(q.alfa));
    if q.angulo != 0. {
        malha.rotate(egui::emath::Rot2::from_angle(q.angulo), rect.center());
    }
    let mut pintor = ui.painter().clone();
    if q.mostra < 1. {
        let mut visivel = rect.expand(2.);
        visivel.set_right(rect.left() + lado.x * q.mostra);
        pintor = pintor.with_clip_rect(visivel);
    }
    pintor.add(egui::Shape::mesh(malha));
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODOS: [Movimento; 7] = [Movimento::Subir, Movimento::Descer, Movimento::Deslizar, Movimento::Girar, Movimento::Surgir, Movimento::Crescer, Movimento::Pulsar];

    #[test]
    fn todo_movimento_termina_no_desenho_final() {
        for m in TODOS {
            assert_eq!(quadro(m, 1.), PARADO, "{m:?}");
            assert_ne!(quadro(m, 0.4), PARADO, "{m:?} não se move no meio");
        }
    }

    #[test]
    fn familia_e_excecao_escolhem_o_movimento() {
        assert_eq!(movimento("furo_cego"), Movimento::Descer);
        assert_eq!(movimento("sk_linha"), Movimento::Surgir);
        assert_eq!(movimento("sk_girar"), Movimento::Girar);
        assert_eq!(movimento("filete"), Movimento::Pulsar);
    }

    #[test]
    fn opcao_e_pedidos_de_menos_movimento_param_o_icone() {
        assert!(permitida(true, false, false, true), "o Windows só conta quando a pessoa pede");
        assert!(!permitida(true, false, true, true));
        assert!(!permitida(true, true, false, false));
        assert!(!permitida(false, false, false, false));
    }

    #[test]
    fn um_gesto_anima_uma_vez_e_parado_nao_pede_quadro() {
        let ctx = egui::Context::default();
        let id = egui::Id::new("x");
        let passo = |tempo: f64, engajado: bool| {
            let mut p = None;
            let mut saida = ctx.run_ui(egui::RawInput { time: Some(tempo), ..Default::default() }, |ui| {
                p = progresso(ui.ctx(), id, engajado);
            });
            saida.textures_delta.clear();
            p
        };
        definir(true);
        assert_eq!(passo(1.0, false), None);
        assert_eq!(passo(1.1, true), Some(0.));
        assert!(passo(1.3, true).is_some_and(|t| t > 0.3 && t < 0.6));
        assert_eq!(passo(2.0, true), None);
        assert_eq!(passo(2.5, true), None);
        assert_eq!(passo(2.6, false), None);
        assert_eq!(passo(2.7, true), Some(0.));
    }
}
