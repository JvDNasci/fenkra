// SPDX-License-Identifier: LGPL-2.1-or-later
//! B613: padrão linear e circular do sketch na tela: valores do próximo padrão, etiqueta com a
//! quantidade sobre o desenho e a seção do painel que edita o padrão escolhido.
//!
//! A tela só escreve as expressões do padrão. Quem cria ou tira as cópias é o
//! `SketchData::sincronizar_padroes`, chamado pelo editor a cada quadro: a etiqueta, o painel e um
//! parâmetro do documento passam pelo mesmo caminho.

use crate::app::fmt;
use crate::i18n::tr;
use crate::sketch_ui::{Ent, Tool};
use eframe::egui::{self, Pos2, Rect, RichText};
use fenkra_core::sketch_padrao::{quantidade, Padrao, TipoPadrao, PADRAO_MAX};
use fenkra_core::{Id, SketchData};
use std::collections::HashMap;

type Vars = HashMap<String, f64>;

/// O que o próximo padrão usa, e a etiqueta aberta para digitar.
pub struct Estado {
    pub n_linear: String,
    pub n_circular: String,
    /// ângulo total do circular
    pub volta: String,
    /// padrão com a quantidade aberta sobre o desenho: (padrão, texto)
    pub aberto: Option<(Id, String)>,
}

impl Default for Estado {
    fn default() -> Self {
        Estado { n_linear: "3".into(), n_circular: "6".into(), volta: "360".into(), aberto: None }
    }
}

pub fn e_padrao(t: Tool) -> bool {
    matches!(t, Tool::PatLinear | Tool::PatCircular)
}

impl Estado {
    pub fn n(&self, t: Tool) -> &str {
        if t == Tool::PatCircular { &self.n_circular } else { &self.n_linear }
    }
    fn n_mut(&mut self, t: Tool) -> &mut String {
        if t == Tool::PatCircular { &mut self.n_circular } else { &mut self.n_linear }
    }
    /// Soma na quantidade; expressão com parâmetro não se mexe pelo teclado.
    pub fn soma(&mut self, t: Tool, d: i64) {
        let n = self.n_mut(t);
        if let Ok(v) = n.trim().parse::<i64>() {
            *n = (v + d).clamp(2, PADRAO_MAX as i64).to_string();
        }
    }
    /// Teclas + e - enquanto nenhum campo de valor está aberto.
    pub fn teclas(&mut self, ui: &egui::Ui, t: Tool) {
        let d = ui.input(|i| {
            i.events
                .iter()
                .map(|e| match e {
                    egui::Event::Text(t) if t == "+" || t == "=" => 1,
                    egui::Event::Text(t) if t == "-" => -1,
                    _ => 0,
                })
                .sum()
        });
        if d != 0 {
            self.soma(t, d);
        }
    }
    pub fn circular(&self, centro: Id) -> TipoPadrao {
        TipoPadrao::Circular { centro, angulo: self.volta.clone() }
    }
    /// Direção e espaço pelos dois cliques; o que foi digitado entra como texto, com a expressão.
    pub fn linear(&self, a: [f64; 2], b: [f64; 2], digitado: &[(&'static str, String, f64)]) -> TipoPadrao {
        let texto = |l: &str| digitado.iter().rev().find(|t| t.0 == l).map(|t| t.1.clone());
        let d = [b[0] - a[0], b[1] - a[1]];
        TipoPadrao::Linear {
            direcao: None,
            angulo: texto("ângulo").unwrap_or_else(|| fmt(d[1].atan2(d[0]).to_degrees())),
            passo: texto("espaçamento").unwrap_or_else(|| fmt(d[0].hypot(d[1]))),
            total: false,
            n2: "1".into(),
            passo2: String::new(),
        }
    }
}

/// Texto curto da etiqueta: `6×`, ou `n = 6×` quando a quantidade vem de um parâmetro.
pub fn etiqueta(p: &Padrao, vars: &Vars) -> String {
    let n = p.quantidades(vars).map_or("?".to_string(), |(a, b)| if b > 1 { format!("{a} × {b}") } else { format!("{a}×") });
    let e = p.n.trim();
    if e.parse::<f64>().is_ok() { n } else { format!("{e} = {n}") }
}

/// Onde a etiqueta fica: no centro do giro, ou a meio caminho entre o original e a 2ª instância.
fn lugar(sk: &SketchData, p: &Padrao) -> Option<[f64; 2]> {
    if let TipoPadrao::Circular { centro, .. } = p.tipo {
        return Some(sk.pos(centro));
    }
    let meio = |c: Id| {
        let pts = SketchData::curve_points(&sk.curve(c)?.geom);
        let n = pts.len().max(1) as f64;
        Some(pts.iter().map(|q| sk.pos(*q)).fold([0., 0.], |s, q| [s[0] + q[0] / n, s[1] + q[1] / n]))
    };
    let a = meio(*p.curvas.first()?)?;
    let b = p.copias.first().and_then(|c| meio(*c.curvas.first()?)).unwrap_or(a);
    Some([(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.])
}

/// Curvas do padrão: originais e cópias.
pub fn curvas_do_padrao(p: &Padrao) -> Vec<Ent> {
    p.curvas.iter().chain(p.copias.iter().flat_map(|c| &c.curvas)).map(|c| Ent::Cv(*c)).collect()
}

/// Padrão que a seleção mostra no painel: o da primeira curva que pertence a um.
fn da_selecao(sk: &SketchData, sel: &[Ent]) -> Option<Id> {
    sel.iter().find_map(|e| if let Ent::Cv(c) = e { sk.padrao_da_curva(*c).map(|p| p.id) } else { None })
}

/// Etiquetas de quantidade sobre o desenho e o campo da que está aberta. Devolve se o clique foi delas.
pub fn etiquetas(ui: &mut egui::Ui, painter: &egui::Painter, tela: &dyn Fn([f64; 2]) -> Pos2, sk: &mut SketchData, est: &mut Estado, sel: &mut Vec<Ent>, vars: &Vars) -> bool {
    let mut ocupado = false;
    let cores = crate::estilo::atual();
    let mut quadro_aberto = None;
    for p in &sk.padroes {
        let Some(q) = lugar(sk, p) else { continue };
        let ativo = est.aberto.as_ref().is_some_and(|a| a.0 == p.id) || p.curvas.iter().any(|c| sel.contains(&Ent::Cv(*c)));
        let e = crate::estilo::etiqueta_atual(if ativo { cores.selecao.cor } else { cores.referencia.cor });
        let g = painter.layout_no_wrap(etiqueta(p, vars), egui::FontId::proportional(crate::acessibilidade::fonte_3d(12.)), e.texto);
        let r = crate::chapa_manip_ui::reserva_rotulo(ui, Rect::from_center_size(tela(q) + egui::vec2(0., -24.), egui::vec2(g.size().x + 14., 24.)), painter.clip_rect());
        painter.rect(r, 4., e.fundo, egui::Stroke::new(1., e.borda), egui::StrokeKind::Inside);
        painter.galley(r.center() - g.size() / 2., g, e.texto);
        let resp = ui.interact(r, egui::Id::unique(("sk_padrao", p.id.0)), egui::Sense::click()).on_hover_text(tr(DICA_ETIQUETA));
        ocupado |= resp.hovered();
        if resp.clicked() {
            est.aberto = Some((p.id, p.n.clone()));
            *sel = curvas_do_padrao(p);
        }
        if est.aberto.as_ref().is_some_and(|a| a.0 == p.id) {
            quadro_aberto = Some(r);
        }
    }
    let Some(r) = quadro_aberto else {
        est.aberto = None;
        return ocupado;
    };
    let Some((id, texto)) = est.aberto.as_mut() else { return ocupado };
    let id = *id;
    let mut fecha = false;
    egui::Area::new(egui::Id::unique("sk_padrao_n")).fixed_pos(r.left_bottom() + egui::vec2(0., 4.)).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.label(RichText::new(tr("Quantidade, com o original")).small());
            let cid = egui::Id::unique(("sk_padrao_campo", id.0));
            let nova = !ui.memory(|m| m.has_focus(cid));
            let campo = ui.add(egui::TextEdit::singleline(texto).id(cid).desired_width(110.));
            campo.request_focus();
            if nova {
                // o número antigo já vem marcado: digitar substitui
                let mut st = egui::TextEdit::load_state(ui.ctx(), cid).unwrap_or_default();
                st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(texto.chars().count()))));
                egui::TextEdit::store_state(ui.ctx(), cid, st);
            }
            let ok = quantidade(texto, vars);
            if let Err(m) = &ok {
                ui.label(RichText::new(crate::i18n::tr_msg(&m).to_string()).small().color(ui.visuals().error_fg_color));
            }
            let (enter, esc) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
            if enter && ok.is_ok() {
                if let Some(p) = sk.padrao_mut(id) {
                    p.n = texto.trim().to_string();
                }
                fecha = true;
            }
            fecha |= esc;
        });
    });
    if fecha {
        est.aberto = None;
    }
    true
}

const DICA_ETIQUETA: &str = "Clique para trocar a quantidade do padrão.";
const DICA_N: &str = "Quantas instâncias, contando o original. Aceita parâmetro; com o desenho aberto, as teclas + e - trocam.";
const DICA_VOLTA: &str = "Ângulo que as instâncias ocupam. 360 distribui na volta inteira; outro valor vai da primeira à última.";
const DICA_PASSO: &str = "Distância entre duas instâncias vizinhas ou, com a opção abaixo ligada, da primeira à última.";
const DICA_DIRECAO: &str = "Direção do padrão, em graus a partir da horizontal do sketch.";
const DICA_TOTAL: &str = "A distância passa a ser o comprimento do padrão inteiro: mudar a quantidade aperta ou folga as instâncias.";
const DICA_N2: &str = "Quantas fileiras na perpendicular. 1 deixa o padrão numa direção só.";
const DICA_PASSO2: &str = "Distância entre as fileiras.";
const DICA_PULAR: &str = "Traz de volta as instâncias apagadas uma a uma.";
const DICA_SOLTAR: &str = "As cópias viram curvas comuns e deixam de seguir o original.";
const DICA_REMOVER: &str = "Apaga as cópias e guarda o original.";

/// Quantidade e ângulo do padrão que ainda vai nascer, nos parâmetros do comando.
pub fn campos_novos(ui: &mut egui::Ui, est: &mut Estado, t: Tool, vars: &Vars) {
    let mut linha = |nome: &str, dica: &str, texto: &mut String, ok: bool| {
        ui.add(egui::Label::new(tr(nome)).extend()).on_hover_text(tr(dica));
        let mut c = egui::TextEdit::singleline(texto).desired_width(110.);
        if !ok {
            c = c.text_color(ui.visuals().error_fg_color);
        }
        ui.add(c).on_hover_text(tr(dica));
        ui.end_row();
    };
    let ok = quantidade(est.n(t), vars).is_ok_and(|n| n >= 2);
    linha("quantidade", DICA_N, est.n_mut(t), ok);
    if t == Tool::PatCircular {
        let ok = fenkra_core::expr::eval_str(&est.volta, vars).is_ok();
        linha("ângulo total", DICA_VOLTA, &mut est.volta, ok);
    }
}

/// Campo que só vale ao confirmar: a quantidade digitada pela metade não pode apagar cópias.
fn campo(ui: &mut egui::Ui, id: (&str, u64), nome: &str, dica: &str, atual: &mut String, vale: &dyn Fn(&str) -> bool) {
    ui.add(egui::Label::new(tr(nome)).extend()).on_hover_text(tr(dica));
    let cid = egui::Id::unique(id);
    let foco = ui.memory(|m| m.has_focus(cid));
    let mut texto = if foco { ui.data(|d| d.get_temp::<String>(cid)).unwrap_or_else(|| atual.clone()) } else { atual.clone() };
    let ok = vale(&texto);
    let mut c = egui::TextEdit::singleline(&mut texto).id(cid).desired_width(110.);
    if !ok {
        c = c.text_color(ui.visuals().error_fg_color);
    }
    let r = ui.add(c).on_hover_text(tr(dica));
    ui.data_mut(|d| d.insert_temp(cid, texto.clone()));
    if r.lost_focus() && vale(&texto) && !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        *atual = texto.trim().to_string();
    }
    ui.end_row();
}

/// Seção do painel: valores do padrão a que a curva escolhida pertence.
pub fn painel(ui: &mut egui::Ui, sk: &mut SketchData, sel: &[Ent], vars: &Vars) {
    let Some(id) = da_selecao(sk, sel) else { return };
    let copia = sel.iter().any(|e| matches!(e, Ent::Cv(c) if sk.e_copia(*c)));
    let mut remover = None;
    {
        let Some(p) = sk.padrao_mut(id) else { return };
        let circular = matches!(p.tipo, TipoPadrao::Circular { .. });
        ui.add_space(4.);
        ui.label(RichText::new(tr(if circular { "Padrão circular" } else { "Padrão linear" })).strong());
        if copia {
            ui.label(RichText::new(tr("Esta curva é cópia: cotar ou mover vale para o original e para todas.")).weak().small());
        }
        let qtd = |t: &str| quantidade(t, vars).is_ok();
        let val = |t: &str| fenkra_core::expr::eval_str(t, vars).is_ok();
        egui::Grid::new("sk_padrao_grade").num_columns(2).show(ui, |ui| {
            campo(ui, ("sk_pad_n", id.0), "quantidade", DICA_N, &mut p.n, &qtd);
            match &mut p.tipo {
                TipoPadrao::Circular { angulo, .. } => campo(ui, ("sk_pad_a", id.0), "ângulo total", DICA_VOLTA, angulo, &val),
                TipoPadrao::Linear { angulo, passo, n2, passo2, .. } => {
                    campo(ui, ("sk_pad_p", id.0), "espaçamento", DICA_PASSO, passo, &val);
                    campo(ui, ("sk_pad_d", id.0), "direção", DICA_DIRECAO, angulo, &val);
                    campo(ui, ("sk_pad_n2", id.0), "fileiras", DICA_N2, n2, &qtd);
                    if passo2.trim().is_empty() {
                        *passo2 = passo.clone();
                    }
                    if n2.trim() != "1" {
                        campo(ui, ("sk_pad_p2", id.0), "entre fileiras", DICA_PASSO2, passo2, &val);
                    }
                }
            }
        });
        if let TipoPadrao::Linear { total, .. } = &mut p.tipo {
            ui.checkbox(total, tr("distância da primeira à última")).on_hover_text(tr(DICA_TOTAL));
        }
        ui.horizontal_wrapped(|ui| {
            if !p.pular.is_empty() && ui.button(tr("Trazer as puladas")).on_hover_text(tr(DICA_PULAR)).clicked() {
                p.pular.clear();
            }
            if ui.button(tr("Soltar as cópias")).on_hover_text(tr(DICA_SOLTAR)).clicked() {
                remover = Some(true);
            }
            if ui.button(tr("Remover padrão")).on_hover_text(tr(DICA_REMOVER)).clicked() {
                remover = Some(false);
            }
        });
    }
    if let Some(soltar) = remover {
        sk.remover_padrao(id, soltar);
    }
}

#[cfg(test)]
pub const TEXTOS_USADOS: &[&str] = &[
    DICA_ETIQUETA, DICA_N, DICA_VOLTA, DICA_PASSO, DICA_DIRECAO, DICA_TOTAL, DICA_N2, DICA_PASSO2, DICA_PULAR, DICA_SOLTAR, DICA_REMOVER, "Quantidade, com o original", "quantidade", "ângulo total", "espaçamento", "direção", "fileiras",
    "entre fileiras", "distância da primeira à última", "Trazer as puladas", "Soltar as cópias", "Remover padrão", "Padrão circular", "Padrão linear", "Esta curva é cópia: cotar ou mover vale para o original e para todas.",
];
