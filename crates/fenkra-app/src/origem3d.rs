// SPDX-License-Identifier: LGPL-2.1-or-later
//! Planos e eixos da origem (B571): acompanham a peça e a vista (nunca ficam menores que
//! [`PX_MINIMO`] na tela), têm uma cor só, tirada do tema, e o nome deles aparece no passar do mouse.

use crate::render::Camera;
use eframe::egui::{self, Pos2, Rect};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Meio lado mínimo de um plano da origem na tela.
pub const PX_MINIMO: f32 = 90.;
static RECUAR: AtomicBool = AtomicBool::new(false);

/// Com um comando aberto os planos e eixos da origem recuam para não disputar com a prévia.
pub fn definir_recuo(sim: bool) {
    RECUAR.store(sim, Ordering::Relaxed);
}

pub fn recuar() -> bool {
    RECUAR.load(Ordering::Relaxed)
}

/// Degrau do tamanho mínimo: a cena só é refeita quando o zoom anda isso tudo.
const DEGRAU: f32 = 1.25;

static MINIMA: AtomicU32 = AtomicU32::new(0);

/// Meio lado mínimo no mundo (mm) para a escala da tela, em degraus.
pub fn minima_no_mundo(px_por_mm: f32) -> f32 {
    if !(px_por_mm.is_finite() && px_por_mm > 0.) {
        return 0.;
    }
    DEGRAU.powf((PX_MINIMO / px_por_mm).log(DEGRAU).ceil())
}

/// Meio lado em uso: o do modelo, ou o mínimo da vista quando é maior.
pub fn meia(do_modelo: f32, minima: f32) -> f32 {
    do_modelo.max(minima)
}

pub fn meia_atual(do_modelo: f32) -> f32 {
    meia(do_modelo, f32::from_bits(MINIMA.load(Ordering::Relaxed)))
}

/// Chamado a cada quadro pela vista. `true`: o tamanho desenhado mudou e a cena precisa ser refeita.
pub fn atualizar(cam: &Camera, altura_px: f32, do_modelo: f32) -> bool {
    let nova = minima_no_mundo(cam.px_por_mm(cam.dist, altura_px));
    let antes = f32::from_bits(MINIMA.swap(nova.to_bits(), Ordering::Relaxed));
    (meia(do_modelo, nova) - meia(do_modelo, antes)).abs() > 1e-3
}

/// A cor dos planos e eixos: o papel de referência do tema, lisa.
pub fn cor(alfa: f32) -> [f32; 4] {
    let [r, g, b] = crate::estilo::atual().referencia.cor.map(|v| v as f32 / 255.);
    [r, g, b, alfa]
}

/// Nome junto do cursor do que está sob ele (pré-seleção).
pub fn nome_no_cursor(ui: &egui::Ui, viewport: Rect, mouse: Pos2, nome: &str) {
    let e = crate::estilo::etiqueta_atual(crate::estilo::atual().mouse.cor);
    let p = ui.painter_at(viewport);
    let g = p.layout_no_wrap(nome.to_string(), egui::FontId::proportional(crate::acessibilidade::fonte_3d(12.)), e.texto);
    let tam = g.size() + egui::vec2(12., 8.);
    let mut r = Rect::from_min_size(mouse + egui::vec2(16., -tam.y - 8.), tam);
    r = r.translate(egui::vec2((viewport.right() - r.right()).min(0.), (viewport.top() - r.top()).max(0.)));
    p.rect_filled(r, 4., e.fundo);
    p.rect_stroke(r, 4., egui::Stroke::new(1., e.borda), egui::StrokeKind::Inside);
    p.galley(r.min + egui::vec2(6., 4.), g, e.texto);
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Aceite do B571: a escala dos planos pela distância da câmera.
    #[test]
    fn os_planos_crescem_com_a_distancia_e_nunca_ficam_menores_que_o_minimo_na_tela() {
        let mut cam = Camera::default();
        let altura = 800.;
        let mut antes = 0.;
        for dist in [10., 100., 1000., 10_000.] {
            cam.dist = dist;
            let px = cam.px_por_mm(dist, altura);
            let h = meia(30., minima_no_mundo(px));
            assert!(h * px >= PX_MINIMO - 0.01 || h == 30., "dist {dist}: {} px", h * px);
            assert!(h >= antes && h >= 30.);
            antes = h;
        }
        assert!(antes > 30., "de longe o mínimo da tela vale");
        // de perto o tamanho é o da peça e o zoom não refaz a cena
        assert_eq!(meia(30., minima_no_mundo(100.)), 30.);
    }

    #[test]
    fn o_zoom_pequeno_nao_muda_o_degrau() {
        assert_eq!(minima_no_mundo(1.0), minima_no_mundo(1.02));
        assert!(minima_no_mundo(0.1) > minima_no_mundo(1.0));
        assert_eq!(minima_no_mundo(0.), 0.);
    }
}
