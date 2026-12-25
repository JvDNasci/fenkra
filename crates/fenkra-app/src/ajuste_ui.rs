// SPDX-License-Identifier: LGPL-2.1-or-later
//! B626: componentes das janelas de ajuste (Configurações, Personalizar e Controle visual): grupo em
//! cartão, linha de ajuste, chave, segmentado, deslizante com valor, cor, atalho e botões.
//!
//! Nenhum valor de cor mora aqui: tudo sai do tema em uso ([`cores`]) e o canto também, então o tema
//! de canto reto continua reto. Os nomes e as ajudas chegam já traduzidos.

use crate::estilo::{contraste, mistura, Rgb};
use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, Rect, Response, Sense, Stroke, Ui, Vec2};

/// Largura reservada à coluna dos controles (todos alinhados à direita nela).
pub const COLUNA: f32 = 264.;
/// Abaixo desta largura o controle desce para baixo do nome.
const EMPILHAR: f32 = 430.;
/// Altura mínima de uma linha de ajuste.
pub const LINHA: f32 = 40.;
/// Altura dos controles.
pub const ALTURA: f32 = 30.;

/// Cores das janelas de ajuste, derivadas do tema em uso.
#[derive(Clone, Copy)]
pub struct Cores {
    /// fundo da janela, atrás dos cartões
    pub fundo: Color32,
    pub cartao: Color32,
    pub borda: Color32,
    /// preenchimento de controle parado
    pub controle: Color32,
    pub texto: Color32,
    /// texto de apoio, ainda com 4,5:1 sobre o cartão
    pub fraco: Color32,
    pub destaque: Color32,
    pub sobre_destaque: Color32,
    /// véu do item marcado
    pub veu: Color32,
    pub canto: u8,
    pub alto_contraste: bool,
}

fn rgb(c: Color32) -> Rgb {
    [c.r(), c.g(), c.b()]
}

fn cor(c: Rgb) -> Color32 {
    crate::theme::cor_de(c)
}

/// Branco ou preto, o que ler melhor sobre `fundo`.
fn legivel_sobre(fundo: Color32) -> Color32 {
    let (b, p) = ([255; 3], [0; 3]);
    cor(if contraste(b, rgb(fundo)) >= contraste(p, rgb(fundo)) { b } else { p })
}

pub fn cores_de(v: &egui::Visuals) -> Cores {
    let def = crate::theme::current().unwrap_or_else(crate::theme::default_def);
    let alto = crate::estilo::alto_contraste(&def);
    let (fundo, cartao) = if v.dark_mode { (v.extreme_bg_color, v.window_fill) } else { (v.panel_fill, v.extreme_bg_color) };
    let texto = v.text_color();
    let fraco = [0.32, 0.22, 0.12, 0.].into_iter().map(|k| mistura(rgb(texto), rgb(cartao), k)).find(|c| contraste(*c, rgb(cartao)) >= 4.5).map(cor).unwrap_or(texto);
    let destaque = crate::theme::accent(v);
    let borda = cor(mistura(rgb(cartao), rgb(texto), if alto { 0.75 } else { 0.16 }));
    Cores {
        fundo,
        cartao,
        borda,
        controle: cor(mistura(rgb(cartao), rgb(texto), 0.07)),
        texto,
        fraco: if alto { texto } else { fraco },
        destaque,
        sobre_destaque: legivel_sobre(destaque),
        veu: cor(mistura(rgb(cartao), rgb(destaque), 0.16)),
        canto: v.widgets.inactive.corner_radius.nw.min(8),
        alto_contraste: alto,
    }
}

pub fn cores(ui: &Ui) -> Cores {
    cores_de(ui.visuals())
}

impl Cores {
    pub fn raio(&self) -> CornerRadius {
        CornerRadius::same(self.canto)
    }
    /// Canto de cartão: um pouco mais aberto, reto no tema reto.
    pub fn raio_cartao(&self) -> CornerRadius {
        CornerRadius::same(if self.canto == 0 { 0 } else { self.canto + 2 })
    }
    pub fn traco(&self) -> Stroke {
        Stroke::new(if self.alto_contraste { 1.5 } else { 1. }, self.borda)
    }
}

/// Transição curta; zero com as animações desligadas.
fn duracao(ctx: &egui::Context) -> f32 {
    if ctx.global_style().animation_time > 0. { 0.12 } else { 0. }
}

fn foco(ui: &Ui, resp: &Response, rect: Rect) {
    crate::teclado::anel_de_foco(ui, resp, rect);
}

/// Cartão com título. `restaurar`: há o que restaurar no grupo; o botão só aparece então. Devolve se
/// foi clicado.
pub fn grupo(ui: &mut Ui, titulo: &str, restaurar: bool, rotulo_restaurar: &str, conteudo: impl FnOnce(&mut Ui)) -> bool {
    let c = cores(ui);
    let mut clicou = false;
    egui::Frame::new().fill(c.cartao).stroke(c.traco()).corner_radius(c.raio_cartao()).inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.;
        if !titulo.is_empty() {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.), Sense::hover());
            let fonte = crate::theme::fonte_de_titulo(ui, 14.5);
            ui.painter().text(pos2(r.left(), r.center().y - 2.), egui::Align2::LEFT_CENTER, esboco(titulo), fonte, c.texto);
            if restaurar {
                let g = ui.painter().layout_no_wrap(rotulo_restaurar.to_string(), egui::FontId::proportional(12.), c.texto);
                let area = Rect::from_min_max(pos2(r.right() - g.size().x - 16., r.top()), pos2(r.right(), r.top() + 24.));
                let resp = ui.interact(area, ui.scope_id().with(("restaurar", titulo)), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{rotulo_restaurar}: {titulo}")));
                if resp.hovered() {
                    ui.painter().rect_filled(area, c.raio(), c.veu);
                }
                foco(ui, &resp, area);
                ui.painter().galley(area.center() - g.size() / 2., g, c.texto);
                clicou = resp.clicked();
            }
            ui.add_space(2.);
        }
        conteudo(ui);
    });
    ui.add_space(14.);
    clicou
}

/// Na interface em português, estas janelas dizem "esboço", e não "sketch".
pub fn esboco(t: &str) -> std::borrow::Cow<'_, str> {
    if crate::i18n::english() || !(t.contains("ketch")) {
        return t.into();
    }
    t.replace("Sketches", "Esboços").replace("sketches", "esboços").replace("Sketch", "Esboço").replace("sketch", "esboço").into()
}

/// Balão com o nome só quando o desenho o cortou: repetir o que está à vista só atrapalha.
pub fn dica_se_cortado(r: Response, cortado: bool, texto: &str) -> Response {
    if cortado {
        r.on_hover_text(texto)
    } else {
        r
    }
}

/// Fio entre duas linhas do mesmo grupo.
pub fn fio(ui: &mut Ui) {
    let c = cores(ui);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1., c.borda.gamma_multiply(if c.alto_contraste { 1. } else { 0.6 })));
}

fn textos(ui: &Ui, nome: &str, ajuda: &str, largura: f32) -> (std::sync::Arc<egui::Galley>, Option<std::sync::Arc<egui::Galley>>) {
    let c = cores(ui);
    let (nome, ajuda) = (esboco(nome), esboco(ajuda));
    let (nome, ajuda) = (&*nome, &*ajuda);
    let corpo = egui::TextStyle::Body.resolve(ui.style());
    let n = ui.painter().layout(nome.to_string(), egui::FontId::new(corpo.size + 0.5, corpo.family.clone()), c.texto, largura);
    let a = (!ajuda.is_empty()).then(|| ui.painter().layout(ajuda.to_string(), egui::FontId::new((corpo.size - 1.).max(11.), corpo.family), c.fraco, largura));
    (n, a)
}

/// Linha de ajuste: nome à esquerda, explicação embaixo, controle alinhado à direita. Em coluna
/// estreita o controle desce.
pub fn linha(ui: &mut Ui, nome: &str, ajuda: &str, controle: impl FnOnce(&mut Ui)) -> Response {
    let total = ui.available_width();
    let empilha = total < EMPILHAR;
    let coluna = if empilha { total } else { COLUNA.min(total * 0.55) };
    let largura_texto = if empilha { total } else { total - coluna - 16. };
    let (n, a) = textos(ui, nome, ajuda, largura_texto);
    let alto_texto = n.size().y + a.as_ref().map_or(0., |a| a.size().y + 2.);
    // altura inteira: fração de ponto desalinha tudo o que vem depois
    let alto = if empilha { alto_texto + ALTURA + 22. } else { (alto_texto + 14.).max(LINHA) }.ceil();
    let (r, resp) = ui.allocate_exact_size(vec2(total, alto), Sense::hover());
    let c = cores(ui);
    let y = if empilha { r.top() + 8. } else { r.center().y - alto_texto / 2. };
    let alto_nome = n.size().y;
    ui.painter().galley(pos2(r.left(), y), n, c.texto);
    if let Some(a) = a {
        ui.painter().galley(pos2(r.left(), y + alto_nome + 2.), a, c.fraco);
    }
    let area = if empilha { Rect::from_min_size(pos2(r.left(), y + alto_texto + 6.), vec2(total, ALTURA)) } else { Rect::from_min_max(pos2(r.right() - coluna, r.top()), r.max) };
    let layout = if empilha { egui::Layout::left_to_right(egui::Align::Center) } else { egui::Layout::right_to_left(egui::Align::Center) };
    let mut filho = ui.new_child(egui::UiBuilder::new().id_salt(("ajuste", nome)).max_rect(area).layout(layout));
    filho.spacing_mut().item_spacing = vec2(6., 4.);
    filho.spacing_mut().interact_size.y = ALTURA - 4.;
    controle(&mut filho);
    resp
}

/// Ajuste que ocupa a largura toda: nome e explicação em cima, conteúdo embaixo.
pub fn bloco(ui: &mut Ui, nome: &str, ajuda: &str, conteudo: impl FnOnce(&mut Ui)) {
    ui.add_space(8.);
    if !nome.is_empty() {
        let (n, a) = textos(ui, nome, ajuda, ui.available_width());
        let alto = (n.size().y + a.as_ref().map_or(0., |a| a.size().y + 2.)).ceil();
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), alto), Sense::hover());
        let c = cores(ui);
        let alto_nome = n.size().y;
        ui.painter().galley(r.min, n, c.texto);
        if let Some(a) = a {
            ui.painter().galley(pos2(r.left(), r.top() + alto_nome + 2.), a, c.fraco);
        }
        ui.add_space(8.);
    }
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(8., 6.);
        conteudo(ui);
    });
    ui.add_space(10.);
}

/// Texto de apoio solto, na cor fraca legível.
pub fn nota(ui: &mut Ui, texto: &str) {
    let c = cores(ui);
    let largura = ui.available_width();
    let texto = &*esboco(texto);
    let g = ui.painter().layout(texto.to_string(), egui::FontId::proportional(12.), c.fraco, largura);
    let (r, resp) = ui.allocate_exact_size(vec2(largura.min(g.size().x.ceil()), g.size().y.ceil()), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, texto));
    ui.painter().galley(r.min, g, c.fraco);
}

/// Chave liga e desliga (36 × 20). `nome` é o que o leitor de tela anuncia.
pub fn chave(ui: &mut Ui, ligado: &mut bool, nome: &str) -> Response {
    let (area, mut resp) = ui.allocate_exact_size(vec2(40., ALTURA - 4.), Sense::click());
    if resp.clicked() {
        *ligado = !*ligado;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *ligado, nome));
    let c = cores(ui);
    let t = ui.ctx().animate_bool_with_time(resp.id, *ligado, duracao(ui.ctx()));
    let r = Rect::from_center_size(area.center(), vec2(36., 20.));
    let canto = if c.canto == 0 { CornerRadius::ZERO } else { CornerRadius::same(10) };
    let apaga = if ui.is_enabled() { 1. } else { 0.45 };
    let trilha = if *ligado { c.destaque } else { c.controle };
    let contorno = if *ligado { c.destaque } else if resp.hovered() { c.texto } else { c.fraco };
    ui.painter().rect(r, canto, trilha.gamma_multiply(apaga), Stroke::new(1.2, contorno.gamma_multiply(apaga)), egui::StrokeKind::Inside);
    let x = egui::lerp((r.left() + 10.)..=(r.right() - 10.), t);
    let bola = if *ligado { c.sobre_destaque } else { c.fraco };
    let p = pos2(x, r.center().y);
    if c.canto == 0 {
        ui.painter().rect_filled(Rect::from_center_size(p, vec2(12., 12.)), 0., bola.gamma_multiply(apaga));
    } else {
        ui.painter().circle_filled(p, 7., bola.gamma_multiply(apaga));
    }
    foco(ui, &resp, r.expand(1.));
    resp
}

/// Escolha exclusiva em segmentos de largura igual, até `largura` no total.
pub fn segmentado<T: PartialEq + Copy>(ui: &mut Ui, valor: &mut T, opcoes: &[(T, &str)], largura: f32) -> bool {
    let fonte = egui::FontId::proportional(12.5);
    let c = cores(ui);
    let maior = opcoes.iter().map(|(_, n)| ui.painter().layout_no_wrap(n.to_string(), fonte.clone(), c.texto).size().x).fold(0., f32::max);
    let cabe = ui.available_width().min(largura.max((maior + 20.) * opcoes.len() as f32));
    let cada = (cabe / opcoes.len() as f32).floor().max(30.);
    let (r, _) = ui.allocate_exact_size(vec2(cada * opcoes.len() as f32, ALTURA), Sense::hover());
    ui.painter().rect(r, c.raio(), c.controle, c.traco(), egui::StrokeKind::Inside);
    let mut mudou = false;
    for (i, (v, nome)) in opcoes.iter().enumerate() {
        let parte = Rect::from_min_size(pos2(r.left() + i as f32 * cada, r.top()), vec2(cada, ALTURA));
        let resp = ui.interact(parte, ui.scope_id().with(("segmento", r.min.x as i32, r.min.y as i32, i)), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), *valor == *v, *nome));
        let marcado = *valor == *v;
        if marcado {
            ui.painter().rect_filled(parte.shrink(2.), c.raio(), c.destaque);
        } else if resp.hovered() {
            ui.painter().rect_filled(parte.shrink(2.), c.raio(), c.veu);
        }
        let cor_texto = if marcado { c.sobre_destaque } else { c.texto };
        let mut job = egui::text::LayoutJob::simple_singleline(esboco(nome).into_owned(), fonte.clone(), cor_texto);
        job.wrap = egui::text::TextWrapping::truncate_at_width(cada - 8.);
        let g = ui.painter().layout_job(job);
        let cortado = g.elided;
        ui.painter().galley(parte.center() - g.size() / 2., g, cor_texto);
        foco(ui, &resp, parte);
        if dica_se_cortado(resp, cortado, nome).clicked() && !marcado {
            *valor = *v;
            mudou = true;
        }
    }
    mudou
}

/// Deslizante de 140 px com o valor editável ao lado.
pub fn deslizante<N: egui::emath::Numeric>(ui: &mut Ui, valor: &mut N, faixa: std::ops::RangeInclusive<N>, sufixo: &str, casas: usize) -> Response {
    ui.allocate_ui_with_layout(vec2(COLUNA.min(ui.available_width()), ALTURA), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let c = cores(ui);
            ui.spacing_mut().interact_size = vec2(68., ALTURA - 4.);
            ui.spacing_mut().slider_width = (ui.available_width() - 68. - 12.).clamp(60., 140.);
            let v = ui.visuals_mut();
            v.widgets.inactive.bg_fill = c.borda;
            v.slider_trailing_fill = true;
            v.selection.bg_fill = c.destaque;
            let mut s = crate::ui_ext::slider(valor, faixa).clamping(egui::SliderClamping::Edits).suffix(sufixo);
            s = s.fixed_decimals(casas);
            ui.add(s)
        })
        .inner
    })
    .inner
}

/// Amostra de cor com o código ao lado; o clique abre o seletor.
pub fn cor_ui(ui: &mut Ui, valor: &mut [u8; 3]) {
    ui.spacing_mut().interact_size = vec2(34., 24.);
    let c = cores(ui);
    let codigo = format!("#{:02X}{:02X}{:02X}", valor[0], valor[1], valor[2]);
    ui.color_edit_button_srgb(valor);
    ui.label(egui::RichText::new(codigo).monospace().size(12.).color(c.fraco));
}

/// Botão comum (contorno) ou principal (preenchido com o destaque).
pub fn botao(ui: &mut Ui, texto: &str, principal: bool) -> Response {
    let c = cores(ui);
    let rico = egui::RichText::new(texto).size(13.).color(if principal { c.sobre_destaque } else { c.texto });
    let b = egui::Button::new(rico).min_size(vec2(0., ALTURA)).corner_radius(c.raio()).fill(if principal { c.destaque } else { c.controle }).stroke(if principal { Stroke::new(1., c.destaque) } else { c.traco() });
    ui.add(b)
}

/// Campo de atalho (144 × 30) com as teclas separadas em plaquinhas.
pub fn atalho(ui: &mut Ui, teclas: Option<&str>, gravando: Option<&str>, conflito: bool) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(160., ALTURA - 2.), Sense::click());
    let c = cores(ui);
    let aviso = crate::theme::st_warn();
    let borda = if gravando.is_some() { Stroke::new(2., c.destaque) } else if conflito { Stroke::new(1.5, aviso) } else if resp.hovered() { Stroke::new(1., c.destaque) } else { c.traco() };
    ui.painter().rect(r, c.raio(), if resp.hovered() { c.veu } else { c.cartao }, borda, egui::StrokeKind::Inside);
    let fonte = egui::FontId::monospace(11.5);
    match (gravando, teclas) {
        (Some(t), _) => {
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, t, egui::FontId::proportional(12.), c.destaque);
        }
        (None, None) => {
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "—", fonte, c.fraco);
        }
        (None, Some(t)) => {
            // "Tab / Shift+Tab" são duas combinações: vão numa plaquinha só
            let partes: Vec<&str> = if t.contains(" / ") { vec![t] } else if t.ends_with("++") { vec![&t[..t.len() - 2], "+"] } else { t.split('+').collect() };
            let gs: Vec<_> = partes.iter().filter(|p| !p.is_empty()).map(|p| ui.painter().layout_no_wrap(p.to_string(), fonte.clone(), c.texto)).collect();
            let larg: f32 = gs.iter().map(|g| g.size().x + 10.).sum::<f32>() + 3. * gs.len().saturating_sub(1) as f32;
            let mut x = (r.center().x - larg / 2.).max(r.left() + 3.);
            for g in gs {
                let q = Rect::from_min_size(pos2(x, r.center().y - 9.), vec2(g.size().x + 10., 18.));
                ui.painter().rect(q, c.raio(), c.controle, c.traco(), egui::StrokeKind::Inside);
                ui.painter().galley(q.center() - g.size() / 2., g, c.texto);
                x = q.right() + 3.;
            }
        }
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, teclas.unwrap_or("—")));
    foco(ui, &resp, r);
    resp
}

/// Campo de busca de 30 px com a lupa desenhada.
pub fn busca(ui: &mut Ui, id: egui::Id, texto: &mut String, dica: &str, largura: f32) -> Response {
    let c = cores(ui);
    let (r, _) = ui.allocate_exact_size(vec2(largura, ALTURA), Sense::hover());
    let focado = ui.memory(|m| m.has_focus(id));
    ui.painter().rect(r, c.raio(), c.cartao, if focado { Stroke::new(2., c.destaque) } else { c.traco() }, egui::StrokeKind::Inside);
    let l = pos2(r.left() + 14., r.center().y - 1.);
    ui.painter().circle_stroke(l, 5., Stroke::new(1.5, c.fraco));
    ui.painter().line_segment([l + vec2(3.5, 3.5), l + vec2(7.5, 7.5)], Stroke::new(1.8, c.fraco));
    let campo = Rect::from_min_max(pos2(r.left() + 28., r.top() + 3.), pos2(r.right() - 6., r.bottom() - 3.));
    let edit = egui::TextEdit::singleline(texto).id(id).hint_text(egui::RichText::new(dica).color(c.fraco)).frame(egui::Frame::NONE).align(egui::Align2::LEFT_CENTER);
    ui.put(campo, edit.desired_width(campo.width()))
}

/// Item de navegação (36 px) com ícone de 16 px e marcador de 3 px no ativo.
pub fn item_nav(ui: &mut Ui, icone: &str, nome: &str, marcado: bool, apagado: bool) -> Response {
    let c = cores(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, marcado, nome));
    if marcado {
        ui.painter().rect_filled(r, c.raio(), c.veu);
        ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(0., 4.), vec2(3., r.height() - 8.)), if c.canto == 0 { 0. } else { 1.5 }, c.destaque);
    } else if resp.hovered() {
        ui.painter().rect_filled(r, c.raio(), c.controle);
    }
    let img = egui::Image::new(crate::icons::get(icone));
    img.paint_at(ui, Rect::from_center_size(pos2(r.left() + 20., r.center().y), Vec2::splat(18.)));
    let mut job = egui::text::LayoutJob::simple_singleline(nome.to_string(), egui::FontId::proportional(13.5), if apagado { c.fraco } else { c.texto });
    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 40.);
    let g = ui.painter().layout_job(job);
    let cortado = g.elided;
    ui.painter().galley(pos2(r.left() + 36., r.center().y - g.size().y / 2.), g, c.texto);
    foco(ui, &resp, r);
    dica_se_cortado(resp, cortado, nome)
}

/// Miniatura desenhada de um estilo de exibição: um cubo em vista isométrica.
pub fn miniatura_estilo(p: &egui::Painter, r: Rect, modo: crate::render::DisplayMode, c: &Cores) {
    use crate::render::DisplayMode as M;
    let def = crate::theme::current().unwrap_or_else(crate::theme::default_def);
    let peca = def.peca.unwrap_or(crate::theme::PECA_PADRAO);
    let fundo = mistura(def.bg_top, def.bg_bottom, 0.5);
    p.rect_filled(r, c.raio(), cor(fundo));
    let s = (r.height() * 0.36).min(r.width() * 0.3);
    let m = r.center();
    let (dx, dy) = (s * 0.95, s * 0.52);
    let topo = [m + vec2(0., -s), m + vec2(dx, -s + dy), m + vec2(0., -s + 2. * dy), m + vec2(-dx, -s + dy)];
    let base = [m + vec2(0., s - 2. * dy), m + vec2(dx, s - dy), m + vec2(0., s), m + vec2(-dx, s - dy)];
    let faces = [(vec![topo[0], topo[1], topo[2], topo[3]], 0.28, [255; 3]), (vec![topo[3], topo[2], base[2], base[3]], 0.05, [0; 3]), (vec![topo[2], topo[1], base[1], base[2]], 0.3, [0; 3])];
    let linha_clara = contraste([20; 3], fundo) < 3.;
    let aresta = cor(if linha_clara { [225; 3] } else { [25; 3] });
    let tom = |k: f32, para: Rgb| cor(mistura(peca, para, k));
    let (cheio, linhas) = match modo {
        M::Arame | M::LinhasOcultas => (false, true),
        M::Sombreado | M::SemiRenderizado => (true, false),
        _ => (true, true),
    };
    if cheio {
        for (i, (pts, k, para)) in faces.iter().enumerate() {
            let mut cor_face = tom(*k, *para);
            match modo {
                M::RaioX => cor_face = cor_face.gamma_multiply(0.42),
                M::SemiRenderizado => cor_face = tom(k + if i == 0 { 0.2 } else { 0.1 }, *para),
                M::Curvatura => cor_face = [crate::theme::st_ok(), crate::theme::papel_alvo(), crate::theme::st_warn()][i],
                M::Inclinacao => cor_face = [crate::theme::st_ok(), crate::theme::st_warn(), crate::theme::st_err()][i],
                M::Dfm => cor_face = if i == 2 { crate::theme::st_warn() } else { cor_face },
                _ => {}
            }
            p.add(egui::Shape::convex_polygon(pts.clone(), cor_face, Stroke::NONE));
        }
    }
    if matches!(modo, M::Zebra | M::Isofotas) {
        let listra = cor(if modo == M::Zebra { [20; 3] } else { [240; 3] });
        for k in 1..5 {
            let t = k as f32 / 5.;
            p.line_segment([topo[3].lerp(base[3], t), topo[2].lerp(base[2], t)], Stroke::new(if modo == M::Zebra { 2.5 } else { 1. }, listra));
            p.line_segment([topo[2].lerp(base[2], t), topo[1].lerp(base[1], t)], Stroke::new(if modo == M::Zebra { 2.5 } else { 1. }, listra));
        }
    }
    if linhas {
        let traco = Stroke::new(1.2, aresta);
        for (a, b) in [(topo[0], topo[1]), (topo[1], topo[2]), (topo[2], topo[3]), (topo[3], topo[0]), (topo[3], base[3]), (topo[2], base[2]), (topo[1], base[1]), (base[3], base[2]), (base[2], base[1])] {
            p.line_segment([a, b], traco);
        }
        // arestas de trás: no arame e no raio-x aparecem; com linhas ocultas, não
        if matches!(modo, M::Arame | M::RaioX) {
            for (a, b) in [(topo[0], base[0]), (base[0], base[1]), (base[0], base[3])] {
                p.line_segment([a, b], Stroke::new(1., aresta.gamma_multiply(0.6)));
            }
        }
    }
}

/// Grade de estilos de exibição com miniatura; o nome vai embaixo, por extenso.
pub fn estilos(ui: &mut Ui, valor: &mut crate::render::DisplayMode, modos: &[crate::render::DisplayMode], por_linha: usize) {
    let total = ui.available_width();
    // o pedido, ou menos quando a janela é estreita (cartão de 90 px no mínimo)
    let colunas = ((total + 8.) / 98.).floor().min(por_linha as f32).max(1.);
    let largura = ((total - 8. * (colunas - 1.)) / colunas).floor().min(210.);
    let c = cores(ui);
    // todas com a altura do nome mais alto, para nenhum sair da caixa
    let nomes: Vec<_> = modos.iter().map(|m| ui.painter().layout(m.label().to_string(), egui::FontId::proportional(12.), c.texto, largura - 8.)).collect();
    let alto = nomes.iter().map(|g| g.size().y).fold(28., f32::max).ceil();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8., 8.);
        ui.set_max_width(colunas * (largura + 8.) - 8. + 0.5);
        for (m, g) in modos.iter().zip(nomes) {
            let nome = m.label();
            let (r, resp) = ui.allocate_exact_size(vec2(largura, 72. + alto), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, *valor == *m, nome));
            let marcado = *valor == *m;
            let borda = if marcado { Stroke::new(2., c.destaque) } else if resp.hovered() { Stroke::new(1.5, c.destaque) } else { c.traco() };
            ui.painter().rect(r, c.raio(), if marcado { c.veu } else { c.cartao }, borda, egui::StrokeKind::Inside);
            miniatura_estilo(ui.painter(), Rect::from_min_size(r.min + vec2(4., 4.), vec2(largura - 8., 64.)), *m, &c);
            let y = r.top() + 70. + (alto - g.size().y) / 2.;
            ui.painter().galley(pos2(r.center().x - g.size().x / 2., y), g, c.texto);
            foco(ui, &resp, r);
            if resp.clicked() {
                *valor = *m;
            }
        }
    });
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Texto, apoio e botão principal legíveis em todo tema pronto.
    #[test]
    fn cores_legiveis_em_todo_tema() {
        for def in crate::theme::builtin() {
            let ctx = egui::Context::default();
            crate::theme::apply(&ctx, &def);
            let c = cores_de(&ctx.global_style().visuals);
            assert!(contraste(rgb(c.texto), rgb(c.cartao)) >= 4.5, "{}: texto", def.name);
            assert!(contraste(rgb(c.fraco), rgb(c.cartao)) >= 4.5, "{}: apoio", def.name);
            assert!(contraste(rgb(c.sobre_destaque), rgb(c.destaque)) >= 4.5, "{}: botão principal", def.name);
            assert_eq!(c.canto == 0, def.canto == 0, "{}: tema reto continua reto", def.name);
        }
    }
}
