// SPDX-License-Identifier: LGPL-2.1-or-later
//! Acabamento da interface à escolha da pessoa (B598 e B605): dicas, atalhos nas dicas e realce
//! ligados em separado, brilho que acompanha o mouse e a luz do 3D (força, direção, ambiente).
//! Tudo fica no perfil. Parado, nada aqui pede redesenho.

use crate::i18n::tr;
use crate::render::Camera;
use crate::settings::Settings;
use eframe::egui::{self, Color32, RichText};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Acabamento {
    pub dicas: bool,
    pub atalhos: bool,
    pub realce: bool,
    /// brilho que acompanha o mouse: 0 desligado, 1 cheio
    pub brilho: f32,
    /// força da luz principal do 3D (1 = de fábrica)
    pub luz_forca: f32,
    /// direção da luz presa à vista, em graus: para o lado (negativo = esquerda) e para cima
    pub luz_giro: f32,
    pub luz_altura: f32,
    /// força da luz de ambiente (1 = de fábrica)
    pub luz_ambiente: f32,
}

impl Default for Acabamento {
    fn default() -> Self {
        Acabamento { dicas: true, atalhos: true, realce: true, brilho: 1., luz_forca: 1., luz_giro: -45., luz_altura: 37.5, luz_ambiente: 1. }
    }
}

impl Acabamento {
    pub fn luz_de_fabrica(&self) -> bool {
        let d = Acabamento::default();
        (self.luz_forca, self.luz_giro, self.luz_altura, self.luz_ambiente) == (d.luz_forca, d.luz_giro, d.luz_altura, d.luz_ambiente)
    }

    /// Direção do modelo para a luz, presa à câmera.
    pub fn direcao(&self, cam: &Camera) -> Vec3 {
        let v = (cam.eye() - cam.target).normalize_or(Vec3::Z);
        let direita = Vec3::Z.cross(v).try_normalize().unwrap_or(Vec3::X);
        let cima = v.cross(direita);
        let (g, a) = (self.luz_giro.to_radians(), self.luz_altura.to_radians());
        (v * (a.cos() * g.cos()) + direita * (a.cos() * g.sin()) + cima * a.sin()).normalize()
    }

    /// A luz no estilo da vista. A cena de apresentação do documento manda nela quando existe.
    pub fn na_vista(&self, cena: &mut crate::render_efeitos::CenaVista, cam: &Camera) {
        if self.luz_de_fabrica() {
            return;
        }
        let d = self.direcao(cam);
        cena.luz_fixa = Some([d.x, d.y, d.z]);
        cena.luz_cor = [self.luz_forca.clamp(0., 2.); 3];
        cena.ambiente = self.luz_ambiente.clamp(0., 2.);
    }
}

static LUZ_X: AtomicU32 = AtomicU32::new(0xbf35_04f3); // -0.707
static LUZ_Y: AtomicU32 = AtomicU32::new(0xbf35_04f3);

/// De que lado da tela vem a luz (para o volume das setas).
pub fn luz_na_tela() -> egui::Vec2 {
    egui::vec2(f32::from_bits(LUZ_X.load(Ordering::Relaxed)), f32::from_bits(LUZ_Y.load(Ordering::Relaxed)))
}

/// Aplica as escolhas no quadro (depois do tema).
pub fn aplicar(ctx: &egui::Context, a: &Acabamento) {
    let na_tela = egui::vec2(a.luz_giro.to_radians().sin(), -a.luz_altura.to_radians().sin()).normalized();
    LUZ_X.store(na_tela.x.to_bits(), Ordering::Relaxed);
    LUZ_Y.store(na_tela.y.to_bits(), Ordering::Relaxed);
    ctx.data_mut(|d| d.insert_temp(chave_brilho(), a.brilho));
    let estilo = ctx.global_style();
    let sem_dica = !a.dicas && estilo.interaction.tooltip_delay < 1.0e8;
    let sem_realce = !a.realce && estilo.visuals.widgets.hovered != estilo.visuals.widgets.inactive;
    if sem_dica || sem_realce {
        ctx.global_style_mut(|s| {
            if !a.dicas {
                s.interaction.tooltip_delay = 1.0e9;
                s.interaction.tooltip_grace_time = 0.;
            }
            if !a.realce {
                s.visuals.widgets.hovered = s.visuals.widgets.inactive;
            }
        });
    }
}

fn chave_brilho() -> egui::Id {
    egui::Id::unique("acabamento_brilho")
}

/// Brilho suave sob o mouse no fundo de um painel. Chamado antes do conteúdo: nunca passa por cima
/// de texto.
pub fn brilho(ui: &egui::Ui) {
    let forca: f32 = ui.ctx().data(|d| d.get_temp(chave_brilho())).unwrap_or(1.);
    let area = ui.max_rect();
    let Some(m) = ui.input(|i| i.pointer.hover_pos()).filter(|p| area.contains(*p)) else { return };
    if forca <= 0. {
        return;
    }
    let def = crate::theme::current().unwrap_or_else(crate::theme::default_def);
    let cor = crate::estilo::luz(&def).gamma_multiply(forca.min(1.));
    if cor.a() == 0 {
        return;
    }
    const RAIO: f32 = 150.;
    const N: u32 = 32;
    let mut malha = egui::Mesh::default();
    malha.colored_vertex(m, cor);
    for k in 0..N {
        let t = std::f32::consts::TAU * k as f32 / N as f32;
        malha.colored_vertex(m + egui::vec2(t.cos(), t.sin()) * RAIO, Color32::TRANSPARENT);
    }
    for k in 0..N {
        malha.add_triangle(0, 1 + k, 1 + (k + 1) % N);
    }
    ui.painter().with_clip_rect(area).add(egui::Shape::mesh(malha));
}

/// Acabamento de um menu (do topo ou do botão direito): linhas altas, respiro e realce do item sob o
/// mouse, com as cores do tema. Chamado no começo do conteúdo de cada menu.
pub fn menu(ui: &mut egui::Ui) {
    let s = ui.style_mut();
    s.spacing.interact_size.y = 26.;
    s.spacing.button_padding = egui::vec2(8., 3.);
    s.spacing.item_spacing.y = 1.;
    for w in [&mut s.visuals.widgets.inactive, &mut s.visuals.widgets.hovered, &mut s.visuals.widgets.active, &mut s.visuals.widgets.open] {
        w.corner_radius = 4.into();
    }
    // com o realce desligado, o item sob o mouse continua igual aos outros
    if s.visuals.widgets.hovered.weak_bg_fill != s.visuals.widgets.inactive.weak_bg_fill {
        s.visuals.widgets.hovered.weak_bg_fill = s.visuals.selection.bg_fill.gamma_multiply(0.4);
    }
    ui.set_min_width(220.);
}

/// Item cujo texto traz o atalho depois de três espaços: o atalho vai alinhado à direita.
pub fn com_atalho(ui: &mut egui::Ui, texto: &str) -> egui::Response {
    let (nome, atalho) = texto.split_once("   ").unwrap_or((texto, ""));
    let mut b = egui::Button::new(nome);
    if !atalho.is_empty() {
        b = b.shortcut_text(atalho.trim());
    }
    ui.add(b)
}

/// Item de menu: coluna do ícone (vazia quando não há, para os nomes alinharem) e atalho à direita.
pub fn item(ui: &mut egui::Ui, icone: Option<&str>, rotulo: impl Into<String>, atalho: &str, ligado: bool) -> egui::Response {
    let mut img = egui::Image::new(crate::icons::get(icone.unwrap_or("salvar"))).fit_to_exact_size(egui::vec2(16., 16.));
    if icone.is_none() {
        img = img.tint(Color32::TRANSPARENT);
    }
    let mut b = egui::Button::image_and_text(img, rotulo.into());
    if !atalho.is_empty() {
        b = b.shortcut_text(atalho);
    }
    ui.add_enabled(ligado, b)
}

/// Luz do 3D, brilho do mouse, realce e dicas (B605, B598), para a janela de configurações encaixar
/// na página certa. A vista atrás da janela é a prévia ao vivo.
#[allow(dead_code)]
pub fn pagina_aparencia_3d(ui: &mut egui::Ui, s: &mut Settings) {
    let a = &mut s.acabamento;
    let cartao = |ui: &mut egui::Ui, titulo: &str, conteudo: &mut dyn FnMut(&mut egui::Ui)| {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(tr(titulo)).strong());
            conteudo(ui);
        });
        ui.add_space(8.);
    };
    cartao(ui, "Luz do 3D", &mut |ui| {
        ui.add(crate::ui_ext::slider(&mut a.luz_forca, 0.0..=2.0).text(tr("força da luz"))).on_hover_text(tr("Quanto a luz principal clareia a peça. Exemplo: 1,3 para um visual mais aberto."));
        ui.add(crate::ui_ext::slider(&mut a.luz_giro, -180.0..=180.0).text(tr("de que lado (graus)"))).on_hover_text(tr("Negativo: a luz vem da esquerda. Exemplo: -45."));
        ui.add(crate::ui_ext::slider(&mut a.luz_altura, -30.0..=85.0).text(tr("altura da luz (graus)"))).on_hover_text(tr("Quanto a luz vem de cima. Exemplo: 40."));
        ui.add(crate::ui_ext::slider(&mut a.luz_ambiente, 0.2..=2.0).text(tr("luz de ambiente"))).on_hover_text(tr("Clareia as faces na sombra. Exemplo: 1,2."));
        ui.label(RichText::new(tr("O degradê e as cores do fundo são escolhidos à parte. Uma cena de apresentação na peça tem a luz própria dela.")).weak().small());
    });
    cartao(ui, "Sob o mouse", &mut |ui| {
        ui.add(crate::ui_ext::slider(&mut a.brilho, 0.0..=1.0).text(tr("brilho que acompanha o mouse"))).on_hover_text(tr("Zero desliga. Fica atrás dos textos."));
        ui.checkbox(&mut a.realce, tr("realce no botão, campo ou linha sob o mouse"));
    });
    cartao(ui, "Dicas", &mut |ui| {
        ui.checkbox(&mut a.dicas, tr("mostrar dicas"));
        ui.add_enabled(a.dicas, egui::Checkbox::new(&mut a.atalhos, tr("mostrar a tecla de atalho nas dicas e menus")));
    });
    if ui.button(tr("Restaurar luz e acabamento")).clicked() {
        s.acabamento = Acabamento::default();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_luz_de_fabrica_e_a_mesma_direcao_da_vista_e_nao_mexe_na_cena() {
        let cam = Camera::default();
        let a = Acabamento::default();
        assert!(a.direcao(&cam).dot(crate::render_efeitos::direcao_da_luz(&cam)) > 0.999);
        let mut cena = crate::render_efeitos::CenaVista::default();
        a.na_vista(&mut cena, &cam);
        assert_eq!(cena, Default::default());
        let b = Acabamento { luz_forca: 1.5, luz_giro: 60., ..a };
        b.na_vista(&mut cena, &cam);
        assert!(cena.luz_fixa.is_some() && cena.luz_cor == [1.5; 3]);
    }

    #[test]
    fn dicas_e_realce_desligam_em_separado() {
        let ctx = egui::Context::default();
        let antes = ctx.global_style();
        aplicar(&ctx, &Acabamento { dicas: false, ..Default::default() });
        assert!(ctx.global_style().interaction.tooltip_delay > 1.0e8);
        assert_eq!(ctx.global_style().visuals.widgets.hovered, antes.visuals.widgets.hovered);
        let ctx = egui::Context::default();
        aplicar(&ctx, &Acabamento { realce: false, ..Default::default() });
        assert_eq!(ctx.global_style().visuals.widgets.hovered, ctx.global_style().visuals.widgets.inactive);
        assert!(ctx.global_style().interaction.tooltip_delay < 10.);
    }

    #[test]
    fn arquivo_antigo_abre_com_o_padrao() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.acabamento, Acabamento::default());
    }
}
