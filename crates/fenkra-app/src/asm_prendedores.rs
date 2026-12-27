// SPDX-License-Identifier: LGPL-2.1-or-later
//! Resistência na caixa do conjunto de fixadores (B678): o botão Verificar, a cor de cada prendedor na vista e o
//! tamanho sugerido. A conta é de `fenkra_montagem::prendedores_conta`, a mesma dos comandos.
//!
//! Depois do primeiro Verificar, cada mudança na caixa refaz a conta. A que segue o movimento do estudo pode
//! demorar: anda em outra linha de execução e só refaz a pedido.

use crate::app::fmt;
use crate::asm_ui::AsmState;
use crate::i18n::{tr, tr_msg};
use crate::render::Camera;
use crate::theme::{readable, st_err, st_ok, st_warn};
use eframe::egui::{self, Color32, Rect, RichText, Stroke};
use fenkra_core::Id;
use fenkra_montagem::conjuntos::ConjuntoFixadores;
use fenkra_montagem::dinamica::Cenario;
use fenkra_montagem::load::PartCache;
use fenkra_montagem::prendedores::{Carga, Grupo, Pedido};
use fenkra_montagem::prendedores_conta::{analisar, Relatorio};
use fenkra_montagem::NodeKind;
use fenkra_solidos::biblioteca;
use fenkra_solidos::st_verifica_solda::{Estado as Situacao, AVISO};
use glam::Vec3;

/// Classes oferecidas; a da biblioteca é a primeira escolha.
const CLASSES: [&str; 7] = ["4.6", "4.8", "5.8", "8.8", "10.9", "12.9", "A2-70"];

type Resposta = Result<Relatorio, String>;

#[derive(Default)]
pub struct Estado {
    /// já verificou uma vez: a conta acompanha as mudanças
    ligada: bool,
    /// força de fora: peça, força (N) e ponto no mundo (mm)
    carga: Option<(Id, [f64; 3], [f64; 3])>,
    so_carga: bool,
    movimento: bool,
    pub pronto: Option<Resposta>,
    fio: Option<std::thread::JoinHandle<Resposta>>,
    /// linha da tabela sob o ponteiro
    foco: Option<Id>,
}

impl Estado {
    /// O conjunto mudou: o resultado de antes não vale mais.
    pub fn mudou(&mut self) -> bool {
        self.pronto = None;
        self.fio = None;
        self.ligada && !self.movimento
    }
}

/// Faz a conta do conjunto `id`. Com o movimento do estudo, em outra linha de execução.
pub fn verificar(st: &mut AsmState, e: &mut Estado, id: Id, tela: Option<&egui::Context>) {
    e.ligada = true;
    let Some(dir) = st.dir() else { return };
    let cargas = e.carga.iter().map(|(comp, forca, ponto)| Carga { comp: *comp, ponto: *ponto, forca: *forca, momento: [0.; 3] }).collect();
    let mut pedido = Pedido { cargas, so_carga: e.so_carga && e.carga.is_some(), ..Default::default() };
    if e.movimento {
        pedido.cenario = crate::asm_dinamica::pedido(st);
        pedido.movimento = Some((st.sim_t1, st.sim_steps.clamp(1, 200)));
        let a = st.asm.clone();
        let tela = tela.cloned();
        e.pronto = None;
        e.fio = Some(std::thread::spawn(move || {
            let r = analisar(&a, &dir, &mut PartCache::default(), biblioteca::publica(), Grupo::Conjunto(id), &pedido, &Default::default());
            if let Some(t) = tela {
                t.request_repaint();
            }
            r
        }));
        return;
    }
    pedido.cenario = Cenario::default();
    e.pronto = Some(analisar(&st.asm, &dir, &mut st.cache, biblioteca::publica(), Grupo::Conjunto(id), &pedido, &Default::default()));
}

fn receber(e: &mut Estado) {
    if let Some(f) = e.fio.take_if(|f| f.is_finished()) {
        e.pronto = Some(f.join().unwrap_or_else(|_| Err("a conta parou por um erro interno".into())));
    }
}

fn cor(s: &Situacao) -> (Color32, &'static str, &'static str) {
    match s {
        Situacao::Verificada => (st_ok(), "✔", "Aguenta"),
        Situacao::Reprovada => (st_err(), "✖", "Não aguenta"),
        Situacao::NaoVerificada(_) => (st_warn(), "⚠", "Não verificada"),
    }
}

fn por_cento(k: Option<f64>) -> String {
    k.map_or("—".into(), |k| format!("{} %", fmt((k * 1000.).round() / 10.)))
}

/// A seção da caixa. Devolve `true` quando a pessoa pediu a conta agora.
pub fn secao(ui: &mut egui::Ui, st: &mut AsmState, c: &mut ConjuntoFixadores, e: &mut Estado) -> bool {
    receber(e);
    let mut pedir = false;
    egui::CollapsingHeader::new(RichText::new(tr("Resistência")).strong()).id_salt("conjunto_resistencia").default_open(true).show(ui, |ui| {
        ui.horizontal(|ui| {
            let r = ui.add_enabled(e.fio.is_none() && !c.alvos.is_empty(), egui::Button::new(tr("Verificar")));
            pedir = r.on_hover_text(tr("Acha a força em cada prendedor pelo peso das peças e pela carga de fora, e compara com o que ele e as chapas aguentam.")).clicked();
            if e.fio.is_some() {
                ui.spinner();
                ui.label(RichText::new(tr("Calculando o movimento…")).small());
            }
            if let Some(Ok(r)) = &e.pronto {
                let (k, s, t) = cor(r.estado());
                ui.label(RichText::new(format!("{s} {}  {}", tr(t), por_cento(r.aproveitamento()))).color(readable(k, ui.visuals())).strong()).on_hover_text(tr("Quanto do limite o prendedor mais carregado usa, no pior caso."));
            }
        });
        egui::CollapsingHeader::new(tr("Carga e dados")).id_salt("conjunto_carga").show(ui, |ui| pedir |= dados(ui, st, c, e));
        match &e.pronto {
            None => {}
            Some(Err(m)) => {
                ui.label(RichText::new(tr_msg(m)).small().color(readable(st_warn(), ui.visuals())));
            }
            Some(Ok(r)) => {
                e.foco = tabela(ui, r);
                if let Some(s) = r.sugestao.as_ref().filter(|s| !s.atual) {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("{} {} ({}), {} {} mm", tr("Menor que passa:"), s.tamanho, por_cento(Some(s.aproveitamento)), tr("furo de"), fmt((s.furo * 10.).round() / 10.))).small());
                        if ui.small_button(tr("Usar o tamanho sugerido")).on_hover_text(tr("Troca o diâmetro do conjunto. O furo que já existe na peça não muda: refaça com a medida ao lado.")).clicked() {
                            c.tamanho = s.tamanho.clone();
                            c.por_cor = false;
                        }
                    });
                }
                if let (Some(m), true) = (&r.sem_sugestao, *r.estado() != Situacao::Verificada) {
                    ui.label(RichText::new(tr_msg(m)).small().weak());
                }
                for a in &r.avisos {
                    ui.label(RichText::new(tr_msg(a)).small().weak());
                }
                ui.label(RichText::new(tr(AVISO)).small().weak());
            }
        }
    });
    pedir
}

/// Classe, aperto e carga de fora: o que a biblioteca e as peças não dizem.
fn dados(ui: &mut egui::Ui, st: &mut AsmState, c: &mut ConjuntoFixadores, e: &mut Estado) -> bool {
    let mut mudou = false;
    ui.horizontal(|ui| {
        let fam = biblioteca::publica().familia(&c.familia);
        let rebite = fam.is_some_and(|f| f.tipo == biblioteca::TipoFixador::Rebite);
        let (rotulo, dica) = if rebite { ("Liga", "Liga do rebite. A letra é a marca da liga na cabeça dele.") } else { ("Classe", "Resistência do parafuso. Sem escolha, vale a da biblioteca.") };
        ui.label(tr(rotulo)).on_hover_text(tr(dica));
        let da_lib = fam.and_then(|f| f.classe.clone());
        // o nome guardado é a primeira palavra: "2117 (AD)" vira "2117"
        let lista: Vec<(&str, &str)> = if rebite {
            fenkra_solidos::st_rebites::LIGAS_REBITE.iter().map(|l| (l.0.split(' ').next().unwrap_or(l.0), l.0)).collect()
        } else {
            CLASSES.iter().map(|k| (*k, *k)).collect()
        };
        let padrao = da_lib.map_or_else(|| tr("Sem classe na biblioteca").to_string(), |k| format!("{k} · {}", tr("da biblioteca")));
        let largura = crate::ui_ext::largura_lista(ui, 190.);
        egui::ComboBox::from_id_salt("conjunto_classe").width(largura).selected_text(c.classe.clone().unwrap_or_else(|| padrao.clone())).show_ui(ui, |ui| {
            ui.selectable_value(&mut c.classe, None, padrao);
            for (k, nome) in lista {
                ui.selectable_value(&mut c.classe, Some(k.to_string()), nome);
            }
        });
    });
    let mut aperta = c.aperto.is_some() && c.atrito.is_some();
    if ui.checkbox(&mut aperta, tr("Conferir escorregamento")).on_hover_text(tr("Compara a força que faz as chapas correrem com o atrito que o aperto dá.")).changed() {
        (c.aperto, c.atrito) = if aperta { (Some(5000.), Some(0.2)) } else { (None, None) };
    }
    if let (Some(f), Some(m)) = (c.aperto.as_mut(), c.atrito.as_mut()) {
        ui.horizontal_wrapped(|ui| {
            ui.add(crate::ui_ext::dv(f).speed(50.).range(1.0..=1e6).suffix(" N").rotulo(tr("Aperto")).dica(tr("Força com que cada parafuso aperta as chapas, na montagem.")));
            ui.add(crate::ui_ext::dv(m).speed(0.01).range(0.01..=1.0).max_decimals(2).prefix("µ ").dica(tr("Atrito entre as chapas: o valor vem do acabamento delas.")));
        });
    }
    let mut tem = e.carga.is_some();
    let unidas: Vec<(Id, String)> = st.asm.nodes.iter().filter(|n| matches!(n.kind, NodeKind::Part { .. }) && fenkra_montagem::pilhas::da_peca(&st.asm, n.id).is_none()).map(|n| (n.id, n.name.clone())).collect();
    if ui.checkbox(&mut tem, tr("Carga de fora")).on_hover_text(tr("Uma força a mais, além do peso, num ponto de uma peça.")).changed() {
        let livre = st.asm.nodes.iter().find(|n| !n.fixed && unidas.iter().any(|u| u.0 == n.id)).map(|n| n.id).or(unidas.first().map(|u| u.0));
        e.carga = livre.filter(|_| tem).map(|c| (c, [0., 0., -1000.], meio(st, c)));
        mudou = true;
    }
    if let Some((comp, f, p)) = e.carga.as_mut() {
        let antes = *comp;
        let largura = crate::ui_ext::largura_lista(ui, 220.);
        egui::ComboBox::from_id_salt("conjunto_carga_peca").width(largura).selected_text(st.asm.name_of(*comp)).show_ui(ui, |ui| {
            for (id, n) in &unidas {
                ui.selectable_value(comp, *id, n);
            }
        });
        if antes != *comp {
            *p = meio(st, *comp);
            mudou = true;
        }
        for (v, un, rotulo, dica) in [(f, " N", "Força", "Força em cada eixo da montagem."), (p, " mm", "Ponto", "Onde a força entra, nas coordenadas da montagem.")] {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tr(rotulo)).small());
                for (x, eixo) in v.iter_mut().zip(["X ", "Y ", "Z "]) {
                    let r = ui.add(crate::ui_ext::dv(x).speed(1.).prefix(eixo).suffix(un).dica(tr(dica)));
                    mudou |= r.drag_stopped() || r.lost_focus() || (r.changed() && !r.dragged() && !r.has_focus());
                }
            });
        }
        mudou |= ui.checkbox(&mut e.so_carga, tr("Só esta carga")).on_hover_text(tr("Sem o peso e sem o resto da montagem: serve quando as peças têm mais de um apoio.")).changed();
    }
    if st.asm.joints.iter().any(|j| !j.suppressed) {
        let r = ui.checkbox(&mut e.movimento, tr("Usar o movimento do estudo")).on_hover_text(tr("Confere também cada instante do estudo de movimento, com os motores, as forças e as pancadas dele."));
        if r.changed() {
            e.pronto = None;
            mudou |= !e.movimento;
        }
    }
    mudou && e.ligada && !e.movimento
}

/// Meio da peça, no mundo.
fn meio(st: &mut AsmState, c: Id) -> [f64; 3] {
    let dir = st.dir();
    let Some(n) = st.asm.node(c) else { return [0.; 3] };
    let NodeKind::Part { path } = &n.kind else { return n.placement.origin };
    let caixa = st.cache.get(&fenkra_montagem::load::full_path(dir.as_deref(), path), true).ok().and_then(|p| p.shape.as_ref()?.bbox());
    caixa.map_or(n.placement.origin, |(a, b)| n.placement.point([0, 1, 2].map(|i| ((a[i] + b[i]) / 2. * 10.).round() / 10.)))
}

/// Uma linha por prendedor, com a conta na dica. Devolve o que está sob o ponteiro.
fn tabela(ui: &mut egui::Ui, r: &Relatorio) -> Option<Id> {
    let mut foco = None;
    egui::ScrollArea::vertical().id_salt("conjunto_resistencia_tabela").max_height(150.).auto_shrink([false, true]).show(ui, |ui| {
        egui::Grid::new("conjunto_resistencia_grade").striped(true).num_columns(5).show(ui, |ui| {
            for t in ["", "Prendedor", "Uso", "Corte", "Tração"] {
                ui.label(RichText::new(tr(t)).small().strong());
            }
            ui.end_row();
            for p in &r.prendedores {
                let (k, s, _) = cor(&p.estado);
                let mut dica: Vec<String> = vec![];
                if let Situacao::NaoVerificada(m) = &p.estado {
                    dica.push(tr_msg(m).into_owned());
                }
                if !p.manda.is_empty() {
                    dica.push(format!("{}: {} ({})", tr("Manda"), tr_msg(&p.manda), tr_msg(&p.caso)));
                }
                dica.extend(p.contas.iter().map(|c| tr_msg(c).into_owned()));
                let marca = ui.label(RichText::new(s).color(readable(k, ui.visuals())));
                let nome = ui.label(RichText::new(&p.nome).small());
                let uso = ui.label(RichText::new(por_cento(p.aproveitamento)).small());
                let v = ui.label(RichText::new(format!("{} N", fmt(p.corte.round()))).small());
                let t = ui.label(RichText::new(format!("{} N", fmt(p.tracao.round()))).small());
                let linha = marca | nome | uso | v | t;
                if linha.hovered() {
                    foco = Some(p.id);
                }
                linha.on_hover_text(dica.join("\n"));
                ui.end_row();
            }
        });
    });
    foco
}

/// Marca e uso de cada prendedor na vista, na cor do estado. Some com a caixa.
pub fn overlay(ui: &egui::Ui, e: &Estado, rect: Rect, cam: &Camera) {
    let Some(Ok(r)) = &e.pronto else { return };
    let p = ui.painter_at(rect);
    for x in &r.prendedores {
        let Some(s) = cam.project(rect, Vec3::new(x.p[0] as f32, x.p[1] as f32, x.p[2] as f32)) else { continue };
        let k = cor(&x.estado).0;
        let foco = e.foco == Some(x.id);
        p.circle_stroke(s, if foco { 12. } else { 10. }, Stroke::new(if foco { 3. } else { 2. }, k));
        if foco || r.prendedores.len() <= 12 {
            let g = ui.painter().layout_no_wrap(por_cento(x.aproveitamento), egui::FontId::proportional(11.), ui.visuals().strong_text_color());
            let q = Rect::from_min_size(s + egui::vec2(14., -g.size().y / 2.), g.size()).expand(2.);
            p.rect_filled(q, 3., ui.visuals().panel_fill.gamma_multiply(0.85));
            p.galley(q.min + egui::vec2(2., 2.), g, ui.visuals().strong_text_color());
        }
    }
}
