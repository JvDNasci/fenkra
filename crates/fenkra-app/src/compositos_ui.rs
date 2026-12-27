// SPDX-License-Identifier: LGPL-2.1-or-later
//! Bancada Compósitos (B622, B137, B199, B200): o painel em cinco passos e o desenho no 3D.
//!
//! O laminado fica na peça (`Document::laminado`); o resultado fica só na sessão, amarrado à identidade do
//! que o gerou. A conta roda em fio próprio e se refaz sozinha quando algo muda; a anterior é cancelada.

use crate::app::{fmt, App};
use crate::compositos::{self as comp, Bruto, Falta};
use crate::i18n::tr;
use crate::render::{push_wide, Camera, MeshVertex, Scene};
use crate::simulacao_ui::{balao, fraco, n3, passo, seta};
use crate::ui_ext::{dv, largura_lista};
use eframe::egui::{self, Color32, Rect, RichText, Stroke};
use fenkra_core::laminado::{CamadaLam, ContornoLam, EixoZero, FamiliaLam, LaminadoDoc, SimetriaLam};
use fenkra_core::{Document, FeatureKind, SurfRef};
use fenkra_laminado::acomoda::{ErroRede, Superficie};
use fenkra_laminado::vista::{afastar, corte, direcao_na_semente, vistas, Corte, Vista};
use fenkra_laminado::zonas::ErroPlano;
use fenkra_laminado::{livro, notacao, sequencia, Aviso, Entrada, ErroLam, Resumo};
use glam::Vec3;
use std::cell::RefCell;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

/// Comandos da bancada, na ordem do trabalho.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AcaoLam {
    Molde,
    Camada,
    Corte,
    Fibras,
    Livro,
    Solido,
}

/// O que o 3D mostra.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Ver {
    #[default]
    Camada,
    Todas,
    Corte,
}

type Linha3 = Vec<([f64; 3], [f64; 3])>;

struct Rodada {
    chave: u64,
    e: Entrada,
    r: Resumo,
    /// posição de cada camada do cálculo na lista da pessoa
    quais: Vec<usize>,
    vistas: Vec<Vista>,
    corte: Vec<Corte>,
    /// contorno de cada camada, com a normal em cada ponto
    linhas: Vec<Vec<Linha3>>,
}

enum Falha {
    SemArea,
    Conta(ErroLam),
}

struct Rodando {
    chave: u64,
    parar: Arc<AtomicBool>,
    rx: Receiver<Result<Box<Rodada>, Falha>>,
}

/// Quadro do GIF de ajuda: o comando e o andamento, de 0 a 1.
#[derive(Clone, Copy)]
struct Midia {
    caso: &'static str,
    t: f32,
}

struct Estado {
    aberto: bool,
    dono: (String, Option<std::path::PathBuf>),
    /// a peça e o laminado que deram este pedido
    pedido: Option<(u64, LaminadoDoc, Result<Bruto, Vec<Falta>>)>,
    rodando: Option<Rodando>,
    rodada: Option<Box<Rodada>>,
    /// pedido que não deu certo, para não tentar de novo a cada quadro
    erro: Option<(u64, String)>,
    /// o clique no 3D entra na lista do molde
    escolhendo: bool,
    sel: usize,
    zona: usize,
    ver: Ver,
    cisalhamento: bool,
    /// distância entre camadas separadas, de 0 a 1
    afastar: f32,
    mostrar: bool,
    /// Nx, Ny, Nxy em N/mm e Mx, My, Mxy em N·mm/mm
    carga: [f64; 6],
    demo: u8,
    midia: Option<Midia>,
}

impl Default for Estado {
    fn default() -> Self {
        Estado {
            aberto: false,
            dono: Default::default(),
            pedido: None,
            rodando: None,
            rodada: None,
            erro: None,
            escolhendo: false,
            sel: 0,
            zona: 0,
            ver: Ver::Camada,
            cisalhamento: false,
            afastar: 0.5,
            mostrar: true,
            carga: [100., 0., 0., 0., 0., 0.],
            demo: 0,
            midia: None,
        }
    }
}

thread_local! {
    static ST: RefCell<Estado> = RefCell::new(Estado::default());
}

impl Estado {
    fn chave(&self) -> Option<u64> {
        self.pedido.as_ref()?.2.as_ref().ok().map(|b| b.chave)
    }
    fn em_dia(&self) -> bool {
        self.rodada.as_ref().is_some_and(|r| Some(r.chave) == self.chave())
    }
    /// Enquanto a conta nova roda, a anterior continua no 3D: sem piscar a cada valor digitado.
    fn mostrando(&self) -> bool {
        self.aberto && self.mostrar && (self.em_dia() || self.rodando.is_some() && self.rodada.is_some())
    }
}

pub fn aberto() -> bool {
    ST.with(|s| s.borrow().aberto)
}

fn mostra(v: Ver) -> bool {
    ST.with(|s| {
        let s = s.borrow();
        s.mostrando() && s.ver == v
    })
}

pub fn no_corte() -> bool {
    mostra(Ver::Corte)
}

pub fn nas_fibras() -> bool {
    mostra(Ver::Camada)
}

/// Superfícies clicadas no 3D que servem de molde.
fn clicadas(app: &App, com_arvore: bool) -> Vec<SurfRef> {
    app.seed(com_arvore).surface.into_iter().filter(|s| !matches!(s, SurfRef::Plane(_))).collect()
}

/// Botão da barra.
pub fn acao(app: &mut App, a: AcaoLam) {
    if app.sem_peca_em_edicao() {
        app.toast(tr("O laminado usa uma peça: abra uma peça primeiro.").to_string(), true);
        return;
    }
    let tinha = app.open.doc.laminado.is_some();
    if !tinha {
        // o que já está escolhido vira o molde
        let antes = app.open.doc.clone();
        app.open.doc.laminado = Some(comp::novo(clicadas(app, true)));
        app.picks.clear();
        app.push_undo_pub(antes);
    }
    let mut st = ST.with(|s| s.take());
    let fechar = a == AcaoLam::Molde && st.aberto && tinha;
    st.aberto = !fechar;
    let em_dia = st.em_dia();
    match a {
        AcaoLam::Molde => st.escolhendo = app.open.doc.laminado.as_ref().is_some_and(|l| l.molde.is_empty()),
        AcaoLam::Camada if tinha => {
            let antes = app.open.doc.clone();
            if let Some(l) = &mut app.open.doc.laminado {
                st.sel = acrescentar(l, st.sel);
            }
            app.push_undo_pub(antes);
        }
        AcaoLam::Camada => {}
        AcaoLam::Corte | AcaoLam::Fibras => {
            let v = if a == AcaoLam::Corte { Ver::Corte } else { Ver::Camada };
            // o segundo clique esconde
            st.mostrar = !(st.mostrar && st.ver == v && tinha);
            st.ver = v;
        }
        AcaoLam::Livro if em_dia => exportar(app, &st, Arquivo::Pagina),
        AcaoLam::Solido if em_dia => solido(app, &st),
        AcaoLam::Livro | AcaoLam::Solido => app.toast(tr("O laminado ainda não está pronto: veja no painel o que falta.").to_string(), true),
    }
    ST.with(|s| s.replace(st));
    app.scene_dirty = true;
}

/// Nova camada depois da escolhida, com o material dela e o próximo ângulo de costume.
fn acrescentar(l: &mut LaminadoDoc, sel: usize) -> usize {
    let base = l.camadas.get(sel).or(l.camadas.last()).cloned();
    let material = base.as_ref().map(|c| c.material.clone()).or(l.materiais.first().map(|m| m.nome.clone())).unwrap_or_default();
    let angulo = base.map_or(0., |c| match c.angulo {
        0. => 45.,
        45. => -45.,
        -45. => 90.,
        _ => 0.,
    });
    let nome = (1..).map(|n| format!("{} {n}", tr("Camada"))).find(|n| l.camadas.iter().all(|c| c.nome != *n)).unwrap_or_default();
    let i = if l.camadas.is_empty() { 0 } else { (sel + 1).min(l.camadas.len()) };
    l.camadas.insert(i, CamadaLam { nome, material, angulo, contorno: ContornoLam::Inteiro, ativa: true });
    i
}

// ------------------------------------------------------------------ conta

fn calcular(b: Bruto, parar: &AtomicBool) -> Result<Box<Rodada>, Falha> {
    let (chave, quais) = (b.chave, b.quais.clone());
    let parou = || parar.load(Ordering::Relaxed);
    let e = b.entrada().ok_or(Falha::SemArea)?;
    let r = e.calcular(&parou).map_err(Falha::Conta)?;
    let vistas = vistas(&e, &r, e.molde.diagonal / 45., &parou);
    if parou() {
        return Err(Falha::Conta(ErroLam::Cancelado));
    }
    let s = Superficie::nova(&e.molde);
    let com_normal = |l: &Vec<[f64; 3]>| l.iter().filter_map(|p| Some((*p, s.perto(*p)?.1))).collect();
    let linhas = r.camadas.iter().map(|c| c.linhas.iter().map(com_normal).collect()).collect();
    let corte = corte(&e, &r);
    Ok(Box::new(Rodada { chave, quais, vistas, corte, linhas, e, r }))
}

fn texto_do_erro(f: &Falha) -> String {
    match f {
        Falha::SemArea => tr("A superfície escolhida não tem área.").into(),
        Falha::Conta(e) => match e {
            ErroLam::SemCamadas => tr("Acrescente ao menos uma camada ligada.").into(),
            ErroLam::Material(n, p) => format!("{n}: {}", tr(p)),
            ErroLam::ContornosDemais => tr("São contornos diferentes demais: use até 64.").into(),
            ErroLam::Indice | ErroLam::Cancelado => tr("A conta não terminou. Mude algo no laminado para tentar de novo.").into(),
        },
    }
}

/// Mantém o pedido e o resultado em dia com a peça.
fn atualizar(app: &mut App, ctx: &egui::Context, st: &mut Estado) {
    let dono = (app.open.doc.name.clone(), app.open.file.clone());
    if st.dono != dono {
        if let Some(r) = &st.rodando {
            r.parar.store(true, Ordering::Relaxed);
        }
        *st = Estado { aberto: st.aberto, demo: st.demo, ver: st.ver, cisalhamento: st.cisalhamento, sel: st.sel, midia: st.midia, dono, ..Default::default() };
        app.scene_dirty = true;
    }
    let gen = app.geracao();
    match (&app.open.doc.laminado, &app.result) {
        (Some(l), Some(r)) if !app.calculando() => {
            if st.pedido.as_ref().is_none_or(|p| p.0 != gen || p.1 != *l) {
                st.pedido = Some((gen, l.clone(), comp::montar(r, l)));
                app.scene_dirty = true;
            }
        }
        (None, _) => (st.pedido, st.rodada) = (None, None),
        _ => {}
    }
    let chave = st.chave();
    if st.rodando.as_ref().is_some_and(|r| Some(r.chave) != chave) {
        if let Some(r) = st.rodando.take() {
            r.parar.store(true, Ordering::Relaxed);
        }
    }
    let falhou = st.erro.as_ref().is_some_and(|e| Some(e.0) == chave);
    if let (false, None, false, Some((_, _, Ok(b)))) = (st.em_dia(), &st.rodando, falhou, &st.pedido) {
        let (tx, rx) = channel();
        let parar = Arc::new(AtomicBool::new(false));
        let (b2, p2, c) = (b.clone(), parar.clone(), ctx.clone());
        st.rodando = Some(Rodando { chave: b.chave, parar, rx });
        std::thread::spawn(move || {
            let _ = tx.send(calcular(b2, &p2));
            c.request_repaint();
        });
    }
    let fim = st.rodando.as_ref().and_then(|r| match r.rx.try_recv() {
        Ok(x) => Some((r.chave, x)),
        Err(TryRecvError::Disconnected) => Some((r.chave, Err(Falha::Conta(ErroLam::Indice)))),
        Err(TryRecvError::Empty) => None,
    });
    if let Some((k, x)) = fim {
        st.rodando = None;
        match x {
            Ok(r) => (st.rodada, st.erro) = (Some(r), None),
            Err(f) => st.erro = Some((k, texto_do_erro(&f))),
        }
        app.scene_dirty = true;
        ctx.request_repaint();
    }
    if st.rodando.is_some() {
        ctx.request_repaint_after(Duration::from_millis(80));
    }
}

// ------------------------------------------------------------------ painel

fn aviso(ui: &mut egui::Ui, t: impl std::fmt::Display) {
    ui.label(RichText::new(format!("⚠ {}", crate::i18n::tr_msg(&t.to_string()))).small().color(crate::theme::st_warn()));
}

fn erro(ui: &mut egui::Ui, t: impl std::fmt::Display) {
    ui.label(RichText::new(format!("✖ {}", crate::i18n::tr_msg(&t.to_string()))).small().color(crate::theme::st_err()));
}

/// Cor da camada pelo ângulo: vai de uma cor do tema a outra; o sentido fica por conta do risco.
fn cor_do_angulo(v: &egui::Visuals, graus: f64) -> Color32 {
    let (a, b) = (crate::theme::accent(v).to_array(), crate::theme::papel_ferramenta().to_array());
    let t = (sequencia::reduzir(graus).abs() / 90.) as f32;
    crate::theme::cor_de([0, 1, 2].map(|k| (a[k] as f32 * (1. - t) + b[k] as f32 * t).round() as u8))
}

fn nome_do_contorno(doc: &Document, c: ContornoLam) -> String {
    match c {
        ContornoLam::Inteiro => tr("Molde inteiro").into(),
        ContornoLam::Esboco(id) => doc.name_of(id),
    }
}

fn painel_molde(ui: &mut egui::Ui, app: &App, st: &mut Estado, l: &mut LaminadoDoc, cliques: &[SurfRef]) {
    let faltas = st.pedido.as_ref().and_then(|p| p.2.as_ref().err());
    let ruim = l.molde.is_empty() || faltas.is_some_and(|f| f.iter().any(|x| matches!(x, Falta::SuperficiePerdida(_))));
    passo(ui, 1, "Molde", Some(!ruim));
    let doc = &app.open.doc;
    let vazia = crate::slots::surf();
    let mut itens = if l.molde.is_empty() { vec![vazia] } else { l.molde.clone() };
    crate::geo_ui::bag(
        ui,
        "lam_molde",
        "Superfícies",
        &mut itens,
        cliques,
        1,
        |s| if *s == vazia { tr("clique uma superfície no 3D").to_string() } else { crate::geo_ui::surf_name(doc, s) },
        |ui, _, _| fraco(ui, tr("Clique outra superfície para somar; clique de novo numa escolhida para tirar.")),
        || vazia,
        Some(vazia),
        crate::geo_ui::mesma_superficie,
    );
    itens.retain(|s| *s != vazia);
    l.molde = itens;
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut st.escolhendo, tr("Escolher no 3D")).on_hover_text(tr("Ligado, cada superfície clicada entra na lista ou sai dela. Desligue para clicar sem mudar o molde."));
        ui.checkbox(&mut l.inverter, tr("Outro lado")).on_hover_text(tr("As camadas crescem para o outro lado da superfície."));
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("0°").on_hover_text(tr("Direção de referência: o eixo da peça deitado sobre o molde. Todo ângulo é contado a partir dela, na seta do 3D."));
        for (e, n) in EixoZero::TODOS {
            ui.selectable_value(&mut l.eixo, e, n).on_hover_text(tr("Na direção deste eixo da peça."));
        }
        ui.add(dv(&mut l.giro).speed(1.).range(-180.0..=180.).suffix("°").rotulo(tr("Giro")).dica(tr("Gira o 0° sobre o molde. Exemplo: 15 quando a peça trabalha torta em relação ao eixo.")));
    });
    ui.horizontal_wrapped(|ui| {
        let onde = l.semente.map_or(tr("centro do molde").to_string(), |p| format!("({})", p.map(|v| fmt((v * 10.).round() / 10.)).join("; ")));
        ui.label(format!("{}: {onde}", tr("Começo"))).on_hover_text(tr("Ponto em que a camada encosta primeiro. A partir dele ela é assentada para os lados, e o cisalhamento cresce com a distância."));
        let ponto = app.picks.iter().rev().find_map(|p| match p {
            crate::picking::Pick::Face { point, .. } => Some(point.map(f64::from)),
            _ => None,
        });
        if ui.add_enabled(ponto.is_some() && !st.escolhendo, egui::Button::new(tr("Usar o clique"))).on_hover_text(tr("Clique um ponto do molde no 3D, com Escolher no 3D desligado, e use este botão.")).clicked() {
            l.semente = ponto;
        }
        if l.semente.is_some() && ui.button(tr("Centro")).on_hover_text(tr("Volta ao centro do molde.")).clicked() {
            l.semente = None;
        }
    });
}

fn simetrias() -> [(SimetriaLam, &'static str, &'static str); 3] {
    [
        (SimetriaLam::Espelhada, tr("Espelhar a lista"), tr("A lista é a metade de baixo e se repete ao contrário por cima. A peça não empena ao curar.")),
        (SimetriaLam::MeioUnico, tr("Espelhar, com a última única"), tr("Espelha tudo menos a última camada, que fica uma vez só no meio. Exemplo: núcleo de espuma entre duas peles.")),
        (SimetriaLam::Nenhuma, tr("Lista inteira"), tr("A lista é a pilha inteira, da que encosta no molde à última.")),
    ]
}

fn painel_camadas(ui: &mut egui::Ui, app: &App, st: &mut Estado, l: &mut LaminadoDoc) {
    passo(ui, 2, "Camadas", Some(l.camadas.iter().any(|c| c.ativa)));
    let nomes = simetrias();
    let atual = nomes.iter().find(|s| s.0 == l.simetria).map_or("", |s| s.1);
    egui::ComboBox::from_id_salt("lam_simetria").selected_text(atual).width(largura_lista(ui, 240.)).truncate().show_ui(ui, |ui| {
        for (s, n, d) in nomes {
            ui.selectable_value(&mut l.simetria, s, n).on_hover_text(d);
        }
    });
    let ang: Vec<f64> = l.camadas.iter().filter(|c| c.ativa).map(|c| c.angulo).collect();
    fraco(ui, format!("{} · {} {}", notacao(&ang, comp::simetria(l.simetria)), fenkra_laminado::expandir(ang.len(), comp::simetria(l.simetria)).len(), tr("camadas ao todo")));
    fraco(ui, tr("A primeira encosta no molde."));
    let doc = &app.open.doc;
    let v = ui.visuals().clone();
    egui::ScrollArea::vertical().id_salt("lam_lista").max_height(190.).show(ui, |ui| {
        for (i, c) in l.camadas.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.checkbox(&mut c.ativa, "").on_hover_text(tr("Desligada, a camada continua na lista e sai da conta."));
                let (r, _) = ui.allocate_exact_size(egui::vec2(22., 14.), egui::Sense::hover());
                amostra(ui.painter(), r, cor_do_angulo(&v, c.angulo), c.angulo, v.extreme_bg_color);
                let onde = if c.contorno == ContornoLam::Inteiro { String::new() } else { format!(" · {}", nome_do_contorno(doc, c.contorno)) };
                let t = RichText::new(format!("{}. {} · {}°{onde}", i + 1, c.nome, fmt(c.angulo)));
                let tam = egui::vec2(crate::ui_ext::sobra(ui).max(60.), 20.);
                // à esquerda, como toda lista: os números ficam numa coluna
                ui.allocate_ui_with_layout(tam, egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                    let b = egui::Button::selectable(st.sel == i, if c.ativa { t } else { t.weak() }).truncate();
                    if ui.add(b).clicked() {
                        st.sel = i;
                    }
                });
            });
        }
    });
    let n = l.camadas.len();
    ui.horizontal_wrapped(|ui| {
        if ui.button(format!("+ {}", tr("Camada"))).on_hover_text(tr("Acrescenta uma camada depois da escolhida, com o mesmo material.")).clicked() {
            st.sel = acrescentar(l, st.sel);
        }
        let tem = st.sel < n;
        if ui.add_enabled(tem, egui::Button::new(tr("Duplicar"))).on_hover_text(tr("Repete a camada escolhida logo depois dela.")).clicked() {
            let c = l.camadas[st.sel].clone();
            l.camadas.insert(st.sel + 1, c);
            st.sel += 1;
        }
        if ui.add_enabled(tem && st.sel > 0, egui::Button::new("↑")).on_hover_text(tr("Leva para mais perto do molde.")).clicked() {
            l.camadas.swap(st.sel, st.sel - 1);
            st.sel -= 1;
        }
        if ui.add_enabled(tem && st.sel + 1 < n, egui::Button::new("↓")).on_hover_text(tr("Leva para mais longe do molde.")).clicked() {
            l.camadas.swap(st.sel, st.sel + 1);
            st.sel += 1;
        }
        if ui.add_enabled(tem, egui::Button::new(tr("Tirar"))).on_hover_text(tr("Tira a camada escolhida da lista.")).clicked() {
            l.camadas.remove(st.sel);
            st.sel = st.sel.min(l.camadas.len().saturating_sub(1));
        }
    });
    let Some(c) = l.camadas.get_mut(st.sel) else { return };
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(tr("Nome"));
        ui.add(egui::TextEdit::singleline(&mut c.nome).desired_width(largura_lista(ui, 200.))).on_hover_text(tr("Vai no livro de camadas e no DXF. Exemplo: Pele externa 1."));
    });
    ui.horizontal_wrapped(|ui| {
        ui.add(dv(&mut c.angulo).speed(1.).range(-180.0..=180.).suffix("°").rotulo(tr("Ângulo")).dica(tr("Direção da fibra a partir do 0°. Exemplo: 45 para resistir a torção.")));
        for a in [0., 45., -45., 90.] {
            ui.selectable_value(&mut c.angulo, a, format!("{}°", fmt(a))).on_hover_text(tr("Ângulo de costume."));
        }
    });
    ui.horizontal(|ui| {
        ui.label(tr("Material"));
        egui::ComboBox::from_id_salt("lam_material").selected_text(c.material.as_str()).width(largura_lista(ui, 240.)).truncate().show_ui(ui, |ui| {
            for m in &l.materiais {
                ui.selectable_value(&mut c.material, m.nome.clone(), m.nome.as_str());
            }
            ui.separator();
            for i in 0..fenkra_laminado::FABRICA.len() {
                let m = comp::de_fabrica(i);
                if !l.materiais.iter().any(|x| x.nome == m.nome) && ui.selectable_label(false, format!("+ {}", m.nome)).clicked() {
                    c.material = m.nome;
                }
            }
        }).response.on_hover_text(tr("Material desta camada. Os números dele ficam em Dados do material, logo abaixo."));
    });
    // material de fábrica escolhido entra na lista da peça
    if !l.materiais.iter().any(|m| m.nome == c.material) {
        if let Some(m) = (0..fenkra_laminado::FABRICA.len()).map(comp::de_fabrica).find(|m| m.nome == c.material) {
            l.materiais.push(m);
        }
    }
    ui.horizontal(|ui| {
        ui.label(tr("Contorno"));
        egui::ComboBox::from_id_salt("lam_contorno").selected_text(nome_do_contorno(doc, c.contorno)).width(largura_lista(ui, 240.)).truncate().show_ui(ui, |ui| {
            ui.selectable_value(&mut c.contorno, ContornoLam::Inteiro, tr("Molde inteiro"));
            for f in doc.features.iter().filter(|f| matches!(f.kind, FeatureKind::Sketch(_))) {
                ui.selectable_value(&mut c.contorno, ContornoLam::Esboco(f.id), doc.name_of(f.id));
            }
        }).response.on_hover_text(tr("Até onde a camada vai. Para um reforço, desenhe um sketch fechado num plano em frente ao molde: ele é levado à superfície pela normal do plano."));
    });
    painel_material(ui, l, st.sel);
}

fn painel_material(ui: &mut egui::Ui, l: &mut LaminadoDoc, sel: usize) {
    let Some(i) = l.camadas.get(sel).and_then(|c| l.materiais.iter().position(|m| m.nome == c.material)) else { return };
    let antigo = l.materiais[i].nome.clone();
    let m = &mut l.materiais[i];
    if m.exemplo {
        aviso(ui, tr("Material de exemplo: troque os números pelos da ficha do fornecedor antes de usar o resultado."));
    }
    let mut nome = m.nome.clone();
    egui::CollapsingHeader::new(tr("Dados do material")).id_salt("lam_mat").show(ui, |ui| {
        ui.add(egui::TextEdit::singleline(&mut nome).desired_width(largura_lista(ui, 260.))).on_hover_text(tr("Nome do material. Exemplo: Carbono 200 g/m² do fornecedor."));
        ui.horizontal_wrapped(|ui| {
            for (f, n) in [(FamiliaLam::Unidirecional, "Unidirecional"), (FamiliaLam::Tecido, "Tecido"), (FamiliaLam::Nucleo, "Núcleo")] {
                ui.selectable_value(&mut m.familia, f, tr(n)).on_hover_text(tr("Unidirecional tem fibra numa direção; tecido, em duas; núcleo é espuma, colmeia ou madeira entre as peles."));
            }
        });
        egui::Grid::new("lam_mat_g").num_columns(2).spacing([8., 3.]).show(ui, |ui| {
            let mut campo = |v: &mut f64, n: &str, u: &str, passo: f64, d: &str| {
                ui.label(tr(n));
                ui.add(dv(v).speed(passo).range(0.0..=1e6).max_decimals(4).suffix(u.to_string()).dica(tr(d)));
                ui.end_row();
            };
            campo(&mut m.espessura, "Espessura curada", " mm", 0.005, "De uma camada, depois de curada. Exemplo: 0,2.");
            campo(&mut m.densidade, "Densidade", " g/cm³", 0.01, "Do laminado curado, fibra e resina. Exemplo: carbono com epóxi, perto de 1,6.");
            campo(&mut m.e1, "E na fibra", " MPa", 500., "Rigidez na direção da fibra. Exemplo: carbono unidirecional, perto de 130000.");
            campo(&mut m.e2, "E atravessado", " MPa", 50., "Rigidez atravessada à fibra. Exemplo: carbono unidirecional, perto de 9000.");
            campo(&mut m.g12, "G no plano", " MPa", 50., "Rigidez ao cisalhamento no plano da camada. Exemplo: 5000.");
            campo(&mut m.nu12, "ν", "", 0.01, "Quanto a camada afina atravessada quando se puxa na fibra. Exemplo: 0,3.");
            campo(&mut m.cisalhamento[0], "Fibra gira sem rugas até", "°", 1., "Acima deste ângulo o 3D avisa que a camada pode enrugar. Exemplo: 30 num tecido comum. Tire do ensaio do seu tecido.");
            campo(&mut m.cisalhamento[1], "Limite de giro", "°", 1., "Acima deste ângulo a camada não assenta: corte em duas ou mude o começo. Exemplo: 45.");
        });
        fraco(ui, tr("Resistências, em MPa. Zero é sem dado: a conta mostra a tensão e não dá fator de segurança."));
        egui::Grid::new("lam_mat_r").num_columns(2).spacing([8., 3.]).show(ui, |ui| {
            for (v, n) in m.resistencia.iter_mut().zip(["Tração na fibra", "Compressão na fibra", "Tração atravessada", "Compressão atravessada", "Cisalhamento no plano"]) {
                ui.label(tr(n));
                ui.add(dv(v).speed(5.).range(0.0..=1e5).suffix(" MPa").dica(tr("Da ficha do fornecedor ou do seu ensaio. Exemplo: 1500. Zero é sem dado.")));
                ui.end_row();
            }
        });
        if m.exemplo && ui.button(tr("Conferi os números")).on_hover_text(tr("Tira o aviso de exemplo deste material.")).clicked() {
            m.exemplo = false;
        }
    });
    let livre = !nome.trim().is_empty() && !l.materiais.iter().any(|x| x.nome == nome);
    if nome != antigo && livre {
        l.camadas.iter_mut().filter(|c| c.material == antigo).for_each(|c| c.material = nome.clone());
        l.materiais[i].nome = nome;
    }
}

/// Retângulo com o risco na direção da fibra: o ângulo se lê sem depender da cor.
fn amostra(p: &egui::Painter, r: Rect, cor: Color32, graus: f64, risco: Color32) {
    p.rect_filled(r, 0., cor);
    let (s, c) = (graus.to_radians().sin() as f32, graus.to_radians().cos() as f32);
    let p = p.with_clip_rect(r.intersect(p.clip_rect()));
    // de ponta (90°) a fibra aparece como pontos; as outras, como riscos inclinados
    let passo = 7.;
    if c.abs() < 0.05 {
        let mut x = r.left() + passo / 2.;
        while x < r.right() {
            p.circle_filled(egui::pos2(x, r.center().y), 1.3, risco);
            x += passo;
        }
        return;
    }
    if s.abs() < 0.05 {
        p.line_segment([r.left_center(), r.right_center()], Stroke::new(1., risco));
        return;
    }
    let d = egui::vec2(c, -s) * 40.;
    let mut x = r.left() - r.height();
    while x < r.right() + r.height() {
        let m = egui::pos2(x, r.center().y);
        p.line_segment([m - d, m + d], Stroke::new(1., risco));
        x += passo;
    }
}

/// Corte esquemático: uma coluna por zona, com a espessura aumentada e a rampa entre elas.
fn desenho_do_corte(ui: &mut egui::Ui, rod: &Rodada, zona: &mut usize) {
    let v = ui.visuals().clone();
    let (e, r) = (&rod.e, &rod.r);
    // da mais fina à mais grossa
    let mut ordem: Vec<usize> = (0..r.zonas.len()).collect();
    ordem.sort_by(|a, b| r.zonas[*a].espessura.total_cmp(&r.zonas[*b].espessura));
    ordem.truncate(6);
    let maior = r.zonas.iter().map(|z| z.espessura).fold(1e-9, f64::max);
    let largura = crate::ui_ext::sobra(ui).max(120.);
    let altura = (r.pilha.len() as f32 * 16.).clamp(70., 190.);
    let (area, resp) = ui.allocate_exact_size(egui::vec2(largura, altura + 26.), egui::Sense::click());
    let p = ui.painter_at(area);
    let escala = altura / maior as f32;
    let col = largura / ordem.len() as f32;
    let rampa = if ordem.len() > 1 { (col * 0.22).min(26.) } else { 0. };
    // base de cada camada da pilha em cada zona; quem não passa tem altura zero
    let perfis: Vec<Vec<[f32; 2]>> = ordem.iter().map(|z| {
        let mut h = 0.;
        (0..r.pilha.len()).map(|k| {
            let a = h;
            if r.zonas[*z].camadas.contains(&k) {
                h += e.materiais[e.camadas[r.pilha[k].base].material].espessura as f32 * escala;
            }
            [a, h]
        }).collect()
    }).collect();
    let chao = area.top() + altura;
    for k in 0..r.pilha.len() {
        let c = &e.camadas[r.pilha[k].base];
        let cor = cor_do_angulo(&v, c.angulo);
        for (j, h) in perfis.iter().enumerate() {
            let [x0, x1] = [area.left() + col * j as f32 + if j > 0 { rampa / 2. } else { 0. }, area.left() + col * (j + 1) as f32 - if j + 1 < perfis.len() { rampa / 2. } else { 0. }];
            let [a, b] = h[k];
            if b > a {
                let q = Rect::from_min_max(egui::pos2(x0, chao - b), egui::pos2(x1, chao - a));
                if q.height() >= 5. { amostra(&p, q, cor, c.angulo, v.extreme_bg_color.gamma_multiply(0.7)) } else { p.rect_filled(q, 0., cor); }
                p.line_segment([q.left_top(), q.right_top()], Stroke::new(1., v.extreme_bg_color));
            }
            let Some([c2, d2]) = perfis.get(j + 1).map(|n| n[k]) else { continue };
            if b > a || d2 > c2 {
                let x2 = x1 + rampa;
                let quad = vec![egui::pos2(x1, chao - a), egui::pos2(x2, chao - c2), egui::pos2(x2, chao - d2), egui::pos2(x1, chao - b)];
                p.add(egui::Shape::convex_polygon(quad, cor, Stroke::NONE));
                p.line_segment([egui::pos2(x1, chao - b), egui::pos2(x2, chao - d2)], Stroke::new(1., v.extreme_bg_color));
            }
        }
    }
    // a face do molde
    p.line_segment([egui::pos2(area.left(), chao + 1.), egui::pos2(area.right(), chao + 1.)], Stroke::new(2.5, v.strong_text_color()));
    let letra = egui::TextStyle::Small.resolve(ui.style());
    for (j, z) in ordem.iter().enumerate() {
        let x = area.left() + col * (j as f32 + 0.5);
        p.text(egui::pos2(x, chao + 6.), egui::Align2::CENTER_TOP, format!("{} · {} mm", *z + 1, n3(r.zonas[*z].espessura)), letra.clone(), if z == zona { v.strong_text_color() } else { v.text_color() });
        if z == zona && ordem.len() > 1 {
            let q = Rect::from_min_max(egui::pos2(x - col / 2. + 1., chao - r.zonas[*z].espessura as f32 * escala), egui::pos2(x + col / 2. - 1., chao));
            p.rect_stroke(q, 0., Stroke::new(2., v.strong_text_color()), egui::StrokeKind::Inside);
        }
    }
    if let Some(q) = resp.interact_pointer_pos().filter(|_| resp.clicked()) {
        *zona = ordem[(((q.x - area.left()) / col) as usize).min(ordem.len() - 1)];
    }
    resp.on_hover_text(tr("Uma coluna por zona, com a espessura aumentada. O risco mostra o ângulo da fibra. Clique numa coluna para ver os números dela."));
}

fn painel_corte(ui: &mut egui::Ui, st: &mut Estado) {
    passo(ui, 3, "Corte e fibras", None);
    let Some(rod) = &st.rodada else {
        fraco(ui, tr("Aparece aqui e no 3D quando o molde e as camadas estiverem prontos."));
        return;
    };
    st.zona = st.zona.min(rod.r.zonas.len().saturating_sub(1));
    desenho_do_corte(ui, rod, &mut st.zona);
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut st.mostrar, tr("No 3D")).on_hover_text(tr("Desenha o laminado sobre o molde."));
        ui.selectable_value(&mut st.ver, Ver::Camada, tr("Camada")).on_hover_text(tr("Só a camada escolhida na lista, com a direção das fibras."));
        ui.selectable_value(&mut st.ver, Ver::Todas, tr("Separadas")).on_hover_text(tr("A pilha inteira, uma camada afastada da outra."));
        ui.selectable_value(&mut st.ver, Ver::Corte, tr("Corte")).on_hover_text(tr("Corta o molde ao longo do 0°, no começo da laminação, com a espessura aumentada."));
    });
    match st.ver {
        Ver::Camada => {
            ui.checkbox(&mut st.cisalhamento, tr("Mapa de cisalhamento")).on_hover_text(tr("Quanto a fibra girou para assentar na curva. Verde assenta, aviso pode enrugar, erro não assenta."));
        }
        Ver::Todas => {
            ui.add(crate::ui_ext::slider(&mut st.afastar, 0.0..=1.).show_value(false).text(tr("Distância")));
        }
        Ver::Corte => {}
    }
    let Some(k) = rod.quais.iter().position(|q| *q == st.sel) else { return };
    let (c, m) = (&rod.r.camadas[k], &rod.e.materiais[rod.e.camadas[k].material]);
    if c.rede.is_some() {
        let t = format!("{} {}°", tr("Maior giro da fibra nesta camada:"), n3((c.cisalhamento * 10.).round() / 10.));
        if c.cisalhamento >= m.cis_limite {
            erro(ui, format!("{t}. {}", tr("Passa do limite: corte a camada em duas ou mude o começo.")));
        } else if c.cisalhamento >= m.cis_aviso {
            aviso(ui, format!("{t}. {}", tr("Pode enrugar.")));
        } else {
            fraco(ui, t);
        }
        if m.familia == fenkra_laminado::Familia::Tecido && c.cisalhamento > 1. {
            // o tecido que fecha junta mais fibra na mesma área
            fraco(ui, format!("{} {} mm", tr("Ali ela engrossa para"), n3(m.espessura / c.cisalhamento.to_radians().cos().max(0.05))));
        }
    }
    if let Err(x) = &c.plano {
        aviso(ui, texto_do_plano(*x));
    }
}

fn texto_do_plano(e: ErroPlano) -> &'static str {
    match e {
        ErroPlano::ForaDoMolde => tr("O contorno desta camada não passa pelo molde: ela não entra em lugar nenhum."),
        ErroPlano::SemBorda => tr("O molde não tem borda aqui, então não há corte plano. Divida a superfície."),
        ErroPlano::NaoAlcanca => tr("A camada não chega a uma parte do molde sem dobrar. Mude o começo ou divida a camada."),
        ErroPlano::Rede(ErroRede::DaAVolta) => tr("O molde dá a volta e a camada passaria por cima dela mesma. Divida a superfície."),
        ErroPlano::Rede(ErroRede::SemDirecao) => tr("O 0° fura o molde de frente no começo da laminação. Escolha outro eixo."),
        ErroPlano::Rede(_) => tr("A curvatura é forte demais para assentar a camada a partir deste começo. Escolha outro."),
    }
}

fn texto_do_aviso(a: &Aviso) -> String {
    match a {
        Aviso::NaoSimetrico => tr("A pilha não é simétrica: a peça empena ao curar.").into(),
        Aviso::NaoBalanceado => tr("Falta o par de alguma camada inclinada: puxar a peça também a entorta.").into(),
        Aviso::Agrupadas(n) => format!("{n} {}", tr("camadas seguidas no mesmo ângulo: a resina pode trincar entre elas. Intercale.")),
        Aviso::FaltaDirecao => tr("Menos de um décimo das camadas em 0°, 45°, −45° ou 90°: a peça fica fraca nessa direção.").into(),
    }
}

fn painel_resultado(ui: &mut egui::Ui, st: &mut Estado) {
    let em_dia = st.em_dia();
    passo(ui, 4, "Resultado", Some(em_dia));
    if let Some((_, _, Err(f))) = &st.pedido {
        f.iter().for_each(|x| erro(ui, comp::texto_da_falta(x)));
    }
    if let Some((_, t)) = st.erro.as_ref().filter(|e| Some(e.0) == st.chave()) {
        erro(ui, t);
    }
    if st.rodando.is_some() {
        ui.horizontal(|ui| {
            ui.spinner();
            fraco(ui, tr("Atualizando…"));
        });
    }
    let Some(rod) = st.rodada.as_ref().filter(|_| em_dia) else { return };
    let r = &rod.r;
    ui.label(RichText::new(format!("{} {} g · {} cm²", tr("Massa"), n3(r.massa), n3(r.area / 100.))).strong()).on_hover_text(tr("Área de cada camada sobre o molde vezes a espessura e a densidade dela, sem a sobra do corte."));
    egui::Grid::new("lam_zonas").num_columns(5).striped(true).spacing([10., 2.]).show(ui, |ui| {
        for t in ["Zona", "Camadas", "mm", "cm²", "g"] {
            ui.label(RichText::new(tr(t)).small().weak());
        }
        ui.end_row();
        for (i, z) in r.zonas.iter().enumerate().take(12) {
            if ui.selectable_label(st.zona == i, format!("{}", i + 1)).on_hover_text(tr("Região em que passam as mesmas camadas.")).clicked() {
                st.zona = i;
            }
            ui.label(z.camadas.len().to_string());
            ui.label(n3(z.espessura));
            ui.label(n3(z.area / 100.));
            ui.label(n3(z.massa));
            ui.end_row();
        }
    });
    let Some(z) = r.zonas.get(st.zona) else { return };
    if z.camadas.is_empty() {
        fraco(ui, tr("Nenhuma camada passa por esta zona."));
        return;
    }
    if let Some(q) = z.rigidez.equivalente() {
        ui.label(format!("Ex {} · Ey {} · Gxy {} GPa · ν {}", n3(q.ex / 1e3), n3(q.ey / 1e3), n3(q.gxy / 1e3), n3(q.nuxy))).on_hover_text(tr("Rigidez da zona como se fosse um material só, para puxar no plano. X é o 0°."));
    }
    z.avisos.iter().for_each(|a| aviso(ui, texto_do_aviso(a)));
    if z.camadas.iter().any(|k| rod.e.materiais[rod.e.camadas[r.pilha[*k].base].material].exemplo) {
        aviso(ui, tr("Há material de exemplo nesta zona."));
    }
    egui::CollapsingHeader::new(tr("Matrizes A, B e D")).id_salt("lam_abd").show(ui, |ui| {
        for (n, m, u, d) in [("A", &z.rigidez.a, "N/mm", "Força no plano para esticar."), ("B", &z.rigidez.b, "N", "Liga esticar com curvar. Zero na pilha simétrica."), ("D", &z.rigidez.d, "N·mm", "Momento para curvar.")] {
            ui.label(RichText::new(format!("{n} ({u})")).small().strong()).on_hover_text(tr(d));
            egui::Grid::new(("lam_abd", n)).num_columns(3).spacing([12., 1.]).show(ui, |ui| {
                // resto de conta perto de zero não vira número
                let ref_a = z.rigidez.a[0][0].max(z.rigidez.a[1][1]) * z.espessura.powi(["A", "B", "D"].iter().position(|x| *x == n).unwrap_or(0) as i32);
                for l in m {
                    l.iter().for_each(|v| {
                        ui.label(RichText::new(if v.abs() < 1e-9 * ref_a { "0".into() } else { n3(*v) }).small());
                    });
                    ui.end_row();
                }
            });
        }
    });
    let (carga, zona) = (&mut st.carga, st.zona);
    egui::CollapsingHeader::new(tr("Conferir uma carga")).id_salt("lam_carga").show(ui, |ui| conferencia(ui, rod, zona, carga));
}

/// Tensão por camada sob uma carga por largura, com o fator de cada critério.
fn conferencia(ui: &mut egui::Ui, rod: &Rodada, zona: usize, carga: &mut [f64; 6]) {
    fraco(ui, tr("Carga por milímetro de largura, num trecho plano e longe de furos e bordas."));
    egui::Grid::new("lam_cargas").num_columns(4).spacing([6., 3.]).show(ui, |ui| {
        for i in 0..3 {
            ui.label(["Nx", "Ny", "Nxy"][i]);
            ui.add(dv(&mut carga[i]).speed(1.).range(-1e6..=1e6).suffix(" N/mm").dica(tr("Força no plano dividida pela largura. Exemplo: 1000 N numa tira de 25 mm são 40 N/mm.")));
            ui.label(["Mx", "My", "Mxy"][i]);
            ui.add(dv(&mut carga[i + 3]).speed(1.).range(-1e6..=1e6).suffix(" N").dica(tr("Momento dividido pela largura, em N·mm por mm. Exemplo: 500 N·mm numa tira de 25 mm são 20.")));
            ui.end_row();
        }
    });
    let [a, b, c, d, e, f] = *carga;
    let Some(res) = rod.e.conferir(&rod.r, zona, [a, b, c], [d, e, f]) else {
        aviso(ui, tr("A rigidez desta zona não permite a conta."));
        return;
    };
    let pilha = &rod.r.zonas[zona].camadas;
    let menor = res.iter().filter_map(|c| c.tsai_wu).fold(f64::MAX, f64::min);
    let sem = res.iter().any(|c| c.tsai_wu.is_none());
    egui::ScrollArea::vertical().id_salt("lam_tensoes").max_height(200.).show(ui, |ui| {
        egui::Grid::new("lam_tensoes_g").num_columns(6).striped(true).spacing([8., 2.]).show(ui, |ui| {
            for (t, d) in [("Camada", "Do molde para fora."), ("σ1", "Na direção da fibra, em MPa."), ("σ2", "Atravessada à fibra, em MPa."), ("τ12", "Cisalhamento no plano, em MPa."), ("FS TW", "Quantas vezes a carga pode crescer pelo critério de Tsai-Wu."), ("FS máx", "Quantas vezes a carga pode crescer pelo critério da tensão máxima.")] {
                ui.label(RichText::new(tr(t)).small().weak()).on_hover_text(tr(d));
            }
            ui.end_row();
            for (k, x) in pilha.iter().zip(&res) {
                let c = &rod.e.camadas[rod.r.pilha[*k].base];
                ui.label(RichText::new(format!("{} · {}°", k + 1, fmt(c.angulo))).small());
                x.tensao.iter().for_each(|t| {
                    ui.label(RichText::new(n3(if t.abs() < 1e-6 { 0. } else { *t })).small());
                });
                for v in [x.tsai_wu, x.maxima] {
                    let t = RichText::new(v.map_or("—".into(), |v| if v > 999. { ">999".into() } else { n3(v) })).small();
                    ui.label(if v.is_some_and(|v| v < 1.) { t.color(crate::theme::st_err()) } else { t });
                }
                ui.end_row();
            }
        });
    });
    if menor < f64::MAX {
        let t = format!("{} {}", tr("Menor fator:"), n3(menor));
        if menor < 1. { erro(ui, format!("{t}. {}", tr("A primeira camada falha com esta carga."))) } else { ui.label(t); }
    }
    if sem {
        aviso(ui, tr("Há camada sem resistência informada: sem as cinco, não há fator de segurança para ela."));
    }
}

fn painel_saida(ui: &mut egui::Ui, app: &App, st: &Estado, l: &LaminadoDoc, pedido: &mut Option<Saida>) {
    let em_dia = st.em_dia();
    passo(ui, 5, "Saída", None);
    ui.add_enabled_ui(em_dia, |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Página para imprimir")).on_hover_text(tr("Livro de camadas com a ordem, as zonas e a figura de cada corte. Abre em qualquer navegador.")).clicked() {
                *pedido = Some(Saida::Gravar(Arquivo::Pagina));
            }
            if ui.button(tr("Tabela CSV")).on_hover_text(tr("A mesma ordem de laminação, para planilha.")).clicked() {
                *pedido = Some(Saida::Gravar(Arquivo::Tabela));
            }
            if ui.button(tr("DXF de cada camada")).on_hover_text(tr("Um arquivo por camada, em milímetros, com o corte plano, a direção da fibra e o ponto de começo.")).clicked() {
                *pedido = Some(Saida::Gravar(Arquivo::Dxf));
            }
            if ui.button(tr("Seção para o CalculiX")).on_hover_text(tr("Materiais, orientações e a pilha de cada zona, para incluir numa análise de casca. A malha e os conjuntos ZONA são seus.")).clicked() {
                *pedido = Some(Saida::Gravar(Arquivo::Ccx));
            }
        });
        let feito = comp::espessura_do_solido(&app.open.doc);
        let agora = st.rodada.as_ref().filter(|_| em_dia).map(|r| comp::espessura_inteira(&r.e, &r.r.pilha));
        ui.horizontal_wrapped(|ui| {
            let t = if feito.is_some() { tr("Atualizar sólido") } else { tr("Gerar sólido") };
            if ui.button(t).on_hover_text(tr("Engrossa o molde com as camadas que cobrem ele inteiro. Os reforços locais não entram no sólido.")).clicked() {
                *pedido = Some(Saida::Solido);
            }
        });
        if let (Some(a), Some(b)) = (feito, agora) {
            if (a - b).abs() > 1e-3 {
                aviso(ui, format!("{} {} mm; {} {} mm.", tr("O sólido está com"), n3(a), tr("o laminado, com"), n3(b)));
            }
        }
        if l.camadas.iter().any(|c| c.ativa && c.contorno != ContornoLam::Inteiro) {
            fraco(ui, tr("O sólido não leva os reforços locais; a massa e as zonas acima levam."));
        }
    });
}

/// Estado vazio: ensina o caminho inteiro e abre a peça de exemplo.
fn primeiro_passo(ui: &mut egui::Ui, comecar: &mut bool, exemplo: &mut bool) {
    ui.label(tr("Monte uma peça de fibra camada por camada sobre uma superfície."));
    for (n, t) in [(1, "Clique a superfície do molde e veja para onde aponta o 0°."), (2, "Monte a lista de camadas: material, ângulo e contorno."), (3, "Veja o corte e a direção das fibras."), (4, "Confira espessura, massa e rigidez de cada zona."), (5, "Grave o livro de camadas e o DXF de cada corte.")] {
        ui.horizontal(|ui| {
            ui.label(RichText::new(n.to_string()).strong().color(crate::theme::accent(ui.visuals())));
            ui.add(egui::Label::new(tr(t)).wrap());
        });
    }
    ui.horizontal(|ui| {
        *comecar = ui.button(RichText::new(tr("Começar")).strong()).on_hover_text(tr("Cria um laminado de carbono com camadas a 0°, 45°, −45° e 90°, espelhado.")).clicked();
        *exemplo = ui.button(tr("Abrir o exemplo")).on_hover_text(tr("Abre um painel curvo com reforço local, já laminado.")).clicked();
    });
}

/// `FENKRA_DEMO_COMPOSITOS_PASSO=<3 a 5>`: rola o painel até o passo, para a captura sem mouse.
fn rolar_na_demo(ui: &egui::Ui, n: u8) {
    static PASSO: std::sync::OnceLock<Option<u8>> = std::sync::OnceLock::new();
    if *PASSO.get_or_init(|| std::env::var("FENKRA_DEMO_COMPOSITOS_PASSO").ok()?.parse().ok()) == Some(n) {
        ui.scroll_to_cursor(Some(egui::Align::Min));
    }
}

/// Aviso fixo do painel: vale para todo resultado.
fn limites(ui: &mut egui::Ui) {
    ui.separator();
    ui.label(RichText::new(tr("Estimativa para orientar o projeto. Não substitui a análise, os ensaios e a responsabilidade de um engenheiro.")).small().strong());
    fraco(ui, tr("A rigidez vale para laminado fino e plano. O giro da fibra é só geometria: não vê atrito nem prensa, e na camada unidirecional é uma primeira ideia."));
}

enum Saida {
    Gravar(Arquivo),
    Solido,
}

/// Painel livre. Chamado a cada quadro; também recolhe as contas.
pub fn painel(app: &mut App, ctx: &egui::Context, area: Rect) {
    use crate::paineis::{self, Parte};
    let mut st = ST.with(|s| s.take());
    demo(app, &mut st);
    if !st.aberto || app.sem_peca_em_edicao() {
        // painel fechado não gasta processador
        if let Some(r) = st.rodando.take() {
            r.parar.store(true, Ordering::Relaxed);
        }
        ST.with(|s| s.replace(st));
        return;
    }
    atualizar(app, ctx, &mut st);
    if st.midia.is_some() {
        // gravação de GIF: só a cena, sem painel
        ST.with(|s| s.replace(st));
        ctx.request_repaint();
        return;
    }
    let foto = |s: &Estado| (s.ver, s.cisalhamento, s.afastar.to_bits(), s.mostrar, s.sel);
    let foto_antes = foto(&st);
    let antes = app.open.doc.clone();
    let mut lam = antes.laminado.clone();
    let recebe = app.session.is_none() && app.sketch.is_none() && st.escolhendo && lam.is_some();
    let cliques = if recebe { clicadas(app, false) } else { vec![] };
    if recebe {
        crate::campos::inicio(ctx, 0x1a3_u64 << 32, crate::campos::assinatura(&app.picks));
    }
    let posicao = app.settings.painel("compositos", paineis::Encaixe::Direita);
    let (mut comecar, mut exemplo, mut fechar, mut pedido) = (false, false, false, None);
    let saida = paineis::mostrar_bancada(ctx, area, "compositos", tr("Compósitos").to_string(), posicao, |ui, parte| {
        if parte == Parte::Rodape {
            ui.horizontal(|ui| {
                if lam.is_some() {
                    let r = ui.add_enabled_ui(st.em_dia(), |ui| crate::barra_comando::botao_principal(ui, tr("Livro de camadas").to_string(), 150.)).inner;
                    if r.on_hover_text(tr("Grava a página para imprimir, com a ordem de laminação e os cortes.")).clicked() {
                        pedido = Some(Saida::Gravar(Arquivo::Pagina));
                    }
                }
                if ui.button(tr("Fechar")).clicked() {
                    fechar = true;
                }
            });
            return;
        }
        let Some(l) = &mut lam else {
            primeiro_passo(ui, &mut comecar, &mut exemplo);
            limites(ui);
            return;
        };
        painel_molde(ui, app, &mut st, l, &cliques);
        painel_camadas(ui, app, &mut st, l);
        rolar_na_demo(ui, 3);
        painel_corte(ui, &mut st);
        rolar_na_demo(ui, 4);
        painel_resultado(ui, &mut st);
        rolar_na_demo(ui, 5);
        painel_saida(ui, app, &st, l, &mut pedido);
        limites(ui);
    });
    if let Some(m) = saida.movido {
        app.settings.guardar_painel("compositos", m);
    }
    if recebe && crate::campos::fim(ctx) {
        app.picks.clear();
        app.scene_dirty = true;
    }
    if comecar {
        lam = Some(comp::novo(clicadas(app, true)));
        st.escolhendo = lam.as_ref().is_some_and(|l| l.molde.is_empty());
        app.picks.clear();
    }
    if app.open.doc.laminado != lam {
        // a primeira superfície escolhida basta; para somar outras, a pessoa liga de novo
        if antes.laminado.as_ref().is_some_and(|l| l.molde.is_empty()) && lam.as_ref().is_some_and(|l| !l.molde.is_empty()) {
            st.escolhendo = false;
        }
        app.open.doc.laminado = lam;
        app.push_undo_pub(antes);
        app.scene_dirty = true;
        ctx.request_repaint();
    }
    match pedido {
        Some(Saida::Gravar(a)) => exportar(app, &st, a),
        Some(Saida::Solido) => solido(app, &st),
        None => {}
    }
    if fechar {
        st.aberto = false;
    }
    if fechar || foto_antes != foto(&st) {
        app.scene_dirty = true;
    }
    ST.with(|s| s.replace(st));
    if exemplo {
        app.abrir_exemplo_nomeado(comp::EXEMPLO);
    }
}

// ------------------------------------------------------------------ saída

#[derive(Clone, Copy, PartialEq)]
enum Arquivo {
    Pagina,
    Tabela,
    Dxf,
    Ccx,
}

fn nome_de_arquivo(t: &str) -> String {
    let t: String = t.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let t = t.trim().trim_end_matches('.').to_string();
    if t.is_empty() { "camada".into() } else { t }
}

/// Um DXF por camada da lista que abriu na mesa. Devolve quantos gravou e as que ficaram de fora.
fn gravar_dxf(pasta: &Path, rod: &Rodada) -> std::io::Result<(usize, Vec<String>)> {
    let (mut n, mut fora) = (0, vec![]);
    for (i, c) in rod.e.camadas.iter().enumerate() {
        match livro::dxf(&rod.e, &rod.r, i, &|t| tr(t).to_string()) {
            Some(t) => {
                std::fs::write(pasta.join(format!("{:02}-{}-{}.dxf", i + 1, nome_de_arquivo(&c.nome), c.angulo)), t)?;
                n += 1;
            }
            None => fora.push(c.nome.clone()),
        }
    }
    Ok((n, fora))
}

fn exportar(app: &mut App, st: &Estado, a: Arquivo) {
    let Some(rod) = st.rodada.as_ref().filter(|_| st.em_dia()) else { return };
    let doc = &app.open.doc;
    let camadas = doc.laminado.as_ref().map(|l| l.camadas.clone()).unwrap_or_default();
    // o contorno do cálculo volta ao nome do sketch pela primeira camada que o usa
    let contorno = |k: Option<usize>| match k.and_then(|k| rod.e.camadas.iter().position(|c| c.contorno == Some(k))) {
        Some(i) => camadas.get(rod.quais[i]).map_or(String::new(), |c| nome_do_contorno(doc, c.contorno)),
        None => tr("Molde inteiro").into(),
    };
    let t = |x: &str| tr(x).to_string();
    let nome = nome_de_arquivo(&doc.name);
    let gravado = |p: &Path, r: std::io::Result<()>| match r {
        Ok(()) => (format!("{}: {}", tr("Gravado"), p.display()), false),
        Err(e) => (format!("{}: {e}", p.display()), true),
    };
    let msg = match a {
        Arquivo::Pagina => crate::dialogo_dono::novo().add_filter(tr("Página web"), &["html"]).set_file_name(format!("{nome} - {}.html", tr("livro de camadas"))).save_file().map(|p| {
            let r = std::fs::write(&p, livro::pagina(&doc.name, &rod.e, &rod.r, &contorno, &t));
            gravado(&p, r)
        }),
        Arquivo::Tabela => crate::dialogo_dono::novo().add_filter("CSV", &["csv"]).set_file_name(format!("{nome} - {}.csv", tr("livro de camadas"))).save_file().map(|p| {
            let r = std::fs::write(&p, livro::csv(&rod.e, &rod.r, &contorno, &t));
            gravado(&p, r)
        }),
        Arquivo::Dxf => crate::dialogo_dono::novo().set_title(tr("Pasta para os DXF das camadas")).pick_folder().map(|p| match gravar_dxf(&p, rod) {
            Ok((n, fora)) if fora.is_empty() => (format!("{n} DXF: {}", p.display()), false),
            Ok((n, fora)) => (format!("{n} DXF: {}. {}: {}", p.display(), tr("Sem corte plano"), fora.join(", ")), true),
            Err(e) => (format!("{}: {e}", p.display()), true),
        }),
        Arquivo::Ccx => match fenkra_laminado::ccx::secoes(&rod.e, &rod.r) {
            Ok(texto) => crate::dialogo_dono::novo().add_filter("CalculiX", &["inp"]).set_file_name(format!("{nome} - {}.inp", tr("laminado"))).save_file().map(|p| {
                let r = std::fs::write(&p, &texto);
                gravado(&p, r)
            }),
            Err(e) => Some((crate::i18n::tr_msg(&e).to_string(), true)),
        },
    };
    if let Some((t, ruim)) = msg {
        app.toast(t, ruim);
    }
}

fn solido(app: &mut App, st: &Estado) {
    let Some(rod) = st.rodada.as_ref().filter(|_| st.em_dia()) else { return };
    let t = comp::espessura_inteira(&rod.e, &rod.r.pilha);
    if t <= 0. {
        app.toast(tr("Nenhuma camada cobre o molde inteiro: não há o que engrossar.").to_string(), true);
        return;
    }
    let antes = app.open.doc.clone();
    if comp::gerar_solido(&mut app.open.doc, t).is_none() {
        app.toast(tr("O sólido sai de uma superfície só. Junte as superfícies do molde e use a junção.").to_string(), true);
        return;
    }
    app.push_undo_pub(antes);
    app.request_recompute();
}

// ------------------------------------------------------------------ demonstração e GIFs

/// `FENKRA_DEMO_COMPOSITOS=<vazio|molde|camada|todas|corte|cisalhamento|solido>`: abre a bancada com o
/// exemplo, para a captura sem mouse.
fn demo(app: &mut App, st: &mut Estado) {
    if st.demo == 255 {
        return;
    }
    let q = std::env::var("FENKRA_DEMO_COMPOSITOS").unwrap_or_default();
    if q.is_empty() {
        st.demo = 255;
        return;
    }
    st.aberto = true;
    match q.as_str() {
        "vazio" => app.open.doc.laminado = None,
        "molde" => st.sel = 1,
        "camada" => st.sel = 4,
        "todas" => (st.ver, st.afastar) = (Ver::Todas, 0.8),
        "corte" => st.ver = Ver::Corte,
        "cisalhamento" => (st.cisalhamento, st.sel) = (true, 1),
        "solido" if st.demo == 0 => {
            atualizar_demo(app, st);
            return;
        }
        _ => {}
    }
    st.demo = 255;
}

/// O sólido precisa da conta pronta: espera por ela.
fn atualizar_demo(app: &mut App, st: &mut Estado) {
    if st.em_dia() {
        solido(app, st);
        st.demo = 255;
    }
}

/// Casos que a esteira de mídia grava: um por comando.
pub const CASOS_MIDIA: [&str; 6] = ["lam_molde", "lam_camada", "lam_corte", "lam_fibras", "lam_livro", "lam_solido"];

/// Prepara o caso no painel de exemplo. Devolve se já dá para gravar; é chamado a cada quadro até dar.
pub fn midia_pronta(caso: &str) -> bool {
    let Some(caso) = CASOS_MIDIA.into_iter().find(|c| *c == caso) else { return false };
    ST.with(|s| {
        let mut s = s.borrow_mut();
        if s.midia.is_none() {
            (s.aberto, s.demo, s.midia) = (true, 255, Some(Midia { caso, t: 0. }));
        }
        s.em_dia()
    })
}

pub fn midia_quadro(t: f32) {
    ST.with(|s| {
        if let Some(m) = &mut s.borrow_mut().midia {
            m.t = t;
        }
    });
}

/// O que a cena mostra agora: pela escolha da pessoa ou pelo andamento do GIF.
struct Quadro {
    ver: Ver,
    /// camada do cálculo
    camada: Option<usize>,
    /// de 0 a 1
    afastar: f32,
    /// quantas da pilha
    quantas: usize,
    /// altura do corte, de 0 a 1
    altura: f32,
    fibras: bool,
}

impl Estado {
    fn quadro(&self, rod: &Rodada) -> Quadro {
        let n = rod.r.pilha.len();
        let mut q = Quadro { ver: self.ver, camada: rod.quais.iter().position(|q| *q == self.sel), afastar: self.afastar, quantas: n, altura: 1., fibras: true };
        let Some(m) = self.midia else { return q };
        let t = m.t.clamp(0., 1.);
        match m.caso {
            "lam_molde" => (q.ver, q.camada, q.fibras) = (Ver::Camada, (t > 0.25).then_some(0), t > 0.7),
            "lam_camada" => (q.ver, q.afastar, q.quantas) = (Ver::Todas, 1., (t * 1.15 * n as f32).ceil().clamp(1., n as f32) as usize),
            "lam_corte" => (q.ver, q.altura) = (Ver::Corte, (t / 0.7).clamp(0.02, 1.)),
            "lam_fibras" => (q.ver, q.camada) = (Ver::Camada, Some(((t * 4.) as usize).min(3))),
            "lam_livro" => (q.ver, q.camada) = (Ver::Camada, Some(((t * 5.) as usize).min(4))),
            _ => (q.ver, q.afastar) = (Ver::Todas, (1. - t / 0.8).max(0.)),
        }
        q
    }
}

// ------------------------------------------------------------------ 3D

fn p3(p: [f64; 3]) -> [f32; 3] {
    p.map(|v| v as f32)
}

fn cor4(c: Color32, a: f32) -> [f32; 4] {
    let c = c.to_normalized_gamma_f32();
    [c[0], c[1], c[2], a]
}

fn triangulo(out: &mut Vec<MeshVertex>, p: [[f64; 3]; 3], n: [f64; 3], col: [f32; 4]) {
    out.extend(p.map(|q| MeshVertex { pos: p3(q), nrm: p3(n), col, mat: [1., 0., 1., 0.] }));
}

/// Pinta a cena: a camada escolhida, a pilha separada ou o corte.
pub fn decorar(doc: &Document, v: &egui::Visuals, s: &mut Scene) {
    ST.with(|st| {
        let st = st.borrow();
        let Some(rod) = st.rodada.as_ref().filter(|_| st.mostrando()) else { return };
        let q = st.quadro(rod);
        let diag = rod.e.molde.diagonal;
        // um fio de distância do molde, e por fora do sólido se ele já existe
        let base = diag * 2e-3 + comp::espessura_do_solido(doc).unwrap_or(0.);
        match q.ver {
            Ver::Camada => {
                if let Some(k) = q.camada {
                    // dos dois lados: olhando pelo avesso do molde a camada também aparece
                    for d in [base, -diag * 2e-3] {
                        camada(rod, k, d, (st.cisalhamento, q.fibras, 0.9), v, s);
                    }
                }
            }
            Ver::Todas => {
                let vao = q.afastar as f64 * diag * 0.25 / rod.r.pilha.len().max(6) as f64 + diag * 1e-3;
                for (i, p) in rod.r.pilha.iter().enumerate().take(q.quantas) {
                    camada(rod, p.base, base + vao * i as f64, (false, true, 0.75), v, s);
                }
            }
            Ver::Corte => fatia(rod, q.altura as f64, v, s),
        }
    });
}

fn camada(rod: &Rodada, k: usize, dist: f64, (cisalhamento, fibras, alfa): (bool, bool, f32), v: &egui::Visuals, s: &mut Scene) {
    let (c, vista) = (&rod.e.camadas[k], &rod.vistas[k]);
    let m = &rod.e.materiais[c.material];
    let cor = cor4(cor_do_angulo(v, c.angulo), alfa);
    let sinal = [crate::theme::st_ok(), crate::theme::st_warn(), crate::theme::st_err()].map(|c| cor4(c, alfa));
    for (i, cis) in &vista.pecas {
        let p = &rod.r.pecas[*i as usize];
        let col = if cisalhamento { sinal[usize::from(*cis as f64 >= m.cis_aviso) + usize::from(*cis as f64 >= m.cis_limite)] } else { cor };
        let normais: Vec<[f64; 3]> = p.pts.iter().map(|q| rod.e.molde.normal(p.tri as usize, *q)).collect();
        let pts: Vec<[f64; 3]> = p.pts.iter().zip(&normais).map(|(q, n)| afastar(*q, *n, dist)).collect();
        for j in 1..pts.len() - 1 {
            triangulo(&mut s.ghost, [pts[0], pts[j], pts[j + 1]], normais[0], col);
        }
    }
    let risco = cor4(v.extreme_bg_color, 0.9);
    let acima = dist + rod.e.molde.diagonal * 1e-3 * dist.signum();
    if fibras {
        for t in &vista.tracos {
            push_wide(&mut s.wide, &[p3(afastar(t.a, t.n, acima)), p3(afastar(t.b, t.n, acima))], risco, 1.2, 0);
        }
    }
    let borda = cor4(v.strong_text_color(), 1.);
    for l in &rod.linhas[k] {
        let l: Vec<[f32; 3]> = l.iter().map(|(p, n)| p3(afastar(*p, *n, acima))).collect();
        push_wide(&mut s.wide, &l, borda, 2., 0);
    }
}

/// Quanto o corte aumenta a espessura: a zona mais grossa fica com um oitavo da peça.
fn aumento(rod: &Rodada) -> f64 {
    let maior = rod.r.zonas.iter().map(|z| z.espessura).fold(1e-9, f64::max);
    (rod.e.molde.diagonal * 0.125 / maior).max(1.)
}

fn fatia(rod: &Rodada, altura: f64, v: &egui::Visuals, s: &mut Scene) {
    let k = aumento(rod) * altura;
    let linha = cor4(v.strong_text_color(), 0.8);
    for c in &rod.corte {
        let Some(z) = rod.r.zonas.get(c.zona) else { continue };
        let Some(n) = lado(c) else { continue };
        let mut h = 0.;
        push_wide(&mut s.wide, &[p3(c.a), p3(c.b)], linha, 2.5, 0);
        for i in &z.camadas {
            let cam = &rod.e.camadas[rod.r.pilha[*i].base];
            let topo = h + rod.e.materiais[cam.material].espessura * k;
            let q = [afastar(c.a, c.na, h), afastar(c.b, c.nb, h), afastar(c.b, c.nb, topo), afastar(c.a, c.na, topo)];
            let col = cor4(cor_do_angulo(v, cam.angulo), 1.);
            triangulo(&mut s.ghost, [q[0], q[1], q[2]], n, col);
            triangulo(&mut s.ghost, [q[0], q[2], q[3]], n, col);
            push_wide(&mut s.wide, &[p3(q[3]), p3(q[2])], linha, 1., 0);
            h = topo;
        }
    }
}

/// Normal do plano do corte.
fn lado(c: &Corte) -> Option<[f64; 3]> {
    let d = [0, 1, 2].map(|k| c.b[k] - c.a[k]);
    let n = c.na;
    let x = [d[1] * n[2] - d[2] * n[1], d[2] * n[0] - d[0] * n[2], d[0] * n[1] - d[1] * n[0]];
    let l = x.iter().map(|v| v * v).sum::<f64>().sqrt();
    (l > 1e-12).then(|| x.map(|v| v / l))
}

/// Por cima do 3D: a seta do 0°, a da camada escolhida, o ponto de começo e o aumento do corte.
pub fn overlay(ui: &egui::Ui, rect: Rect, cam: &Camera) {
    ST.with(|st| {
        let st = st.borrow();
        let Some(rod) = st.rodada.as_ref().filter(|_| st.mostrando()) else { return };
        let p = ui.painter_at(rect);
        let v = ui.visuals();
        let q = st.quadro(rod);
        let de = Vec3::from(p3(rod.r.semente));
        let Some(a) = cam.project(rect, de) else { return };
        // comprimento de tela fixo, na direção certa
        let ponta = |graus: f64, px: f32| {
            let (d, _) = direcao_na_semente(&rod.e, &rod.r, graus)?;
            let b = cam.project(rect, de + Vec3::from(p3(d)) * (cam.eye() - de).length() * 0.02)?;
            ((b - a).length() > 1.).then(|| a + (b - a).normalized() * px)
        };
        if st.midia.is_some_and(|m| m.caso == "lam_molde" && m.t < 0.5) {
            return;
        }
        let zero = v.strong_text_color();
        if let Some(b) = ponta(0., 70.) {
            seta(&p, a, b, zero);
            balao(&p, ui, b, "0°", zero);
        }
        let da_camada = q.camada.filter(|_| q.ver == Ver::Camada).map(|k| rod.e.camadas[k].angulo).filter(|x| sequencia::reduzir(*x) != 0.);
        if let Some((x, b)) = da_camada.and_then(|x| Some((x, ponta(x, 56.)?))) {
            seta(&p, a, b, crate::theme::accent(v));
            balao(&p, ui, b, &format!("{}°", fmt(x)), crate::theme::accent(v));
        }
        // para que lado a pilha cresce
        if let Some((_, n)) = direcao_na_semente(&rod.e, &rod.r, 0.).filter(|_| q.ver == Ver::Camada) {
            let passo = (cam.eye() - de).length() * 0.1;
            if let Some(b) = cam.project(rect, de + Vec3::from(p3(n)) * passo).filter(|b| (*b - a).length() > 8.) {
                seta(&p, a, b, v.weak_text_color());
                balao(&p, ui, b, tr("camadas"), v.weak_text_color());
            }
        }
        p.circle(a, 4., zero, Stroke::new(1.5, v.extreme_bg_color));
        if q.ver == Ver::Corte {
            if let Some(c) = rod.corte.iter().find(|c| rod.r.zonas.get(c.zona).is_some_and(|z| !z.camadas.is_empty())) {
                if let Some(at) = cam.project(rect, Vec3::from(p3(c.a))) {
                    balao(&p, ui, at, &format!("{} ×{}", tr("espessura"), n3(aumento(rod))), zero);
                }
            }
        }
        if let Some(m) = st.midia.filter(|m| m.caso == "lam_livro") {
            cortes_na_mesa(&p, rect, rod, m.t, v);
        }
    });
}

/// No GIF do livro: os cortes planos aparecem um a um ao lado do molde.
fn cortes_na_mesa(p: &egui::Painter, rect: Rect, rod: &Rodada, t: f32, v: &egui::Visuals) {
    let quantos = ((t * 5.) as usize + 1).min(rod.r.camadas.len());
    let c = rect.center();
    for (i, x) in rod.r.camadas.iter().enumerate().take(quantos) {
        let Ok(l) = &x.plano else { continue };
        let maior = l.iter().flatten().flatten().fold(1e-9, |m: f64, v| m.max(v.abs()));
        let o = egui::pos2(c.x + 190., c.y - 145. + 57. * i as f32);
        let quadro = Rect::from_center_size(o, egui::vec2(70., 54.));
        p.rect(quadro, 3., v.extreme_bg_color, Stroke::new(1., v.weak_text_color()), egui::StrokeKind::Inside);
        for q in l {
            let pts: Vec<egui::Pos2> = q.iter().map(|a| o + egui::vec2(a[0] as f32, -a[1] as f32) * (24. / maior as f32)).collect();
            p.add(egui::Shape::line(pts, Stroke::new(1.5, cor_do_angulo(v, rod.e.camadas[i].angulo))));
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn rodada() -> Option<Box<Rodada>> {
        if !fenkra_kernel::AVAILABLE {
            return None;
        }
        let d = comp::painel_curvo();
        let b = comp::montar(&fenkra_solidos::recompute(&d), d.laminado.as_ref().unwrap()).unwrap_or_else(|f| panic!("{f:?}"));
        Some(calcular(b, &AtomicBool::new(false)).unwrap_or_else(|f| panic!("{}", texto_do_erro(&f))))
    }

    #[test]
    fn camada_nova_entra_depois_da_escolhida_com_o_proximo_angulo() {
        let mut l = comp::novo(vec![]);
        assert_eq!(acrescentar(&mut l, 1), 2);
        assert_eq!(l.camadas.iter().map(|c| c.angulo).collect::<Vec<_>>(), [0., 45., -45., -45., 90.]);
        assert_eq!(l.camadas[2].nome, format!("{} 5", tr("Camada")));
        l.camadas.clear();
        assert_eq!(acrescentar(&mut l, 7), 0);
        assert_eq!(l.camadas[0].material, l.materiais[0].nome);
    }

    /// O que vai ao 3D: a pilha separada tem uma folha por camada, e o corte passa pela pele e pelo reforço.
    #[test]
    fn exemplo_desenha_camada_pilha_e_corte() {
        let Some(rod) = rodada() else { return };
        assert_eq!((rod.vistas.len(), rod.linhas.len()), (5, 5));
        assert!(rod.vistas.iter().all(|v| !v.tracos.is_empty() && !v.pecas.is_empty()));
        assert!(rod.corte.iter().any(|c| c.zona == 0) && rod.corte.iter().any(|c| c.zona == 1));
        // o reforço de 120 mm no corte ao longo de X
        let soma: f64 = rod.corte.iter().filter(|c| c.zona == 1).map(|c| (c.b[0] - c.a[0]).abs()).sum();
        assert!((soma - 120.).abs() < 1e-3, "{soma}");
        let v = egui::Visuals::dark();
        let mut st = Estado { aberto: true, rodada: Some(rod), ..Default::default() };
        st.pedido = Some((0, Default::default(), Ok(Bruto { chave: st.rodada.as_ref().unwrap().chave, ..Default::default() })));
        assert!(st.em_dia() && st.mostrando());
        ST.with(|s| s.replace(st));
        let mut n = vec![];
        for ver in [Ver::Camada, Ver::Todas, Ver::Corte] {
            ST.with(|s| s.borrow_mut().ver = ver);
            let mut s = Scene::default();
            decorar(&Document::new("x"), &v, &mut s);
            assert!(!s.ghost.is_empty() && !s.wide.is_empty() && s.mesh.is_empty());
            n.push(s.ghost.len());
        }
        // oito folhas inteiras e duas do reforço contra uma inteira, desenhada dos dois lados
        assert!(n[1] > 4 * n[0], "{n:?}");
        ST.with(|s| s.take());
    }

    #[test]
    fn dxf_sai_um_por_camada_com_nome_seguro() {
        let Some(mut rod) = rodada() else { return };
        rod.e.camadas[0].nome = "Pele: 1/2".into();
        let pasta = std::env::temp_dir().join(format!("fenkra_lam_{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let (n, fora) = gravar_dxf(&pasta, &rod).unwrap();
        assert_eq!((n, fora.len()), (5, 0));
        assert!(pasta.join("01-Pele_ 1_2-0.dxf").exists());
        assert!(pasta.join(format!("03-{} 3--45.dxf", tr("Camada"))).exists());
        std::fs::remove_dir_all(&pasta).unwrap();
        assert_eq!(nome_de_arquivo(" .. "), "camada");
    }

    #[test]
    fn cancelar_para_a_conta() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let d = comp::painel_curvo();
        let b = comp::montar(&fenkra_solidos::recompute(&d), d.laminado.as_ref().unwrap()).ok().unwrap();
        assert!(matches!(calcular(b, &AtomicBool::new(true)), Err(Falha::Conta(ErroLam::Cancelado))));
    }

    #[test]
    fn cada_angulo_de_costume_se_distingue() {
        for v in [egui::Visuals::dark(), egui::Visuals::light()] {
            let c = [0., 45., 90.].map(|a| cor_do_angulo(&v, a));
            assert!(c[0] != c[1] && c[1] != c[2] && c[0] != c[2]);
            // o par ±45 tem a mesma cor: quem separa é o risco
            assert_eq!(cor_do_angulo(&v, 45.), cor_do_angulo(&v, -45.));
        }
    }
}
