// SPDX-License-Identifier: LGPL-2.1-or-later
//! B626: a moldura da janela Configurações: navegação com ícones, busca em todas as opções (Ctrl+F),
//! cabeçalho, rolagem e a confirmação do "Restaurar padrões". As opções moram em `config_opcoes`.

use super::config_barras::EstadoBarras;
use super::config_opcoes::{self, Alvo, Pedido, PAGINAS};
use super::App;
use crate::ajuste_ui as ui_a;
use crate::i18n::tr;
use crate::personaliza::sem_acento;
use crate::settings::Settings;
use eframe::egui::{self, pos2, vec2, Rect, RichText, Sense, Vec2};

/// Tamanho do conteúdo na primeira abertura e o menor confortável.
const TAMANHO: [f32; 2] = [940., 660.];
const MINIMO: Vec2 = vec2(700., 460.);
/// O que a janela gasta em volta do conteúdo (margens e barra de título).
const MOLDURA: Vec2 = vec2(18., 46.);
const ID_BUSCA: &str = "config_busca";

#[derive(Default)]
pub(super) struct EstadoConfig {
    pub busca: String,
    confirmar_tudo: bool,
    aberta: bool,
    tamanho_ao_abrir: Vec2,
    pub barras: EstadoBarras,
    /// até onde a página atual rola, medido no quadro anterior
    rolagem_max: f32,
}

/// Tamanho do conteúdo: o lembrado, sem passar da área livre.
fn tamanho(lembrado: Option<[f32; 2]>, livre: Vec2) -> (Vec2, Vec2, Vec2) {
    let maximo = (livre - MOLDURA).max(vec2(320., 240.));
    let minimo = MINIMO.min(maximo);
    let [x, y] = lembrado.unwrap_or(TAMANHO);
    (vec2(x, y).clamp(minimo, maximo), minimo, maximo)
}

impl App {
    pub(super) fn janela_configuracoes(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            self.config.aberta = false;
            return;
        }
        let abriu = !std::mem::replace(&mut self.config.aberta, true);
        // abre centralizada na área de trabalho, sem cobrir a barra do topo
        let tela = ctx.content_rect();
        let topo = (self.area_util.top() - tela.top()).clamp(0., 120.);
        let livre = Rect::from_min_max(pos2(tela.left() + 8., tela.top() + topo + 4.), tela.max - vec2(8., 8.));
        let (tam, minimo, maximo) = tamanho(self.settings.janela_config, livre.size());
        if abriu {
            self.config.tamanho_ao_abrir = tam;
            self.config.busca.clear();
            self.config.confirmar_tudo = false;
        }
        let capturando = ctx.data(|d| d.get_temp::<crate::keymap::KeyAction>(egui::Id::unique("captura_atalho"))).is_some();
        if !capturando && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
            ctx.memory_mut(|m| m.request_focus(egui::Id::unique(ID_BUSCA)));
        }
        if !capturando && !self.config.busca.is_empty() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.config.busca.clear();
        }
        // desenvolvimento: com `FENKRA_DEMO_JANELA=config_<página>`, desce a página para a foto
        let demo_rolagem = std::env::var("FENKRA_DEMO_ROLAR").ok().and_then(|v| v.parse::<f32>().ok())
            // a seção Desempenho fica no fim da página
            .or_else(|| std::env::var_os("FENKRA_DEMO_DESEMPENHO").map(|_| 2000.));
        if let Some(b) = std::env::var("FENKRA_DEMO_BUSCA").ok().filter(|_| abriu) {
            self.config.busca = b;
        }
        let mut open = true;
        let mut pedidos = vec![];
        let mut medido = tam;
        let mut janela = egui::Window::new(tr("Configurações"))
            .id(egui::Id::unique("janela_config"))
            .open(&mut open)
            .collapsible(false)
            .default_size(tam)
            .min_size(minimo)
            .max_size(maximo)
            .constrain_to(livre);
        if abriu {
            janela = janela.current_pos(livre.center() - (tam + MOLDURA) / 2.);
        }
        janela.show(ctx, |ui| {
            let area = ui.available_rect_before_wrap();
            ui.allocate_rect(area, Sense::hover());
            medido = area.size();
            let c = ui_a::cores(ui);
            ui.painter().rect_filled(area, c.raio(), c.fundo);
            let largura_nav = if area.width() < 760. { 184. } else { 216. };
            let nav = Rect::from_min_size(area.min, vec2(largura_nav, area.height())).shrink(8.);
            let conteudo = Rect::from_min_max(pos2(nav.right() + 16., area.top() + 10.), pos2(area.right() - 8., area.bottom() - 6.));
            ui.painter().vline(nav.right() + 8., area.y_range(), c.traco());
            let mut filho = ui.new_child(egui::UiBuilder::new().id_salt("config_nav").max_rect(nav).layout(egui::Layout::bottom_up(egui::Align::Min)));
            filho.set_clip_rect(nav.expand(2.).intersect(ui.clip_rect()));
            self.navegacao(&mut filho);
            let mut filho = ui.new_child(egui::UiBuilder::new().id_salt("config_conteudo").max_rect(conteudo).layout(egui::Layout::top_down(egui::Align::Min)));
            filho.set_clip_rect(conteudo.expand(2.).intersect(ui.clip_rect()));
            pedidos = self.conteudo_config(&mut filho, demo_rolagem);
        });
        self.confirmar_restaurar(ctx);
        // tamanho lembrado: só quando a pessoa arrastou a beira
        if ctx.input(|i| i.pointer.any_released()) && (medido - self.config.tamanho_ao_abrir).length() > 4. {
            self.config.tamanho_ao_abrir = medido;
            self.settings.janela_config = Some([medido.x.round(), medido.y.round()]);
        }
        self.settings_open = open;
        if !open {
            self.settings.save();
        }
        for p in pedidos {
            match p {
                Pedido::Desfazer => self.desfazer_personalizacao(ctx, false),
                Pedido::Personalizar => self.abrir_personalizar(None),
            }
        }
    }

    /// Lista de páginas; montada de baixo para cima para o "Restaurar padrões" ficar sempre à vista.
    fn navegacao(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 2.;
        if ui_a::botao(ui, tr("Restaurar padrões"), false).clicked() {
            self.config.confirmar_tudo = true;
        }
        ui.add_space(6.);
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            egui::ScrollArea::vertical().id_salt("config_paginas").auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                let busca = sem_acento(&self.config.busca);
                for (k, (pag, icone, nome, _)) in PAGINAS.iter().enumerate() {
                    let sem = !busca.is_empty() && !config_opcoes::OPCOES.iter().any(|i| i.pag == *pag && config_opcoes::casa_busca(i, &busca, &self.settings));
                    if ui_a::item_nav(ui, icone, tr(nome), busca.is_empty() && self.settings_page == k, sem).clicked() {
                        self.settings_page = k;
                        self.config.busca.clear();
                    }
                }
            });
        });
    }

    fn conteudo_config(&mut self, ui: &mut egui::Ui, demo_rolagem: Option<f32>) -> Vec<Pedido> {
        let c = ui_a::cores(ui);
        let k = self.settings_page.min(PAGINAS.len() - 1);
        let buscando = !self.config.busca.trim().is_empty();
        let (titulo, descricao) = if buscando { (tr("Resultados da busca"), tr("Esc limpa a busca.")) } else { (tr(PAGINAS[k].2), tr(PAGINAS[k].3)) };
        // cabeçalho: título e descrição à esquerda, busca à direita
        let largura = ui.available_width();
        let campo = (largura * 0.38).clamp(150., 260.);
        let texto = largura - campo - 16.;
        let fonte = crate::theme::fonte_de_titulo(ui, 20.);
        let t = ui.painter().layout(titulo.to_string(), fonte, c.texto, texto);
        let d = ui.painter().layout(descricao.to_string(), egui::FontId::proportional(12.5), c.fraco, texto);
        let alto = (t.size().y + d.size().y + 8.).max(48.).ceil();
        let (r, _) = ui.allocate_exact_size(vec2(largura, alto), Sense::hover());
        let alto_titulo = t.size().y;
        ui.painter().galley(r.min, t, c.texto);
        ui.painter().galley(pos2(r.left(), r.top() + alto_titulo + 2.), d, c.fraco);
        let onde = Rect::from_min_size(pos2(r.right() - campo, r.top() + 2.), vec2(campo, ui_a::ALTURA));
        let mut filho = ui.new_child(egui::UiBuilder::new().max_rect(onde));
        ui_a::busca(&mut filho, egui::Id::unique(ID_BUSCA), &mut self.config.busca, tr("Buscar em tudo (Ctrl+F)"), campo);
        ui.add_space(8.);

        let busca = sem_acento(self.config.busca.trim());
        let sketching = self.sketch.is_some();
        let pode_desfazer = self.personaliza.hist.pode_desfazer();
        let mut rolagem = egui::ScrollArea::vertical().id_salt(("pagina_config", k, buscando)).auto_shrink([false, false]);
        // forçar a posição passando do fim desenhava a página vazia: vale no máximo o fim do conteúdo
        if let Some(y) = demo_rolagem {
            rolagem = rolagem.vertical_scroll_offset(y.min(self.config.rolagem_max));
        }
        let mut a = Alvo { s: &mut self.settings, doc: &mut self.open.doc, sketching, pode_desfazer, busca: &busca, barras: &mut self.config.barras, pedidos: vec![] };
        let saida = rolagem.show(ui, |ui| {
            // a barra de rolagem não passa por cima dos cartões
            ui.set_width(ui.available_width() - 10.);
            if busca.is_empty() {
                config_opcoes::pagina(ui, PAGINAS[k].0, &mut a);
            } else {
                let n: usize = PAGINAS.iter().map(|p| config_opcoes::pagina(ui, p.0, &mut a)).sum();
                if n == 0 {
                    ui_a::nota(ui, tr("Nada encontrado. Tente outra palavra."));
                }
            }
        });
        self.config.rolagem_max = (saida.content_size.y - saida.inner_rect.height()).max(0.).floor();
        if demo_rolagem.is_some() {
            ui.ctx().request_repaint();
        }
        a.pedidos
    }

    fn confirmar_restaurar(&mut self, ctx: &egui::Context) {
        if !self.config.confirmar_tudo {
            return;
        }
        let r = egui::Modal::new(egui::Id::unique("config_confirmar_tudo")).show(ctx, |ui| {
            ui.set_width(360.);
            ui.label(RichText::new(tr("Restaurar todas as configurações?")).strong().size(15.));
            ui.add_space(4.);
            ui_a::nota(ui, tr("Tema, atalhos, barras, abas, perfis e a lista de arquivos recentes voltam como no primeiro uso. Seus arquivos não mudam."));
            ui.add_space(10.);
            let mut fim = false;
            ui.horizontal(|ui| {
                if ui_a::botao(ui, tr("Restaurar tudo"), true).clicked() {
                    self.settings = Settings::default();
                    crate::barras_layout::esquecer_tamanhos(ui.ctx());
                    fim = true;
                }
                if ui_a::botao(ui, tr("Cancelar"), false).clicked() {
                    fim = true;
                }
            });
            fim
        });
        if r.inner || r.should_close() {
            self.config.confirmar_tudo = false;
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Cabe na tela pequena, lembra o tamanho e não passa da área livre.
    #[test]
    fn tamanho_cabe_na_area_livre() {
        let (t, ..) = tamanho(None, vec2(1900., 900.));
        assert_eq!(t, vec2(940., 660.));
        let (t, min, max) = tamanho(Some([1200., 900.]), vec2(970., 470.));
        assert_eq!(t, max);
        assert!(min.x <= max.x && min.y <= max.y && t.y <= 470. - MOLDURA.y);
        assert_eq!(tamanho(Some([800., 500.]), vec2(1900., 900.)).0, vec2(800., 500.));
    }
}
