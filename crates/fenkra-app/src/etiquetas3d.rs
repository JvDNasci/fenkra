// SPDX-License-Identifier: LGPL-2.1-or-later
//! Etiquetas das alças no 3D: com muitas alças, só a que importa fica à vista e as outras aparecem
//! quando o mouse chega perto. Com até [`LIVRES`] etiquetas nada muda.
//!
//! A decisão é imediata (a etiqueta tem clique): usa o que a passada anterior registrou (quantas
//! eram, qual foi arrastada, onde cada uma estava). Nada aqui pede redesenho sem parar: o mouse que
//! se mexe já redesenha, e a mudança na quantidade pede um quadro só.

use eframe::egui::{self, Id, Pos2, Rect};
use std::collections::HashMap;

/// Até este número de etiquetas, todas ficam à vista.
pub const LIVRES: usize = 2;
/// Distância do mouse à pega (px) que revela a etiqueta dela.
pub const PERTO: f32 = 36.;

/// O que se sabe de uma etiqueta na hora de decidir.
#[derive(Clone, Copy, Default, Debug)]
pub struct Caso {
    pub total: usize,
    /// a alça (ou o rótulo) dela está sob o cursor, arrastando ou em digitação
    pub ativa: bool,
    /// outra alça está sendo arrastada
    pub outra_arrastada: bool,
    /// distância do mouse à pega, em px
    pub distancia: Option<f32>,
    /// o mouse está sobre o lugar onde ela apareceu na passada anterior
    pub sob_o_mouse: bool,
    pub principal: bool,
}

pub fn decidir(c: Caso) -> bool {
    if c.ativa {
        return true;
    }
    if c.outra_arrastada {
        return false;
    }
    c.total <= LIVRES || c.sob_o_mouse || c.principal || c.distancia.is_some_and(|d| d <= PERTO)
}

#[derive(Clone, Default)]
struct Memoria {
    passada: u64,
    /// (chave, prioridade) desta passada
    vistas: Vec<(Id, u8)>,
    antes: Vec<(Id, u8)>,
    arrastada: Option<Id>,
    arrastada_antes: Option<Id>,
    ultima: Option<Id>,
    lugares: HashMap<Id, Rect>,
}

/// A que fica à vista sem o mouse perto: a última arrastada ou, sem ela, a primeira de maior
/// prioridade (prioridade 0 nunca é a principal).
pub fn principal(vistas: &[(Id, u8)], ultima: Option<Id>) -> Option<Id> {
    if let Some(u) = ultima.filter(|u| vistas.iter().any(|v| v.0 == *u)) {
        return Some(u);
    }
    let maior = vistas.iter().map(|v| v.1).max().filter(|p| *p > 0)?;
    vistas.iter().find(|v| v.1 == maior).map(|v| v.0)
}

fn memoria(ctx: &egui::Context) -> Memoria {
    let mut m: Memoria = ctx.data(|d| d.get_temp(Id::unique("etiquetas3d"))).unwrap_or_default();
    let passada = ctx.cumulative_pass_nr();
    if m.passada != passada {
        if m.vistas.len() != m.antes.len() {
            ctx.request_repaint();
        }
        m.antes = std::mem::take(&mut m.vistas);
        m.arrastada_antes = m.arrastada.take();
        m.passada = passada;
    }
    m
}

fn guardar(ctx: &egui::Context, m: Memoria) {
    ctx.data_mut(|d| d.insert_temp(Id::unique("etiquetas3d"), m));
}

/// Registra a etiqueta `chave`, da pega em `pega`, e diz se ela aparece nesta passada.
pub fn visivel(ui: &egui::Ui, chave: Id, pega: Pos2, ativa: bool, arrastando: bool, prioridade: u8) -> bool {
    let ctx = ui.ctx();
    let mut m = memoria(ctx);
    if !m.vistas.iter().any(|v| v.0 == chave) {
        m.vistas.push((chave, prioridade));
    }
    if arrastando {
        m.arrastada = Some(chave);
        m.ultima = Some(chave);
    }
    let mouse = ui.input(|i| i.pointer.latest_pos());
    let total = m.antes.len().max(m.vistas.len());
    let caso = Caso {
        total,
        ativa: ativa || arrastando,
        outra_arrastada: m.arrastada.or(m.arrastada_antes).is_some_and(|a| a != chave) && ui.input(|i| i.pointer.primary_down()),
        distancia: mouse.map(|p| (p - pega).length()),
        sob_o_mouse: mouse.zip(m.lugares.get(&chave)).is_some_and(|(p, r)| r.expand(6.).contains(p)),
        principal: principal(&m.antes, m.ultima) == Some(chave),
    };
    let sim = decidir(caso);
    if !sim {
        m.lugares.remove(&chave);
    }
    guardar(ctx, m);
    sim
}

/// Onde a etiqueta foi posta: passar o mouse nela a mantém à vista para clicar.
pub fn posta(ui: &egui::Ui, chave: Id, lugar: Rect) {
    let ctx = ui.ctx();
    let mut m = memoria(ctx);
    m.lugares.insert(chave, lugar);
    guardar(ctx, m);
}

/// Aviso recolhido: só a marca; o texto inteiro aparece com o mouse perto dela ou com a anotação
/// escolhida.
pub fn aviso(ui: &egui::Ui, painter: &egui::Painter, em: Pos2, texto: &str, cor: egui::Color32, aberto: bool) {
    let marca = Rect::from_min_size(em, egui::vec2(18., 16.));
    let fonte = egui::FontId::proportional(crate::acessibilidade::fonte_3d(11.));
    let perto = ui.input(|i| i.pointer.latest_pos()).is_some_and(|p| marca.expand(10.).contains(p));
    let t = if aberto || perto { format!("⚠ {texto}") } else { "⚠".to_string() };
    let g = painter.layout_no_wrap(t, fonte, cor);
    let r = Rect::from_min_size(em, g.size() + egui::vec2(8., 2.));
    painter.rect_filled(r, 4., ui.visuals().extreme_bg_color);
    painter.galley(r.min + egui::vec2(4., 1.), g, cor);
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn poucas_etiquetas_ficam_todas_e_muitas_so_a_que_importa() {
        let base = Caso { total: 2, ..Default::default() };
        assert!(decidir(base));
        let muitas = Caso { total: 7, distancia: Some(200.), ..Default::default() };
        assert!(!decidir(muitas));
        assert!(decidir(Caso { principal: true, ..muitas }));
        assert!(decidir(Caso { distancia: Some(PERTO - 1.), ..muitas }), "o mouse perto revela");
        assert!(decidir(Caso { sob_o_mouse: true, ..muitas }), "o mouse sobre a etiqueta a mantém");
        // arrastando uma, só ela
        assert!(decidir(Caso { ativa: true, ..muitas }));
        assert!(!decidir(Caso { outra_arrastada: true, principal: true, distancia: Some(1.), ..muitas }));
    }

    #[test]
    fn a_principal_e_a_ultima_arrastada_ou_a_de_maior_prioridade() {
        let (a, b, c) = (Id::unique("a"), Id::unique("b"), Id::unique("c"));
        let v = [(a, 0), (b, 1), (c, 2)];
        assert_eq!(principal(&v, None), Some(c));
        assert_eq!(principal(&v, Some(b)), Some(b));
        assert_eq!(principal(&v, Some(Id::unique("outra"))), Some(c));
        assert_eq!(principal(&[(a, 0)], None), None);
    }

    /// Sete etiquetas sem mouse: depois do primeiro quadro só a principal; o mouse parado não gera
    /// pedidos de redesenho.
    #[test]
    fn no_egui_sete_viram_uma_e_parado_nao_redesenha() {
        let ctx = egui::Context::default();
        let mut visiveis = 0;
        let mut pedidos = vec![];
        for _ in 0..4 {
            visiveis = 0;
            let mut saida = ctx.run_ui(Default::default(), |ui| {
                for k in 0..7u8 {
                    if visivel(ui, Id::unique(("t", k)), egui::pos2(40. * k as f32, 10.), false, false, if k == 3 { 2 } else { 1 }) {
                        visiveis += 1;
                    }
                }
            });
            saida.textures_delta.clear();
            pedidos.push(saida.viewport_output.values().map(|v| v.repaint_delay).min().unwrap_or_default());
        }
        assert_eq!(visiveis, 1);
        assert!(pedidos.last().is_some_and(|d| d.as_secs() > 1), "parado: {pedidos:?}");
    }
}
