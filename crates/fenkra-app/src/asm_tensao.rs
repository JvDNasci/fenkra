// SPDX-License-Identifier: LGPL-2.1-or-later
//! Tensão numa peça do mecanismo (B675), no estudo de movimento: o pior instante e cada pancada.
//!
//! A conta é a de `fenkra_montagem::tensao`, a mesma da linha de comando. Ela parte do movimento que já foi
//! calculado e anda em outra linha de execução. A marca no 3D some com o estudo.

use crate::app::fmt;
use crate::asm_ui::AsmState;
use crate::i18n::{tr, tr_msg};
use crate::render::Camera;
use crate::theme::{readable, st_err, st_ok, st_warn};
use eframe::egui::{self, Color32, Rect, RichText, Stroke};
use fenkra_core::Id;
use fenkra_montagem::dinamica::{Cenario, Resultado};
use fenkra_montagem::tensao::{self, Caso, Casos, Origens};
use fenkra_montagem::NodeKind;
use std::sync::Arc;

type Resposta = Result<Casos, String>;

/// Elementos da análise rápida: poucos segundos numa peça comum.
const ELEMENTOS: f64 = 8000.;

const QUADROS_A_VISTA: u8 = 8;

#[derive(Default)]
pub struct Estado {
    cenario: Option<Cenario>,
    peca: Option<Id>,
    escoamento: Option<f64>,
    pronto: Option<Resposta>,
    fio: Option<std::thread::JoinHandle<Resposta>>,
    /// caso marcado no 3D
    caso: usize,
    /// quadros em que a seção ainda vem à vista, porque fica no fim de um painel comprido: um só se
    /// perde quando o painel muda de altura junto
    mostrar: u8,
    /// calcula assim que houver movimento (captura sem mouse)
    pub pedir: bool,
}

impl Estado {
    /// O movimento saiu da tela: a tensão dele também.
    pub fn limpar(&mut self) {
        (self.cenario, self.pronto, self.fio) = (None, None, None);
    }

    pub fn novo_movimento(&mut self, ce: Cenario) {
        self.limpar();
        self.cenario = Some(ce);
    }
}

fn calcular(st: &mut AsmState, r: &Arc<Resultado>, tela: &egui::Context) {
    let e = &mut st.estudo.forcas.tensao;
    (e.pronto, e.fio, e.caso) = (None, None, 0);
    let (Some(ce), Some(comp)) = (e.cenario.clone(), e.peca) else { return };
    let dir = st.dir();
    let lida = (|| {
        let Some(NodeKind::Part { path }) = st.asm.node(comp).map(|n| &n.kind) else { return Err("a peça saiu da montagem".to_string()) };
        let p = st.cache.get(&fenkra_montagem::load::full_path(dir.as_deref(), path), true)?;
        let forma = p.shape.as_ref().ok_or("a peça não tem superfície")?;
        let nome = p.doc.collectors.first().map_or_else(|| p.doc.props.material.clone(), |c| fenkra_core::materiais::material_do_corpo(&p.doc, c.id));
        tensao::peca(forma, &nome)
    })();
    let e = &mut st.estudo.forcas.tensao;
    let x = match lida {
        Ok(x) => x,
        Err(m) => {
            (e.pronto, e.mostrar) = (Some(Err(m)), QUADROS_A_VISTA);
            return;
        }
    };
    e.escoamento = x.material.escoamento;
    e.mostrar = QUADROS_A_VISTA;
    let (a, r, tela) = (st.asm.clone(), r.clone(), tela.clone());
    e.fio = Some(std::thread::spawn(move || {
        let s = tensao::no_mecanismo(&a, comp, &x, &ce, &r, None, ELEMENTOS);
        tela.request_repaint();
        s
    }));
}

/// Cor pelo fator de segurança: abaixo de 1 a peça passa do escoamento; até 1,5 a folga é pequena.
fn cor(fator: Option<f64>) -> (Color32, &'static str, &'static str) {
    match fator {
        None => (st_warn(), "⚠", "Material sem limite de escoamento"),
        Some(f) if f < 1. => (st_err(), "✖", "Passa do escoamento"),
        Some(f) if f < 1.5 => (st_warn(), "⚠", "Aguenta com pouca folga"),
        Some(_) => (st_ok(), "✔", "Aguenta"),
    }
}

fn nome(st: &AsmState, o: Origens) -> String {
    match o {
        Origens::Movimento => tr("Pior instante").into(),
        Origens::Batida(c) => format!("{} {}", tr("Batida em"), st.asm.name_of(c)),
        Origens::FimDeCurso(j) => format!("{} {}", tr("Fim de curso de"), st.asm.joints.iter().find(|x| x.id == j).map_or("", |x| &x.name)),
    }
}

/// Um número com três algarismos: 0,42; 9,4; 182.
fn curto(x: f64) -> String {
    let casas = if x.abs() >= 100. { 0 } else if x.abs() >= 10. { 1 } else { 2 };
    crate::ui_ext::dec(format!("{x:.casas$}"))
}

pub fn secao(st: &mut AsmState, ui: &mut egui::Ui, r: &Arc<Resultado>) {
    let e = &mut st.estudo.forcas.tensao;
    if let Some(f) = e.fio.take_if(|f| f.is_finished()) {
        e.pronto = Some(f.join().unwrap_or_else(|_| Err("a conta parou por um erro interno".into())));
        e.mostrar = QUADROS_A_VISTA;
    }
    if e.mostrar > 0 {
        e.mostrar -= 1;
        ui.scroll_to_cursor(Some(egui::Align::Min));
        ui.ctx().request_repaint();
    }
    let moveis: Vec<(Id, String)> = st.asm.nodes.iter().filter(|n| !n.fixed && matches!(n.kind, NodeKind::Part { .. })).filter(|n| st.asm.joints.iter().any(|j| !j.suppressed && (j.a.comp == n.id || j.b.comp == n.id))).map(|n| (n.id, n.name.clone())).collect();
    crate::editor::section(ui, "Tensão na peça");
    if moveis.is_empty() {
        ui.label(RichText::new(tr("Nenhuma peça móvel tem junta: a conta precisa de uma para servir de apoio.")).small().weak());
        return;
    }
    if e.peca.is_none_or(|p| !moveis.iter().any(|m| m.0 == p)) {
        (e.peca, e.pronto) = (Some(moveis[0].0), None);
    }
    let mut pedir = std::mem::take(&mut e.pedir);
    ui.horizontal_wrapped(|ui| {
        let antes = e.peca;
        let largura = crate::ui_ext::largura_lista(ui, 150.);
        egui::ComboBox::from_id_salt("tensao_peca").width(largura).selected_text(moveis.iter().find(|m| Some(m.0) == e.peca).map_or("", |m| &m.1)).show_ui(ui, |ui| {
            for (id, n) in &moveis {
                ui.selectable_value(&mut e.peca, Some(*id), n);
            }
        });
        if antes != e.peca {
            (e.pronto, e.fio) = (None, None);
        }
        pedir |= ui.add_enabled(e.fio.is_none(), egui::Button::new(tr("Calcular tensão"))).on_hover_text(tr("Leva as forças do movimento para a peça e acha onde ela mais sofre: no pior instante, em cada batida e no fim de curso.")).clicked();
        if e.fio.is_some() {
            ui.spinner();
            ui.label(RichText::new(tr("A conta pode levar um minuto. Você pode continuar trabalhando.")).small().weak());
        }
    });
    let mut ir = None;
    let e = &st.estudo.forcas.tensao;
    match &e.pronto {
        None => {}
        Some(Err(m)) => {
            ui.label(RichText::new(tr_msg(m)).small().color(readable(st_warn(), ui.visuals())));
        }
        Some(Ok(c)) => {
            ir = tabela(ui, st, c, e.escoamento, e.caso);
            let aviso = |ui: &mut egui::Ui, t: &str| {
                ui.label(RichText::new(tr(t)).small().weak());
            };
            if c.casos.iter().any(|x| x.tensao.resultado.pico_na_fixacao) {
                aviso(ui, "O pico está no apoio e cresce com a malha: olhe também a tensão longe dele, na dica da linha.");
            }
            if c.casos.iter().any(|x| x.tensao.aproximado) {
                aviso(ui, "Uma força entrou pela face mais próxima do ponto: confira se é a face certa.");
            }
            if c.lado > c.parede {
                aviso(ui, "O elemento é maior que a parede mais fina: o valor serve para comparar.");
            }
            aviso(ui, "Pré-dimensionamento: nas batidas as outras peças contam como rígidas. Quem aprova é o engenheiro.");
        }
    }
    if let Some((i, t)) = ir {
        st.estudo.forcas.tensao.caso = i;
        st.sim_play = false;
        st.sim_t = t;
    }
    if pedir {
        let tela = ui.ctx().clone();
        calcular(st, r, &tela);
    }
}

/// Uma linha por caso. O clique leva o estudo ao instante dele; devolve o caso e o tempo.
fn tabela(ui: &mut egui::Ui, st: &AsmState, c: &Casos, escoamento: Option<f64>, atual: usize) -> Option<(usize, f64)> {
    let mut ir = None;
    egui::Grid::new("tensao_casos").striped(true).num_columns(4).show(ui, |ui| {
        // sem isto a grade estreita parte "Pior instante" no meio da palavra
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        for t in ["", "Caso", "Tensão", "Fator"] {
            ui.label(RichText::new(tr(t)).small().strong());
        }
        ui.end_row();
        for (i, x) in c.casos.iter().enumerate() {
            let f = &x.tensao.resultado;
            let fator = escoamento.map(|e| f.fator(e));
            let (k, s, t) = cor(fator);
            let marca = ui.label(RichText::new(s).color(readable(k, ui.visuals())));
            let linha = ui.selectable_label(i == atual, RichText::new(nome(st, x.origem)).small());
            let mpa = ui.label(RichText::new(format!("{} MPa", curto(f.vm_max))).small());
            let fs = ui.label(RichText::new(fator.map_or("—".into(), curto)).small());
            ui.end_row();
            if linha.clicked() {
                ir = Some((i, x.t));
            }
            (marca | linha | mpa | fs).on_hover_text(dica(st, x, tr(t)));
        }
    });
    ir
}

fn dica(st: &AsmState, x: &Caso, estado: &str) -> String {
    let f = &x.tensao.resultado;
    let mut l = vec![
        estado.to_string(),
        format!("{}: {} s", tr("Instante"), fmt((x.t * 1e3).round() / 1e3)),
        format!("{}: {} mm", tr("Deslocamento"), curto(f.desloc_max)),
        format!("{}: {} MPa", tr("Longe do apoio"), curto(f.vm_longe)),
        format!("{}: {}", tr("Junta de apoio"), st.asm.joints.iter().find(|j| j.id == x.tensao.apoio).map_or("", |j| &j.name)),
        format!("{}: {} %", tr("Diferença entre a reação do movimento e a da análise"), curto(x.tensao.erro() * 100.)),
    ];
    if let Some((energia, _)) = x.pancada {
        l.push(format!("{}: {} J", tr("Energia da batida"), curto(energia)));
    }
    l.push(tr("Clique para ver esse instante no 3D.").into());
    l.join("\n")
}

/// Ponto mais tensionado do caso escolhido, na posição que a peça tem agora.
pub fn overlay(ui: &egui::Ui, st: &AsmState, rect: Rect, cam: &Camera) {
    let e = &st.estudo.forcas.tensao;
    let (Some(Ok(c)), Some(comp)) = (&e.pronto, e.peca) else { return };
    let (Some(x), Some(pl)) = (c.casos.get(e.caso), st.asm.lugar(comp)) else { return };
    let f = &x.tensao.resultado;
    let q = pl.point(f.onde_vm);
    let Some(s) = cam.project(rect, glam::Vec3::new(q[0] as f32, q[1] as f32, q[2] as f32)) else { return };
    let k = cor(e.escoamento.map(|y| f.fator(y))).0;
    let vis = ui.visuals();
    let p = ui.painter_at(rect);
    p.circle_stroke(s, 8., Stroke::new(2., k));
    p.circle_filled(s, 2.5, k);
    let g = p.layout_no_wrap(format!("{} MPa", curto(f.vm_max)), egui::FontId::proportional(crate::acessibilidade::fonte_3d(12.)), vis.strong_text_color());
    let caixa = Rect::from_min_size(s + egui::vec2(16., -g.size().y - 12.), g.size()).expand(4.);
    p.line_segment([s + egui::vec2(6., -6.), caixa.left_bottom()], Stroke::new(1., k));
    p.rect_filled(caixa, 4., vis.window_fill().gamma_multiply(0.92));
    p.galley(caixa.min + egui::vec2(4., 4.), g, vis.strong_text_color());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estado_segue_o_fator_de_seguranca() {
        assert_eq!([None, Some(0.9), Some(1.2), Some(3.)].map(|f| cor(f).1), ["⚠", "✖", "⚠", "✔"]);
        assert_eq!([182.4, 22.18, 9.413].map(curto), ["182", "22,2", "9,41"]);
    }

    #[test]
    fn textos_da_secao_tem_traducao() {
        let fonte = include_str!("asm_tensao.rs").split("#[cfg(test)]").next().unwrap();
        for p in fonte.split("tr(\"").skip(1).chain(fonte.split("aviso(ui, \"").skip(1)) {
            let t = &p[..p.find('"').unwrap()];
            assert!(crate::i18n::tem_traducao(t), "sem tradução: {t}");
        }
        for t in ["Tensão na peça", "Caso", "Tensão", "Fator", "Aguenta", "Passa do escoamento", "Aguenta com pouca folga", "Material sem limite de escoamento"] {
            assert!(crate::i18n::tem_traducao(t), "sem tradução: {t}");
        }
    }
}
