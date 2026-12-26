// SPDX-License-Identifier: LGPL-2.1-or-later
//! Vista anterior e próxima, e zoom por janela.
//!
//! O histórico guarda só câmeras, fora do desfazer do modelo: voltar a vista não desfaz comando, e
//! desfazer comando não mexe na vista. Entra no histórico a vista em que a câmera parou, não o caminho.

use super::*;
use crate::render::Camera;

/// Vistas guardadas de cada lado.
const LIMITE: usize = 20;

/// Menor lado, em pixels, para o arrasto valer como janela.
const JANELA_MIN: f32 = 6.;

/// Mesma vista? O giro vale módulo uma volta; a projeção (ortogonal ou perspectiva) não conta.
fn mesma(a: &Camera, b: &Camera) -> bool {
    let tau = std::f32::consts::TAU;
    let giro = (a.yaw - b.yaw).rem_euclid(tau);
    let giro = giro.min(tau - giro);
    let escala = a.dist.max(b.dist).max(1e-3);
    giro < 1e-3 && (a.pitch - b.pitch).abs() < 1e-3 && (a.target - b.target).length() < 1e-3 * escala && (a.dist - b.dist).abs() < 1e-3 * escala
}

#[derive(Default)]
pub(crate) struct Historico {
    atras: Vec<Camera>,
    frente: Vec<Camera>,
    /// última vista em que a câmera parou
    parada: Option<Camera>,
    /// câmera do quadro anterior: igual à de agora, a câmera está parada
    anterior: Option<Camera>,
}

impl Historico {
    /// Chamado a cada quadro. `mexendo` é verdadeiro no meio de um giro ou de uma animação.
    pub fn observar(&mut self, cam: Camera, mexendo: bool) {
        let quieta = self.anterior.is_some_and(|a| mesma(&a, &cam));
        self.anterior = Some(cam);
        if quieta && !mexendo {
            self.registrar(cam);
        }
    }

    fn registrar(&mut self, cam: Camera) {
        match self.parada {
            Some(p) if mesma(&p, &cam) => {}
            Some(p) => {
                self.atras.push(p);
                if self.atras.len() > LIMITE {
                    self.atras.remove(0);
                }
                self.frente.clear();
                self.parada = Some(cam);
            }
            None => self.parada = Some(cam),
        }
    }

    /// Vista anterior (ou a próxima) a partir da câmera de agora.
    pub fn passo(&mut self, agora: Camera, proxima: bool) -> Option<Camera> {
        // a câmera pode ter acabado de parar, sem quadro novo para registrar
        self.registrar(agora);
        let (de, para) = if proxima { (&mut self.frente, &mut self.atras) } else { (&mut self.atras, &mut self.frente) };
        let alvo = de.pop()?;
        para.extend(self.parada.replace(alvo));
        Some(alvo)
    }

    pub fn tem(&self, proxima: bool) -> bool {
        if proxima { !self.frente.is_empty() } else { !self.atras.is_empty() }
    }
}

/// Estado das vistas da área 3D.
#[derive(Default)]
pub(crate) struct Vistas {
    pub historico: Historico,
    /// zoom por janela pedido: o próximo arrasto com o esquerdo marca a janela
    pub janela: bool,
    inicio: Option<egui::Pos2>,
}

impl Vistas {
    pub(crate) fn cancelar_janela(&mut self) {
        self.janela = false;
        self.inicio = None;
    }

    /// Esc com o zoom por janela ligado só desliga o zoom: a seleção e o comando ficam.
    pub(crate) fn esc(&mut self, ctx: &egui::Context) {
        if self.janela && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.cancelar_janela();
        }
    }
}

impl App {
    pub(crate) fn vista_do_historico(&mut self, proxima: bool) {
        let Some(vp) = self.viewport.as_mut() else { return };
        if vp.animando() {
            return;
        }
        match self.vistas.historico.passo(vp.camera, proxima) {
            Some(c) => {
                let antes = vp.camera;
                vp.camera = Camera { ortho: antes.ortho, ..c };
                vp.animate_from(antes);
            }
            None => self.toast(tr(if proxima { "Não há vista seguinte." } else { "Não há vista anterior." }), false),
        }
    }

    pub(crate) fn zoom_janela_alternar(&mut self) {
        if self.vistas.janela {
            self.vistas.cancelar_janela();
        } else {
            self.vistas.janela = true;
        }
    }

    /// Fim do quadro da área 3D: histórico da câmera e a janela em arrasto. A área que marca a janela
    /// fica por cima da vista, então o arrasto não seleciona nem gira nada.
    pub(super) fn vistas_na_vista(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let Some(vp) = self.viewport.as_mut() else { return };
        self.vistas.historico.observar(vp.camera, vp.navegando() || vp.animando());
        if !self.vistas.janela {
            return;
        }
        crate::faixa_instrucao::propor(ui.ctx(), crate::faixa_instrucao::Prioridade::Instrucao, format!("{} · {}", tr("Zoom por janela: arraste um retângulo"), tr("Esc cancela")), None);
        let resp = ui.interact(rect, egui::Id::unique("zoom_janela"), egui::Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::Crosshair);
        if resp.drag_started_by(egui::PointerButton::Primary) {
            self.vistas.inicio = ui.input(|i| i.pointer.press_origin());
        }
        if resp.secondary_clicked() {
            self.vistas.cancelar_janela();
            return;
        }
        let (Some(a), Some(b)) = (self.vistas.inicio, ui.input(|i| i.pointer.latest_pos())) else { return };
        let janela = Rect::from_two_pos(a, b).intersect(rect);
        if !resp.drag_stopped() {
            let cor = crate::theme::accent(ui.visuals());
            ui.painter_at(rect).rect(janela, 0., crate::theme::com_alfa(cor, 30), egui::Stroke::new(1.2, cor), egui::StrokeKind::Inside);
            return;
        }
        self.vistas.cancelar_janela();
        if janela.width() < JANELA_MIN || janela.height() < JANELA_MIN {
            return;
        }
        // a profundidade vem do que está no centro da janela; no vazio, do alvo da câmera
        let filtro = crate::picking::Filter { faces: true, edges: false, vertices: false, planes: false, hidden_env: self.hidden_env, exclude_sketch: None, fantasma: None, planos_origem: false, planos_ref: false };
        let foco = self.result.as_ref().and_then(|r| crate::picking::pick(r, &self.open.doc, &vp.camera, rect, janela.center(), &filtro).and_then(|p| p.ponto_3d(Some(r))));
        let antes = vp.camera;
        vp.camera.zoom_na_janela(rect, janela, foco.map(Vec3::from));
        vp.animate_from(antes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cam(yaw: f32) -> Camera {
        Camera { yaw, ..Default::default() }
    }

    /// Dois quadros iguais: a câmera parou.
    fn parar(h: &mut Historico, c: Camera) {
        h.observar(c, false);
        h.observar(c, false);
    }

    #[test]
    fn volta_e_avanca_pelas_vistas_paradas() {
        let mut h = Historico::default();
        parar(&mut h, cam(0.));
        assert!(!h.tem(false));
        // no meio do giro nada entra
        h.observar(cam(0.2), true);
        h.observar(cam(0.2), true);
        parar(&mut h, cam(0.5));
        parar(&mut h, cam(1.));
        assert_eq!(h.passo(cam(1.), false).map(|c| c.yaw), Some(0.5));
        parar(&mut h, cam(0.5));
        assert_eq!(h.passo(cam(0.5), false).map(|c| c.yaw), Some(0.));
        assert!(h.passo(cam(0.), false).is_none());
        assert_eq!(h.passo(cam(0.), true).map(|c| c.yaw), Some(0.5));
        // o giro com uma volta a mais é a mesma vista: não apaga a próxima
        parar(&mut h, cam(0.5 + std::f32::consts::TAU));
        assert!(h.tem(true));
        assert_eq!(h.passo(cam(0.5), true).map(|c| c.yaw), Some(1.));
    }

    #[test]
    fn mexer_na_vista_descarta_as_seguintes_e_o_limite_vale() {
        let mut h = Historico::default();
        parar(&mut h, cam(0.));
        parar(&mut h, cam(1.));
        h.passo(cam(1.), false);
        assert!(h.tem(true));
        parar(&mut h, cam(2.));
        assert!(!h.tem(true));
        for k in 0..50 {
            parar(&mut h, cam(2.1 + k as f32 * 0.05));
        }
        assert_eq!(h.atras.len(), LIMITE);
    }

    #[test]
    fn voltar_logo_depois_de_mexer_nao_perde_a_vista_de_agora() {
        let mut h = Historico::default();
        parar(&mut h, cam(0.));
        assert_eq!(h.passo(cam(1.), false).map(|c| c.yaw), Some(0.));
        assert_eq!(h.passo(cam(0.), true).map(|c| c.yaw), Some(1.));
    }

    #[test]
    fn textos_com_traducao() {
        for t in ["Não há vista seguinte.", "Não há vista anterior.", "Zoom por janela: arraste um retângulo", "Vista anterior", "Próxima vista", "Vista anterior   Alt+Left", "Próxima vista   Alt+Right", "Zoom por janela", "Zoom por janela   Alt+Z", "Navegar"] {
            assert!(crate::i18n::tem_traducao(t), "{t}");
        }
    }
}
