// SPDX-License-Identifier: LGPL-2.1-or-later
//! Painel à direita: edição no lugar do objeto selecionado (RF-UI-002, RF-NUC-020).
//! Toda alteração modifica o objeto existente; o recompute é disparado automaticamente.

use crate::app::{fmt, App, Sel};
use crate::scene::{plane_name, plane_ref_name};
use eframe::egui::{self, Color32, RichText};
use fenkra_core::*;
use fenkra_solidos::hardware;
use fenkra_solidos::Status;
use std::collections::HashMap;
use crate::i18n::tr;

pub(crate) type Vars = HashMap<String, f64>;

/// Ícone de um parâmetro pelo que ele mede (comprimento, ângulo, raio…), pelo nome.
pub(crate) fn param_icon(label: &str) -> &'static str {
    let l = label.to_lowercase();
    let has = |ks: &[&str]| ks.iter().any(|k| l.contains(k));
    if has(&["ângulo", "angulo", "angle", "inclina", "giro", "rota"]) {
        "∠"
    } else if has(&["diâmetro", "diametro", "diameter", "⌀", "ø"]) {
        "⌀"
    } else if has(&["raio", "radius", "arredond", "filete"]) {
        "◜"
    } else if has(&["espessura", "thickness", "parede", "chapa"]) {
        "▭"
    } else if has(&["profundidade", "depth", "fundo"]) {
        "↧"
    } else if has(&["altura", "height", "elevação"]) {
        "↕"
    } else if has(&["largura", "width", "boca"]) {
        "⇿"
    } else if has(&["folga", "gap", "recuo", "alívio", "alivio", "relief", "clearance"]) {
        "⇹"
    } else if has(&["deslocamento", "offset", "distância", "distancia", "afast", "desvio"]) {
        "⇥"
    } else if has(&["passo", "pitch", "espaçamento", "espacamento", "intervalo"]) {
        "⋯"
    } else if has(&["quantidade", "número", "numero", "count", "instâncias", "cópias", "voltas"]) {
        "#"
    } else if has(&["fator", "factor", "razão", "ratio", "escala", "scale"]) || l == "k" {
        "ƒ"
    } else if has(&["comprimento", "length", "extensão", "extensao", "tamanho", "lado", "aba", "bainha"]) {
        "↔"
    } else if has(&["peso", "massa", "densidade"]) {
        "⚖"
    } else if has(&["tempo", "velocidade", "duração"]) {
        "⏱"
    } else {
        "◦"
    }
}

/// Ícone de uma seção/aba do painel, pelo título.
pub(crate) fn section_icon(title: &str) -> &'static str {
    let l = title.to_lowercase();
    let has = |ks: &[&str]| ks.iter().any(|k| l.contains(k));
    if has(&["perfil", "profile", "sketch", "guia"]) {
        "✏"
    } else if has(&["rosca", "fixador", "thread"]) {
        "🔩"
    } else if has(&["restri", "relaç", "junta", "acopla", "link"]) {
        "🔗"
    } else if has(&["material", "textura", "nome e exib", "aparência"]) {
        "🎨"
    } else if has(&["massa", "medidas"]) {
        "⚖"
    } else if has(&["posição", "mover", "orientação", "direção", "eixo", "eop"]) {
        "✥"
    } else if has(&["extensão", "limite", "boca", "fundo"]) {
        "↔"
    } else if has(&["padrão", "repetir", "centros"]) {
        "⁂"
    } else if has(&["texto"]) {
        "🅰"
    } else if has(&["dobra", "parede", "aba", "joggle", "estampo", "veneziana", "flangeado", "chapa", "recorte", "rasgo", "compensação", "cantos", "base (web)", "suporte"]) {
        "▱"
    } else if has(&["movimento", "comando", "simula", "explod"]) {
        "⟳"
    } else if has(&["operação", "costurar", "dividir", "fechar", "engrossar", "preencher", "malha"]) {
        "⊕"
    } else if has(&["estado", "usado por", "interfer"]) {
        "ⓘ"
    } else if has(&["tipo", "forma", "definição", "plano", "elemento"]) {
        "☰"
    } else if has(&["componente", "peças", "montagem", "recurso"]) {
        "☰"
    } else if has(&["parâmetro", "propriedades"]) {
        "ƒ"
    } else {
        "•"
    }
}

/// Ícone de uma opção liga/desliga, pelo texto.
pub(crate) fn check_icon(label: &str) -> &'static str {
    let l = label.to_lowercase();
    let has = |ks: &[&str]| ks.iter().any(|k| l.contains(k));
    if has(&["invert", "outro lado", "reverse", "flip", "sentido"]) {
        "⇄"
    } else if has(&["suprim", "desativ"]) {
        "⊘"
    } else if has(&["simétric", "simetric", "dois lados", "meio"]) {
        "⇋"
    } else if has(&["fix", "travar", "trava"]) {
        "📌"
    } else if has(&["mostrar", "exibir", "visível", "visivel", "ocult", "visualiza"]) {
        "👁"
    } else if has(&["raio", "arredond"]) {
        "◜"
    } else if has(&["alívio", "alivio", "recuo", "folga", "relimit"]) {
        "⇹"
    } else if has(&["meia-esquadria", "esquadria", "canto"]) {
        "◳"
    } else if has(&["cor", "aparência", "textura"]) {
        "🎨"
    } else if has(&["relacional", "link", "associ"]) {
        "🔗"
    } else if has(&["fino", "parede", "espessura", "casca"]) {
        "▭"
    } else if has(&["automátic", "automatic", "auto"]) {
        "⟳"
    } else if has(&["próprio", "proprio", "personaliz"]) {
        "✎"
    } else if has(&["planific", "dobr"]) {
        "▱"
    } else {
        "◦"
    }
}

/// Caixa de marcar com ícone pelo significado (texto traduzido).
pub(crate) fn check(ui: &mut egui::Ui, v: &mut bool, label: &str) -> egui::Response {
    let label = tr(label);
    // o texto já começa com um símbolo: não repete
    if label.chars().next().is_some_and(|c| !c.is_alphanumeric() && !c.is_whitespace() && c != '(') {
        return ui.checkbox(v, label);
    }
    ui.checkbox(v, format!("{} {label}", check_icon(label)))
}

/// Dica das caixas de expressão.
pub(crate) const EXPR_HINT: &str = "Aceita número (vírgula ou ponto), parâmetro ou expressão: L/2 + 5, 2*pi*r, sqrt(a; b). Roda do mouse soma/subtrai (Shift ×10, Ctrl ×0,1).";

/// Campo de expressão: mostra o valor avaliado ou o erro.
/// Dica própria do campo (B278): o que faz, faixa e efeito, e a unidade do campo. A dica genérica de
/// expressão fica como última linha, depois desta.
pub(crate) fn dica_do_campo(ui: &mut egui::Ui, rotulo_pt: &str, unit: &str) {
    if let Some(d) = crate::textos_campos::dica(rotulo_pt) {
        ui.label(tr(d));
        if !unit.is_empty() {
            ui.label(RichText::new(format!("{}: {unit}", tr("Unidade"))).small());
        }
        // a figura da cota mostra o que o número mede (B278)
        crate::figura_cota::desenhar(ui, rotulo_pt);
    }
}

/// Campos em que o vazio quer dizer "automático", com o valor que o cálculo usa.
pub(crate) fn automatico(rotulo: &str) -> Option<&'static str> {
    match rotulo {
        "Profundidade da rosca" => Some("= furo − folga"),
        "Ângulo de início" => Some("= 0°"),
        _ => None,
    }
}

pub(crate) fn expr(ui: &mut egui::Ui, label: &str, s: &mut String, vars: &Vars, unit: &str) {
    expr_lim(ui, label, s, vars, unit, None)
}

/// Como `expr`, com a faixa válida do campo (B31): fora dela o texto fica vermelho e o limite
/// aparece escrito ao lado, em vez de só falhar no recálculo.
pub(crate) fn expr_lim(ui: &mut egui::Ui, label: &str, s: &mut String, vars: &Vars, unit: &str, lim: Option<(f64, f64)>) {
    let rotulo_pt = label;
    let label = tr(label);
    ui.horizontal(|ui| {
        let icon = param_icon(label);
        // B601: o nome do campo usa o que sobra do painel; só corta se o painel for estreitado
        let largura = (crate::ui_ext::sobra(ui) - 180.).clamp(118., 190.);
        let lr = ui.add_sized([largura, 18.], egui::Label::new(RichText::new(format!("{icon} {label}"))).wrap().sense(egui::Sense::click_and_drag()));
        // valor ao abrir o campo: o duplo clique no rótulo e o menu do campo voltam a ele
        let ini_id = lr.id.with("valor_inicial");
        let inicial: String = ui.ctx().data_mut(|d| d.get_temp_mut_or_insert_with(ini_id, || s.clone()).clone());
        // arrasto horizontal no rótulo soma/subtrai quando o texto é um número (mesmas teclas da roda)
        if lr.dragged() {
            if let Some(v) = crate::ui_ext::parse_com_unidade(s, unit == "°") {
                let m = ui.input(|i| crate::ui_ext::mult_teclas(i.modifiers));
                *s = fmt(crate::ui_ext::arrastar_valor(v, lr.drag_delta().x as f64, 0.5, m, None));
            }
        }
        if lr.double_clicked() {
            *s = inicial.clone();
        }
        let lr = lr.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        lr.on_hover_ui(|ui| {
            ui.label(RichText::new(format!("{icon} {label}")).strong());
            if let Ok(v) = fenkra_core::expr::eval_str(s, vars) {
                ui.label(format!("= {} {unit}", fmt(v)));
            }
            dica_do_campo(ui, rotulo_pt, unit);
            ui.label(RichText::new(tr(EXPR_HINT)).weak().small());
            ui.label(RichText::new(tr("arraste o nome para mudar o valor; duplo clique restaura o valor inicial")).weak().small());
        });
        // número com unidade (10 cm, 2 in, 90°) vale como o valor convertido para mm ou graus
        let unid = crate::ui_ext::parse_com_unidade(s, unit == "°");
        let r = match (fenkra_core::expr::eval_str(s, vars), unid) {
            (Err(_), Some(v)) => Ok(v),
            (r, _) => r,
        };
        // B601: vazio que significa automático não é erro
        let auto = if s.trim().is_empty() { automatico(rotulo_pt) } else { None };
        let bad = r.is_err() && auto.is_none();
        // fora da faixa válida (B31): vermelho e o limite escrito
        let fora = match (&r, lim) {
            (Ok(v), Some((a, b))) => *v < a - 1e-9 || *v > b + 1e-9,
            _ => false,
        };
        // B601: o campo cede largura para a unidade não sair do painel estreito
        let mut te = egui::TextEdit::singleline(s).desired_width((crate::ui_ext::sobra(ui) - 46.).clamp(40., 110.));
        if auto.is_some() {
            te = te.hint_text(tr("automático"));
        }
        if bad || fora {
            te = te.text_color(crate::theme::st_err());
        }
        let resp = ui.add(te);
        // B514: parâmetro do comando aberto entra na ordem do Tab e do Enter
        crate::campos::numero(ui.ctx(), &resp);
        // roda do mouse sobre o campo soma/subtrai (Shift ×10, Ctrl ×0,1)
        crate::ui_ext::wheel_text(ui, &resp, s);
        // ao sair do campo, a unidade digitada vira o número convertido
        if let (true, Some(v)) = (resp.lost_focus(), unid) {
            if s.trim().replace(',', ".").parse::<f64>().is_err() && fenkra_core::expr::eval_str(s, vars).is_err() {
                *s = fmt(v);
            }
        }
        resp.context_menu(|ui| {
            if ui.button(format!("{} ({inicial})", tr("Restaurar valor inicial"))).clicked() {
                *s = inicial.clone();
                ui.close();
            }
        });
        let resp = if bad {
            resp
        } else {
            match crate::textos_campos::dica(rotulo_pt) {
                Some(_) => resp.on_hover_ui(|ui| {
                    dica_do_campo(ui, rotulo_pt, unit);
                    // o limite do campo também na dica, não só quando o valor sai dele
                    if let Some((a, b)) = lim {
                        let faixa = if b.is_finite() { format!("{} {} {} {} {unit}", tr("válido de"), fmt(a), tr("até"), fmt(b)) } else { format!("{} {} {unit}", tr("válido a partir de"), fmt(a)) };
                        ui.label(RichText::new(faixa).small());
                    }
                    ui.label(RichText::new(tr(EXPR_HINT)).weak().small());
                }),
                None => resp.on_hover_text(tr(EXPR_HINT)),
            }
        };
        match r {
            Ok(v) if s.trim().replace(',', ".").parse::<f64>().is_err() => {
                ui.label(RichText::new(format!("= {} {unit}", fmt(v))).weak());
            }
            Ok(_) => {
                ui.label(RichText::new(unit).weak());
            }
            Err(e) => match auto {
                Some(valor) => {
                    ui.label(RichText::new(tr(valor)).weak());
                }
                None => {
                    resp.on_hover_text(e.to_string());
                    ui.label(RichText::new(tr("⚠")).color(crate::theme::st_err()));
                }
            },
        }
        if let (true, Some((a, b))) = (fora, lim) {
            let faixa = if b.is_finite() { format!("{} {} {} {} {unit}", tr("válido de"), fmt(a), tr("até"), fmt(b)) } else { format!("{} {} {unit}", tr("válido a partir de"), fmt(a)) };
            ui.label(RichText::new(format!("⚠ {faixa}")).small().color(crate::theme::st_err()));
        }
    });
}

/// Abas do painel em edição: cada `section` vira uma aba (as abas vêm da lista do quadro
/// anterior). A aba ativa aparece num cartão; as outras são desenhadas fora de vista (sem pintura
/// nem clique) e o cursor volta, então o painel não muda de código para ganhar abas.
struct TabRun {
    key: egui::Id,
    ui_id: egui::Id,
    prev: Vec<String>,
    titles: Vec<String>,
    active: usize,
    tabs: bool,
    /// seção atual: escondida (y de início, recorte salvo) ou visível (cartão)
    hidden: Option<(f32, egui::Rect)>,
    card: Option<(egui::layers::ShapeIdx, f32)>,
    /// B360: altura somada das seções neste quadro (visíveis e escondidas), para decidir no próximo
    /// se o comando é curto (fluxo único) ou longo (abas)
    altura: f32,
    /// B360: comando que nunca vira abas, por longo que seja (o furo: tipo, os campos do tipo, rosca
    /// e medida seguem a decisão de cima para baixo; o painel rola)
    sempre_fluxo: bool,
}

/// B360: comandos cujo painel fica sempre num fluxo só, pela ordem da decisão. No furo a escolha do
/// tipo muda o que vem logo abaixo (rebaixo, escareado), e uma aba esconderia essa consequência.
pub(crate) const SEMPRE_FLUXO: [&str; 1] = ["Furo"];

/// B360: acima desta altura somada das seções o painel vira abas; abaixo de `FLUXO_ATE` volta ao
/// fluxo único. Entre as duas fica como estava, para o painel não piscar entre os modos.
pub(crate) const ABAS_ACIMA: f32 = 720.;
pub(crate) const FLUXO_ATE: f32 = 640.;
/// O que uma seção escondida numa aba deixa de ocupar e ocuparia no fluxo: título e margens do cartão.
const CARTAO_EXTRA: f32 = 25.;

/// O painel do próximo quadro usa abas? `antes` é o modo do quadro anterior.
pub(crate) fn usa_abas(secoes: usize, altura: f32, antes: bool) -> bool {
    if secoes < 2 {
        return false;
    }
    if altura > ABAS_ACIMA {
        true
    } else if altura < FLUXO_ATE {
        false
    } else {
        antes
    }
}

thread_local! {
    static TABS: std::cell::RefCell<Option<TabRun>> = const { std::cell::RefCell::new(None) };
}

/// Começa o painel com abas (`key` identifica o tipo de comando: a aba escolhida é lembrada).
pub(crate) fn tabs_begin(ui: &mut egui::Ui, key: impl std::hash::Hash) {
    let h = {
        use std::hash::Hasher;
        let mut st = std::collections::hash_map::DefaultHasher::new();
        key.hash(&mut st);
        st.finish()
    };
    let key = egui::Id::unique(("abas_painel", h));
    let prev: Vec<String> = ui.ctx().data(|d| d.get_temp::<Vec<String>>(key)).unwrap_or_default();
    let active: usize = ui.ctx().data(|d| d.get_temp::<usize>(key.with("ativa"))).unwrap_or(0);
    // desenvolvimento: FENKRA_DEMO_ABA=<n> abre o painel já na aba n (capturas sem mouse)
    let active = std::env::var("FENKRA_DEMO_ABA").ok().and_then(|v| v.parse().ok()).unwrap_or(active);
    TABS.with(|t| *t.borrow_mut() = Some(TabRun { key, ui_id: ui.scope_id(), prev, titles: vec![], active, tabs: false, hidden: None, card: None, altura: 0., sempre_fluxo: false }));
}

/// O painel aberto por `tabs_begin` fica num fluxo só, por mais longo que seja.
fn sem_abas() {
    TABS.with(|t| {
        if let Some(r) = t.borrow_mut().as_mut() {
            r.sempre_fluxo = true;
        }
    });
}

/// `tabs_begin` de um comando da árvore pelo nome do tipo: os de `SEMPRE_FLUXO` nunca ganham abas.
pub(crate) fn tabs_begin_comando(ui: &mut egui::Ui, tipo: &'static str) {
    tabs_begin(ui, ("comando", tipo));
    if SEMPRE_FLUXO.contains(&tipo) {
        sem_abas();
    }
}

/// Fecha a seção atual: volta o cursor (escondida) ou pinta o cartão por baixo (visível).
fn tab_close(ui: &mut egui::Ui, run: &mut TabRun) {
    if let Some((y0, clip)) = run.hidden.take() {
        ui.set_clip_rect(clip);
        let dy = ui.cursor().top() - y0;
        // medida como se estivesse no fluxo: sem isto o painel medido em abas parecia curto e voltava ao
        // fluxo, que medido de novo parecia longo, piscando a cada quadro
        run.altura += dy.max(0.) + CARTAO_EXTRA;
        if dy > 0. {
            ui.add_space(-dy);
        }
    }
    if let Some((slot, top)) = run.card.take() {
        run.altura += (ui.cursor().top() - top).max(0.);
        let r = egui::Rect::from_min_max(egui::pos2(ui.max_rect().left() - 4., top), egui::pos2(ui.max_rect().right() + 4., ui.cursor().top() + 4.));
        let fill = if ui.visuals().dark_mode { Color32::from_rgba_unmultiplied(255, 255, 255, 10) } else { Color32::from_rgba_unmultiplied(0, 0, 0, 10) };
        ui.painter().set(slot, egui::Shape::rect_filled(r, 10., fill));
        ui.add_space(10.);
    }
}

/// Termina o painel com abas (guarda a lista para o próximo quadro).
pub(crate) fn tabs_end(ui: &mut egui::Ui) {
    let Some(mut run) = TABS.with(|t| t.borrow_mut().take()) else { return };
    tab_close(ui, &mut run);
    let modo = !run.sempre_fluxo && usa_abas(run.titles.len(), run.altura, run.tabs);
    ui.ctx().data_mut(|d| {
        d.insert_temp(run.key, run.titles.clone());
        d.insert_temp(run.key.with("modo_abas"), modo);
    });
}

/// Barra de abas: poucas abas numa linha; muitas viram uma grade de botões iguais (2 ou 3 por
/// linha, conforme a largura), com ícone, para o painel não virar uma fita comprida.
fn tab_bar(ui: &mut egui::Ui, run: &mut TabRun) {
    ui.add_space(4.);
    let accent = crate::theme::accent(ui.visuals());
    let n = run.prev.len();
    let w = ui.available_width();
    let mut cols = if n <= 3 { n.max(1) } else if w < 250. { 2 } else { 3 };
    let gap = 4.;
    // B608: se o nome mais comprido não cabe, entram menos abas por linha
    let maior = run.prev.iter().map(|t| ui.painter().layout_no_wrap(format!("{} {t}", section_icon(t)), egui::FontId::proportional(12.), Color32::PLACEHOLDER).size().x).fold(0., f32::max);
    while cols > 1 && maior + 10. > ((w - gap * (cols as f32 - 1.)) / cols as f32).floor() {
        cols -= 1;
    }
    let cell_w = ((w - gap * (cols as f32 - 1.)) / cols as f32).floor();
    let agora = ui.input(|i| i.time);
    // B222: o brilho só corre por 1,4 s depois que a aba ativa muda; parado, a barra não pede quadros
    let marca_id = run.key.with("brilho");
    let (marcada, desde): (usize, f64) = ui.ctx().data(|d| d.get_temp(marca_id)).unwrap_or((usize::MAX, agora - 10.));
    let desde = if marcada != run.active { agora } else { desde };
    ui.ctx().data_mut(|d| d.insert_temp(marca_id, (run.active, desde)));
    let corrida = ((agora - desde) / 1.4) as f32;
    let t = corrida; // posição 0..1 do brilho na aba
    let rows: Vec<(usize, Vec<String>)> = run.prev.chunks(cols).enumerate().map(|(r, c)| (r * cols, c.to_vec())).collect();
    for (first, row) in rows {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
            for (k, title) in row.iter().enumerate() {
                let i = first + k;
                let on = i == run.active;
                let (r, resp) = ui.allocate_exact_size(egui::vec2(cell_w, 26.), egui::Sense::click());
                // B321: anel de foco quando o Tab chega aqui
                let resp = crate::teclado::anel(ui, resp);
                let hot = ui.ctx().animate_bool(egui::Id::unique(("aba_hot", run.key, i)), resp.hovered() || on);
                let v = ui.visuals();
                let fill = if on { accent } else { v.faint_bg_color.lerp_to_gamma(accent, 0.25 * hot) };
                ui.painter().rect_filled(r, 8., fill);
                if !on {
                    ui.painter().rect_stroke(r, 8., egui::Stroke::new(1., v.widgets.inactive.bg_stroke.color.gamma_multiply(0.7)), egui::StrokeKind::Inside);
                } else {
                    // brilho suave correndo na aba ativa
                    let x = r.left() + t.clamp(0., 1.) * (r.width() + 40.) - 20.;
                    let sh = egui::Rect::from_min_max(egui::pos2(x.max(r.left() + 4.), r.top() + 2.), egui::pos2((x + 20.).min(r.right() - 4.), r.bottom() - 2.));
                    if sh.width() > 0. {
                        ui.painter().rect_filled(sh, 6., Color32::from_white_alpha(14));
                    }
                }
                let col = if on { Color32::WHITE } else { v.text_color() };
                let mut job = egui::text::LayoutJob::simple_singleline(format!("{} {}", section_icon(title), title), egui::FontId::proportional(12.), col);
                job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 10.);
                let g = ui.painter().layout_job(job);
                ui.painter().galley(r.center() - g.size() / 2., g, col);
                let resp = resp.on_hover_text(title.as_str());
                if resp.clicked() {
                    run.active = i;
                    ui.ctx().data_mut(|d| d.insert_temp(run.key.with("ativa"), i));
                }
            }
        });
    }
    if corrida < 1. {
        ui.ctx().request_repaint();
    }
    ui.add_space(8.);
}

/// A dica do diagnóstico genérico só repete o erro já dito com a causa: fica de fora (B608).
fn sugestao_do_erro(ui: &mut egui::Ui, codigo: &str, sugestao: &str) {
    if codigo != "E-GER-001" {
        ui.label(RichText::new(format!("{codigo}  💡 {}", tr(sugestao))).small().weak());
    }
}

pub(crate) fn section(ui: &mut egui::Ui, title: &str) {
    let title = tr(title);
    let handled = TABS.with(|t| {
        let mut b = t.borrow_mut();
        let Some(run) = b.as_mut() else { return false };
        // só no corpo principal do painel (seções dentro de grupos ficam como título simples)
        if ui.scope_id() != run.ui_id {
            return false;
        }
        tab_close(ui, run);
        if run.titles.is_empty() {
            // primeira seção: abas só no comando longo (B360); o curto mostra tudo num fluxo,
            // na ordem da decisão (elemento, tipo, definição)
            let longo = ui.ctx().data(|d| d.get_temp::<bool>(run.key.with("modo_abas"))).unwrap_or(false);
            run.tabs = !run.sempre_fluxo && run.prev.len() >= 2 && (longo || std::env::var_os("FENKRA_DEMO_ABA").is_some());
            if run.active >= run.prev.len() {
                run.active = 0;
            }
            if run.tabs {
                tab_bar(ui, run);
            }
        }
        let idx = run.titles.len();
        run.titles.push(title.to_string());
        let visible = !run.tabs || idx == run.active;
        if visible {
            let top = ui.cursor().top();
            let slot = ui.painter().add(egui::Shape::Noop);
            run.card = Some((slot, top));
            ui.add_space(6.);
            ui.label(RichText::new(format!("{}  {}", section_icon(title), title.to_uppercase())).size(12.).strong().color(ui.visuals().weak_text_color()));
            ui.add_space(2.);
        } else {
            run.hidden = Some((ui.cursor().top(), ui.clip_rect()));
            ui.set_clip_rect(egui::Rect::NOTHING);
        }
        true
    });
    if !handled {
        ui.add_space(6.);
        ui.label(RichText::new(format!("{} {title}", section_icon(title))).strong());
    }
}

/// B360: campos que dependem da escolha logo acima, recuados e com um fio na cor de destaque à
/// esquerda: a hierarquia acompanha a decisão (tipo do furo, depois os campos daquele tipo).
pub(crate) fn subnivel<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let cor = crate::theme::accent(ui.visuals()).gamma_multiply(0.7);
    ui.horizontal_top(|ui| {
        ui.add_space(6.);
        let (x, top) = (ui.cursor().left(), ui.cursor().top());
        ui.add_space(8.);
        let r = ui.vertical(add);
        ui.painter().line_segment([egui::pos2(x, top + 2.), egui::pos2(x, r.response.rect.bottom() - 2.)], egui::Stroke::new(1.5, cor));
        r.inner
    })
    .inner
}

/// Selo de estado (como "ATIVO" nos menus do sistema).
pub(crate) fn status_chip(ui: &mut egui::Ui, txt: &str, col: Color32) {
    let col = crate::theme::readable(col, ui.visuals());
    let g = ui.painter().layout_no_wrap(txt.to_string(), egui::FontId::proportional(11.), col);
    let (r, _) = ui.allocate_exact_size(g.size() + egui::vec2(16., 8.), egui::Sense::hover());
    ui.painter().rect_filled(r, 7., col.gamma_multiply(0.18));
    ui.painter().galley(r.min + egui::vec2(8., 4.), g, col);
}

/// B561: o campo de plano na caixa universal. `vazio` = o X esvazia o campo.
pub(crate) fn plane_combo(ui: &mut egui::Ui, id: &str, label: &str, doc: &Document, p: &mut PlaneRef, exclude: Option<Id>, vazio: Option<PlaneRef>) {
    crate::campo_unico::plano(ui, id, label, doc, p, exclude, vazio);
}

/// A lista ▾ dos planos (editor do item da caixa).
pub(crate) fn lista_de_planos(ui: &mut egui::Ui, id: &str, doc: &Document, p: &mut PlaneRef, exclude: Option<Id>) {
    // sem o próprio elemento e sem quem depende dele (evita ciclos)
    let deps = exclude.map(|x| doc.dependents(x)).unwrap_or_default();
    egui::ComboBox::from_id_salt(id).selected_text(plane_ref_name(doc, p)).width(crate::ui_ext::largura_lista(ui, 150.)).truncate().show_ui(ui, |ui| {
        for o in [OriginPlane::XY, OriginPlane::XZ, OriginPlane::YZ] {
            ui.selectable_value(p, PlaneRef::Origin(o), format!("Origem · {}", plane_name(o)));
        }
        for r in doc.references.iter().filter(|r| Some(r.id) != exclude && r.kind.class() == RefClass::Plane && !deps.contains(&r.id)) {
            ui.selectable_value(p, PlaneRef::Datum(r.id), &r.name);
        }
    });
}

fn sketch_combo(ui: &mut egui::Ui, id: &str, doc: &Document, before: usize, s: &mut Id) {
    crate::campo_unico::sketch(ui, id, "Perfil", doc, before, s);
}

/// Nome do perfil escolhido (sketch ou curva do wireframe), em laranja quando falta escolher.
pub fn profile_text(doc: &Document, s: Id) -> RichText {
    let name = doc
        .feature(s)
        .map(|f| f.name.clone())
        .or_else(|| doc.reference(s).map(|r| format!("〰 {}", r.name)))
        .or_else(|| crate::slots::label(s))
        .or_else(|| doc.dominio(s).map(|_| doc.name_of(s)))
        .unwrap_or_else(crate::ref_nome::perdida);
    if crate::slots::is_unset(s) {
        RichText::new(name).color(Color32::from_rgb(255, 170, 60))
    } else {
        RichText::new(name)
    }
}

/// Opções de perfil: sketches antes do comando e os livres (pastas de geometria), mais as curvas
/// do wireframe (fechadas viram perfil; abertas, linha ou parede fina).
pub fn profile_options(ui: &mut egui::Ui, doc: &Document, before: usize, s: &mut Id) {
    for (i, f) in doc.features.iter().enumerate().filter(|(_, f)| matches!(f.kind, FeatureKind::Sketch(_))) {
        if i < before || doc.is_free(f) {
            ui.selectable_value(s, f.id, &f.name);
            crate::sketch_arvore::opcoes_de_dominio(ui, f, s);
        }
    }
    let curves: Vec<_> = doc.references.iter().filter(|r| r.kind.class() == RefClass::Curve).collect();
    if !curves.is_empty() {
        ui.separator();
        ui.label(RichText::new(tr("Curvas do wireframe")).weak().small());
        for r in curves {
            ui.selectable_value(s, r.id, format!("〰 {}", r.name));
        }
    }
}

/// Linha de opções com ícone + nome (uma variação = um ícone). Devolve o índice clicado.
pub fn icon_choice(ui: &mut egui::Ui, opts: &[(&str, &str, &str, bool)]) -> Option<usize> {
    let mut hit = None;
    // cinco opções não cabem na coluna: 3 em cima e 2 embaixo, em vez de uma sobrar sozinha
    let por_linha = if opts.len() == 5 { 3 } else { opts.len().max(1) };
    for (linha, grupo) in opts.chunks(por_linha).enumerate() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            for (i, (icon, name, tip, sel)) in grupo.iter().enumerate() {
                if crate::icons::tool_button(ui, icon, name, 26., true, *sel, tip, "").clicked() {
                    hit = Some(linha * por_linha + i);
                }
            }
        });
    }
    hit
}

fn op_combo(ui: &mut egui::Ui, _id: &str, op: &mut BoolOp) {
    ui.label(RichText::new(tr("Operação")).weak());
    let o = *op;
    let opts = [
        ("op_adicionar", "Adicionar", "Une ao corpo", o == BoolOp::Add),
        ("op_remover", "Remover", "Subtrai do corpo", o == BoolOp::Cut),
        ("op_intersecao", "Interseção", "Mantém só a parte comum", o == BoolOp::Intersect),
    ];
    if let Some(i) = icon_choice(ui, &opts) {
        *op = [BoolOp::Add, BoolOp::Cut, BoolOp::Intersect][i];
    }
}

pub(crate) fn extent_ui(ui: &mut egui::Ui, _id: &str, e: &mut Extent, vars: &Vars, allow: &[&str], doc: &Document, seed: &crate::geo_ui::Seed) {
    let cur = match e {
        Extent::Blind(_) => "Cego",
        Extent::Symmetric(_) => "Plano médio",
        Extent::TwoSides(..) => "Dois sentidos",
        Extent::ThroughAll => "Passante",
        Extent::UpToLast => "Até o último",
        Extent::UpTo(_) => "Até plano",
        Extent::UpToNext => "Até o próximo",
        Extent::UpToSurface(_) => "Até a superfície",
    };
    let keep = match e {
        Extent::Blind(d) | Extent::Symmetric(d) | Extent::TwoSides(d, _) => d.clone(),
        _ => "20".into(),
    };
    // B601: o valor principal vem antes das oito variantes de término
    let com_valor = matches!(e, Extent::Blind(_) | Extent::Symmetric(_) | Extent::TwoSides(..));
    match e {
        Extent::Blind(d) => expr(ui, "Distância", d, vars, "mm"),
        Extent::Symmetric(d) => expr(ui, "Total", d, vars, "mm"),
        Extent::TwoSides(a, b) => {
            expr(ui, "Sentido 1", a, vars, "mm");
            expr(ui, "Sentido 2", b, vars, "mm");
        }
        _ => {}
    }
    ui.label(RichText::new(tr("Término")).weak());
    let info = |n: &str| match n {
        "Cego" => ("ext_cego", "Distância fixa a partir do plano do sketch"),
        "Plano médio" => ("ext_simetrico", "Metade para cada lado do plano do sketch"),
        "Dois sentidos" => ("ext_dois_sentidos", "Distâncias diferentes para cada lado"),
        "Passante" => ("ext_passante", "Atravessa todo o corpo"),
        "Até o último" => ("ext_ate_ultimo", "Vai até a última parede do corpo nessa direção"),
        "Até o próximo" => ("ext_ate_face", "Para na primeira parede do corpo nessa direção"),
        "Até a superfície" => ("ext_ate_superficie", "Termina numa superfície ou face (estendida se for menor que o perfil)"),
        _ => ("ext_ate_plano", "Termina exatamente num plano (inclusive inclinado)"),
    };
    let opts: Vec<(&str, &str, &str, bool)> = allow.iter().map(|n| (info(n).0, *n, info(n).1, cur == *n)).collect();
    if let Some(i) = icon_choice(ui, &opts) {
        let n = allow[i];
        if n != cur {
            *e = match n {
                "Cego" => Extent::Blind(keep.clone()),
                "Plano médio" => Extent::Symmetric(keep.clone()),
                "Dois sentidos" => Extent::TwoSides(keep.clone(), keep.clone()),
                "Passante" => Extent::ThroughAll,
                "Até o próximo" => Extent::UpToNext,
                "Até o último" => Extent::UpToLast,
                "Até a superfície" => Extent::UpToSurface(seed.surface.unwrap_or_else(|| {
                    doc.references
                        .iter()
                        .find(|r| r.kind.class() == RefClass::Surface)
                        .map(|r| SurfRef::Ref(r.id))
                        .unwrap_or(SurfRef::Plane(PlaneRef::Origin(OriginPlane::XY)))
                })),
                _ => Extent::UpTo(doc.references.first().map(|r| PlaneRef::Datum(r.id)).unwrap_or(PlaneRef::Origin(OriginPlane::XY))),
            };
        }
    }
    match e {
        // já escritos acima; trocado o término neste quadro, o campo aparece no seguinte
        Extent::Blind(_) | Extent::Symmetric(_) | Extent::TwoSides(..) => {
            if !com_valor {
                ui.ctx().request_repaint();
            }
        }
        Extent::ThroughAll => {
            ui.label(RichText::new(tr("atravessa todo o corpo de destino")).weak().small());
        }
        Extent::UpToLast => {
            ui.label(RichText::new(tr("vai até a parede mais distante do corpo nessa direção")).weak().small());
        }
        Extent::UpToNext => {
            ui.label(RichText::new(tr("para na primeira parede do corpo encontrada")).weak().small());
        }
        Extent::UpToSurface(s) => {
            crate::geo_ui::surf_slot(ui, "ate_sup", "Até a superfície", doc, Id(u64::MAX), s, seed);
            ui.label(RichText::new(tr("Selecione uma face na peça ou uma superfície da pasta de geometria e clique em ⊙.")).weak().small());
        }
        Extent::UpTo(p) => {
            plane_combo(ui, "ate_plano", "Até o plano", doc, p, None, Some(crate::slots::plane()));
            ui.label(RichText::new(tr("Crie planos inclinados em Referências › Plano por ângulo.")).weak().small());
        }
    }
}

fn target_combo(ui: &mut egui::Ui, doc: &Document, t: &mut Id) {
    ui.horizontal(|ui| {
        ui.add_sized([96., 18.], egui::Label::new(tr("Coletor")));
        let name = doc.collectors.iter().find(|c| c.id == *t).map(|c| c.name.clone()).unwrap_or("?".into());
        egui::ComboBox::from_id_salt("alvo").selected_text(name).show_ui(ui, |ui| {
            for c in &doc.collectors {
                ui.selectable_value(t, c.id, &c.name);
            }
        });
    });
}

/// Lista "onde é usado" (RF-LNK-022).
fn used_by(ui: &mut egui::Ui, doc: &Document, id: Id, sel: &mut Option<Sel>) {
    let deps = doc.dependents(id);
    if deps.is_empty() {
        return;
    }
    section(ui, &format!("Usado por ({})", deps.len()));
    for d in deps {
        if ui.link(doc.name_of(d)).clicked() {
            *sel = Some(if doc.reference(d).is_some() { Sel::Ref(d) } else { Sel::Feature(d) });
        }
    }
}

/// Painel do que está selecionado. Com um comando aberto, os campos dele se registram em `campos`
/// (B514): o campo ativo recebe o clique do 3D, Tab e Enter andam entre os campos.
pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let sessao = app.session.as_ref().map(|s| s.id).filter(|id| matches!(app.sel, Sel::Feature(x) | Sel::Ref(x) if x == *id));
    let Some(id) = sessao else {
        show_painel(app, ui);
        return;
    };
    crate::campos::inicio(ui.ctx(), id.0, crate::campos::assinatura(&app.picks));
    // ADR 0107: o descritor do comando diz qual campo é o ativo (o widget com esse nome recebe o clique)
    crate::campos::definir_contrato(ui.ctx(), crate::contrato::id_do_ativo_no_doc(&app.open.doc, id));
    crate::campos::definir_ordem(ui.ctx(), crate::contrato::spec_do(&app.open.doc, id).map(|s| s.ordem_tab()).unwrap_or_default());
    show_painel(app, ui);
    app.aplicar_pedidos_da_caixa(ui.ctx());
    if crate::campos::fim(ui.ctx()) {
        // o campo usou o clique: a seleção sai, e o clique seguinte (até no mesmo elemento) chega
        // como novo; as entradas consumidas ficam ocultas, como no preenchimento pelos campos vazios
        app.picks.clear();
        app.open.doc.hide_consumed(id);
        app.scene_dirty = true;
    }
}

fn show_painel(app: &mut App, ui: &mut egui::Ui) {
    let vars = app.vars();
    let mut new_sel = None;
    let mut delete = None;
    let status = match app.sel {
        Sel::Feature(id) => app.status_of(id).cloned(),
        _ => None,
    };
    let sel = app.sel;
    // B419: causa estrutural do erro do comando selecionado, para o código e a sugestão
    let tipo_erro = match (sel, &status) {
        (Sel::Feature(id), Some(Status::Error(_))) => app.result.as_ref().and_then(|r| r.tipos_de_erro(&app.open.doc).get(&id).copied()),
        _ => None,
    };
    let doc_ro = app.open.doc.clone();
    let frozen = app.open.frozen.clone();
    let bodies: Vec<(Id, f64, f64)> = app.result.as_ref().map(|r| r.bodies.iter().map(|b| (b.collector, b.mass.volume, b.mass.area)).collect()).unwrap_or_default();
    let geo: Vec<crate::props_geometria::Geometria> = app.result.as_ref().map(|r| r.bodies.iter().map(crate::props_geometria::Geometria::de).collect()).unwrap_or_default();
    let picked = app.picked_edges();
    let picked_faces = app.picked_faces();
    let session = app.session.as_ref().map(|s| (s.id, s.is_new));
    let mut seed = app.seed(false);
    // ADR 0107: campo com "seguir tangentes" ligado: o clique numa curva leva as vizinhas tangentes
    if let Sel::Ref(cid) | Sel::Feature(cid) = sel {
        if app.open.doc.campos.iter().any(|d| d.dono == cid && d.tangentes) {
            seed.curves = app.chained(std::mem::take(&mut seed.curves));
        }
    }
    // B466: a lista dos campos de curva oferece as curvas e arestas do modelo
    if matches!(sel, Sel::Ref(_)) {
        seed.modelo = std::sync::Arc::new(crate::curvas_modelo::lista(app));
    }
    let ref_err = match sel {
        Sel::Ref(id) => match app.status_of(id) {
            Some(Status::Error(e)) => Some(e.clone()),
            _ => None,
        },
        _ => None,
    };
    let ref_note = match sel {
        Sel::Ref(id) => app.result.as_ref().and_then(|r| r.notes.get(&id).cloned()),
        _ => None,
    };
    let mut sess_act: Option<u8> = None; // 0 = concluir, 1 = cancelar, 2 = abrir
    let tex_names: Vec<String> = app.open.doc.textures.iter().map(|t| t.name.clone()).collect();
    // prévia do PN (B47): só para o documento que ainda não está no projeto
    let pn_info = if app.open.entry.is_none() { app.project.as_ref().map(|p| (p.pn_previa(&app.open.doc).ok(), p.pn_mascara_ativa())) } else { None };
    let info_modelo = app.info_do_modelo();
    let doc = &mut app.open.doc;

    if let Some(rev) = &frozen {
        egui::Frame::NONE.fill(Color32::from_rgb(70, 55, 25)).inner_margin(6.).corner_radius(4.).show(ui, |ui| {
            ui.label(RichText::new(format!("🔒 {} {rev} {}", tr("Revisão"), tr("congelada — somente leitura"))).color(Color32::from_rgb(255, 210, 120)));
        });
    }

    match sel {
        Sel::None => {
            if app.settings.bench == crate::settings::Bench::Chapa {
                crate::theme::titulo_de_painel(ui, tr("Chapa metálica"), egui::TextStyle::Heading);
                ui.label(RichText::new(tr("▭ Parâmetros (espessura, raio, fator K) → sketch → Parede base → abas, bainhas, joggles, estampos e furos flangeados nas arestas e faces. Dobrar/Desdobrar alterna com o planificado.")).weak());
            } else if app.settings.bench == crate::settings::Bench::FormaLivre {
                crate::theme::titulo_de_painel(ui, tr("Forma livre"), egui::TextStyle::Heading);
                ui.label(RichText::new(tr("Escolha uma primitiva e arraste no plano. Depois clique num nó, aresta ou face e puxe as setas: a superfície lisa acompanha a gaiola.")).weak());
            } else if app.settings.bench == crate::settings::Bench::Superficies {
                crate::theme::titulo_de_painel(ui, tr("Superfícies"), egui::TextStyle::Heading);
                ui.label(RichText::new(tr("Wireframe (Referências) → superfícies → operações → Volume para virar sólido. As superfícies ficam na pasta de geometria e servem de entrada para os comandos de sólido.")).weak());
            } else {
                crate::theme::titulo_de_painel(ui, tr("Modelagem Sólida"), egui::TextStyle::Heading);
                ui.label(RichText::new(tr("Escolha um comando na barra ou clique num plano/face na viewport.")).weak());
            }
            ui.add_space(6.);
            ui.label(RichText::new(tr("Atalhos")).strong());
            ui.label(RichText::new(tr("Espaço: vistas · F: ajustar · N: alinhar ao plano · H: ocultar · Esc: limpar seleção")).weak().small());
        }

        Sel::Part => {
            crate::theme::titulo_de_painel(ui, tr("Peça"), egui::TextStyle::Heading);
            ui.horizontal(|ui| {
                ui.add_sized([96., 18.], egui::Label::new(tr("Nome")));
                ui.text_edit_singleline(&mut doc.name);
            });
            section(ui, "Propriedades");
            let p = &mut doc.props;
            ui.horizontal(|ui| {
                ui.add_sized([96., 18.], egui::Label::new(tr("PN")));
                match &pn_info {
                    Some((Some(segs), mascara)) if p.pn.is_empty() => {
                        // cinza enquanto há campo por preencher (hint do campo vazio é cinza)
                        let hint = fenkra_project::pn::texto(segs);
                        let r = ui.add(egui::TextEdit::singleline(&mut p.pn).hint_text(hint));
                        let exemplo = fenkra_project::pn::exemplo(mascara).unwrap_or_default();
                        r.on_hover_text(format!(
                            "{}: {}
{}: {}
{}",
                            tr("Máscara"),
                            mascara,
                            tr("Exemplo"),
                            exemplo,
                            tr("Vazio = automático. A prévia em cinza vira definitiva ao salvar no projeto.")
                        ));
                        let faltam: Vec<&str> = segs.iter().filter(|x| !x.preenchido).map(|x| x.texto.as_str()).collect();
                        if !faltam.is_empty() {
                            ui.label(RichText::new(format!("{} {}", tr("falta preencher:"), faltam.join(", "))).weak().small());
                        }
                    }
                    _ => {
                        ui.text_edit_singleline(&mut p.pn);
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.add_sized([96., 18.], egui::Label::new(tr("Descrição")));
                ui.text_edit_singleline(&mut p.description);
            });
            ui.horizontal(|ui| {
                ui.add_sized([96., 18.], egui::Label::new(tr("Material")));
                egui::ComboBox::from_id_salt("mat").selected_text(p.material.clone()).show_ui(ui, |ui| {
                    for m in fenkra_core::materiais::MATERIAIS {
                        ui.selectable_value(&mut p.material, m.nome.to_string(), m.nome);
                    }
                });
            });
            // B408: nome que veio de arquivo ou importação e não está na tabela: a massa cai na
            // densidade padrão, e isso não pode passar calado
            if fenkra_core::materiais::aviso_fora_da_tabela(&p.material).is_some() {
                ui.label(RichText::new(format!("⚠ {}", tr("Material fora da tabela: a massa usa a densidade padrão (7,85 g/cm³). Escolha um da lista."))).color(crate::theme::st_warn()).small());
            }
            ui.horizontal(|ui| {
                ui.add_sized([96., 18.], egui::Label::new(tr("Tipo")));
                egui::ComboBox::from_id_salt("tipo").selected_text(p.part_type.label()).show_ui(ui, |ui| {
                    for t in PartType::ALL {
                        ui.selectable_value(&mut p.part_type, t, t.label());
                    }
                });
            });
            section(ui, "Projeto estrutural");
            ui.horizontal(|ui| {
                ui.add_sized([96., 18.], egui::Label::new(tr("Barra máx.")));
                let r = ui.add(egui::TextEdit::singleline(&mut p.stock_length).desired_width(80.).hint_text(tr("sem limite")));
                crate::ui_ext::wheel_text(ui, &r, &mut p.stock_length);
                ui.label("mm");
            })
            .response
            .on_hover_text(tr("Comprimento da matéria-prima (ex.: 6000). Membros maiores avisam que precisam de emenda, também na lista de corte."));
            section(ui, "Propriedades personalizadas");
            let mut remove = None;
            for (i, (k, v)) in p.custom.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(k).desired_width(96.));
                    ui.add(egui::TextEdit::singleline(v).desired_width(140.));
                    if ui.small_button(tr("✖")).clicked() {
                        remove = Some(i);
                    }
                });
            }
            if let Some(i) = remove {
                p.custom.remove(i);
            }
            if ui.button(tr("➕ Propriedade")).clicked() {
                p.custom.push((format!("Campo{}", p.custom.len() + 1), String::new()));
            }
            section(ui, "Propriedades de massa");
            for (cid, vol, area) in &bodies {
                let name = doc.collectors.iter().find(|c| c.id == *cid).map(|c| c.name.clone()).unwrap_or_default();
                ui.label(format!("{name}: {}", crate::app::loc(format!("{:.1} cm³ · {:.1} cm² · {}", vol / 1000., area / 100., crate::massa_fmt::texto_kg(1e6, fenkra_core::materiais::massa_kg(doc, *cid, *vol), true)))));
            }
            if bodies.is_empty() {
                ui.label(RichText::new(tr("sem corpos")).weak());
            }
            section(ui, "Pegada de carbono do material");
            let volumes: Vec<_> = bodies.iter().map(|(cid, vol, _)| (*cid, *vol)).collect();
            crate::carbono_ui::quadro(ui, doc, &volumes);
            // B336: o que antes ficava no canto da viewport
            section(ui, "Propriedades de geometria");
            for ((cid, _, _), g) in bodies.iter().zip(&geo) {
                let name = doc.collectors.iter().find(|c| c.id == *cid).map(|c| c.name.clone()).unwrap_or_default();
                ui.label(format!("{name}: {} {} · {} {} · {} {}", g.faces, tr("faces"), g.arestas, tr("arestas"), g.vertices, tr("vértices"))).on_hover_text(tr("Contagens do corpo calculado; a caixa envolve a malha de exibição."));
                ui.label(RichText::new(format!("{}: {} {}", tr("malha"), g.triangulos, tr("triângulos da malha"))).weak().small());
                if let Some(d) = g.dimensoes() {
                    ui.label(RichText::new(format!("{}: {}", tr("caixa envolvente"), crate::app::loc(format!("{:.2} × {:.2} × {:.2} mm", d[0], d[1], d[2])))).weak().small());
                }
            }
            section(ui, "Aparência da peça");
            ui.label(RichText::new(tr("Sobrepõe a cor dos coletores; comandos com aparência própria têm prioridade.")).weak().small());
            let tex: Vec<String> = doc.textures.iter().map(|t| t.name.clone()).collect();
            appearance_opt(ui, "ap_peca", &mut doc.appearance, &tex);
            section(ui, "Texturas da peça");
            crate::texturas_prontas::amostras(ui, doc);
            let mut del = None;
            for (i, t) in doc.textures.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(&t.name);
                    { let __r = ui.add(crate::ui_ext::dv(&mut t.scale).range(0.1..=10000.).speed(1.).suffix(" mm")); crate::ui_ext::wheel(ui, &__r, &mut t.scale); __r }
                        .on_hover_text(tr("tamanho de uma repetição da imagem"));
                    if ui.small_button("✖").clicked() {
                        del = Some(i);
                    }
                });
            }
            if let Some(i) = del {
                doc.textures.remove(i);
            }
            if doc.textures.len() < 8 && ui.button(tr("🖼 Adicionar imagem…")).clicked() {
                if let Some(p) = crate::dialogo_dono::novo().add_filter("Imagem", &["png", "jpg", "jpeg"]).pick_file() {
                    let name = p.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                    doc.textures.push(TextureRef { name, path: p.to_string_lossy().to_string(), scale: 50. });
                }
            }
            ui.label(RichText::new(tr("Projetada nos três planos (triplanar) e multiplicada pela cor: use branco para a imagem pura.")).weak().small());
            // B434: o que saiu da barra de baixo (recálculo, kernel, objeto em trabalho) mora aqui
            section(ui, "Informações do modelo");
            egui::Grid::new("info_do_modelo").num_columns(2).show(ui, |ui| {
                for (k, v) in &info_modelo {
                    ui.label(RichText::new(k).weak());
                    ui.label(v);
                    ui.end_row();
                }
            });
        }

        Sel::Origin(o) => {
            ui.heading(format!("{} {} {}", tr("Plano"), plane_name(o), tr("da Origem")));
            ui.label(RichText::new(tr("Os elementos da Origem são fixos: não podem ser apagados nem movidos.")).weak());
            ui.add_space(6.);
            ui.label(tr("Use os botões ✏ Sketch ou ▱ Plano para criar a partir deste plano."));
            used_by_origin(ui, &doc_ro, o, &mut new_sel);
        }

        Sel::Ref(id) => {
            let names: Vec<String> = doc.params.iter().map(|p| p.name.clone()).chain(doc.features.iter().map(|f| f.name.clone())).collect();
            let Some(r) = doc.references.iter_mut().find(|r| r.id == id) else {
                ui.label(tr("Referência não existe mais."));
                return;
            };
            // B608: ponto, linha, plano e superfície num fluxo só; em abas o painel abria em "Elemento",
            // só com o título, e as entradas ficavam escondidas na aba "Definição"
            tabs_begin(ui, ("elemento", format!("{:?}", crate::geo_ui::GeoKind::of(&r.kind))));
            sem_abas();
            crate::geo_ui::panel(ui, &doc_ro, r, &vars, &seed, ref_err.as_deref(), ref_note.as_ref());
            section(ui, "Nome e exibição");
            ui.horizontal(|ui| {
                ui.add_sized([96., 18.], egui::Label::new(tr("Nome (variável)")));
                let mut n = r.name.clone();
                if ui.text_edit_singleline(&mut n).changed() && !n.is_empty() && !names.contains(&n) {
                    r.name = n;
                }
            });
            ui.label(RichText::new(tr("O nome é a variável referenciável; os comandos apontam para o elemento, então renomear não quebra nada.")).weak().small());
            crate::editor::check(ui, &mut r.visible, "visível");
            if r.kind.class() != RefClass::Surface && !matches!(r.kind, RefKind::Linked { .. }) {
                crate::editor::check(ui, &mut r.published, "📤 publicar (outras peças podem usar por link)");
            }
            ui.add_space(4.);
            ui.label(RichText::new(tr("Trocar uma entrada redireciona a variável: tudo que usa este elemento se atualiza.")).weak().small());
            section(ui, "Relações");
            used_by(ui, &doc_ro, id, &mut new_sel);
            ui.add_space(8.);
            if ui.button(tr("🗑 Apagar…")).clicked() {
                delete = Some(id);
            }
            tabs_end(ui);
        }

        Sel::Params => {
            params_table(ui, doc, &vars, &mut app_toast_sink());
            crate::tabela_projeto_ui::tabela_projeto(ui, doc);
        }
        Sel::Pmi(id) => {
            crate::pmi_ui::panel(app, ui, id);
        }

        Sel::Collector(id) => {
            let active = doc.active_collector == id;
            let users: Vec<String> = doc.features.iter().filter(|f| f.target == id && !matches!(f.kind, FeatureKind::Sketch(_))).map(|f| f.name.clone()).collect();
            let Some(c) = doc.collectors.iter_mut().find(|c| c.id == id) else { return };
            ui.heading(tr("Coletor de corpos"));
            ui.horizontal(|ui| {
                ui.add_sized([96., 18.], egui::Label::new(tr("Nome")));
                ui.text_edit_singleline(&mut c.name);
            });
            let mut a = Appearance { color: c.color, finish: c.finish, texture: c.texture };
            appearance_fields(ui, "ap_col", &mut a, &tex_names);
            c.color = a.color;
            c.finish = a.finish;
            c.texture = a.texture;
            crate::editor::check(ui, &mut c.visible, "visível");
            if active {
                ui.label(RichText::new(tr("✔ coletor ativo: novos comandos atuam nele")).color(Color32::from_rgb(140, 210, 140)));
            } else if ui.button(tr("Tornar ativo")).clicked() {
                doc.active_collector = id;
            }
            section(ui, &format!("Comandos neste coletor ({})", users.len()));
            for u in users {
                ui.label(format!("• {u}"));
            }
        }

        Sel::Folder(id) => {
            let Some(f) = doc.folders.iter_mut().find(|f| f.id == id) else { return };
            ui.heading(tr("Pasta"));
            ui.horizontal(|ui| {
                ui.add_sized([96., 18.], egui::Label::new(tr("Nome")));
                ui.text_edit_singleline(&mut f.name);
            });
            ui.label(RichText::new(tr("Pastas só organizam a árvore: não mudam a ordem de execução.")).weak());
            let items: Vec<String> = doc.features.iter().filter(|g| g.folder == Some(id)).map(|g| g.name.clone()).collect();
            section(ui, &format!("Conteúdo ({})", items.len()));
            for i in items {
                ui.label(format!("• {i}"));
            }
            ui.add_space(8.);
            if ui.button(tr("Remover pasta (mantém os comandos)")).clicked() {
                doc.remove_folder(id);
                new_sel = Some(Sel::None);
            }
        }

        Sel::Feature(id) if session.map(|s| s.0) != Some(id) && !matches!(doc.feature(id).map(|f| &f.kind), Some(FeatureKind::Sketch(_))) => {
            // resumo limpo: o comando só abre para edição com duplo clique / Editar
            let Some(f) = doc.feature_mut(id) else { return };
            ui.heading(format!("{} {}", f.kind.icon(), f.name));
            ui.label(RichText::new(tr(crate::arvore_nomes::tipo_legivel(f.kind.type_name()))).weak());
            match &status {
                Some(Status::Error(m)) => {
                    ui.label(RichText::new(format!("✖ {}", crate::i18n::tr_msg(&m).to_string())).color(crate::theme::st_err()));
                    let d = crate::erro_acao::diagnosticar(tipo_erro, &f.name, m);
                    sugestao_do_erro(ui, d.codigo, d.sugestao);
                    crate::ajudar::botao(ui, f.kind.type_name(), m);
                }
                Some(Status::Warning(m)) => {
                    ui.label(RichText::new(format!("⚠ {}", crate::i18n::tr_msg(&m).to_string())).color(crate::theme::st_warn()));
                    crate::ajudar::botao(ui, f.kind.type_name(), m);
                }
                _ => {}
            }
            ui.add_space(6.);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(RichText::new(tr("✏ Editar")).strong()).min_size(egui::vec2(110., 28.))).clicked() {
                    sess_act = Some(2);
                }
                let mut vis = !f.hidden;
                if crate::editor::check(ui, &mut vis, "visível").changed() {
                    f.hidden = !vis;
                }
                crate::editor::check(ui, &mut f.suppressed, "suprimido");
            });
            crate::param_ui::suprimir_se(ui, &mut f.suppress_if, &doc_ro);
            ui.label(RichText::new(tr("Duplo clique na árvore também abre a edição.")).weak().small());
            used_by(ui, &doc_ro, id, &mut new_sel);
        }

        Sel::Feature(id) => {
            let Some(idx) = doc.feature_index(id) else {
                ui.label(tr("Comando não existe mais."));
                return;
            };
            // B435: o painel do comando mostra só suporte, modo, parâmetros e avançado. Nome, suprimido,
            // aparência, "suprimir quando" e o quadro de entradas completas estão em Propriedades
            // (`bloco_comum`). Aqui fica só o aviso que pede ação.
            match &status {
                Some(Status::Error(m)) => {
                    ui.label(RichText::new(format!("✖ {}", crate::i18n::tr_msg(&m).to_string())).color(crate::theme::st_err()).small());
                    let d = crate::erro_acao::diagnosticar(tipo_erro, &doc.features[idx].name, m);
                    sugestao_do_erro(ui, d.codigo, d.sugestao);
                    crate::ajudar::botao(ui, doc.features[idx].kind.type_name(), m);
                }
                Some(Status::Warning(m)) => {
                    ui.label(RichText::new(format!("⚠ {}", crate::i18n::tr_msg(&m).to_string())).color(crate::theme::st_warn()).small());
                    crate::ajudar::botao(ui, doc.features[idx].kind.type_name(), m);
                }
                // B459: comando que ainda espera uma entrada fica inativo sem ser "suprimido": a faixa
                // de entradas logo abaixo pede o que falta
                Some(Status::Inactive) if !crate::slots::feature_incomplete(&doc.features[idx].kind) => {
                    ui.label(RichText::new(tr("inativo (suprimido ou depois do marcador)")).weak().small());
                }
                _ => {}
            }
            let _ = &tex_names;
            let mut target = doc.features[idx].target;
            let mut kind = doc.features[idx].kind.clone();
            // o quadro de entradas só aparece enquanto pede algo: campo por preencher ou corpo por escolher
            if session.map(|s| s.0) == Some(id) && crate::entradas::pede_atencao(&kind) {
                crate::entradas::faixa(ui, id, &kind, false);
            }
            tabs_begin_comando(ui, kind.type_name());
            crate::campo_unico::publicar(ui.ctx(), &seed);
            feature_ui(ui, &doc_ro, idx, id, &mut kind, &mut target, &vars, doc, &picked, &picked_faces, &seed);
            let criou = crate::entrada_ui::resolver(ui.ctx(), doc, id, &mut kind);
            if let FeatureKind::SmCut(c) = &kind {
                sm_cut_projecao(ui, doc, id, c.sketch);
            }
            let f = &mut doc.features[idx];
            if f.kind != kind {
                f.kind = kind;
            }
            f.target = target;
            if criou {
                doc.hide_consumed(id);
            }
            let f = &mut doc.features[idx];
            // B90: o nome automático do furo acompanha os valores ("Furo M8 roscado x 20"); nome escolhido à mão fica
            if let FeatureKind::Hole(h) = &f.kind {
                if fenkra_solidos::furo_norma::nome_e_automatico(&f.name) {
                    let novo = fenkra_solidos::furo_norma::nome_do_furo(h, &vars);
                    if novo != f.name {
                        f.name = novo;
                    }
                }
            }

            section(ui, "Relações");
            used_by(ui, &doc_ro, id, &mut new_sel);
            if matches!(doc.features[idx].kind, FeatureKind::Sketch(_)) {
                replace_all(ui, doc, id);
            }
            ui.add_space(6.);
            ui.horizontal(|ui| {
                if ui.button(tr("Propriedades…")).on_hover_text(tr("Nome, estado, suprimido, suprimir quando, aparência e o quadro de entradas deste recurso")).clicked() {
                    ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique("fenkra_props"), id));
                }
                if ui.button(tr("🗑 Apagar…")).clicked() {
                    delete = Some(id);
                }
            });
            tabs_end(ui);
        }
    }

    if let Some(s) = new_sel {
        app.sel = s;
    }
    aplicar_acao(app, sess_act, sel);
    if let Some(id) = ui.ctx().data_mut(|m| {
        let k = egui::Id::unique("fenkra_editar_sketch");
        let v = m.get_temp::<Id>(k);
        m.remove::<Id>(k);
        v
    }) {
        app.begin_sketch(id);
    }
    if let Some(id) = delete {
        app.ask_delete(id);
    }
}

/// O bloco comum a todo recurso (B435): tipo, nome, selo de estado, suprimido, visível (sketch) e
/// "suprimir quando". Saiu do painel de cada comando e mora em Propriedades. `nomes`: os nomes já
/// usados por parâmetros e referências, que o recurso não pode repetir.
pub fn bloco_comum(ui: &mut egui::Ui, f: &mut Feature, nomes: &[String], status: Option<&Status>, doc_ro: &Document) {
    // B459: sem a entrada escolhida o comando fica inativo, mas não "suprimido"
    let pendente = crate::slots::feature_incomplete(&f.kind);
    egui::Frame::NONE.fill(ui.visuals().faint_bg_color).corner_radius(12.).inner_margin(10.).show(ui, |ui| {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(38., 38.), egui::Sense::hover());
            let acc = crate::theme::accent(ui.visuals());
            ui.painter().rect_filled(r, 9., acc.gamma_multiply(0.18));
            ui.painter().rect_stroke(r, 9., egui::Stroke::new(1., acc.gamma_multiply(0.5)), egui::StrokeKind::Inside);
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, f.kind.icon(), egui::FontId::proportional(22.), acc);
            ui.vertical(|ui| {
                ui.label(RichText::new(tr(crate::arvore_nomes::tipo_legivel(f.kind.type_name()))).size(17.).strong());
                let mut n = f.name.clone();
                if ui.add(egui::TextEdit::singleline(&mut n).desired_width(150.)).changed() && nome_serve(&n, nomes) {
                    f.name = n;
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                let (t, c) = match status {
                    Some(Status::Error(_)) => ("ERRO", crate::theme::st_err()),
                    Some(Status::Warning(_)) => ("AVISO", crate::theme::st_warn()),
                    Some(Status::Inactive) if pendente => ("A ESCOLHER", crate::theme::st_warn()),
                    Some(Status::Inactive) => ("INATIVO", ui.visuals().weak_text_color()),
                    _ => ("OK", crate::theme::st_ok()),
                };
                status_chip(ui, tr(t), c);
            });
        });
        match status {
            Some(Status::Error(m)) => {
                ui.label(RichText::new(crate::i18n::tr_msg(&m).to_string()).color(crate::theme::st_err()).small());
            }
            Some(Status::Warning(m)) => {
                ui.label(RichText::new(crate::i18n::tr_msg(&m).to_string()).color(crate::theme::st_warn()).small());
            }
            Some(Status::Inactive) if pendente => {
                ui.label(RichText::new(tr("aguardando a escolha das entradas")).weak().small());
            }
            Some(Status::Inactive) => {
                ui.label(RichText::new(tr("inativo (suprimido ou depois do marcador)")).weak().small());
            }
            _ => {}
        }
    });
    ui.horizontal(|ui| {
        check(ui, &mut f.suppressed, "suprimido");
        // só sketches têm olho próprio; sólidos aparecem pelo corpo (última feature)
        if matches!(f.kind, FeatureKind::Sketch(_)) {
            let mut vis = !f.hidden;
            if check(ui, &mut vis, "visível").changed() {
                f.hidden = !vis;
            }
        }
    });
    crate::param_ui::suprimir_se(ui, &mut f.suppress_if, doc_ro);
}

/// O nome novo de um recurso vale se não está vazio e não repete parâmetro nem referência.
pub fn nome_serve(novo: &str, nomes: &[String]) -> bool {
    !novo.is_empty() && !nomes.iter().any(|n| n == novo)
}

/// Concluir, Cancelar e Excluir fora da rolagem: ficam à vista em comando de qualquer tamanho.
pub fn barra_fixa(app: &mut App, ui: &mut egui::Ui) {
    let sel = app.sel;
    let aberto = app.session.as_ref().map(|s| s.id);
    let editando = match sel {
        Sel::Ref(id) if app.open.doc.reference(id).is_some() => aberto == Some(id),
        Sel::Feature(id) if aberto == Some(id) => true,
        _ => return,
    };
    let mut acao = None;
    let caixas = aberto.map(|id| crate::campos::caixas(ui.ctx(), id.0)).unwrap_or_default();
    // a linha do que fazer agora fica só na faixa da vista (uma instrução por vez, B601)
    let (motivo, _) = app.andamento_do_comando(&caixas);
    command_bar(ui, editando, crate::continuar::pode(app), motivo.as_deref(), &mut acao);
    aplicar_acao(app, acao, sel);
}

fn aplicar_acao(app: &mut App, sess_act: Option<u8>, sel: Sel) {
    match (sess_act, sel) {
        (Some(0), _) if app.session.is_some() => app.confirmar_sessao(),
        (Some(4), _) => app.confirmar_e_continuar(),
        (Some(0), _) => app.sel = Sel::None,
        (Some(1), _) => app.cancel_session(),
        // excluir: comando novo some (como cancelar); existente pede confirmação dos dependentes
        (Some(3), Sel::Feature(id) | Sel::Ref(id)) => {
            if app.session.as_ref().is_some_and(|s| s.is_new && s.id == id) {
                app.cancel_session();
            } else {
                app.session = None;
                app.ask_delete(id);
            }
        }
        (Some(2), Sel::Feature(id) | Sel::Ref(id)) => app.start_session(id, false, None),
        _ => {}
    }
}

/// Barra do comando aberto: Concluir (Enter), Cancelar (Esc, só em edição) e Excluir.
fn command_bar(ui: &mut egui::Ui, editing: bool, continuar: bool, motivo: Option<&str>, act: &mut Option<u8>) {
    use crate::barra_comando::Acao;
    *act = crate::barra_comando::desenhar(ui, editing, continuar, motivo).map(|a| match a {
        Acao::Concluir => 0,
        Acao::Cancelar => 1,
        Acao::Excluir => 3,
        Acao::Continuar => 4,
    });
}

/// Cor + acabamento + predefinições.
pub(crate) fn appearance_fields(ui: &mut egui::Ui, id: &str, a: &mut Appearance, tex: &[String]) {
    if !tex.is_empty() {
        ui.horizontal(|ui| {
            ui.add_sized([96., 18.], egui::Label::new(tr("Textura")));
            let cur = a.texture.and_then(|t| tex.get(t as usize)).cloned().unwrap_or_else(|| tr("sem textura").to_string());
            egui::ComboBox::from_id_salt((id, "tex")).selected_text(cur).show_ui(ui, |ui| {
                ui.selectable_value(&mut a.texture, None, tr("sem textura"));
                for (i, n) in tex.iter().enumerate() {
                    ui.selectable_value(&mut a.texture, Some(i as u8), n);
                }
            });
        });
    }
    ui.horizontal(|ui| {
        ui.add_sized([96., 18.], egui::Label::new(tr("Cor")));
        ui.color_edit_button_srgb(&mut a.color);
        egui::ComboBox::from_id_salt((id, "acab")).selected_text(a.finish.label()).show_ui(ui, |ui| {
            for f in Finish::ALL {
                ui.selectable_value(&mut a.finish, f, f.label());
            }
        });
    });
    ui.horizontal_wrapped(|ui| {
        for (name, p) in APPEARANCE_PRESETS {
            let c = Color32::from_rgb(p.color[0], p.color[1], p.color[2]);
            if ui.add(egui::Button::new(RichText::new(tr("■")).color(c)).small()).on_hover_text(name).clicked() {
                *a = p;
            }
        }
    });
    color_table(ui, id, &mut a.color);
    ui.horizontal(|ui| {
        if ui.small_button(tr("📋 Copiar aparência")).clicked() {
            *crate::palette::CLIP.lock().unwrap() = Some(*a);
        }
        let clip = *crate::palette::CLIP.lock().unwrap();
        if ui.add_enabled(clip.is_some(), egui::Button::new(tr("📋 Colar aparência")).small()).clicked() {
            if let Some(c) = clip {
                *a = c;
            }
        }
    });
}

/// Tabela de cores: padrões RAL com nome e as cores salvas pelo usuário (com nome).
pub(crate) fn color_table(ui: &mut egui::Ui, id: &str, color: &mut [u8; 3]) {
    let name_of = |c: [u8; 3]| {
        crate::palette::RAL.iter().find(|(_, x)| *x == c).map(|(n, _)| n.to_string())
            .or_else(|| crate::palette::USER.lock().unwrap().iter().find(|(_, x)| *x == c).map(|(n, _)| n.clone()))
    };
    ui.horizontal(|ui| {
        ui.add_sized([96., 18.], egui::Label::new(tr("Tabela")));
        egui::ComboBox::from_id_salt((id, "tabela_cores")).selected_text(name_of(*color).unwrap_or_else(|| tr("— escolher —").to_string())).width(crate::ui_ext::largura_lista(ui, 170.)).truncate().show_ui(ui, |ui| {
            let swatch = |ui: &mut egui::Ui, n: &str, c: [u8; 3], cur: &mut [u8; 3]| {
                ui.horizontal_wrapped(|ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(14., 14.), egui::Sense::hover());
                    ui.painter().rect_filled(r, 2., Color32::from_rgb(c[0], c[1], c[2]));
                    if ui.selectable_label(*cur == c, n).clicked() {
                        *cur = c;
                    }
                });
            };
            let user = crate::palette::USER.lock().unwrap().clone();
            if !user.is_empty() {
                ui.label(RichText::new(tr("Minhas cores")).strong());
                for (n, c) in &user {
                    swatch(ui, n, *c, color);
                }
                ui.separator();
            }
            ui.label(RichText::new(tr("RAL clássico")).strong());
            for (n, c) in crate::palette::RAL {
                swatch(ui, n, c, color);
            }
        });
    });
    // salvar a cor atual com um nome (fica nas preferências)
    let key = egui::Id::unique(("nome_cor", id));
    let mut name: String = ui.ctx().data(|m| m.get_temp(key)).unwrap_or_default();
    ui.horizontal(|ui| {
        ui.add_space(100.);
        ui.add(egui::TextEdit::singleline(&mut name).hint_text(tr("nome da cor")).desired_width(110.));
        if ui.add_enabled(!name.trim().is_empty(), egui::Button::new(tr("＋ Salvar cor")).small()).clicked() {
            let mut u = crate::palette::USER.lock().unwrap();
            u.retain(|(n, _)| n != name.trim());
            u.push((name.trim().to_string(), *color));
            *crate::palette::DIRTY.lock().unwrap() = true;
            name.clear();
        }
    });
    ui.ctx().data_mut(|m| m.insert_temp(key, name));
}

/// Aparência opcional (com botão para aplicar/remover).
pub(crate) fn appearance_opt(ui: &mut egui::Ui, id: &str, a: &mut Option<Appearance>, tex: &[String]) {
    match a {
        Some(ap) => {
            appearance_fields(ui, id, ap, tex);
            if ui.small_button(tr("remover aparência")).clicked() {
                *a = None;
            }
        }
        None => {
            if ui.button(tr("🎨 Definir aparência")).clicked() {
                *a = Some(APPEARANCE_PRESETS[0].1);
            }
        }
    }
}

/// Ninguém consome as mensagens aqui; erros de nome aparecem no próprio campo.
fn app_toast_sink() -> Vec<String> {
    vec![]
}

fn used_by_origin(ui: &mut egui::Ui, doc: &Document, o: OriginPlane, sel: &mut Option<Sel>) {
    let users: Vec<&Feature> = doc.features.iter().filter(|f| matches!(&f.kind, FeatureKind::Sketch(s) if s.plane == PlaneRef::Origin(o))).collect();
    let refs: Vec<&RefElement> = doc.references.iter().filter(|r| matches!(&r.kind, RefKind::OffsetPlane { base, .. } if *base == PlaneRef::Origin(o))).collect();
    if users.is_empty() && refs.is_empty() {
        return;
    }
    section(ui, "Usado por");
    for f in users {
        if ui.link(&f.name).clicked() {
            *sel = Some(Sel::Feature(f.id));
        }
    }
    for r in refs {
        if ui.link(&r.name).clicked() {
            *sel = Some(Sel::Ref(r.id));
        }
    }
}

/// Substituir referência em todos os usuários (RF-NUC-021).
fn replace_all(ui: &mut egui::Ui, doc: &mut Document, id: Id) {
    let users = doc.dependents(id);
    if users.is_empty() {
        return;
    }
    let others: Vec<(Id, String)> = doc.features.iter().filter(|f| f.id != id && matches!(f.kind, FeatureKind::Sketch(_))).map(|f| (f.id, f.name.clone())).collect();
    if others.is_empty() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Substituir em todos os usuários por"));
        egui::ComboBox::from_id_salt("subst_all").selected_text("…").show_ui(ui, |ui| {
            for (o, n) in others {
                if ui.selectable_label(false, n).clicked() {
                    let _ = doc.replace_reference(id, o);
                }
            }
        });
    });
}

fn params_table(ui: &mut egui::Ui, doc: &mut Document, vars: &Vars, _sink: &mut Vec<String>) {
    ui.heading(tr("Parâmetros"));
    ui.label(RichText::new(tr("Expressões: + − × ÷ ^, sin cos tan sqrt abs min max round if(cond; a; b), pi. Ângulos em graus.")).weak().small());
    ui.add_space(4.);
    let mut rename: Option<(Id, String)> = None;
    let mut remove = None;
    let det_key = egui::Id::new("param_detalhes");
    let det: Option<Id> = ui.ctx().data(|d| d.get_temp(det_key));
    let mut det_novo = det;
    let avisos = doc.avisos_param();
    // coluna estreita: cada parâmetro em duas linhas, sem espremer nem cortar
    let estreito = ui.available_width() < 400.;
    egui::Grid::new(("params", estreito)).striped(!estreito).num_columns(if estreito { 3 } else { 7 }).show(ui, |ui| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        ui.label(RichText::new(tr("Nome")).strong());
        ui.label(RichText::new(tr("Expressão")).strong());
        ui.label(RichText::new(tr("Unid.")).strong());
        if !estreito {
            ui.label(RichText::new(tr("Valor")).strong());
            ui.label(RichText::new(tr("📤")).strong()).on_hover_text(tr("publicado: outras peças podem usar por link"));
            ui.label(tr(""));
            ui.label(tr(""));
        }
        ui.end_row();
        for p in &mut doc.params {
            let mut n = p.name.clone();
            let r = ui.add(egui::TextEdit::singleline(&mut n).desired_width(70.));
            if r.changed() {
                rename = Some((p.id, n));
            }
            crate::param_ui::editar_expr(ui, p);
            egui::ComboBox::from_id_salt(("un", p.id.0)).width(40.).selected_text(match p.unit {
                Unit::Comprimento => "mm",
                Unit::Angulo => "°",
                Unit::Numero => "—",
            }).show_ui(ui, |ui| {
                ui.selectable_value(&mut p.unit, Unit::Comprimento, tr("mm"));
                ui.selectable_value(&mut p.unit, Unit::Angulo, tr("°"));
                ui.selectable_value(&mut p.unit, Unit::Numero, tr("—"));
            });
            if estreito {
                ui.end_row();
            }
            ui.horizontal(|ui| {
                match crate::param_ui::valor_texto(p, vars) {
                    Some(v) => ui.label(v),
                    None => ui.label(RichText::new(tr("⚠")).color(crate::theme::st_err())),
                };
                if let Some(m) = crate::param_ui::avisos_do_param_texto(&avisos, p.id) {
                    ui.label(RichText::new("⚠").color(crate::theme::st_warn())).on_hover_text(crate::i18n::tr_msg(&m).to_string());
                }
            });
            let mut resto = |ui: &mut egui::Ui| {
            ui.checkbox(&mut p.published, if estreito { "📤" } else { "" }).on_hover_text(tr("publicado: outras peças podem usar por link"));
            if ui.selectable_label(det == Some(p.id), "⚙").on_hover_text(tr("Detalhes do parâmetro: tipo, unidade, limites, checagem e opções")).clicked() {
                det_novo = if det == Some(p.id) { None } else { Some(p.id) };
            }
            if ui.small_button(tr("✖")).clicked() {
                remove = Some(p.id);
            }
            };
            if estreito {
                ui.horizontal(|ui| resto(ui));
            } else {
                resto(ui);
            }
            ui.end_row();
        }
    });
    if let Some(p) = det.and_then(|id| doc.params.iter_mut().find(|p| p.id == id)) {
        crate::param_ui::detalhes(ui, p);
    }
    ui.ctx().data_mut(|d| {
        if let Some(id) = det_novo {
            d.insert_temp(det_key, id);
        } else {
            d.remove::<Id>(det_key);
        }
    });
    if let Some((id, n)) = rename {
        // renomeia reescrevendo todas as expressões que usam o parâmetro
        let _ = doc.rename_param(id, &n);
    }
    if let Some(id) = remove {
        let name = doc.params.iter().find(|p| p.id == id).map(|p| p.name.clone()).unwrap_or_default();
        let mut used = false;
        let mut probe = doc.clone();
        probe.for_each_expr(|e| {
            if rename_ident(e, &name, "\u{1}") != *e {
                used = true
            }
        });
        if used {
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("param_used"), name));
        } else {
            doc.params.retain(|p| p.id != id);
        }
    }
    if let Some(n) = ui.ctx().data(|d| d.get_temp::<String>(egui::Id::unique("param_used"))) {
        ui.label(RichText::new(format!("'{n}' {}", tr("está em uso em expressões e não pode ser removido."))).color(crate::theme::st_warn()));
    }
    ui.add_space(6.);
    if ui.button(tr("➕ Parâmetro")).clicked() {
        let n = (1..).map(|i| format!("P{i}")).find(|n| !doc.params.iter().any(|p| &p.name == n)).unwrap();
        let _ = doc.add_param(&n, "10", Unit::Comprimento);
    }
}

/// Botão do recorte de chapa: desenha o contorno da planificada, como linhas de construção, dentro
/// do sketch do recorte, para cotar contra ele (projeção ortogonal no plano do sketch).
fn sm_cut_projecao(ui: &mut egui::Ui, doc: &mut Document, id: Id, sketch: Id) {
    let key = egui::Id::new(("sm_cut_proj", id.0));
    if ui.button(tr("⌗ Projetar a planificada no sketch")).on_hover_text(tr("Desenha o contorno da planificada como linhas de construção no sketch do recorte, para cotar contra ele.")).clicked() {
        let msg = match fenkra_solidos::contorno_planificado_no_sketch(doc, id) {
            Ok(loops) => {
                let ids: Vec<Id> = (0..loops.iter().map(|l| l.len() * 2).sum::<usize>()).map(|_| doc.alloc()).collect();
                let mut ids = ids.into_iter();
                let mut al = || ids.next().unwrap_or(Id(0));
                match doc.feature_mut(sketch).map(|f| &mut f.kind) {
                    Some(FeatureKind::Sketch(s)) => {
                        for l in &loops {
                            // polilinha fechada: sem repetir o ponto final
                            let pts: Vec<[f64; 2]> = if l.len() > 1 && l.first() == l.last() { l[..l.len() - 1].to_vec() } else { l.clone() };
                            let ps: Vec<Id> = pts.iter().map(|p| s.data.add_point(&mut al, p[0], p[1])).collect();
                            for i in 0..ps.len() {
                                s.data.add_curve(&mut al, fenkra_core::sketch::Curve::Line { a: ps[i], b: ps[(i + 1) % ps.len()] }, true);
                            }
                        }
                        String::new()
                    }
                    _ => tr("O sketch do recorte não está disponível.").to_string(),
                }
            }
            Err(m) => m,
        };
        ui.ctx().data_mut(|d| d.insert_temp(key, msg));
    }
    if let Some(m) = ui.ctx().data(|d| d.get_temp::<String>(key)).filter(|m| !m.is_empty()) {
        ui.label(RichText::new(crate::i18n::tr_msg(&m).to_string()).color(crate::theme::st_err()).small());
    }
}

#[allow(clippy::too_many_arguments)]
fn feature_ui(
    ui: &mut egui::Ui,
    doc: &Document,
    idx: usize,
    id: Id,
    kind: &mut FeatureKind,
    target: &mut Id,
    vars: &Vars,
    live: &mut Document,
    picked: &[[f64; 3]],
    picked_faces: &[[f64; 3]],
    seed: &crate::geo_ui::Seed,
) {
    if crate::feat_ui::panel(ui, doc, idx, id, kind, vars, picked_faces, seed) {
        // ADR 0107: cada painel desenha o seu "⇄ Inverter direção" (o widget padrão) no lugar certo da
        // seção; aqui não entra um segundo botão (pendências das ondas 1 e 2)
        target_combo(ui, doc, target);
        return;
    }
    match kind {
        FeatureKind::Sketch(s) => {
            section(ui, "Plano do sketch");
            plane_combo(ui, "plano_sk", "Plano", doc, &mut s.plane, None, None);
            let d = &mut s.data;
            ui.label(format!("{} {} · {} {} · {} {}", d.curves.len(), tr("curvas"), d.points.len(), tr("pontos"), d.constraints.len(), tr("restrições")));
            if ui.add(egui::Button::new(RichText::new(tr("✏ Editar sketch")).strong()).min_size(egui::vec2(160., 28.))).clicked() {
                ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique("fenkra_editar_sketch"), id));
            }
            ui.label(RichText::new(tr("Duplo clique no sketch na árvore também abre a edição.")).weak().small());
            let dims: Vec<usize> = (0..d.constraints.len()).filter(|i| d.constraints[*i].kind.is_dimension()).collect();
            if !dims.is_empty() {
                section(ui, &format!("Cotas ({})", dims.len()));
                for i in dims {
                    let c = &mut d.constraints[i];
                    let label = c.kind.label();
                    if let Some(v) = c.kind.value_mut() {
                        expr(ui, label, v, vars, "");
                    }
                }
            }
            let _ = live;
        }

        FeatureKind::Extrude(e) => {
            section(ui, "Perfil");
            sketch_combo(ui, "sk_ex", doc, idx, &mut e.sketch);
            crate::texto_ui::secao(ui, e, vars);
            if e.ends.texto.is_none() {
                crate::regioes_ui::secao(ui, e.sketch, &mut e.ends.regioes);
            }
            op_combo(ui, "op_ex", &mut e.op);
            section(ui, "Extensão");
            extent_ui(ui, "ext_ex", &mut e.extent, vars, &["Cego", "Plano médio", "Dois sentidos", "Passante", "Até o próximo", "Até o último", "Até plano", "Até a superfície"], doc, seed);
            crate::inverter::botao(ui, &mut e.reverse);
            let mut custom = e.dir.is_some();
            if crate::editor::check(ui, &mut custom, "direção por linha, aresta ou eixo").changed() {
                e.dir = custom.then(|| seed.curves.first().map(crate::geo_ui::axis_of).unwrap_or(AxisRef::Origin(OriginAxis::Z)));
            }
            if let Some(a) = &mut e.dir {
                crate::geo_ui::axis_slot(ui, "ex_dir", "Direção", doc, Id(u64::MAX), a, seed);
            }
            crate::feat_ui::extrude_extras(ui, e, vars, doc, seed);
            if e.op == BoolOp::Cut {
                ui.label(RichText::new(tr("O recorte entra no material (contra a normal do plano). Use 'Inverter direção' se necessário.")).weak().small());
            }
            target_combo(ui, doc, target);
        }

        FeatureKind::Revolve(r) => {
            section(ui, "Perfil");
            sketch_combo(ui, "sk_rv", doc, idx, &mut r.sketch);
            crate::regioes_ui::secao(ui, r.sketch, &mut r.regioes);
            op_combo(ui, "op_rv", &mut r.op);
            section(ui, "Eixo");
            let axis_name = |a: &AxisRef| match a {
                AxisRef::Origin(OriginAxis::X) => "Origem · eixo X".to_string(),
                AxisRef::Origin(OriginAxis::Y) => "Origem · eixo Y".to_string(),
                AxisRef::Origin(OriginAxis::Z) => "Origem · eixo Z".to_string(),
                AxisRef::SketchLine { sketch, entity } => doc.nome_no_sketch(*sketch, *entity),
                AxisRef::Ref(id) => doc.name_of(*id),
                AxisRef::Fixed { .. } => "Aresta (direção fixa)".to_string(),
                AxisRef::Face { .. } | AxisRef::Edge { .. } => crate::ref_nome::eixo(doc, a),
                AxisRef::Planes { .. } => tr("Interseção de planos").to_string(),
            };
            let eixo_vazio = crate::slots::axis();
            let nome = |a: &AxisRef| if *a == eixo_vazio { String::new() } else { axis_name(a) };
            let clicados: Vec<AxisRef> = seed.curves.iter().filter_map(|c| crate::geo_ui::eixo_de(doc, c)).collect();
            if !seed.curves.is_empty() && clicados.is_empty() {
                crate::caixa_selecao::guardar_recusa(ui.ctx(), "eixo", Some(tr("Círculo ou curva não serve de eixo: escolha uma linha reta.").to_string()));
            }
            let campo = crate::campo_unico::Unico { salt: "eixo", label: "Eixo", espera: crate::entradas::Espera::Eixo, vazio: Some(crate::slots::axis()), nome: &nome, menu: None, so_3d: false, doc: None };
            crate::campo_unico::um(ui, campo, &mut r.axis, &clicados, &mut |ui, v| {
                egui::ComboBox::from_id_salt("eixo").selected_text(axis_name(v)).width(crate::ui_ext::largura_lista(ui, 200.)).truncate().show_ui(ui, |ui| {
                    for a in [OriginAxis::X, OriginAxis::Y, OriginAxis::Z] {
                        ui.selectable_value(v, AxisRef::Origin(a), axis_name(&AxisRef::Origin(a)));
                    }
                    for f in &doc.features[..idx] {
                        if let FeatureKind::Sketch(s) = &f.kind {
                            for e in s.data.curves.iter().filter(|e| matches!(e.geom, fenkra_core::sketch::Curve::Line { .. })) {
                                let a = AxisRef::SketchLine { sketch: f.id, entity: e.id };
                                ui.selectable_value(v, a, axis_name(&a));
                            }
                        }
                    }
                    for g in doc.references.iter().filter(|g| g.kind.class() == RefClass::Curve) {
                        ui.selectable_value(v, AxisRef::Ref(g.id), &g.name);
                    }
                });
            });
            crate::termino_giro_ui::termino(ui, doc, id, r, seed);
            if r.end.is_none() {
                expr(ui, "Ângulo", &mut r.angle, vars, "°");
            }
            // B562: o mesmo campo da seta do 3D (`inverter::alternar_feature`)
            if r.end.is_some() || !(r.symmetric && r.angle2.is_none()) && !crate::inverter::volta_inteira(&r.angle) {
                crate::inverter::botao_do_sinal(ui, &mut r.angle, r.angle2.as_mut());
            }
            if r.end.is_none() {
                crate::editor::check(ui, &mut r.symmetric, "simétrico ao plano do sketch");
            }
            crate::feat_ui::revolve_extras(ui, r, vars);
            target_combo(ui, doc, target);
        }

        FeatureKind::Hole(h) if fenkra_montagem::furos::editado_pela_montagem(doc, id) => {
            ui.label(RichText::new(tr("Furo da montagem: edite pela série na montagem, ou isole o link para deixá-lo comum.")).color(crate::theme::st_warn()));
            ui.add_enabled_ui(false, |ui| hole_ui(ui, doc, idx, h, vars, target, seed));
        }
        FeatureKind::Hole(h) => hole_ui(ui, doc, idx, h, vars, target, seed),

        FeatureKind::Fillet(o) | FeatureKind::Chamfer(o) => {
            let fillet = matches!(kind_tag(id, doc), Some(true));
            // pontos antes da edição: as chaves v2 seguem os pontos que continuam na lista
            let before = match &o.edges {
                EdgeSel::Edges(m) => m.clone(),
                _ => vec![],
            };
            let lbl = if fillet { "Raio" } else { "Distância" };
            crate::feat_ui::edge_mode_ui(ui, o, vars, fillet, picked_faces);
            if matches!(o.mode, EdgeMode::FaceFace(..) | EdgeMode::FullRound { .. }) {
                if matches!(o.mode, EdgeMode::FaceFace(..)) {
                    expr(ui, lbl, &mut o.value, vars, "mm");
                }
                target_combo(ui, doc, target);
                return;
            }
            expr(ui, lbl, &mut o.value, vars, "mm");
            ui.label(RichText::new(tr("Arestas")).weak());
            let all = matches!(o.edges, EdgeSel::AllOfBody | EdgeSel::CreatedBy(_));
            let opts = [
                ("arestas_selecionar", "Selecionadas", "Só as arestas escolhidas na viewport", !all),
                ("arestas_todas", "Todas", "Coleta todas as arestas do corpo", all),
            ];
            match icon_choice(ui, &opts) {
                Some(0) if all => o.edges = EdgeSel::Edges(picked.to_vec()),
                Some(1) => o.edges = EdgeSel::AllOfBody,
                _ => {}
            }
            // B95: regra de seleção gravada, refeita a cada recálculo
            if let (Some(r), EdgeSel::Edges(m)) = (o.extra.regras.first().copied(), &o.edges) {
                let mut soltar = false;
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{}: {} {} {}", tr("Regra gravada"), tr(crate::selecao_regras::nome_gravada(r.regra)), tr("a partir da aresta"), crate::ref_nome::campo_aresta(doc, o.keys.get(r.semente).and_then(|k| k.as_ref()), m.get(r.semente).copied().unwrap_or_default()))).small())
                        .on_hover_text(crate::ref_nome::dica_em(tr("A cada recálculo a regra é refeita a partir da aresta semente: arestas que a mudança do modelo criar ou mover entram sozinhas."), m.get(r.semente).copied().unwrap_or_default()));
                    soltar = ui.small_button(tr("Soltar a regra")).on_hover_text(tr("Deixa só as arestas da lista, sem refazer a regra.")).clicked();
                });
                if soltar {
                    o.extra.regras.clear();
                }
            }
            if let EdgeSel::Edges(m) = &mut o.edges {
                // B516: cada aresta pelo nome (as duas faces vizinhas), não pela coordenada
                let chaves = o.keys.clone();
                let antes = m.clone();
                // sacola: a lista das arestas (cada clique na aresta soma/tira)
                crate::geo_ui::bag_contrato(
                    ui,
                    doc,
                    id,
                    seed,
                    &format!("arestas{}", id.0),
                    "Arestas",
                    m,
                    picked,
                    0,
                    // B555: nome legível pela chave ("Aresta 3 (Extrusão 1)"), senão pela posição
                    |p| nome_da_aresta(doc, &antes, &chaves, p),
                    None,
                    None,
                    |ui, i, p| {
                        ui.label(crate::ref_nome::campo_aresta(doc, chaves.get(i).and_then(|k| k.as_ref()), *p)).on_hover_text(crate::ref_nome::dica_aresta_em(*p));
                    },
                    || [0.; 3],
                    None,
                    |a, b| (0..3).all(|k| (a[k] - b[k]).abs() < 0.01),
                );
                // B555: as arestas marcadas na caixa acendem no 3D
                let marc = crate::caixa_selecao::marcas(ui.ctx(), &format!("arestas{}", id.0));
                crate::caixa_selecao::publicar_realce(ui.ctx(), marc.marcados.iter().filter_map(|i| m.get(*i).copied()).collect());
                ui.label(RichText::new(tr("Propagação")).weak());
                let opts = [
                    ("prop_tangente", "Tangente", "Segue todas as arestas tangentes às escolhidas", o.prop == EdgeProp::Tangente),
                    ("prop_minima", "Mínima", "Só as arestas escolhidas: nas pontas o filete termina reto (plano normal à aresta)", o.prop == EdgeProp::Minima),
                ];
                match icon_choice(ui, &opts) {
                    Some(0) => o.prop = EdgeProp::Tangente,
                    Some(1) => o.prop = EdgeProp::Minima,
                    _ => {}
                }
                // inverter por aresta: a 1ª medida passa para a outra face (só vale com duas medidas)
                if matches!(o.mode, EdgeMode::TwoDist(_) | EdgeMode::DistAngle(_) | EdgeMode::Asym(_)) && !m.is_empty() {
                    o.extra.flips.resize(m.len(), false);
                    ui.label(RichText::new(tr("Inverter por aresta")).weak());
                    for (i, f) in o.extra.flips.iter_mut().enumerate() {
                        check(ui, f, &format!("{} {}", tr("Inverter aresta"), i + 1)).on_hover_text(tr("Troca a face que recebe a primeira medida nesta aresta. A seta na viewport faz o mesmo."));
                    }
                }
                if fillet && matches!(o.mode, EdgeMode::Constant) {
                    check(ui, &mut o.extra.manter, "Manter recursos").on_hover_text(tr("Quando o filete passa por cima de um furo ou ressalto da face, o recurso continua lá: o filete é feito sem ele e o recurso volta depois. Exemplo: furo a 3 mm da borda com filete de 5 mm."));
                }
                // trecho parcial: o filete vale só entre duas posições da aresta
                let mut parcial = o.extra.partial.is_some();
                if check(ui, &mut parcial, "Trecho parcial da aresta").on_hover_text(tr("Aplica só num trecho, medido em mm desde o começo da aresta; nas pontas termina reto. A seta na viewport move o início.")).changed() {
                    o.extra.partial = parcial.then(|| ["0".to_string(), "10".to_string()]);
                }
                if let Some([a, c]) = &mut o.extra.partial {
                    expr(ui, "Início do trecho", a, vars, "mm");
                    expr(ui, "Fim do trecho", c, vars, "mm");
                }
            }
            // ponto novo fica sem chave (o recompute a calcula); "Todas" não usa chaves
            match &o.edges {
                EdgeSel::Edges(m) => {
                    // sem aresta nova ou tirada não regrava: `[]` viraria `[None]` e o painel aberto
                    // contaria como uma edição a mais no desfazer
                    if before != *m {
                        o.keys = carry_keys(&before, &o.keys, m);
                        o.extra.carry_flips(&before, m);
                    }
                }
                _ => {
                    o.keys.clear();
                    o.extra = Default::default();
                }
            }
            target_combo(ui, doc, target);
        }
        // demais comandos: painel em feat_ui
        _ => {}
    }
}


/// Nome da aresta na caixa do filete e do chanfro: "Aresta n (comando)" pela chave quando houver, senão
/// "Aresta n" com o número da posição na lista (B555).
fn nome_da_aresta(doc: &Document, lista: &[[f64; 3]], chaves: &[Option<EdgeKey>], p: &[f64; 3]) -> String {
    let i = lista.iter().position(|q| (0..3).all(|k| (q[k] - p[k]).abs() < 1e-6));
    let chave = i.and_then(|i| chaves.get(i)).and_then(|k| k.as_ref());
    match chave {
        Some(k) => crate::ref_nome::aresta(doc, k),
        None => format!("{} {}", tr("Aresta"), i.map_or(0, |i| i + 1)),
    }
}

/// true = filete, false = chanfro
fn kind_tag(id: Id, doc: &Document) -> Option<bool> {
    doc.feature(id).map(|f| matches!(f.kind, FeatureKind::Fillet(_)))
}

/// Furo inteligente (RF-SOL-007/008): escolher norma e uso preenche os diâmetros.
fn hole_ui(ui: &mut egui::Ui, doc: &Document, idx: usize, h: &mut Hole, vars: &Vars, target: &mut Id, seed: &crate::geo_ui::Seed) {
    // estado atual: "norma|designação|folga[|sextavada]" (formato antigo "M6 passagem normal" também é lido)
    let fenkra_solidos::furo_norma::Escolha { mut norma, tamanho: mut size, mut folga, mut sextavada } = fenkra_solidos::furo_norma::ler_escolha(h.standard.as_deref());
    crate::furo_etapas::lembrar(h);
    let tapped = h.thread.is_some();
    let head_idx = match &h.kind {
        HoleKind::Rebaixado { .. } => 1,
        HoleKind::Escareado { .. } => 2,
        HoleKind::Contrafurado { .. } => 4,
        _ => 0,
    };
    let before = (norma.clone(), size.clone(), folga.clone(), head_idx, tapped, sextavada);

    // B495: duas etapas, primeiro o tipo e as medidas, depois onde furar
    if crate::furo_etapas::escolher(ui, idx) == crate::furo_etapas::Etapa::Posicoes {
        furo_posicoes(ui, doc, idx, h, target, seed);
        return;
    }
    section(ui, "Tipo do furo");
    let opts = [
        ("furo_simples", "Simples", "Sem rebaixo", head_idx == 0),
        ("furo_rebaixado", "Rebaixado", "Rebaixo para cabeça cilíndrica (Allen)", head_idx == 1),
        ("furo_escareado", "Escareado", "Escareado para cabeça chata", head_idx == 2),
        ("furo_contrafurado", "Contrafurado", "Rebaixo com fundo cônico (counterdrilled)", head_idx == 4),
    ];
    let new_head = match icon_choice(ui, &opts) {
        Some(3) => 4,
        Some(i) => i,
        None => head_idx,
    };
    // B360: os campos do tipo escolhido vêm logo abaixo dele, no mesmo fluxo
    if !matches!(h.kind, HoleKind::Simples) {
        subnivel(ui, |ui| {
            match &mut h.kind {
                HoleKind::Simples => {}
                HoleKind::Rebaixado { diameter, depth } => {
                    expr(ui, "Ø rebaixo", diameter, vars, "mm");
                    expr(ui, "Prof. rebaixo", depth, vars, "mm");
                }
                HoleKind::Escareado { diameter, angle } => {
                    expr(ui, "Ø escareado", diameter, vars, "mm");
                    expr(ui, "Ângulo", angle, vars, "°");
                    // B48: ângulos usuais e por norma
                    ui.horizontal_wrapped(|ui| {
                        for a in fenkra_solidos::hardware::ANGULOS_ESCAREADO {
                            let atual = angle.trim().parse::<f64>().is_ok_and(|v| (v - a).abs() < 1e-9);
                            if ui.selectable_label(atual, format!("{a}°")).clicked() {
                                *angle = format!("{a}");
                            }
                        }
                    });
                    egui::ComboBox::from_id_salt("esc_norma").selected_text(tr("Ângulo por norma")).show_ui(ui, |ui| {
                        for (nome, a) in fenkra_solidos::hardware::NORMAS_ESCAREADO {
                            if ui.selectable_label(false, format!("{nome} ({a}°)")).clicked() {
                                *angle = format!("{a}");
                            }
                        }
                    });
                }
                HoleKind::Contrafurado { diameter, depth, angle } => {
                    expr(ui, "Ø contrafuro", diameter, vars, "mm");
                    expr(ui, "Prof. contrafuro", depth, vars, "mm");
                    expr(ui, "Ângulo do fundo", angle, vars, "°");
                }
            }
        });
    }
    if new_head == 1 || new_head == 4 {
        crate::furo_etapas::cabeca(ui, &mut sextavada);
    }
    // B360: a rosca decide o resto (furo de broca de rosca ou de passagem), então vem antes da medida
    section(ui, "Rosca");
    let opts = [
        ("furo_simples", "Nenhuma", "Sem rosca: diâmetro de passagem pela folga", !tapped),
        ("furo_roscado", "Cosmética", "Broca de rosca + indicação da rosca (leve; vale no desenho e na BOM)", tapped && !h.thread_modeled),
        ("furo_roscado", "Modelada", "Broca de rosca + sulco helicoidal real (mais pesado)", tapped && h.thread_modeled),
    ];
    let mut new_tapped = tapped;
    match icon_choice(ui, &opts) {
        Some(0) => new_tapped = false,
        Some(1) => {
            new_tapped = true;
            h.thread_modeled = false;
        }
        Some(2) => {
            new_tapped = true;
            h.thread_modeled = true;
        }
        _ => {}
    }
    if new_tapped {
        crate::editor::check(ui, &mut h.left_hand, "rosca à esquerda");
    }
    section(ui, "Medida");
    ui.horizontal(|ui| {
        ui.add_sized([60., 18.], egui::Label::new(tr("Norma")));
        egui::ComboBox::from_id_salt("norma_rosca").selected_text(norma.clone()).width(crate::ui_ext::largura_lista(ui, 190.)).truncate().show_ui(ui, |ui| {
            for s in hardware::STANDARDS {
                if ui.selectable_label(norma == s, s).clicked() && norma != s {
                    norma = s.to_string();
                    size = hardware::threads_of(s).next().map(|t| t.name.to_string()).unwrap_or_default();
                }
            }
        });
    });
    ui.horizontal(|ui| {
        ui.add_sized([60., 18.], egui::Label::new(tr("Tamanho")));
        egui::ComboBox::from_id_salt("tam_rosca").selected_text(size.clone()).width(crate::ui_ext::largura_lista(ui, 190.)).truncate().show_ui(ui, |ui| {
            for t in hardware::threads_of(&norma) {
                ui.selectable_value(&mut size, t.name.to_string(), t.name);
            }
        });
    });
    if !new_tapped {
        ui.horizontal(|ui| {
            ui.add_sized([60., 18.], egui::Label::new(tr("Folga")));
            for f in ["fino", "normal", "folgado"] {
                ui.radio_value(&mut folga, f.to_string(), f);
            }
        });
    }

    extent_ui(ui, "ext_furo", &mut h.depth, vars, &["Cego", "Passante", "Até o próximo", "Até o último", "Até plano", "Até a superfície"], doc, seed);


    egui::CollapsingHeader::new(tr("Ajuste fino das dimensões")).default_open(false).show(ui, |ui| {
        expr(ui, "Diâmetro", &mut h.diameter, vars, "mm");
        if let Some(t) = &mut h.thread {
            ui.horizontal(|ui| {
                ui.add_sized([96., 18.], egui::Label::new(tr("Designação")));
                ui.text_edit_singleline(t);
            });
        }
    });
    if new_tapped && h.thread_modeled {
        crate::furo_painel::entrada_e_fim(ui, doc, h, vars, seed, head_idx != 0);
    }

    // aplica a escolha (só quando algo mudou, para não sobrescrever ajustes finos)
    if (norma.clone(), size.clone(), folga.clone(), new_head, new_tapped, sextavada) != before {
        let escolha = fenkra_solidos::furo_norma::Escolha { norma, tamanho: size, folga, sextavada };
        fenkra_solidos::furo_norma::aplicar_norma(h, &escolha, new_head as u8, new_tapped);
    }

    section(ui, "Fundo e corpo");
    let mut v = h.tip.is_some();
    if crate::editor::check(ui, &mut v, "fundo em V (ponta da broca)").changed() {
        h.tip = v.then(|| "118".to_string());
    }
    if let Some(t) = &mut h.tip {
        expr(ui, "Ângulo da ponta", t, vars, "°");
    }
    expr(ui, "Conicidade", &mut h.taper, vars, "°");
    ui.label(RichText::new(tr("Conicidade ≠ 0 faz um furo cônico (meio-ângulo); 0 = cilíndrico.")).weak().small());
    if h.tip.is_some() {
        expr(ui, "Deslocamento da ponta", &mut h.extra.tip_offset, vars, "mm");
        ui.label(RichText::new(tr("Soma à profundidade do cilindro; negativo faz a ponta em V caber na profundidade pedida.")).weak().small());
    }
}

/// B495: segunda etapa do furo: onde furar e em que direção.
fn furo_posicoes(ui: &mut egui::Ui, doc: &Document, idx: usize, h: &mut Hole, target: &mut Id, seed: &crate::geo_ui::Seed) {
    section(ui, "Centros");
    let by_pts = !h.points.is_empty();
    let opts = [
        ("sketch", "Sketch", "Os pontos de um sketch são os centros", !by_pts),
        ("ponto_superficie", "Pontos 3D", "Pontos sobre a peça (vários furos de uma vez), normais à superfície", by_pts),
    ];
    match icon_choice(ui, &opts) {
        Some(0) => h.points.clear(),
        Some(1) if !by_pts => h.points = if seed.points.is_empty() { vec![PointRef::Origin] } else { seed.points.clone() },
        _ => {}
    }
    if h.points.is_empty() {
        sketch_combo(ui, "sk_furo", doc, idx, &mut h.sketch);
        ui.label(RichText::new(tr("Os pontos do sketch são os centros; o furo entra contra a normal do plano.")).weak().small());
    } else {
        crate::geo_ui::points_list(ui, "furo_pts", doc, Id(u64::MAX), &mut h.points, seed, 1);
        crate::furo_etapas::cotas(ui, &mut h.points);
        ui.horizontal(|ui| {
            ui.menu_button(tr("+ pontos de um sketch"), |ui| {
                for f in doc.features.iter() {
                    let FeatureKind::Sketch(sk) = &f.kind else { continue };
                    let pts: Vec<Id> = sk.data.curves.iter().filter(|c| !c.construction).filter_map(|c| if let fenkra_core::sketch::Curve::Point { p } = c.geom { Some(p) } else { None }).collect();
                    if !pts.is_empty() && ui.button(format!("{} ({})", f.name, pts.len())).clicked() {
                        h.points.retain(|p| !matches!(p, PointRef::Origin));
                        h.points.extend(pts.into_iter().map(|point| PointRef::SketchPoint { sketch: f.id, point }));
                        ui.close();
                    }
                }
            });
            ui.menu_button(tr("+ pontos de uma pasta"), |ui| {
                for fo in doc.folders.iter().filter(|f| f.kind == FolderKind::Geometria) {
                    let pts: Vec<Id> = doc.references.iter().filter(|r| r.folder == Some(fo.id) && r.kind.class() == RefClass::Point).map(|r| r.id).collect();
                    if !pts.is_empty() && ui.button(format!("{} ({})", fo.name, pts.len())).clicked() {
                        h.points.retain(|p| !matches!(p, PointRef::Origin));
                        h.points.extend(pts.into_iter().map(PointRef::Ref));
                        ui.close();
                    }
                }
            });
        });
        ui.label(RichText::new(tr("Cada ponto vira um furo. Pontos fora da peça são projetados na superfície (na direção do furo, ou na normal da face mais perto); se não encontrarem a peça, o comando avisa.")).weak().small());
    }
    section(ui, "Direção");
    let mut custom = h.dir.is_some();
    if crate::editor::check(ui, &mut custom, "por uma linha, aresta ou eixo (vetor)").changed() {
        h.dir = custom.then(|| seed.curves.first().map(crate::geo_ui::axis_of).unwrap_or(AxisRef::Origin(OriginAxis::Z)));
    }
    if let Some(a) = &mut h.dir {
        crate::geo_ui::axis_slot(ui, "furo_dir", "Vetor", doc, Id(u64::MAX), a, seed);
    } else {
        let txt = if h.points.is_empty() { "normal ao plano do sketch" } else { "normal à superfície em cada ponto" };
        ui.label(RichText::new(tr(txt)).weak().small());
    }
    crate::inverter::botao(ui, &mut h.reverse);

    target_combo(ui, doc, target);
}

#[cfg(test)]
mod testes_repouso {
    use super::*;

    /// B360: o comando curto fica num fluxo só (todas as seções visíveis, sem barra de abas); o longo
    /// vira abas; entre os dois limites o modo não muda, para não piscar.
    #[test]
    fn comando_curto_e_um_fluxo_e_o_longo_vira_abas() {
        assert!(!usa_abas(1, 5000., true), "uma seção nunca tem abas");
        assert!(!usa_abas(3, 300., true));
        assert!(usa_abas(3, 900., false));
        assert!(usa_abas(3, 680., true) && !usa_abas(3, 680., false), "faixa de histerese");
        let desenhar = |extra: f32| {
            let ctx = egui::Context::default();
            let mut visiveis = 0;
            let mut historia = vec![];
            for k in 0..8 {
                let entrada = egui::RawInput { time: Some(k as f64), screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400., 2000.))), ..Default::default() };
                let mut saida = ctx.run_ui(entrada, |ui| {
                    tabs_begin(ui, ("teste_fluxo", extra as i32));
                    visiveis = 0;
                    for t in ["Elemento", "Tipo", "Definição"] {
                        section(ui, t);
                        if ui.is_rect_visible(ui.cursor()) {
                            visiveis += 1;
                        }
                        ui.add_space(extra);
                    }
                    tabs_end(ui);
                });
                saida.textures_delta.clear();
                historia.push(visiveis);
            }
            // depois de assentar, o modo não troca de um quadro para o outro (não pisca)
            assert!(historia[3..].iter().all(|v| *v == visiveis), "o painel pisca entre fluxo e abas: {historia:?}");
            visiveis
        };
        assert_eq!(desenhar(40.), 3, "curto: as três seções aparecem juntas");
        assert_eq!(desenhar(400.), 1, "longo: só a aba ativa aparece");
        // perto do limite, como o painel do plano de referência que piscava
        for extra in [180., 200., 215., 230., 250.] {
            desenhar(extra);
        }
    }

    /// B360: o furo fica num fluxo só mesmo longo: o tipo e, logo abaixo, os campos dele, depois a
    /// rosca e a medida, sem barra de abas. Um comando qualquer do mesmo tamanho vira abas.
    #[test]
    fn furo_longo_continua_num_fluxo_so() {
        let visiveis = |tipo: &'static str| {
            let ctx = egui::Context::default();
            let mut n = 0;
            for k in 0..6 {
                let entrada = egui::RawInput { time: Some(k as f64), screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400., 4000.))), ..Default::default() };
                let mut saida = ctx.run_ui(entrada, |ui| {
                    tabs_begin_comando(ui, tipo);
                    n = 0;
                    for t in ["Tipo do furo", "Rosca", "Medida", "Fundo e corpo", "Centros"] {
                        section(ui, t);
                        if ui.is_rect_visible(ui.cursor()) {
                            n += 1;
                        }
                        ui.add_space(300.);
                    }
                    tabs_end(ui);
                });
                saida.textures_delta.clear();
            }
            n
        };
        assert_eq!(visiveis("Furo"), 5, "o furo mostra todas as seções em sequência");
        assert_eq!(visiveis("Chanfro"), 1, "o mesmo tamanho em outro comando vira abas");
    }

    /// B222: com o painel de abas aberto e nada mudando, a barra não agenda mais quadros.
    #[test]
    fn barra_de_abas_em_repouso_nao_pede_quadro() {
        let ctx = egui::Context::default();
        let mut atraso = std::time::Duration::ZERO;
        for k in 0..6 {
            let entrada = egui::RawInput { time: Some(k as f64 * 2.0), screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400., 600.))), ..Default::default() };
            let mut saida = ctx.run_ui(entrada, |ui| {
                tabs_begin(ui, "teste");
                section(ui, "Primeira");
                section(ui, "Segunda");
                tabs_end(ui);
            });
            saida.textures_delta.clear();
            atraso = saida.viewport_output.values().map(|v| v.repaint_delay).min().unwrap_or(std::time::Duration::MAX);
        }
        assert!(atraso > std::time::Duration::from_secs(3600), "a barra ainda pede quadros: {atraso:?}");
    }
}

/// B227: o mesmo comando abre idêntico com o painel encaixado à esquerda ou à direita. O painel de
/// comando é um só; o lado só muda onde a janela fica. Este teste desenha o conteúdo de verdade de
/// comandos (campos, abas, dicas) nos dois encaixes e compara texto por texto, na posição relativa ao
/// painel, e o tamanho do painel.
#[cfg(test)]
mod testes_lados {
    use super::*;
    use crate::paineis::{self, Encaixe, Painel, Posicao};

    /// Textos pintados (com a posição relativa ao painel) e o tamanho do painel.
    fn desenhar(doc: &Document, idx: usize, encaixe: Encaixe) -> (Vec<(String, [i32; 2])>, [i32; 2]) {
        let ctx = egui::Context::default();
        let tela = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.));
        let cfg = Painel {
            nome: "comando".into(),
            titulo: "Comando".into(),
            padrao: if encaixe == Encaixe::Direita { paineis::abaixo_do_cubo(tela, 300.) } else { paineis::ao_lado_da_arvore(tela) },
            largura: 300.,
            redimensiona: true,
        };
        let posicao = Posicao { encaixe, ..Default::default() };
        let mut out = (vec![], [0, 0]);
        for _ in 0..4 {
            let mut live = doc.clone();
            let mut kind = doc.features[idx].kind.clone();
            let mut target = doc.features[idx].target;
            let id = doc.features[idx].id;
            let mut rect = None;
            let raw = egui::RawInput { screen_rect: Some(tela), ..Default::default() };
            let mut saida = ctx.run_ui(raw, |ui| {
                let ctx = ui.ctx().clone();
                let s = paineis::mostrar(&ctx, tela, &cfg, posicao, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        tabs_begin_comando(ui, kind.type_name());
                        feature_ui(ui, doc, idx, id, &mut kind, &mut target, &HashMap::new(), &mut live, &[], &[], &crate::geo_ui::Seed::default());
                        tabs_end(ui);
                    });
                });
                rect = s.rect;
            });
            saida.textures_delta.clear();
            let r = rect.expect("o painel foi desenhado");
            let textos = saida
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::epaint::Shape::Text(t) if r.contains(t.pos) => Some((t.galley.text().to_string(), [(t.pos.x - r.min.x).round() as i32, (t.pos.y - r.min.y).round() as i32])),
                    _ => None,
                })
                .collect();
            out = (textos, [r.width().round() as i32, r.height().round() as i32]);
        }
        out
    }

    #[test]
    fn mesmo_comando_abre_identico_nos_paineis_esquerdo_e_direito() {
        let mut vistos = 0;
        for ex in crate::examples::all() {
            for (idx, f) in ex.doc.features.iter().enumerate() {
                if !matches!(f.kind, FeatureKind::Extrude(_) | FeatureKind::Revolve(_) | FeatureKind::Hole(_) | FeatureKind::Fillet(_) | FeatureKind::Pattern(_)) {
                    continue;
                }
                let (esq, te) = desenhar(&ex.doc, idx, Encaixe::Esquerda);
                let (dir, td) = desenhar(&ex.doc, idx, Encaixe::Direita);
                assert!(esq.len() > 3, "{}: painel vazio", f.name);
                assert_eq!(te, td, "{} ({}): tamanho do painel muda com o lado", f.name, ex.name);
                assert_eq!(esq, dir, "{} ({}): conteúdo muda com o lado", f.name, ex.name);
                vistos += 1;
            }
            if vistos >= 6 {
                break;
            }
        }
        assert!(vistos >= 3, "poucos comandos conferidos: {vistos}");
    }
}
