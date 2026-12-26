// SPDX-License-Identifier: LGPL-2.1-or-later
//! Abas do topo (B597). Caixas do mesmo tamanho e na mesma linha de base: acender, marcar a ativa ou
//! mostrar o nome não move nada. Só com ícone (padrão), o nome da aba ativa vai para uma etiqueta de
//! largura fixa no fim da fileira. A aba ativa é marcada por forma, não só por cor: placa chanfrada a
//! 45° e uma linha de chamada, como no desenho técnico, que desliza até a etiqueta.
//!
//! Arrastar uma aba muda a ordem (a marca mostra onde cai); arrastar para fora da fileira esconde.
//! Botão direito: esconder, mostrar, modo de exibição e nova aba. Alt+1 a Alt+9 escolhem a aba.

use super::*;
use crate::i18n::tr;
use crate::settings::Bench;
use crate::personaliza::{IdAba, ModoAba};
use egui::{pos2, vec2, Color32, Pos2, Rect, Stroke};

/// Chanfro da placa da aba ativa.
const CHANFRO: f32 = 5.;
/// Espaço entre abas.
const VAO: f32 = 3.;
/// Folga reservada ao lado direito do topo (estado do documento e Propriedades).
const RESERVA_DIREITA: f32 = 230.;
const BOTAO_MAIS: f32 = 30.;

/// Transição curta; zero com as animações desligadas.
pub(super) fn duracao(ctx: &egui::Context) -> f32 {
    if ctx.global_style().animation_time > 0. { 0.16 } else { 0. }
}

/// Para que serve cada aba de bancada.
pub fn para_que_serve(b: Bench) -> &'static str {
    match b {
        Bench::Solidos => "Peças maciças: sketch, extrusão, furos, arredondados e booleanas.",
        Bench::Superficies => "Formas de superfície: curvas, preenchimentos, costura e continuidade.",
        Bench::Montagem => "Juntar peças: restrições, juntas, lista de materiais.",
        Bench::Chapa => "Peças de chapa dobrada: paredes, dobras, cortes e planificação.",
        Bench::Estrutural => "Quadros de perfis: membros, ligações, solda e lista de corte.",
        Bench::FormaLivre => "Formas orgânicas puxando vértices, arestas e faces.",
        Bench::Simulacao => "Tensão, deformação e segurança da peça sob carga.",
        Bench::Cam => "Usinagem: operações, simulação do corte e G-code.",
        Bench::Compositos => "Peças de fibra: camadas sobre um molde, corte, massa e livro de camadas.",
        Bench::Ergonomia => "Pessoa no projeto: alcance, conforto, notas de postura e relatório.",
        Bench::Desenho => "Folhas 2D: vistas, cotas, anotações e tabelas.",
    }
}

fn chanfrado(r: Rect, c: f32) -> Vec<Pos2> {
    vec![pos2(r.left() + c, r.top()), pos2(r.right(), r.top()), pos2(r.right(), r.bottom() - c), pos2(r.right() - c, r.bottom()), pos2(r.left(), r.bottom()), pos2(r.left(), r.top() + c)]
}

/// Ícone e nome (traduzido nas bancadas; o da pessoa como ela escreveu).
pub(super) fn icone_e_nome(s: &Settings, id: &IdAba) -> (String, String) {
    match id {
        IdAba::Bancada(b) => BANCADAS.iter().find(|x| x.0 == *b).map(|x| (x.1.to_string(), tr(x.2).to_string())).unwrap_or_default(),
        IdAba::Minha(n) => (s.minha_aba(n).map(|m| m.icone.clone()).unwrap_or_default(), n.clone()),
    }
}

fn id_arrastada() -> egui::Id {
    egui::Id::unique("aba_arrastada")
}

impl App {
    pub(super) fn abas_de_bancada(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let t = duracao(&ctx);
        let modo = self.settings.custom.abas.modo;
        let ativa = self.settings.aba_ativa();
        let mut visiveis = self.settings.abas_visiveis();
        // documento de uma bancada escondida continua mostrando onde a pessoa está
        if !visiveis.contains(&ativa) {
            visiveis.push(ativa.clone());
        }
        // o ícone segue o tamanho das Configurações, dentro do que cabe na barra
        let lado = (self.settings.icon_size * 0.6).clamp(16., 22.).round();
        let fonte = crate::theme::fonte_de_titulo(ui, 12.);
        let largura_texto = |ui: &egui::Ui, s: &str| ui.painter().layout_no_wrap(s.to_string(), fonte.clone(), Color32::WHITE).size().x.ceil();
        let maior = self.settings.abas_todas().iter().map(|id| largura_texto(ui, &icone_e_nome(&self.settings, id).1)).fold(0., f32::max);
        let caixa = match modo {
            ModoAba::Icone => lado + 12.,
            ModoAba::IconeNome => lado + maior + 18.,
            ModoAba::Nome => maior + 16.,
        };
        let etiqueta = if modo == ModoAba::Icone { maior + 24. } else { 0. };
        let altura = lado + 4.;
        let alto = altura + 5.;

        // o que não cabe vai para o botão "mais"; a aba ativa fica sempre à vista
        let disponivel = ui.available_width() - RESERVA_DIREITA - etiqueta;
        let cabem = |w: f32| ((w + VAO) / (caixa + VAO)).floor().max(1.) as usize;
        let mut resto: Vec<IdAba> = vec![];
        if visiveis.len() > cabem(disponivel) {
            let n = cabem(disponivel - BOTAO_MAIS);
            resto = visiveis.split_off(n.min(visiveis.len()));
            if let Some(i) = resto.iter().position(|x| *x == ativa) {
                let ultima = visiveis.pop().expect("cabe pelo menos uma");
                visiveis.push(resto.remove(i));
                resto.insert(0, ultima);
            }
        }

        ui.spacing_mut().item_spacing.x = VAO;
        let mut caixas: Vec<(IdAba, Rect)> = vec![];
        let mut escolher = None;
        let mut soltou = false;
        let destaque = crate::theme::accent(ui.visuals());
        for (k, id) in visiveis.iter().enumerate() {
            let (icone, nome) = icone_e_nome(&self.settings, id);
            let (area, resp) = ui.allocate_exact_size(vec2(caixa, alto), egui::Sense::click_and_drag());
            let resp = crate::teclado::anel(ui, resp);
            let r = Rect::from_min_size(area.min, vec2(caixa, altura));
            caixas.push((id.clone(), r));
            let e_ativa = *id == ativa;
            let acesa = ctx.animate_bool_with_time(resp.id.with("luz"), resp.hovered() || resp.has_focus(), t);
            let apagada = self.settings.custom.abas.ocultas.contains(id);
            if ui.is_rect_visible(area) {
                let v = ui.visuals();
                let p = ui.painter();
                if e_ativa {
                    // estilo: selecao (véu do destaque com contorno cheio)
                    p.add(egui::Shape::convex_polygon(chanfrado(r, CHANFRO), destaque.gamma_multiply(0.18), Stroke::new(1.4, destaque)));
                } else if acesa > 0. {
                    // estilo: passar_mouse
                    p.add(egui::Shape::convex_polygon(chanfrado(r, CHANFRO), destaque.gamma_multiply(0.07 * acesa), Stroke::new(1., destaque.gamma_multiply(0.6 * acesa))));
                }
                let mut x = r.left() + if modo == ModoAba::Icone { 6. } else { 8. };
                let tom = if apagada { Color32::from_white_alpha(120) } else { Color32::WHITE };
                if modo != ModoAba::Nome {
                    egui::Image::new(crate::icons::get(&icone)).tint(tom).paint_at(ui, Rect::from_min_size(pos2(x, r.center().y - lado / 2.), vec2(lado, lado)));
                    x += lado + 4.;
                }
                if modo != ModoAba::Icone {
                    let cor = if e_ativa || resp.hovered() { v.strong_text_color() } else { v.text_color() };
                    ui.painter().text(pos2(x, r.center().y), egui::Align2::LEFT_CENTER, &nome, fonte.clone(), cor);
                }
            }
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, e_ativa, &nome));
            if resp.clicked() {
                escolher = Some(id.clone());
            }
            if resp.drag_started() {
                ctx.data_mut(|d| d.insert_temp(id_arrastada(), id.clone()));
            }
            soltou |= resp.drag_stopped();
            self.menu_da_aba(&resp, id);
            let atalho = (k < 9).then(|| format!("Alt+{}", k + 1));
            let serve = match id {
                IdAba::Bancada(b) => tr(para_que_serve(*b)).to_string(),
                IdAba::Minha(n) => format!("{} {}", tr("Aba sua. Grupos nela:"), self.settings.minha_aba(n).map_or(0, |m| m.grupos.len())),
            };
            let dica = |ui: &mut egui::Ui| {
                ui.set_max_width(280.);
                ui.label(RichText::new(&nome).strong());
                ui.label(&serve);
                if let Some(a) = &atalho {
                    ui.label(RichText::new(format!("{}: {a}", tr("Atalho"))).small().weak());
                }
                ui.label(RichText::new(tr("Arraste para mudar a ordem; para fora da fileira, esconde. Botão direito: mais opções.")).small().weak());
            };
            if ctx.data(|d| d.get_temp::<IdAba>(id_arrastada())).is_none() {
                if resp.has_focus() && !resp.hovered() {
                    egui::Tooltip::always_open(ctx.clone(), resp.layer_id, resp.id.with("foco"), resp.rect).show(dica);
                } else {
                    resp.on_hover_ui(dica);
                }
            }
        }
        if !resto.is_empty() {
            let r = ui.menu_button(RichText::new("»").strong(), |ui| {
                ui.label(RichText::new(tr("Mais abas")).weak().small());
                for id in &resto {
                    let (icone, nome) = icone_e_nome(&self.settings, id);
                    let img = egui::Image::new(crate::icons::get(&icone)).fit_to_exact_size(vec2(lado, lado));
                    if ui.add(egui::Button::image_and_text(img, nome)).clicked() {
                        escolher = Some(id.clone());
                        ui.close();
                    }
                }
            });
            r.response.on_hover_text(tr("Mais abas"));
        }

        #[cfg(test)]
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("abas_caixas"), caixas.clone()));

        // etiqueta da aba ativa, de largura fixa, e a linha de chamada até ela
        if let Some(r_ativa) = caixas.iter().find(|(id, _)| *id == ativa).map(|x| x.1) {
            let (_, nome) = icone_e_nome(&self.settings, &ativa);
            let v = ui.visuals().clone();
            let x = ctx.animate_value_with_time(egui::Id::unique("sinal_da_aba_x"), r_ativa.center().x, t);
            let y = r_ativa.bottom() + 3.;
            let traco = Stroke::new(1.6, destaque);
            // desenvolvimento: FENKRA_DEMO_SINAL=cota desenha a variação A (linha de cota e legenda)
            let cota = std::env::var("FENKRA_DEMO_SINAL").is_ok_and(|v| v == "cota");
            if etiqueta > 0. && cota {
                ui.add_space(4.);
                let (e, _) = ui.allocate_exact_size(vec2(etiqueta, alto), egui::Sense::hover());
                let p = ui.painter();
                let legenda = Rect::from_min_max(pos2(e.left(), r_ativa.top()), pos2(e.right(), r_ativa.bottom()));
                p.add(egui::Shape::closed_line(chanfrado(legenda, CHANFRO), Stroke::new(1., v.text_color().gamma_multiply(0.5))));
                p.text(legenda.center(), egui::Align2::CENTER_CENTER, &nome, fonte.clone(), v.strong_text_color());
                let m = caixa / 2. - 1.;
                p.line_segment([pos2(x - m, y), pos2(x + m, y)], traco);
                for s in [-1., 1.] {
                    p.line_segment([pos2(x + s * m, y - 4.), pos2(x + s * m, y + 2.)], Stroke::new(1., destaque));
                    p.line_segment([pos2(x + s * m - 3., y + 3.), pos2(x + s * m + 3., y - 3.)], traco);
                }
            } else if etiqueta > 0. {
                ui.add_space(4.);
                let (e, _) = ui.allocate_exact_size(vec2(etiqueta, alto), egui::Sense::hover());
                let texto = pos2(e.left() + 10., r_ativa.center().y);
                let p = ui.painter();
                // chamada: ponta na aba, prateleira até a etiqueta, chanfro de 45° subindo até o nome
                p.add(egui::Shape::convex_polygon(vec![pos2(x, y - 3.5), pos2(x + 3.5, y + 0.5), pos2(x - 3.5, y + 0.5)], destaque, Stroke::NONE));
                p.line_segment([pos2(x, y), pos2(e.left(), y)], traco);
                p.line_segment([pos2(e.left(), y), pos2(e.left() + 5., y - 5.)], traco);
                let w = largura_texto(ui, &nome);
                ui.painter().line_segment([pos2(e.left() + 5., y - 5.), pos2(e.left() + 5., r_ativa.top() + 3.)], Stroke::new(1., destaque.gamma_multiply(0.6)));
                ui.painter().line_segment([pos2(e.left(), y), pos2(e.left() + 10. + w, y)], traco);
                let surge = ctx.animate_bool_with_time(egui::Id::unique(("nome_da_aba", &nome)), true, t);
                ui.painter().text(texto, egui::Align2::LEFT_CENTER, &nome, fonte.clone(), v.strong_text_color().gamma_multiply(surge));
            } else {
                let m = caixa / 2. - 3.;
                ui.painter().line_segment([pos2(x - m, y), pos2(x + m, y)], traco);
                for s in [-1., 1.] {
                    ui.painter().line_segment([pos2(x + s * m - 2.5, y + 2.5), pos2(x + s * m + 2.5, y - 2.5)], traco);
                }
            }
        }

        // arraste: a marca mostra onde a aba cai; longe da fileira, esconde
        if let Some(arrastada) = ctx.data(|d| d.get_temp::<IdAba>(id_arrastada())) {
            let p = ctx.input(|i| i.pointer.interact_pos().or(i.pointer.latest_pos()));
            if let Some(p) = p {
                let base = caixas.first().map_or(0., |c| c.1.bottom());
                let fora = p.y > base + 28.;
                let antes = caixas.iter().find(|(_, r)| p.x < r.center().x).map(|(id, _)| id.clone());
                let pintor = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("marca_da_aba")));
                let v = ctx.global_style().visuals.clone();
                let pode = self.settings.abas_visiveis().len() > 1;
                if fora {
                    let texto = tr(if pode { "Solte para esconder a aba" } else { "Pelo menos uma aba fica visível" });
                    let g = pintor.layout_no_wrap(texto.to_string(), fonte.clone(), v.text_color());
                    let q = Rect::from_min_size(p + vec2(14., 10.), g.size() + vec2(14., 8.));
                    pintor.rect(q, v.widgets.inactive.corner_radius, v.window_fill, Stroke::new(1., destaque), egui::StrokeKind::Inside);
                    pintor.galley(q.min + vec2(7., 4.), g, v.text_color());
                } else if let Some((_, primeiro)) = caixas.first() {
                    let gx = caixas.iter().find(|(id, _)| Some(id) == antes.as_ref()).map_or_else(|| caixas.last().map_or(0., |c| c.1.right()) + VAO / 2., |c| c.1.left() - VAO / 2.);
                    let (cima, baixo) = (primeiro.top() - 1., primeiro.bottom() + 4.);
                    pintor.line_segment([pos2(gx, cima), pos2(gx, baixo)], Stroke::new(2.5, destaque));
                    for (y, s) in [(cima, -1.), (baixo, 1.)] {
                        pintor.add(egui::Shape::convex_polygon(vec![pos2(gx - 4., y + s * 4.), pos2(gx + 4., y + s * 4.), pos2(gx, y)], destaque, Stroke::NONE));
                    }
                }
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                if soltou || !ctx.input(|i| i.pointer.primary_down()) {
                    if fora {
                        self.settings.ocultar_aba(&arrastada);
                    } else {
                        self.settings.mover_aba(&arrastada, antes.as_ref());
                    }
                    ctx.data_mut(|d| d.remove::<IdAba>(id_arrastada()));
                }
                ctx.request_repaint();
            }
        }
        if let Some(id) = escolher {
            self.settings.ativar_aba(&id);
        }
    }

    fn menu_da_aba(&mut self, resp: &egui::Response, id: &IdAba) {
        resp.context_menu(|ui| {
            let (_, nome) = icone_e_nome(&self.settings, id);
            ui.label(RichText::new(nome).strong());
            let visiveis = self.settings.abas_visiveis();
            let i = visiveis.iter().position(|x| x == id);
            if ui.add_enabled(visiveis.len() > 1, egui::Button::new(tr("Esconder esta aba"))).clicked() {
                self.settings.ocultar_aba(id);
                ui.close();
            }
            if ui.add_enabled(i.is_some_and(|i| i > 0), egui::Button::new(tr("Mover para a esquerda"))).clicked() {
                self.settings.mover_aba(id, i.and_then(|i| visiveis.get(i - 1)));
                ui.close();
            }
            if ui.add_enabled(i.is_some_and(|i| i + 1 < visiveis.len()), egui::Button::new(tr("Mover para a direita"))).clicked() {
                self.settings.mover_aba(id, i.and_then(|i| visiveis.get(i + 2)));
                ui.close();
            }
            let ocultas: Vec<IdAba> = self.settings.abas_todas().into_iter().filter(|x| !visiveis.contains(x)).collect();
            ui.add_enabled_ui(!ocultas.is_empty(), |ui| {
                ui.menu_button(tr("Mostrar aba escondida"), |ui| {
                    for x in &ocultas {
                        if ui.button(icone_e_nome(&self.settings, x).1).clicked() {
                            self.settings.mostrar_aba(x);
                            ui.close();
                        }
                    }
                });
            });
            ui.separator();
            for (m, rotulo) in [(ModoAba::Icone, "Só ícone"), (ModoAba::IconeNome, "Ícone com nome"), (ModoAba::Nome, "Só nome")] {
                if ui.radio(self.settings.custom.abas.modo == m, tr(rotulo)).clicked() {
                    self.settings.custom.abas.modo = m;
                    ui.close();
                }
            }
            ui.separator();
            if ui.button(tr("Restaurar esta aba")).clicked() {
                self.settings.restaurar_aba(id);
                ui.close();
            }
            if ui.button(tr("Nova aba…")).clicked() {
                self.nova_aba();
                ui.close();
            }
            if ui.button(tr("⚙ Personalizar comandos…")).clicked() {
                self.abrir_personalizar(Some(id.clone()));
                ui.close();
            }
        });
    }

    /// Alt+1 a Alt+9 escolhem a aba pela posição na barra.
    pub(super) fn atalhos_das_abas(&mut self, ctx: &egui::Context) {
        use egui::Key as K;
        const TECLAS: [K; 9] = [K::Num1, K::Num2, K::Num3, K::Num4, K::Num5, K::Num6, K::Num7, K::Num8, K::Num9];
        let visiveis = self.settings.abas_visiveis();
        for (tecla, id) in TECLAS.into_iter().zip(&visiveis) {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::ALT, tecla)) {
                self.settings.ativar_aba(id);
            }
        }
    }
}
