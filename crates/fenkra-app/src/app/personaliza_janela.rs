// SPDX-License-Identifier: LGPL-2.1-or-later
//! Janela Personalizar (B597): abas e grupos à esquerda, comandos do grupo no meio, todos os comandos
//! com busca à direita. Tudo vale na hora, então a barra de verdade é a prévia. Também guarda o
//! desfazer da personalização, os perfis e a lista de um grupo, que o modo "na barra" reaproveita.

use super::*;
use crate::ajuste_ui as ui_a;
use crate::barras_layout::ChaveBarra;
use crate::i18n::tr;
use crate::personaliza::{self, sem_acento, Historico, IdAba, ModoAba, Retrato};
use crate::toolbar::{all_entries, entry_key, entry_title, Entry};
use egui::{pos2, vec2, Rect, Sense, Stroke};
use personaliza_abas::{duracao, icone_e_nome};

/// Ícones oferecidos para uma aba própria (todos da família em uso).
pub(super) const ICONES_DE_ABA: [&str; 20] = [
    "banc_solidos", "banc_superficies", "banc_montagem", "banc_chapa", "banc_estrutural", "banc_desenho", "forma", "sketch", "extrusao", "furo", "medir", "parametro", "pasta", "estilo", "macro", "cena", "verificar", "config", "personalizar", "exemplo",
];

#[derive(Default)]
pub(super) struct EstadoPersonaliza {
    pub hist: Historico,
    /// aba escolhida na janela
    pub aba: Option<IdAba>,
    /// mostrando os grupos do modo sketch
    pub sketch: bool,
    pub grupo: Option<ChaveBarra>,
    pub busca: String,
    /// modo personalizar na própria barra
    pub na_barra: bool,
    confirmar_tudo: bool,
    aviso: String,
}

/// O comando que está sendo arrastado.
#[derive(Clone)]
struct Carga {
    chave: String,
    de: Option<ChaveBarra>,
}

enum Feito {
    Andar(isize),
    Mover(ChaveBarra),
    Ocultar(bool),
    Tirar,
}

fn nome_e_icone(chave: &str, todos: &[Entry]) -> (&'static str, String) {
    // B505: chave de versão anterior aparece como o comando atual
    let atual = crate::elementos::chave_atual(chave);
    todos.iter().find(|e| entry_key(e) == atual).map(|e| (entry_title(e).0, ui_a::esboco(tr(entry_title(e).1)).into_owned())).unwrap_or_else(|| ("barra_mais", tr("Comando indisponível nesta versão").to_string()))
}

/// Campo de nome: só grava ao sair dele (Enter, Tab ou clique fora).
pub(super) fn campo_nome(ui: &mut egui::Ui, id: egui::Id, atual: &str, largura: f32) -> Option<String> {
    let guardado = id.with("texto");
    let mut texto = ui.data(|d| d.get_temp::<String>(guardado)).unwrap_or_else(|| atual.to_string());
    let r = ui.add(egui::TextEdit::singleline(&mut texto).id(id).desired_width(largura));
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(guardado, texto.clone()));
    } else {
        ui.data_mut(|d| d.remove::<String>(guardado));
    }
    (r.lost_focus() && texto != atual && !ui.input(|i| i.key_pressed(egui::Key::Escape))).then_some(texto)
}

/// Linha clicável e arrastável com fundo que acende.
fn linha(ui: &mut egui::Ui, id: egui::Id, marcada: bool, altura: f32, conteudo: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), altura), Sense::hover());
    let resp = ui.interact(r, id, Sense::click_and_drag());
    let luz = ui.ctx().animate_bool_with_time(id.with("luz"), resp.hovered() || resp.has_focus(), duracao(ui.ctx()));
    let v = ui.visuals().clone();
    let canto = v.widgets.inactive.corner_radius;
    if marcada {
        // estilo: selecao (véu e marcador, para não depender só da cor)
        ui.painter().rect_filled(r, canto, crate::theme::accent(&v).gamma_multiply(0.18));
        ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(3., r.height())), 0., crate::theme::accent(&v));
    } else if luz > 0. {
        // estilo: passar_mouse
        ui.painter().rect_filled(r, canto, crate::theme::accent(&v).gamma_multiply(0.07 * luz));
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(r, canto, Stroke::new(1.5, crate::theme::accent(&v)), egui::StrokeKind::Inside);
    }
    let mut filho = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(6., 0.))).layout(egui::Layout::left_to_right(egui::Align::Center)));
    filho.style_mut().interaction.selectable_labels = false;
    conteudo(&mut filho);
    resp
}

/// O ponteiro está sobre este retângulo, nesta camada (janela na frente da barra não vaza).
fn sobre(ui: &egui::Ui, r: Rect) -> Option<egui::Pos2> {
    let visivel = r.intersect(ui.clip_rect());
    ui.input(|i| i.pointer.interact_pos().or(i.pointer.latest_pos())).filter(|p| visivel.contains(*p) && ui.ctx().layer_id_at(*p).is_none_or(|l| l == ui.layer_id()))
}

fn titulo(ui: &mut egui::Ui, t: &str) {
    ui.add_space(6.);
    let cor = ui_a::cores(ui).fraco;
    ui.label(RichText::new(tr(t)).size(12.).strong().color(cor));
    ui.add_space(2.);
}

/// Divisória arrastável entre duas colunas; devolve quanto andou.
fn divisoria(ui: &mut egui::Ui, altura: f32, id: &str) -> f32 {
    let (r, _) = ui.allocate_exact_size(vec2(12., altura), Sense::hover());
    let resp = ui.interact(r, egui::Id::unique(id), Sense::drag());
    let ativa = resp.hovered() || resp.dragged();
    let c = ui_a::cores(ui);
    let cor = if ativa { c.destaque } else { c.borda };
    ui.painter().line_segment([pos2(r.center().x, r.center().y - 16.), pos2(r.center().x, r.center().y + 16.)], Stroke::new(if ativa { 3. } else { 2. }, cor));
    resp.on_hover_and_drag_cursor(egui::CursorIcon::ResizeHorizontal).drag_delta().x
}

/// Uma coluna da janela, em cartão do tema.
fn cartao(ui: &mut egui::Ui, largura: f32, altura: f32, conteudo: impl FnOnce(&mut egui::Ui)) {
    let c = ui_a::cores(ui);
    let dentro = vec2(largura - 18., altura - 18.);
    egui::Frame::new().fill(c.cartao).stroke(c.traco()).corner_radius(c.raio_cartao()).inner_margin(8).show(ui, |ui| {
        ui.allocate_ui_with_layout(dentro, egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_min_size(dentro);
            ui.set_max_width(dentro.x);
            conteudo(ui);
        });
    });
}

impl App {
    /// Abre a janela, já na aba (e no grupo) pedidos.
    pub(super) fn abrir_personalizar(&mut self, aba: Option<IdAba>) {
        self.customize_open = true;
        self.personaliza.aba = aba.or_else(|| Some(self.settings.aba_ativa()));
        self.personaliza.sketch = self.sketch.is_some();
        self.personaliza.grupo = None;
    }

    pub(super) fn nova_aba(&mut self) {
        let base = self.settings.bench;
        let nome = self.settings.criar_aba(tr("Minha aba"), "personalizar", base, vec![]);
        let caixa = self.settings.criar_caixa(&nome, false);
        if let Some(m) = self.settings.custom.abas.minhas.iter_mut().find(|m| m.nome == nome) {
            m.grupos.push(ChaveBarra::Minha(caixa.clone()));
        }
        let id = IdAba::Minha(nome);
        self.settings.ativar_aba(&id);
        self.abrir_personalizar(Some(id));
        self.personaliza.sketch = false;
        self.personaliza.grupo = Some(ChaveBarra::Minha(caixa));
    }

    pub(super) fn desfazer_personalizacao(&mut self, ctx: &egui::Context, refazer: bool) {
        let r: Option<Retrato> = if refazer { self.personaliza.hist.refazer() } else { self.personaliza.hist.desfazer() };
        if let Some(r) = r {
            self.settings.aplicar_retrato(r);
            crate::barras_layout::esquecer_tamanhos(ctx);
            self.settings.save();
            ctx.request_repaint();
        }
    }

    /// Antes de o resto ler o teclado: atalhos das abas e, personalizando, Ctrl+Z é da personalização.
    pub(super) fn personaliza_inicio_do_quadro(&mut self, ctx: &egui::Context) {
        self.atalhos_das_abas(ctx);
        // só um campo de texto fica com o Ctrl+Z dele; foco numa linha ou botão não bloqueia
        if !(self.customize_open || self.personaliza.na_barra) || ctx.text_edit_focused() {
            return;
        }
        use egui::{Key as K, Modifiers as M};
        let (refazer, desfazer) = ctx.input_mut(|i| {
            let refazer = i.consume_key(M::COMMAND | M::SHIFT, K::Z) || i.consume_key(M::COMMAND, K::Y);
            (refazer, i.consume_key(M::COMMAND, K::Z))
        });
        if refazer || desfazer {
            self.desfazer_personalizacao(ctx, refazer);
        }
    }

    /// Guarda o passo no histórico quando nada está sendo arrastado nem digitado, e desenha o que
    /// está preso ao ponteiro.
    pub(super) fn personaliza_fim_do_quadro(&mut self, ctx: &egui::Context) {
        if let Some(c) = egui::DragAndDrop::payload::<Carga>(ctx) {
            if let Some(p) = ctx.pointer_latest_pos() {
                let todos = all_entries();
                let (_, nome) = nome_e_icone(&c.chave, &todos);
                let v = ctx.global_style().visuals.clone();
                let pintor = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("comando_no_ponteiro")));
                let g = pintor.layout_no_wrap(nome, egui::FontId::proportional(12.), v.text_color());
                let q = Rect::from_min_size(p + vec2(14., 10.), g.size() + vec2(16., 10.));
                pintor.rect(q, v.widgets.inactive.corner_radius, v.window_fill, Stroke::new(1.4, crate::theme::accent(&v)), egui::StrokeKind::Inside);
                pintor.galley(q.min + vec2(8., 5.), g, v.text_color());
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                ctx.request_repaint();
            }
        }
        if !ctx.input(|i| i.pointer.any_down()) && !ctx.text_edit_focused() {
            self.personaliza.hist.observar(self.settings.retrato());
        }
    }

    /// Comandos de um grupo ou caixa: arrastar para reordenar ou trazer de outro, esconder, mover.
    pub(super) fn lista_do_grupo(&mut self, ui: &mut egui::Ui, b: &ChaveBarra) {
        let todos = all_entries();
        let chaves = personaliza::chaves(&self.settings, b);
        let aba = self.personaliza.aba.clone().filter(|_| self.customize_open).unwrap_or_else(|| self.settings.aba_ativa());
        let destinos = self.settings.grupos_em_uso(self.personaliza.sketch, &aba);
        let mut linhas: Vec<Rect> = vec![];
        let mut fazer: Option<(String, Feito)> = None;
        let area = ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 1.;
            for k in &chaves {
                let (icone, nome) = nome_e_icone(k, &todos);
                let oculto = self.settings.oculto(k);
                let id = egui::Id::unique(("linha_cmd", format!("{b:?}"), k.as_str()));
                let resp = linha(ui, id, false, 30., |ui| {
                    ui.label(RichText::new("⠿").weak());
                    let img = egui::Image::new(crate::icons::get(icone)).fit_to_exact_size(vec2(18., 18.));
                    ui.add(if oculto { img.tint(egui::Color32::from_white_alpha(90)) } else { img });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.menu_button("⋯", |ui| {
                            if ui.button(tr("Subir")).clicked() {
                                fazer = Some((k.clone(), Feito::Andar(-1)));
                                ui.close();
                            }
                            if ui.button(tr("Descer")).clicked() {
                                fazer = Some((k.clone(), Feito::Andar(1)));
                                ui.close();
                            }
                            ui.menu_button(tr("Mover para"), |ui| {
                                egui::ScrollArea::vertical().max_height(320.).show(ui, |ui| {
                                    for d in destinos.iter().filter(|d| *d != b) {
                                        if ui.button(self.settings.nome_da_chave(d)).clicked() {
                                            fazer = Some((k.clone(), Feito::Mover(d.clone())));
                                            ui.close();
                                        }
                                    }
                                });
                            });
                            if matches!(b, ChaveBarra::Minha(_)) && ui.button(tr("Tirar desta caixa")).clicked() {
                                fazer = Some((k.clone(), Feito::Tirar));
                                ui.close();
                            }
                        });
                        let olho = if oculto { "mostrar" } else { "ocultar" };
                        let r = ui.add(egui::Button::image(egui::Image::new(crate::icons::get(olho)).fit_to_exact_size(vec2(15., 15.))).frame(false));
                        if r.on_hover_text(tr(if oculto { "Mostrar na barra" } else { "Esconder da barra" })).clicked() {
                            fazer = Some((k.clone(), Feito::Ocultar(!oculto)));
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let t = RichText::new(&nome);
                            ui.add(egui::Label::new(if oculto { t.weak().strikethrough() } else { t }).truncate());
                        });
                    });
                });
                linhas.push(resp.rect);
                if resp.drag_started() {
                    egui::DragAndDrop::set_payload(ui.ctx(), Carga { chave: k.clone(), de: Some(b.clone()) });
                }
                if resp.has_focus() {
                    ui.input_mut(|i| {
                        use egui::{Key as K, Modifiers as M};
                        if i.consume_key(M::ALT, K::ArrowUp) {
                            fazer = Some((k.clone(), Feito::Andar(-1)));
                        } else if i.consume_key(M::ALT, K::ArrowDown) {
                            fazer = Some((k.clone(), Feito::Andar(1)));
                        } else if i.consume_key(M::NONE, K::Delete) {
                            fazer = Some((k.clone(), Feito::Ocultar(!oculto)));
                        }
                    });
                }
                resp.on_hover_cursor(egui::CursorIcon::Grab);
            }
            // na janela, o resto da coluna diz onde soltar e recebe o comando
            let encher = self.customize_open && !self.personaliza.na_barra;
            let sobra = if encher { (ui.available_height() - 6.).floor() } else { 0. };
            let altura = if chaves.is_empty() { sobra.max(72.) } else if sobra >= 56. { sobra } else { 8. };
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), altura), Sense::hover());
            if altura >= 56. {
                let c = ui_a::cores(ui);
                let arrastando = egui::DragAndDrop::has_payload_of_type::<Carga>(ui.ctx());
                let a = r.shrink(4.);
                let cantos = [a.left_top(), a.right_top(), a.right_bottom(), a.left_bottom(), a.left_top()];
                let traco = Stroke::new(if arrastando { 2. } else { 1. }, if arrastando { c.destaque } else { c.borda });
                ui.painter().extend(egui::Shape::dashed_line(&cantos, traco, 6., 4.));
                let texto = if chaves.is_empty() { tr("Vazio: arraste comandos para cá.") } else { tr("Solte aqui um comando para pôr no fim do grupo") };
                let g = ui.painter().layout(texto.to_string(), egui::FontId::proportional(12.5), c.fraco, (a.width() - 16.).max(40.));
                ui.painter().galley(a.center() - g.size() / 2., g, c.fraco);
            }
        });
        // prévia do destino: a linha entre os comandos onde o arrastado vai cair
        if let Some(c) = egui::DragAndDrop::payload::<Carga>(ui.ctx()) {
            let zona = area.response.rect.expand(2.);
            if let Some(p) = sobre(ui, zona) {
                let i = linhas.iter().position(|r| p.y < r.center().y).unwrap_or(linhas.len());
                let y = linhas.get(i).map_or_else(|| linhas.last().map_or(zona.top() + 4., |r| r.bottom() + 1.), |r| r.top() - 0.5);
                let cor = crate::theme::accent(ui.visuals());
                ui.painter().rect_stroke(zona, ui.visuals().widgets.inactive.corner_radius, Stroke::new(1., cor.gamma_multiply(0.6)), egui::StrokeKind::Inside);
                ui.painter().line_segment([pos2(zona.left() + 4., y), pos2(zona.right() - 4., y)], Stroke::new(2.5, cor));
                ui.painter().circle_filled(pos2(zona.left() + 5., y), 3.5, cor);
                if ui.input(|x| x.pointer.any_released()) {
                    self.settings.mover_comando(&c.chave, c.de.as_ref(), b, Some(i));
                    egui::DragAndDrop::clear_payload(ui.ctx());
                }
            }
        }
        match fazer {
            Some((k, Feito::Andar(d))) => self.settings.andar_comando(&k, b, d),
            Some((k, Feito::Mover(para))) => self.settings.mover_comando(&k, Some(b), &para, None),
            Some((k, Feito::Ocultar(o))) => self.settings.ocultar_comando(&k, o),
            Some((k, Feito::Tirar)) => {
                if let ChaveBarra::Minha(n) = b {
                    self.settings.tirar_da_caixa_propria(n, &k);
                }
            }
            None => {}
        }
    }

    /// Solta o comando arrastado no fim do grupo cujo nome está sob o ponteiro.
    pub(super) fn soltar_no_grupo(&mut self, ui: &mut egui::Ui, r: Rect, b: &ChaveBarra) {
        let Some(c) = egui::DragAndDrop::payload::<Carga>(ui.ctx()) else { return };
        if sobre(ui, r).is_some() {
            ui.painter().rect_stroke(r, ui.visuals().widgets.inactive.corner_radius, Stroke::new(2., crate::theme::accent(ui.visuals())), egui::StrokeKind::Inside);
            if ui.input(|x| x.pointer.any_released()) {
                self.settings.mover_comando(&c.chave, c.de.as_ref(), b, None);
                egui::DragAndDrop::clear_payload(ui.ctx());
            }
        }
    }

    pub(super) fn janela_personalizar(&mut self, ctx: &egui::Context) {
        if let Some(b) = ctx.data_mut(|d| {
            let pedido = d.get_temp::<ChaveBarra>(personaliza_menu::id_pedido());
            d.remove::<ChaveBarra>(personaliza_menu::id_pedido());
            pedido
        }) {
            self.abrir_personalizar(None);
            self.personaliza.grupo = Some(b);
        }
        if !self.customize_open {
            return;
        }
        let aba = self.personaliza.aba.clone().filter(|a| self.settings.abas_todas().contains(a)).unwrap_or_else(|| self.settings.aba_ativa());
        self.personaliza.aba = Some(aba.clone());
        let grupos = self.settings.grupos_em_uso(self.personaliza.sketch, &aba);
        let grupo = self.personaliza.grupo.clone().filter(|g| grupos.contains(g)).or_else(|| grupos.first().cloned());
        self.personaliza.grupo = grupo.clone();
        let mut open = true;
        let tela = ctx.content_rect();
        let largura = (tela.width() - 200.).clamp(760., 1060.);
        let altura = (tela.height() - 190.).clamp(320., 540.);
        egui::Window::new(tr("Personalizar")).id(egui::Id::unique("janela_personalizar")).open(&mut open).collapsible(false).resizable(false).default_pos(pos2((tela.center().x - largura / 2. - 8.).max(tela.left() + 8.), self.area_util.top().max(tela.top() + 40.) + 4.)).show(ctx, |ui| {
            ui.set_width(largura);
            self.cabecalho_personalizar(ui, &aba);
            ui.separator();
            // 250 / 390 / 400 na largura cheia; arrastando as divisórias, o meio fica com a sobra
            let id_colunas = egui::Id::unique("pers_colunas");
            let (mut e, mut d): (f32, f32) = ui.data(|x| x.get_temp(id_colunas)).unwrap_or((250., (largura * 0.38).min(400.)));
            e = e.clamp(200., (largura - 560.).max(200.));
            d = d.clamp(250., (largura - e - 276.).max(250.));
            let m = largura - e - d - 24.;
            ui.horizontal_top(|ui| {
                // sem isto as colunas tomam a altura da tela: a janela estoura e anda sozinha
                ui.set_max_height(altura);
                ui.spacing_mut().item_spacing.x = 0.;
                cartao(ui, e, altura, |ui| {
                    egui::ScrollArea::vertical().id_salt("pers_esq").auto_shrink([false, false]).show(ui, |ui| self.coluna_das_abas(ui, &aba, &grupos));
                });
                e += divisoria(ui, altura, "pers_div_e");
                cartao(ui, m, altura, |ui| {
                    egui::ScrollArea::vertical().id_salt("pers_meio").auto_shrink([false, false]).show(ui, |ui| self.coluna_do_grupo(ui, &aba, grupo.as_ref()));
                });
                d -= divisoria(ui, altura, "pers_div_d");
                cartao(ui, d, altura, |ui| self.coluna_da_busca(ui, grupo.as_ref()));
            });
            ui.data_mut(|x| x.insert_temp(id_colunas, (e, d)));
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(tr("Abas do topo:"));
                ui_a::segmentado(ui, &mut self.settings.custom.abas.modo, &[(ModoAba::Icone, tr("Só ícone")), (ModoAba::IconeNome, tr("Ícone com nome")), (ModoAba::Nome, tr("Só nome"))], 360.);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(tr("As mudanças são salvas na hora. A barra atrás mostra como fica.")).small().weak());
                });
            });
        });
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !ctx.egui_wants_keyboard_input() && !egui::Popup::is_any_open(ctx);
        if !open || esc {
            self.customize_open = false;
            self.personaliza.confirmar_tudo = false;
            self.settings.save();
        }
    }

    fn cabecalho_personalizar(&mut self, ui: &mut egui::Ui, aba: &IdAba) {
        ui.horizontal(|ui| {
            ui.label(tr("Perfil"));
            let atual = self.settings.perfil_em_uso();
            let mut escolhido = atual.clone();
            egui::ComboBox::from_id_salt("pers_perfil").selected_text(&atual).width(130.).show_ui(ui, |ui| {
                for n in self.settings.nomes_de_perfis() {
                    ui.selectable_value(&mut escolhido, n.clone(), n);
                }
            });
            if escolhido != atual && self.settings.trocar_perfil(&escolhido) {
                self.apos_trocar_perfil(ui.ctx());
            }
            ui.menu_button(tr("Perfis ▾"), |ui| self.menu_de_perfis(ui));
            ui.separator();
            if ui.add_enabled_ui(self.personaliza.hist.pode_desfazer(), |ui| ui_a::botao(ui, tr("↩ Desfazer"), false)).inner.on_hover_text("Ctrl+Z").clicked() {
                self.desfazer_personalizacao(ui.ctx(), false);
            }
            if ui.add_enabled_ui(self.personaliza.hist.pode_refazer(), |ui| ui_a::botao(ui, tr("↪ Refazer"), false)).inner.on_hover_text("Ctrl+Shift+Z").clicked() {
                self.desfazer_personalizacao(ui.ctx(), true);
            }
            ui.separator();
            ui.toggle_value(&mut self.personaliza.na_barra, tr("Arrastar na própria barra")).on_hover_text(tr("Os grupos aparecem na lateral com nome: arraste comandos entre eles e renomeie ali mesmo."));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button(tr("Restaurar ▾"), |ui| {
                    if ui.button(tr("Só esta aba")).clicked() {
                        self.settings.restaurar_aba(aba);
                        crate::barras_layout::esquecer_tamanhos(ui.ctx());
                        ui.close();
                    }
                    if let Some(g) = self.personaliza.grupo.clone() {
                        if ui.button(format!("{}: {}", tr("Só este grupo"), self.settings.nome_da_chave(&g))).clicked() {
                            self.settings.restaurar_grupo(&g);
                            ui.close();
                        }
                    }
                    if ui.button(tr("Tudo…")).clicked() {
                        self.personaliza.confirmar_tudo = true;
                        ui.close();
                    }
                });
            });
        });
        if self.personaliza.confirmar_tudo {
            ui.horizontal(|ui| {
                let cor = ui.visuals().warn_fg_color;
                ui.label(RichText::new(tr("Voltar abas, grupos, comandos e barras ao padrão? Suas abas e caixas continuam.")).color(cor));
                if ui_a::botao(ui, tr("Restaurar tudo"), true).clicked() {
                    self.settings.restaurar_personalizacao();
                    crate::barras_layout::esquecer_tamanhos(ui.ctx());
                    self.personaliza.confirmar_tudo = false;
                }
                if ui_a::botao(ui, tr("Cancelar"), false).clicked() {
                    self.personaliza.confirmar_tudo = false;
                }
            });
        }
        if !self.personaliza.aviso.is_empty() {
            ui.label(RichText::new(&self.personaliza.aviso).small().weak());
        }
    }

    fn apos_trocar_perfil(&mut self, ctx: &egui::Context) {
        self.personaliza.hist.esquecer();
        self.personaliza.grupo = None;
        self.personaliza.aba = None;
        crate::barras_layout::esquecer_tamanhos(ctx);
        self.settings.save();
    }

    fn menu_de_perfis(&mut self, ui: &mut egui::Ui) {
        if ui.button(tr("Novo (disposição padrão)")).clicked() {
            self.settings.criar_perfil(tr("Novo perfil"), Retrato::default());
            self.apos_trocar_perfil(ui.ctx());
            ui.close();
        }
        if ui.button(tr("Duplicar o atual")).clicked() {
            let (nome, r) = (format!("{} {}", self.settings.perfil_em_uso(), tr("cópia")), self.settings.retrato());
            self.settings.criar_perfil(&nome, r);
            self.apos_trocar_perfil(ui.ctx());
            ui.close();
        }
        ui.horizontal(|ui| {
            ui.label(tr("Nome"));
            if let Some(n) = campo_nome(ui, egui::Id::unique("pers_nome_perfil"), &self.settings.perfil_em_uso(), 150.) {
                self.settings.renomear_perfil(&n);
            }
        });
        if ui.add_enabled(!self.settings.perfis.is_empty(), egui::Button::new(tr("Apagar o atual"))).clicked() {
            self.settings.apagar_perfil();
            self.apos_trocar_perfil(ui.ctx());
            ui.close();
        }
        ui.separator();
        if ui.button(tr("Exportar perfil…")).clicked() {
            let arquivo = format!("{}.json", self.settings.perfil_em_uso());
            if let Some(p) = crate::dialogo_dono::novo().set_file_name(&arquivo).add_filter("Perfil Fenkra", &["json"]).save_file() {
                self.personaliza.aviso = match std::fs::write(&p, self.settings.exportar_perfil_atual()) {
                    Ok(()) => format!("{} {}", tr("Perfil gravado em"), p.display()),
                    Err(e) => format!("{}: {e}", tr("Não consegui gravar o perfil")),
                };
            }
            ui.close();
        }
        if ui.button(tr("Importar perfil…")).clicked() {
            if let Some(p) = crate::dialogo_dono::novo().add_filter("Perfil Fenkra", &["json"]).pick_file() {
                let nome = p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| tr("Novo perfil").to_string());
                match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| self.settings.importar_como_perfil(&nome, &t)) {
                    Ok(_) => {
                        self.apos_trocar_perfil(ui.ctx());
                        self.personaliza.aviso = format!("{} {nome}", tr("Perfil importado:"));
                    }
                    Err(e) => self.personaliza.aviso = e,
                }
            }
            ui.close();
        }
    }

    fn coluna_das_abas(&mut self, ui: &mut egui::Ui, aba: &IdAba, grupos: &[ChaveBarra]) {
        ui.spacing_mut().item_spacing.y = 1.;
        titulo(ui, "ABAS");
        let visiveis = self.settings.abas_visiveis();
        let mut linhas: Vec<(IdAba, Rect)> = vec![];
        for id in self.settings.abas_todas() {
            let (icone, nome) = icone_e_nome(&self.settings, &id);
            let mut visivel = visiveis.contains(&id);
            let marcada = !self.personaliza.sketch && id == *aba;
            let mut mudou = false;
            let r = linha(ui, egui::Id::unique(("pers_aba", &nome, matches!(id, IdAba::Minha(_)))), marcada, 30., |ui| {
                mudou = ui.add_enabled(!visivel || visiveis.len() > 1, egui::Checkbox::without_text(&mut visivel)).on_hover_text(tr("Aparece na barra do topo")).changed();
                ui.add(egui::Image::new(crate::icons::get(&icone)).fit_to_exact_size(vec2(18., 18.)));
                ui.add(egui::Label::new(&nome).truncate());
            });
            if mudou {
                if visivel {
                    self.settings.mostrar_aba(&id);
                } else {
                    self.settings.ocultar_aba(&id);
                }
            }
            linhas.push((id.clone(), r.rect));
            if r.clicked() {
                // escolher a aba também a mostra na barra de verdade: é a prévia
                self.settings.ativar_aba(&id);
                self.personaliza.aba = Some(id.clone());
                self.personaliza.sketch = false;
                self.personaliza.grupo = None;
            }
            if r.drag_started() {
                egui::DragAndDrop::set_payload(ui.ctx(), id.clone());
            }
        }
        if let Some(arrastada) = egui::DragAndDrop::payload::<IdAba>(ui.ctx()) {
            let zona = linhas.iter().fold(Rect::NOTHING, |a, (_, r)| a.union(*r)).expand(2.);
            if let Some(p) = sobre(ui, zona) {
                let i = linhas.iter().position(|(_, r)| p.y < r.center().y).unwrap_or(linhas.len());
                let y = linhas.get(i).map_or(zona.bottom() - 2., |x| x.1.top() - 0.5);
                ui.painter().line_segment([pos2(zona.left(), y), pos2(zona.right(), y)], Stroke::new(2.5, crate::theme::accent(ui.visuals())));
                if ui.input(|x| x.pointer.any_released()) {
                    self.settings.mover_aba(&arrastada, linhas.get(i).map(|x| &x.0));
                    egui::DragAndDrop::clear_payload(ui.ctx());
                }
            }
        }
        if ui_a::botao(ui, tr("+ Nova aba"), false).clicked() {
            self.nova_aba();
        }
        titulo(ui, "GRUPOS");
        ui.horizontal(|ui| {
            let mut s = self.personaliza.sketch;
            if ui_a::segmentado(ui, &mut s, &[(false, tr("Da aba")), (true, tr("Do esboço"))], ui.available_width()) {
                self.personaliza.sketch = s;
                self.personaliza.grupo = None;
            }
        });
        for g in grupos {
            let nome = self.settings.nome_da_chave(g);
            let nome = if matches!(g, ChaveBarra::Grupo(_)) { ui_a::esboco(&nome).into_owned() } else { nome };
            let caixa = matches!(g, ChaveBarra::Minha(_));
            let marcada = self.personaliza.grupo.as_ref() == Some(g);
            let r = linha(ui, egui::Id::unique(("pers_grupo", format!("{g:?}"))), marcada, 28., |ui| {
                if caixa {
                    let cor = crate::theme::accent(ui.visuals());
                    ui.label(RichText::new("★").small().color(cor));
                }
                ui.add(egui::Label::new(&nome).truncate());
            });
            if r.clicked() {
                self.personaliza.grupo = Some(g.clone());
            }
            self.soltar_no_grupo(ui, r.rect, g);
        }
        if ui_a::botao(ui, tr("+ Novo grupo"), true).clicked() {
            let sketch = self.personaliza.sketch;
            let n = self.settings.criar_caixa(tr("Meu grupo"), sketch);
            if let (false, IdAba::Minha(a)) = (sketch, aba) {
                if let Some(m) = self.settings.custom.abas.minhas.iter_mut().find(|m| m.nome == *a) {
                    m.grupos.push(ChaveBarra::Minha(n.clone()));
                }
            }
            self.personaliza.grupo = Some(ChaveBarra::Minha(n));
        }
    }

    fn propriedades_da_aba(&mut self, ui: &mut egui::Ui, nome: &str) {
        let Some(m) = self.settings.minha_aba(nome).cloned() else { return };
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(tr("Nome da aba"));
                if let Some(n) = campo_nome(ui, egui::Id::unique(("pers_nome_aba", nome)), nome, 180.) {
                    if self.settings.renomear_aba(nome, &n) {
                        self.personaliza.aba = Some(IdAba::Minha(n.trim().to_string()));
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4., 4.);
                ui.spacing_mut().button_padding = vec2(6., 6.);
                for i in ICONES_DE_ABA {
                    let img = egui::Image::new(crate::icons::get(i)).fit_to_exact_size(vec2(18., 18.));
                    if ui.add(egui::Button::image(img).selected(m.icone == i)).clicked() {
                        if let Some(x) = self.settings.custom.abas.minhas.iter_mut().find(|x| x.nome == nome) {
                            x.icone = i.into();
                        }
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.menu_button(tr("Grupos da aba ▾"), |ui| {
                    egui::ScrollArea::vertical().max_height(380.).show(ui, |ui| {
                        let todos: Vec<ChaveBarra> = crate::settings::Group::ALL.iter().filter(|g| !g.de_navegacao() && !g.sketch_only()).map(|g| ChaveBarra::Grupo(*g)).chain(self.settings.custom.groups.iter().filter(|c| !c.sketch).map(|c| ChaveBarra::Minha(c.name.clone()))).collect();
                        for k in todos {
                            let mut tem = m.grupos.contains(&k);
                            if ui.checkbox(&mut tem, self.settings.nome_da_chave(&k)).changed() {
                                if let Some(x) = self.settings.custom.abas.minhas.iter_mut().find(|x| x.nome == nome) {
                                    x.grupos.retain(|g| *g != k);
                                    if tem {
                                        x.grupos.push(k);
                                    }
                                }
                            }
                        }
                    });
                });
                let mut base = m.base;
                let rotulo = BANCADAS.iter().find(|b| b.0 == base).map_or("", |b| b.2);
                egui::ComboBox::from_id_salt("pers_base").selected_text(format!("{} {}", tr("Funciona como:"), tr(rotulo))).show_ui(ui, |ui| {
                    for (b, _, n) in BANCADAS {
                        ui.selectable_value(&mut base, b, tr(n));
                    }
                });
                if base != m.base {
                    if let Some(x) = self.settings.custom.abas.minhas.iter_mut().find(|x| x.nome == nome) {
                        x.base = base;
                    }
                    self.settings.ativar_aba(&IdAba::Minha(nome.into()));
                }
                if ui_a::botao(ui, tr("Apagar aba"), false).clicked() {
                    self.settings.apagar_aba(nome);
                    self.personaliza.aba = None;
                }
            });
        });
    }

    fn coluna_do_grupo(&mut self, ui: &mut egui::Ui, aba: &IdAba, grupo: Option<&ChaveBarra>) {
        if let (false, IdAba::Minha(n)) = (self.personaliza.sketch, aba) {
            self.propriedades_da_aba(ui, n);
        }
        let Some(g) = grupo else {
            ui.label(RichText::new(tr("Esta aba ainda não tem grupos. Crie um com + Novo grupo.")).weak());
            return;
        };
        ui.horizontal(|ui| {
            let atual = self.settings.nome_da_chave(g);
            let atual = if matches!(g, ChaveBarra::Grupo(_)) { ui_a::esboco(&atual).into_owned() } else { atual };
            if let Some(n) = campo_nome(ui, egui::Id::unique(("pers_nome_grupo", format!("{g:?}"))), &atual, 210.) {
                match g {
                    ChaveBarra::Grupo(x) => self.settings.renomear_grupo(*x, &n),
                    ChaveBarra::Minha(x) => {
                        if self.settings.renomear_caixa(x, &n) {
                            self.personaliza.grupo = Some(ChaveBarra::Minha(n.trim().to_string()));
                        }
                    }
                }
            }
            if let ChaveBarra::Minha(x) = g {
                if ui_a::botao(ui, tr("Apagar grupo"), false).clicked() {
                    self.settings.apagar_caixa(x);
                }
            } else if ui_a::botao(ui, tr("Restaurar grupo"), false).clicked() {
                self.settings.restaurar_grupo(g);
            }
        });
        ui.label(RichText::new(tr("Arraste para mudar a ordem ou levar a outro grupo. Teclado: Tab, Alt+↑/↓ move, Delete esconde.")).weak().small());
        ui.add_space(3.);
        self.lista_do_grupo(ui, g);
    }

    fn coluna_da_busca(&mut self, ui: &mut egui::Ui, grupo: Option<&ChaveBarra>) {
        titulo(ui, "TODOS OS COMANDOS");
        let largura = ui.available_width();
        let r = ui_a::busca(ui, egui::Id::unique("pers_busca_campo"), &mut self.personaliza.busca, tr("Buscar comando"), largura);
        let busca = sem_acento(&self.personaliza.busca);
        let todos = all_entries();
        let achados: Vec<&Entry> = todos.iter().filter(|e| busca.is_empty() || sem_acento(tr(entry_title(e).1)).contains(&busca)).collect();
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !busca.is_empty() {
            if let (Some(g), Some(e)) = (grupo, achados.first()) {
                self.settings.mover_comando(&entry_key(e), None, g, None);
            }
        }
        if let Some(g) = grupo {
            ui.label(RichText::new(format!("{} {}", tr("Arraste ou use + para pôr em:"), self.settings.nome_da_chave(g))).weak().small());
        }
        let no_grupo = grupo.map(|g| personaliza::chaves(&self.settings, g)).unwrap_or_default();
        egui::ScrollArea::vertical().id_salt("pers_dir").auto_shrink([false, false]).show_rows(ui, 30., achados.len(), |ui, faixa| {
            ui.spacing_mut().item_spacing.y = 0.;
            for e in &achados[faixa] {
                let k = entry_key(e);
                let (icone, frase) = entry_title(e);
                let ja = no_grupo.contains(&k);
                let mut por = false;
                let resp = linha(ui, egui::Id::unique(("pers_busca", k.as_str())), false, 30., |ui| {
                    ui.add(egui::Image::new(crate::icons::get(icone)).fit_to_exact_size(vec2(18., 18.)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        por = ui.add_enabled(grupo.is_some() && !ja, egui::Button::new(RichText::new("+").size(15.)).min_size(vec2(26., 24.))).clicked();
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let t = RichText::new(&*ui_a::esboco(tr(frase)));
                            ui.add(egui::Label::new(if ja { t.weak() } else { t }).truncate());
                        });
                    });
                });
                if let (true, Some(g)) = (por, grupo) {
                    self.settings.mover_comando(&k, None, g, None);
                }
                if resp.drag_started() {
                    egui::DragAndDrop::set_payload(ui.ctx(), Carga { chave: k.clone(), de: None });
                }
            }
        });
    }
}
