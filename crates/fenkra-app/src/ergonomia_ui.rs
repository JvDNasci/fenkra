// SPDX-License-Identifier: LGPL-2.1-or-later
//! Bancada Ergonomia (B152, B178, B208, B209, ADR 0135): o painel em seis passos e o manequim no 3D.
//!
//! O manequim fica na montagem ([`fenkra_montagem::Assembly::manequins`]). Aqui mora só o que é da sessão:
//! qual está escolhido, se o mapa de cores está ligado, o instante mostrado da animação.

use crate::alca_estado::EstadoAlca;
use crate::app::{fmt, App};
use crate::i18n::tr;
use crate::picking::Pick;
use crate::render::{push_wide, Camera, MeshVertex, Scene};
use crate::settings::Bench;
use crate::simulacao_ui::{balao, fraco, passo};
use crate::ui_ext::{dv, largura_lista, slider};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use fenkra_core::Id;
use fenkra_montagem::ergonomia::animacao::{self, Amostra, Trilha};
use fenkra_montagem::ergonomia::corpo::{self, Apoio, Postura, Seg, BRACO, DIR, ESQ, GDL, TRONCO};
use fenkra_montagem::ergonomia::medidas::{Medidas, Percentil, Sexo};
use fenkra_montagem::ergonomia::metodos::{self, Duracao, Pega, Pontos};
use fenkra_montagem::ergonomia::pecas::{self, Pecas};
use fenkra_montagem::ergonomia::relatorio::{self, Idioma};
use fenkra_montagem::ergonomia::{Ajuste, Alvo, Cor, Lugar, Manequim, PosturaSalva};
use fenkra_montagem::{Assembly, Placement};
use glam::Vec3;
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// Comandos da bancada, na ordem do trabalho.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AcaoErg {
    Manequim,
    Postura,
    Alcance,
    Conforto,
    Avaliar,
    Animar,
    Relatorio,
}

/// O que o próximo clique no 3D define.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pegar {
    Piso,
    Mao(usize),
    Olhar,
}

/// Do que a posição das mãos depende: mudou alguma coisa, elas voltam ao ponto preso.
#[derive(Clone, PartialEq)]
struct Visto {
    doc: String,
    id: Id,
    pontos: [Option<[f64; 3]>; 2],
    corpo: Medidas,
    lugar: Lugar,
}

#[derive(Default)]
struct Estado {
    aberto: bool,
    sel: Option<Id>,
    conforto: bool,
    /// passo a mostrar no próximo quadro
    rolar: Option<u8>,
    parte: usize,
    pegar: Option<Pegar>,
    /// a mudança em curso já entrou no desfazer
    mudando: bool,
    visao: bool,
    alcance: bool,
    vistos: Vec<Visto>,
    faltas: Vec<(usize, f64)>,
    /// instante escolhido no gráfico e a postura mostrada no lugar da gravada
    t: f64,
    tocando: bool,
    mostrado: Option<(Id, Postura, Lugar)>,
    serie: Option<(Box<Manequim>, Vec<Amostra>)>,
    destino: [f64; 2],
    nome_postura: String,
    demo_feita: bool,
    movidas: Option<Movidas>,
    /// a conta das peças que se movem, em outra thread
    calculo: Option<Calculo>,
    /// gravando os quadros da sequência em imagens: quem manda no tempo é a exportação
    exportando: bool,
}

/// Peças que a sequência move junto com a pessoa (a porta que ela abre), calculadas uma vez.
struct Movidas {
    doc: String,
    manequim: Id,
    trilhas: Vec<Trilha>,
    /// lugar de cada peça com a sequência parada: é para onde tudo volta
    base: Vec<(Id, Placement)>,
    pecas: Pecas,
    /// as peças estão fora do lugar agora
    fora: bool,
}

/// Resolver a montagem em cada instante da trilha leva segundos: a tela segue enquanto isso.
struct Calculo {
    doc: String,
    manequim: Id,
    trilhas: Vec<Trilha>,
    base: Vec<(Id, Placement)>,
    chega: Receiver<Result<Pecas, String>>,
}

thread_local! {
    static ST: RefCell<Estado> = RefCell::new(Estado::default());
}

const PASSO_PADRAO: f64 = 600.;
const VELOCIDADE_PADRAO: f64 = 1000.;

pub fn aberto() -> bool {
    ST.with(|s| s.borrow().aberto)
}

pub fn mapa_ligado() -> bool {
    ST.with(|s| s.borrow().conforto)
}

/// Bancadas que trabalham sobre a montagem aberta.
pub fn na_montagem(b: Bench) -> bool {
    matches!(b, Bench::Montagem | Bench::Ergonomia)
}

pub fn acao(app: &mut App, a: AcaoErg) {
    let mut est = ST.with(|s| s.take());
    let ja = est.aberto;
    est.aberto = true;
    est.rolar = Some(match a {
        AcaoErg::Manequim => 1,
        AcaoErg::Postura => 2,
        AcaoErg::Alcance => 3,
        AcaoErg::Conforto | AcaoErg::Avaliar => 4,
        AcaoErg::Animar => 5,
        AcaoErg::Relatorio => 6,
    });
    if a == AcaoErg::Manequim && ja {
        est.fechar();
    }
    if a == AcaoErg::Conforto {
        est.conforto = !est.conforto;
    }
    if a == AcaoErg::Manequim && est.aberto && app.in_asm() && app.asm.as_ref().is_some_and(|s| s.asm.manequins.is_empty()) {
        novo(app, &mut est);
    }
    if a == AcaoErg::Relatorio {
        match escolhido(app, &est) {
            Some(m) => gravar(app, &m, false),
            None => app.toast(tr("Ponha um manequim na montagem antes de gerar o relatório."), true),
        }
    }
    app.scene_dirty = true;
    ST.with(|s| s.replace(est));
}

impl Estado {
    /// Fecha o painel e apaga tudo o que ele acendia no 3D.
    fn fechar(&mut self) {
        self.aberto = false;
        self.conforto = false;
        self.pegar = None;
        self.parar();
    }

    fn parar(&mut self) {
        self.tocando = false;
        self.mostrado = None;
    }
}

/// Devolve as peças ao lugar de antes da sequência. Quem grava ou desfaz chama antes.
pub fn repor(app: &mut App) {
    let mut est = ST.with(|s| s.take());
    repor_em(app, &mut est);
    ST.with(|s| s.replace(est));
}

fn repor_em(app: &mut App, est: &mut Estado) {
    let Some(st) = app.asm.as_mut() else { return };
    let Some(x) = est.movidas.as_mut().filter(|x| x.fora && x.doc == st.asm.uid.0) else { return };
    for (id, p) in &x.base {
        if let Some(n) = st.asm.node_mut(*id) {
            n.placement = *p;
        }
    }
    x.fora = false;
    st.dirty = true;
}

/// Põe as peças onde a sequência as leva no instante mostrado; sem sequência à mostra, repõe.
fn mover_pecas(ctx: &egui::Context, app: &mut App, est: &mut Estado) {
    let Some(st) = app.asm.as_ref() else {
        (est.movidas, est.calculo) = (None, None);
        return;
    };
    if est.movidas.as_ref().is_some_and(|x| x.doc != st.asm.uid.0) {
        est.movidas = None;
    }
    let animado = est.mostrado.and_then(|x| st.asm.manequim(x.0)).filter(|m| !m.animacao.trilhas.is_empty());
    let Some(m) = animado else {
        est.calculo = None;
        repor_em(app, est);
        return;
    };
    let base: Vec<(Id, Placement)> = st.asm.nodes.iter().map(|n| (n.id, n.placement)).collect();
    let serve = |x: &Movidas| x.manequim == m.id && x.trilhas == m.animacao.trilhas && (x.fora || x.base == base);
    if !est.movidas.as_ref().is_some_and(serve) {
        let (manequim, sequencia) = (m.id, m.animacao.clone());
        // conta sempre a partir da montagem parada
        repor_em(app, est);
        let Some(st) = app.asm.as_ref() else { return };
        let base: Vec<(Id, Placement)> = st.asm.nodes.iter().map(|n| (n.id, n.placement)).collect();
        let doc = st.asm.uid.0.clone();
        if !est.calculo.as_ref().is_some_and(|c| c.doc == doc && c.manequim == manequim && c.trilhas == sequencia.trilhas && c.base == base) {
            let (manda, chega) = channel();
            let (asm, an, ctx) = (st.asm.clone(), sequencia.clone(), ctx.clone());
            std::thread::spawn(move || {
                // quem pediu pode ter fechado o painel: aí ninguém recebe
                let _ = manda.send(pecas::no_tempo(&asm, &an));
                ctx.request_repaint();
            });
            est.movidas = None;
            est.calculo = Some(Calculo { doc: doc.clone(), manequim, trilhas: sequencia.trilhas.clone(), base: base.clone(), chega });
        }
        let Some(c) = est.calculo.as_ref() else { return };
        // a imagem gravada não pode sair com a peça parada: a exportação espera a conta
        let chegou = if est.exportando { c.chega.recv().map_err(|_| TryRecvError::Disconnected) } else { c.chega.try_recv() };
        let r = match chegou {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("a conta das peças parou no meio".into()),
        };
        est.calculo = None;
        let (pecas, erro) = match r {
            Ok(p) => (p, None),
            Err(e) => (Pecas::default(), Some(e)),
        };
        est.movidas = Some(Movidas { doc, manequim, trilhas: sequencia.trilhas, base, pecas, fora: false });
        if let Some(e) = erro {
            app.toast(format!("{}: {}", tr("As peças da sequência não se movem"), crate::i18n::tr_msg(&e)), true);
        }
    }
    let (Some(st), Some(x)) = (app.asm.as_mut(), est.movidas.as_mut()) else { return };
    let Some(lugares) = x.pecas.em(est.t) else { return };
    let mut mudou = false;
    for n in &mut st.asm.nodes {
        if let Some(p) = lugares.get(&n.id).filter(|p| n.placement != **p) {
            n.placement = *p;
            mudou = true;
        }
    }
    x.fora |= mudou;
    st.dirty |= mudou;
}

/// Grava a sequência em imagens da área 3D, uma por quadro de vídeo.
fn exportar(app: &mut App, est: &mut Estado, m: &Manequim, pasta: PathBuf) {
    let Some(st) = app.asm.as_mut() else { return };
    let taxa = crate::asm_posicoes::QUADROS_POR_SEGUNDO;
    let fim = m.animacao.duracao();
    let tempos = (0..=(fim * taxa).ceil() as usize).map(|k| (k as f64 / taxa).min(fim));
    match crate::asm_posicoes::exportar_tempos(st, pasta, tempos) {
        Ok(()) => (est.exportando, est.tocando, est.t) = (true, false, 0.),
        Err(e) => app.toast(e, true),
    }
}

/// Durante a exportação, o instante mostrado é o do quadro que está sendo gravado.
fn acompanhar_exportacao(app: &App, est: &mut Estado) {
    if !est.exportando {
        return;
    }
    let agora = app.asm.as_ref().filter(|st| st.posicoes_ui.exportando.is_some()).map(|st| st.sim_t);
    match (agora, escolhido(app, est)) {
        (Some(t), Some(m)) => {
            est.t = t;
            est.mostrado = m.animacao.em(t).map(|(p, l)| (m.id, p, l));
        }
        _ => {
            est.exportando = false;
            est.parar();
        }
    }
}

fn escolhido(app: &App, est: &Estado) -> Option<Manequim> {
    let a = &app.asm.as_ref()?.asm;
    est.sel.and_then(|i| a.manequim(i)).or(a.manequins.first()).cloned()
}

/// Manequim novo no piso, na frente do que já existe, olhando para as peças.
fn novo(app: &mut App, est: &mut Estado) {
    repor_em(app, est);
    let Some(st) = app.asm.as_mut() else { return };
    let x = st.caixas.iter().map(|c| c.0[0]).fold(f32::INFINITY, f32::min);
    let y = st.asm.manequins.len() as f64 * 700.;
    let pos = [if x.is_finite() { x as f64 - 350. } else { 0. }, y, 0.];
    st.push_undo();
    est.sel = Some(st.asm.novo_manequim(tr("Operador"), Sexo::Masculino, Percentil::P50, pos));
    est.parar();
    app.fit_now();
}

fn p3(v: [f64; 3]) -> [f32; 3] {
    v.map(|x| x as f32)
}

fn cor_da(c: Cor, v: &egui::Visuals) -> Color32 {
    match c {
        Cor::Neutra => neutra(v),
        Cor::Verde => crate::theme::st_ok(),
        Cor::Amarela => crate::theme::st_warn(),
        Cor::Vermelha => crate::theme::st_err(),
    }
}

/// Entre o fundo e o texto do tema: o corpo aparece em claro, escuro e alto contraste.
fn neutra(v: &egui::Visuals) -> Color32 {
    let (a, b) = (v.panel_fill, v.text_color());
    let m = |x: u8, y: u8| (x as f32 * 0.45 + y as f32 * 0.55) as u8;
    crate::theme::cor_de([m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b())])
}

/// Sem o mapa de cores, pele, camisa, calça e sapato em tons do mesmo cinza do tema: dá para ler a postura
/// de longe sem confundir com uma nota.
fn roupa(s: Seg, v: &egui::Visuals) -> Color32 {
    let (a, b) = (neutra(v), v.text_color());
    let (f, k) = match s {
        Seg::Cabeca | Seg::MaoE | Seg::MaoD => (v.panel_fill, 0.3),
        Seg::Tronco | Seg::BracoE | Seg::BracoD | Seg::AntebracoE | Seg::AntebracoD => (b, 0.),
        Seg::CoxaE | Seg::CoxaD | Seg::PernaE | Seg::PernaD => (b, 0.35),
        Seg::PeE | Seg::PeD => (b, 0.75),
    };
    let m = |x: u8, y: u8| (x as f32 * (1. - k) + y as f32 * k) as u8;
    crate::theme::cor_de([m(a.r(), f.r()), m(a.g(), f.g()), m(a.b(), f.b())])
}

fn nome_da_cor(c: Cor) -> &'static str {
    match c {
        Cor::Neutra => "sem faixa",
        Cor::Verde => "verde",
        Cor::Amarela => "amarelo",
        Cor::Vermelha => "vermelho",
    }
}

// ------------------------------------------------------------------ painel

enum Pedido {
    Comecar,
    Exemplo,
    Novo,
    Excluir,
    Alcancar,
    Pagina,
    Tabela,
    Imagens,
}

pub fn painel(app: &mut App, ctx: &egui::Context, area: Rect) {
    use crate::paineis::{self, Parte};
    let mut est = ST.with(|s| s.take());
    demo(app, &mut est);
    let mostrado_antes = est.mostrado;
    if app.settings.bench != Bench::Ergonomia || !est.aberto {
        est.cancelar_exportacao(app);
    }
    if app.settings.bench != Bench::Ergonomia {
        // fora da bancada o manequim continua na cena, sem cores nem reprodução
        if est.mostrado.is_some() || est.conforto {
            est.parar();
            est.conforto = false;
            app.scene_dirty = true;
        }
        est.pegar = None;
        mover_pecas(ctx, app, &mut est);
        seguir(app, &mut est);
        ST.with(|s| s.replace(est));
        return;
    }
    // com a porta fora do lugar pela sequência, a mão presa nela não puxa a postura gravada
    if !est.movidas.as_ref().is_some_and(|x| x.fora) {
        seguir(app, &mut est);
    }
    if !est.aberto {
        mover_pecas(ctx, app, &mut est);
        ST.with(|s| s.replace(est));
        return;
    }
    let tem_montagem = app.in_asm();
    let mut m = if tem_montagem { escolhido(app, &est) } else { None };
    est.sel = m.as_ref().map(|m| m.id);
    if let Some(m) = &m {
        tocar(ctx, m, &mut est);
        acompanhar_exportacao(app, &mut est);
        clique(app, m, &mut est);
    }
    // o clique no 3D pode ter mudado o manequim
    if m.is_some() {
        m = escolhido(app, &est);
    }
    let antes = m.clone();
    let foto = |e: &Estado| (e.sel, e.conforto, e.visao, e.alcance, e.mostrado.is_some());
    let foto_antes = foto(&est);
    let pegar_antes = est.pegar;
    let nomes: Vec<(Id, String)> = app.asm.as_ref().map(|s| s.asm.manequins.iter().map(|m| (m.id, m.nome.clone())).collect()).unwrap_or_default();
    let (mut pedido, mut fechar) = (None, false);
    let posicao = app.settings.painel("ergonomia", paineis::Encaixe::Direita);
    let saida = paineis::mostrar_bancada(ctx, area, "ergonomia", tr("Ergonomia").to_string(), posicao, |ui, parte| {
        if parte == Parte::Rodape {
            ui.horizontal(|ui| {
                if m.is_some() && crate::barra_comando::botao_principal(ui, tr("Relatório").to_string(), 120.).on_hover_text(tr("Grava a página para imprimir, com a postura, as notas e o gráfico.")).clicked() {
                    pedido = Some(Pedido::Pagina);
                }
                if ui.button(tr("Fechar")).clicked() {
                    fechar = true;
                }
            });
            return;
        }
        let Some(m) = &mut m else {
            comeco(ui, tem_montagem, &mut pedido);
            return;
        };
        let rolar = est.rolar.take();
        let ir = |ui: &mut egui::Ui, n: u8| {
            if rolar == Some(n) {
                ui.scroll_to_cursor(Some(egui::Align::Min));
            }
        };
        ir(ui, 1);
        passo_corpo(ui, m, &mut est, &nomes, &mut pedido);
        ir(ui, 2);
        passo_postura(ui, m, &mut est, &mut pedido);
        ir(ui, 3);
        passo_alcance(ui, m, &mut est, &mut pedido);
        ir(ui, 4);
        passo_avaliar(ui, m, &mut est);
        ir(ui, 5);
        passo_animar(ui, m, &mut est);
        ir(ui, 6);
        passo_relatorio(ui, m.animacao.quadros.len() > 1 && !est.exportando, &mut pedido);
    });
    if let Some(p) = saida.movido {
        app.settings.guardar_painel("ergonomia", p);
    }
    if est.pegar.is_some() && est.pegar != pegar_antes {
        // o que já estava escolhido não vale como resposta ao pedido novo
        app.picks.clear();
        app.scene_dirty = true;
    }
    if let (Some(novo), Some(antes)) = (m, antes) {
        // trocar de manequim na lista não é mudança do modelo
        if novo != antes {
            est.parar_se_mudou(&novo, &antes);
            aplicar(app, ctx, &mut est, novo);
        } else if !ctx.input(|i| i.pointer.any_down()) {
            est.mudando = false;
        }
    }
    match pedido {
        Some(Pedido::Comecar) => {
            app.asm = Some(crate::asm_ui::AsmState::new(Assembly::new(tr("Montagem")), None));
            novo(app, &mut est);
        }
        Some(Pedido::Exemplo) => {
            // abre pelo caminho de sempre, que pode pedir confirmação: o estado volta antes
            est.sel = None;
            ST.with(|s| s.replace(est));
            app.abrir_exemplo_nomeado(crate::curso_exemplos::POSTO);
            return;
        }
        Some(Pedido::Novo) => novo(app, &mut est),
        Some(Pedido::Excluir) => {
            repor_em(app, &mut est);
            if let (Some(st), Some(id)) = (app.asm.as_mut(), est.sel.take()) {
                st.push_undo();
                st.asm.manequins.retain(|m| m.id != id);
                est.parar();
                est.faltas.clear();
                app.scene_dirty = true;
            }
        }
        Some(Pedido::Alcancar) => {
            if let (Some(st), Some(id)) = (app.asm.as_mut(), est.sel) {
                est.faltas = st.asm.alcancar_alvos(id);
                app.scene_dirty = true;
            }
        }
        Some(p @ (Pedido::Pagina | Pedido::Tabela)) => {
            if let Some(m) = escolhido(app, &est) {
                gravar(app, &m, matches!(p, Pedido::Tabela));
            }
        }
        Some(Pedido::Imagens) => {
            if let (Some(m), Some(pasta)) = (escolhido(app, &est), crate::dialogo_dono::novo().set_title(tr("Pasta para a animação")).pick_folder()) {
                exportar(app, &mut est, &m, pasta);
            }
        }
        None => {}
    }
    if fechar {
        est.fechar();
    }
    if fechar || foto_antes != foto(&est) || mostrado_antes != est.mostrado {
        app.scene_dirty = true;
    }
    mover_pecas(ctx, app, &mut est);
    ST.with(|s| s.replace(est));
}

impl Estado {
    fn cancelar_exportacao(&mut self, app: &mut App) {
        if std::mem::take(&mut self.exportando) {
            if let Some(st) = app.asm.as_mut() {
                st.posicoes_ui.exportando = None;
            }
        }
    }

    /// Mexer na postura gravada com a animação à mostra volta para a gravada, para a pessoa ver o que muda.
    fn parar_se_mudou(&mut self, novo: &Manequim, antes: &Manequim) {
        if novo.postura != antes.postura || novo.lugar != antes.lugar {
            self.parar();
        }
    }
}

/// Grava a mudança do painel ou da alça, com um passo só no desfazer por gesto.
fn aplicar(app: &mut App, ctx: &egui::Context, est: &mut Estado, novo: Manequim) {
    // o desfazer guarda as peças no lugar delas, e não onde a sequência as levou
    repor_em(app, est);
    let Some(st) = app.asm.as_mut() else { return };
    if !est.mudando {
        st.push_undo();
    }
    est.mudando = ctx.input(|i| i.pointer.any_down());
    st.modified = true;
    if let Some(m) = st.asm.manequim_mut(novo.id) {
        *m = novo;
    }
    app.scene_dirty = true;
    ctx.request_repaint();
}

/// As mãos presas acompanham a peça, o corpo e o lugar. Só reage a mudança: abrir um arquivo não mexe nele.
fn seguir(app: &mut App, est: &mut Estado) {
    if !app.in_asm() {
        return;
    }
    let Some(st) = app.asm.as_mut() else { return };
    let doc = st.asm.uid.0.clone();
    let agora: Vec<Visto> = st
        .asm
        .manequins
        .iter()
        .filter(|m| m.alvos.iter().any(|a| a.is_some()))
        .map(|m| Visto { doc: doc.clone(), id: m.id, pontos: m.alvos.map(|a| a.and_then(|a| a.no_mundo(&st.asm))), corpo: m.medidas, lugar: m.lugar })
        .collect();
    if agora == est.vistos {
        return;
    }
    for v in &agora {
        // só o que já era conhecido e mudou; documento recém-aberto fica como foi gravado
        if est.vistos.iter().any(|x| x.doc == v.doc && x.id == v.id && x != v) {
            let faltas = st.asm.alcancar_alvos(v.id);
            if est.sel == Some(v.id) || est.sel.is_none() {
                est.faltas = faltas;
            }
            st.modified = true;
            app.scene_dirty = true;
        }
    }
    est.vistos = agora;
}

/// O clique pedido por um botão do painel: ponto da peça para a mão, o piso ou o olhar.
fn clique(app: &mut App, m: &Manequim, est: &mut Estado) {
    let Some(o) = est.pegar else { return };
    let Some(p) = app.picks.last().copied() else { return };
    let (body, ponto) = match p {
        Pick::Face { body, point, .. } => (Some(body), point),
        Pick::Vertex { body, pos } => (Some(body), pos),
        Pick::Edge { body, mid, .. } => (Some(body), mid),
        _ => return,
    };
    let ponto = ponto.map(|x| x as f64);
    // a peça clicada volta ao lugar, e o ponto vai com ela
    let peca = app.asm.as_ref().and_then(|st| body.and_then(|b| st.comp_of_body(b)));
    let onde = |app: &App| peca.and_then(|c| app.asm.as_ref()?.asm.lugar(c));
    let preso = onde(app).map(|l| l.to_local(ponto));
    repor_em(app, est);
    let ponto = onde(app).zip(preso).map_or(ponto, |(l, p)| l.point(p));
    est.parar();
    let Some(st) = app.asm.as_mut() else { return };
    let comp = body.and_then(|b| st.comp_of_body(b));
    st.push_undo();
    let no_comp = comp.and_then(|c| st.asm.lugar(c)).map(|l| l.to_local(ponto));
    let mut chegou = true;
    if let Some(m) = st.asm.manequim_mut(m.id) {
        match o {
            Pegar::Piso => m.lugar.pos = ponto,
            Pegar::Mao(l) => m.alvos[l] = Some(Alvo { comp: no_comp.and(comp), ponto: no_comp.unwrap_or(ponto) }),
            Pegar::Olhar => chegou = m.olhar_para(ponto),
        }
    }
    est.faltas = st.asm.alcancar_alvos(m.id);
    est.pegar = None;
    app.picks.clear();
    app.scene_dirty = true;
    if !chegou {
        app.toast(tr("O pescoço não vira tanto. Gire o corpo ou o tronco para o lado do ponto."), true);
    }
}

fn comeco(ui: &mut egui::Ui, tem_montagem: bool, pedido: &mut Option<Pedido>) {
    ui.label(tr("Ponha uma pessoa no projeto e veja se ela alcança, enxerga e trabalha sem se torcer."));
    ui.add_space(6.);
    if tem_montagem {
        if crate::barra_comando::botao_principal(ui, tr("Pôr manequim").to_string(), 160.).clicked() {
            *pedido = Some(Pedido::Novo);
        }
    } else {
        fraco(ui, tr("O manequim fica numa montagem. Abra a sua ou comece uma nova."));
        if crate::barra_comando::botao_principal(ui, tr("Montagem nova com manequim").to_string(), 200.).clicked() {
            *pedido = Some(Pedido::Comecar);
        }
    }
    if ui.button(tr("Abrir o posto de exemplo")).clicked() {
        *pedido = Some(Pedido::Exemplo);
    }
    aviso(ui);
}

fn aviso(ui: &mut egui::Ui) {
    ui.add_space(6.);
    ui.label(RichText::new(tr(relatorio::AVISO)).small().color(crate::theme::st_warn()));
}

fn combo<T: PartialEq + Copy>(ui: &mut egui::Ui, id: &str, v: &mut T, largura: f32, op: &[(T, &'static str)]) -> bool {
    let antes = *v;
    let nome = op.iter().find(|o| o.0 == *v).map_or("", |o| o.1);
    let largura = largura_lista(ui, largura);
    egui::ComboBox::from_id_salt(id).selected_text(tr(nome)).width(largura).show_ui(ui, |ui| {
        for (x, n) in op {
            ui.selectable_value(v, *x, tr(n));
        }
    });
    *v != antes
}

fn passo_corpo(ui: &mut egui::Ui, m: &mut Manequim, est: &mut Estado, nomes: &[(Id, String)], pedido: &mut Option<Pedido>) {
    passo(ui, 1, "Corpo e lugar", Some(m.medidas.erro().is_none()));
    ui.horizontal_wrapped(|ui| {
        let mut id = m.id;
        egui::ComboBox::from_id_salt("erg_qual").selected_text(m.nome.as_str()).width(largura_lista(ui, 130.)).show_ui(ui, |ui| {
            for (i, n) in nomes {
                ui.selectable_value(&mut id, *i, n.as_str());
            }
        });
        if id != m.id {
            est.sel = Some(id);
            est.faltas.clear();
            est.parar();
        }
        if ui.button(tr("Outro")).on_hover_text(tr("Põe mais um manequim na montagem.")).clicked() {
            *pedido = Some(Pedido::Novo);
        }
        if ui.button(tr("Excluir")).on_hover_text(tr("Tira este manequim. Desfazer traz de volta.")).clicked() {
            *pedido = Some(Pedido::Excluir);
        }
        ui.checkbox(&mut m.visivel, tr("Visível"));
    });
    ui.horizontal(|ui| {
        ui.label(tr("Nome"));
        ui.add(egui::TextEdit::singleline(&mut m.nome).desired_width(largura_lista(ui, 180.)));
    });
    ui.horizontal_wrapped(|ui| {
        let mut mudou = combo(ui, "erg_sexo", &mut m.sexo, 90., &[(Sexo::Feminino, "Mulher"), (Sexo::Masculino, "Homem")]);
        for p in Percentil::TODOS {
            let dica = match p {
                Percentil::P5 => "Pessoa pequena: só 5 em cada 100 são menores. Use para conferir o alcance.",
                Percentil::P50 => "Pessoa do meio da tabela.",
                Percentil::P95 => "Pessoa grande: só 5 em cada 100 são maiores. Use para conferir o espaço livre.",
            };
            if ui.selectable_label(m.percentil == Some(p), p.nome()).on_hover_text(tr(dica)).clicked() {
                m.percentil = Some(p);
                mudou = true;
            }
        }
        if mudou {
            m.medidas = match m.percentil {
                Some(p) => Medidas::do_percentil(m.sexo, p),
                None => Medidas::da_estatura(m.sexo, m.medidas.estatura),
            };
        }
    });
    let mut estatura = m.medidas.estatura;
    if ui.add(dv(&mut estatura).range(1200. ..=2200.).speed(2.).suffix(" mm").rotulo(tr("Estatura")).dica(tr("As outras medidas acompanham, em linha reta entre os percentis da tabela."))).changed() {
        m.medidas = Medidas::da_estatura(m.sexo, estatura);
        m.percentil = None;
    }
    egui::CollapsingHeader::new(tr("Medidas do corpo")).id_salt("erg_medidas").show(ui, |ui| {
        fraco(ui, tr("Valores sugeridos de um levantamento público de militares dos Estados Unidos. Troque pelos do seu público."));
        let mut mudou = false;
        for (l, v) in m.medidas.campos_mut() {
            let (max, un) = if l.chave == "peso" { (300., " kg") } else { (2500., " mm") };
            mudou |= ui.add(dv(v).range(1. ..=max).speed(1.).suffix(un).rotulo(tr(l.nome))).changed();
        }
        if mudou {
            m.percentil = None;
        }
    });
    if let Some(e) = m.medidas.erro() {
        ui.label(RichText::new(crate::i18n::tr_msg(&e).to_string()).color(crate::theme::st_err()));
    }
    ui.horizontal_wrapped(|ui| {
        for (i, eixo) in ["X", "Y", "Z"].into_iter().enumerate() {
            ui.add(dv(&mut m.lugar.pos[i]).speed(5.).suffix(" mm").rotulo(eixo));
        }
        ui.add(dv(&mut m.lugar.giro).range(-360. ..=360.).speed(1.).suffix("°").rotulo(tr("Giro")).dica(tr("Para que lado a pessoa olha, a partir do eixo X.")));
    });
    pegar(ui, est, Pegar::Piso, "Pôr no ponto clicado", "Clique no piso ou na plataforma em que a pessoa pisa.");
}

/// Botão que liga a espera por um clique no 3D.
fn pegar(ui: &mut egui::Ui, est: &mut Estado, o: Pegar, nome: &str, dica: &str) {
    let ligado = est.pegar == Some(o);
    let texto = if ligado { tr("Clique no 3D…") } else { tr(nome) };
    if ui.selectable_label(ligado, texto).on_hover_text(tr(dica)).clicked() {
        est.pegar = (!ligado).then_some(o);
    }
}

fn juntas_de(s: Seg) -> impl Iterator<Item = usize> {
    (0..corpo::N).filter(move |i| GDL[*i].seg == s)
}

fn passo_postura(ui: &mut egui::Ui, m: &mut Manequim, est: &mut Estado, pedido: &mut Option<Pedido>) {
    passo(ui, 2, "Postura", None);
    ui.horizontal_wrapped(|ui| {
        for (n, p) in Postura::prontas() {
            if ui.button(tr(n)).clicked() {
                m.assumir(p);
                est.faltas.clear();
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        combo(ui, "erg_apoio", &mut m.postura.apoio, 150., &Apoio::TODOS.map(|a| (a, a.nome())));
        if ui.button(tr("Trocar os lados")).on_hover_text(tr("O que o lado direito faz passa para o esquerdo, e o contrário.")).clicked() {
            let p = m.postura.espelhada();
            m.assumir(p);
        }
    });
    let c = m.conforto();
    ui.horizontal_wrapped(|ui| {
        let nomes: Vec<(usize, &'static str)> = Seg::TODOS.iter().enumerate().map(|(i, s)| (i, s.nome())).collect();
        combo(ui, "erg_parte", &mut est.parte, 180., &nomes);
        let cor = c.partes[est.parte];
        ui.label(RichText::new("●").color(cor_da(cor, ui.visuals()))).on_hover_text(tr(nome_da_cor(cor)));
    });
    let s = Seg::TODOS[est.parte];
    let mut tronco = false;
    for j in juntas_de(s) {
        let (min, max) = m.limites(j);
        let mut v = m.postura.g[j];
        ui.horizontal(|ui| {
            let mut presa = m.travadas.contains(&j);
            if ui.checkbox(&mut presa, "").on_hover_text(tr("Travada: o alcance das mãos não mexe nesta junta.")).changed() {
                m.travadas.retain(|x| *x != j);
                if presa {
                    m.travadas.push(j);
                }
            }
            ui.label(RichText::new("●").color(cor_da(c.juntas[j], ui.visuals()))).on_hover_text(tr(nome_da_cor(c.juntas[j])));
            ui.label(tr(GDL[j].nome));
        });
        if ui.add(slider(&mut v, min..=max).suffix("°")).changed() {
            m.girar(j, v);
            // braço mexido à mão solta a mão; o tronco leva os braços, que voltam ao ponto preso
            for l in [ESQ, DIR] {
                if (BRACO[l]..BRACO[l] + 7).contains(&j) {
                    m.alvos[l] = None;
                    est.faltas.retain(|f| f.0 != l);
                }
            }
            tronco |= (TRONCO..TRONCO + 3).contains(&j);
        }
    }
    if tronco && !m.usa_tronco && m.alvos.iter().any(|a| a.is_some()) {
        *pedido = Some(Pedido::Alcancar);
    }
    egui::CollapsingHeader::new(tr("Limites e faixas de cor")).id_salt("erg_limites").show(ui, |ui| {
        for j in juntas_de(s) {
            let (min, max) = m.limites(j);
            let mut a = Ajuste { junta: j, min, max, faixa: m.faixa(j) };
            let antes = a;
            ui.label(tr(GDL[j].nome));
            let par = |ui: &mut egui::Ui, nome: &str, v: &mut [f64; 2]| {
                ui.horizontal(|ui| {
                    ui.add(dv(&mut v[0]).range(-180. ..=180.).speed(1.).suffix("°").rotulo(tr(nome)));
                    ui.add(dv(&mut v[1]).range(-180. ..=180.).speed(1.).suffix("°"));
                });
                // os dois lados não se cruzam
                v[1] = v[1].max(v[0]);
            };
            let mut lim = [a.min, a.max];
            par(ui, "Limite", &mut lim);
            [a.min, a.max] = lim;
            match &mut a.faixa {
                Some(f) => {
                    par(ui, "Verde", &mut f.verde);
                    par(ui, "Amarelo", &mut f.amarela);
                }
                None => fraco(ui, tr("Sem faixa publicada: esta junta não entra no mapa de cores.")),
            }
            if a != antes {
                m.ajustar(a);
            }
        }
        if !m.ajustes.is_empty() && ui.button(tr("Voltar aos valores sugeridos")).clicked() {
            m.ajustes.clear();
            m.postura = m.dentro(m.postura);
        }
    });
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut est.nome_postura).hint_text(tr("Nome da postura")).desired_width(largura_lista(ui, 150.)));
        if ui.button(tr("Guardar postura")).clicked() {
            let nome = match est.nome_postura.trim() {
                "" => format!("{} {}", tr("Postura"), m.salvas.len() + 1),
                n => n.to_string(),
            };
            m.salvas.retain(|s| s.nome != nome);
            m.salvas.push(PosturaSalva { nome, postura: m.postura });
            est.nome_postura.clear();
        }
    });
    let mut tira = None;
    for (i, s) in m.salvas.clone().into_iter().enumerate() {
        ui.horizontal(|ui| {
            if ui.button(s.nome.as_str()).on_hover_text(tr("Volta a esta postura.")).clicked() {
                m.assumir(s.postura);
                est.faltas.clear();
            }
            if ui.small_button("✕").on_hover_text(tr("Tira da lista.")).clicked() {
                tira = Some(i);
            }
        });
    }
    if let Some(i) = tira {
        m.salvas.remove(i);
    }
}

const LADOS: [&str; 2] = ["Mão esquerda", "Mão direita"];

fn passo_alcance(ui: &mut egui::Ui, m: &mut Manequim, est: &mut Estado, pedido: &mut Option<Pedido>) {
    let presas = m.alvos.iter().filter(|a| a.is_some()).count();
    passo(ui, 3, "Alcance e visão", (presas > 0).then_some(est.faltas.is_empty()));
    fraco(ui, tr("Arraste a bolinha da mão no 3D, ou prenda a mão num ponto da peça: ela segue a peça."));
    for l in [ESQ, DIR] {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr(LADOS[l]));
            pegar(ui, est, Pegar::Mao(l), "Prender num ponto", "Clique na peça onde esta mão segura ou aperta.");
            if m.alvos[l].is_some() && ui.button(tr("Soltar")).clicked() {
                m.alvos[l] = None;
                est.faltas.retain(|f| f.0 != l);
            }
            match est.faltas.iter().find(|f| f.0 == l) {
                Some((_, f)) if f.is_finite() => {
                    ui.label(RichText::new(format!("{} {} mm", tr("Não alcança: faltam"), fmt(f.round()))).color(crate::theme::st_err()));
                }
                Some(_) => {
                    ui.label(RichText::new(tr("A peça deste ponto não existe mais. Prenda em outra ou solte a mão.")).color(crate::theme::st_err()));
                }
                None if m.alvos[l].is_some() => {
                    ui.label(RichText::new(tr("Alcança")).color(crate::theme::st_ok()));
                }
                None => {}
            }
        });
    }
    if ui.checkbox(&mut m.usa_tronco, tr("O tronco ajuda")).on_hover_text(tr("Ligado, a pessoa se inclina para chegar. Desligado, só os braços se mexem.")).changed() && presas > 0 {
        *pedido = Some(Pedido::Alcancar);
    }
    ui.checkbox(&mut est.alcance, tr("Mostrar até onde os braços vão")).on_hover_text(tr("Arcos do braço esticado, de cada ombro: na horizontal e na vertical."));
    ui.checkbox(&mut est.visao, tr("Mostrar a linha de visão"));
    pegar(ui, est, Pegar::Olhar, "Olhar para um ponto", "Clique no mostrador ou na peça que a pessoa precisa ver.");
}

fn cor_do_nivel(n: u8) -> Color32 {
    match n {
        0 => crate::theme::st_ok(),
        1 => crate::theme::st_warn(),
        _ => crate::theme::st_err(),
    }
}

fn linha_de_notas(ui: &mut egui::Ui, metodo: &str, lado: &str, p: &Pontos) {
    let titulo = format!("{metodo}{}{}: {}", if lado.is_empty() { "" } else { " · " }, tr(lado), p.total);
    egui::CollapsingHeader::new(RichText::new(titulo).strong().color(cor_do_nivel(p.nivel))).id_salt((metodo, lado)).show(ui, |ui| {
        egui::Grid::new((metodo, lado, "grade")).striped(true).show(ui, |ui| {
            for (n, v) in &p.partes {
                ui.label(tr(n));
                ui.label(v.to_string());
                ui.end_row();
            }
        });
    });
    fraco(ui, tr(p.texto));
}

fn passo_avaliar(ui: &mut egui::Ui, m: &mut Manequim, est: &mut Estado) {
    passo(ui, 4, "Conforto e avaliação", None);
    let postura = est.mostrado.filter(|x| x.0 == m.id).map_or(m.postura, |x| x.1);
    let c = m.conforto_de(&postura);
    ui.checkbox(&mut est.conforto, tr("Mapa de conforto no corpo")).on_hover_text(tr("Verde, amarelo e vermelho pela faixa de cada junta. Cinza é parte sem faixa publicada."));
    ui.label(format!("{}: {}", tr("Índice de conforto"), fmt(c.indice.round()))).on_hover_text(tr("Média das juntas pela faixa em que estão. É conta do programa, não método publicado."));
    for (i, s) in Seg::TODOS.iter().enumerate().filter(|(i, _)| c.partes[*i] == Cor::Vermelha) {
        if ui.selectable_label(false, RichText::new(format!("● {}", tr(s.nome()))).color(crate::theme::st_err())).on_hover_text(tr("Abre os ângulos desta parte.")).clicked() {
            est.parte = i;
            est.rolar = Some(2);
        }
    }
    let t = &mut m.tarefa;
    ui.add(dv(&mut t.carga).range(0. ..=200.).speed(0.1).suffix(" kg").rotulo(tr("Carga nas mãos")));
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut t.estatica, tr("Parada mais de 1 min"));
        ui.checkbox(&mut t.repetida, tr("Repetida mais de 4 vezes por min"));
        ui.checkbox(&mut t.choque, tr("Com tranco")).on_hover_text(tr("A força chega de uma vez, como numa martelada."));
        ui.checkbox(&mut t.brusca, tr("Mudança brusca ou piso instável"));
        ui.checkbox(&mut t.tronco_apoiado, tr("Encosto nas costas"));
    });
    ui.horizontal(|ui| {
        ui.label(tr("Pega"));
        combo(ui, "erg_pega", &mut t.pega, 120., &[(Pega::Boa, "Boa"), (Pega::Regular, "Regular"), (Pega::Ruim, "Ruim"), (Pega::Inaceitavel, "Inaceitável")]);
    });
    for l in [ESQ, DIR] {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr(LADOS[l]));
            ui.checkbox(&mut t.ombro_elevado[l], tr("Ombro levantado"));
            ui.checkbox(&mut t.braco_apoiado[l], tr("Braço apoiado"));
        });
    }
    let e = corpo::esqueleto(&m.medidas, &postura);
    let t = &m.tarefa;
    for (l, nome) in LADOS.into_iter().enumerate() {
        linha_de_notas(ui, "RULA", nome, &metodos::rula(&postura, &e, t, l));
    }
    for (l, nome) in LADOS.into_iter().enumerate() {
        linha_de_notas(ui, "REBA", nome, &metodos::reba(&postura, t, l));
    }
    let o = metodos::owas(&postura, &e, t);
    linha_de_notas(ui, "OWAS", "", &o);
    egui::CollapsingHeader::new(tr("Levantar peso (NIOSH)")).id_salt("erg_niosh").show(ui, |ui| levantar(ui, m, &e));
    aviso(ui);
}

fn levantar(ui: &mut egui::Ui, m: &mut Manequim, e: &corpo::Esqueleto) {
    let n = &mut m.tarefa.niosh;
    for (i, nome) in ["Onde pega", "Onde solta"].into_iter().enumerate() {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr(nome));
            ui.add(dv(&mut n.h[i]).range(0. ..=200.).speed(0.5).suffix(" cm").rotulo("H").dica(tr("Distância na horizontal do meio dos tornozelos até as mãos.")));
            ui.add(dv(&mut n.v[i]).range(0. ..=250.).speed(0.5).suffix(" cm").rotulo("V").dica(tr("Altura das mãos a partir do piso.")));
            ui.add(dv(&mut n.a[i]).range(0. ..=180.).speed(1.).suffix("°").rotulo("A").dica(tr("Quanto o corpo gira para o lado da carga.")));
            if ui.button(tr("Usar a postura")).on_hover_text(tr("Lê as três medidas das mãos do manequim agora.")).clicked() {
                let (h, v, a) = metodos::niosh_da_postura(e);
                (n.h[i], n.v[i], n.a[i]) = (h, v, a);
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        ui.add(dv(&mut n.freq).range(0. ..=20.).speed(0.1).rotulo(tr("Vezes por minuto")));
        combo(ui, "erg_duracao", &mut n.duracao, 150., &[(Duracao::Curta, "Até 1 h, com descanso"), (Duracao::Moderada, "De 1 a 2 h"), (Duracao::Longa, "De 2 a 8 h")]);
        ui.checkbox(&mut n.controle, tr("Solta com cuidado")).on_hover_text(tr("A pessoa segura e acerta a peça ao soltar: o destino também entra na conta."));
    });
    let t = &m.tarefa;
    let r = metodos::niosh(&t.niosh, t.carga, t.pega);
    ui.label(format!("{}: {} kg", tr("Peso recomendado"), fmt((r.limite * 10.).round() / 10.)));
    match r.indice {
        Some(_) if t.carga <= 0. => fraco(ui, tr("Digite a carga nas mãos para ver o índice.")),
        Some(i) => {
            let cor = if i <= 1. { crate::theme::st_ok() } else { crate::theme::st_err() };
            ui.label(RichText::new(format!("{}: {}", tr("Índice de levantamento"), fmt((i * 100.).round() / 100.))).strong().color(cor)).on_hover_text(tr("Até 1, a carga cabe no recomendado. Acima de 1, o risco para as costas cresce."));
        }
        None => {
            ui.label(RichText::new(tr("Fora do que o método aceita: longe, alto, girado ou repetido demais.")).color(crate::theme::st_err()));
        }
    }
}

// ------------------------------------------------------------------ animação

/// Avança a reprodução e escolhe a postura mostrada.
fn tocar(ctx: &egui::Context, m: &Manequim, est: &mut Estado) {
    if !est.tocando {
        return;
    }
    let fim = m.animacao.duracao();
    if m.animacao.quadros.len() < 2 || fim <= 0. {
        est.parar();
        return;
    }
    if est.calculo.is_some() {
        // sem a porta calculada a pessoa abriria uma porta parada
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        return;
    }
    // um quadro demorado atrasa a sequência; sem o teto, ele a faria pular
    est.t += (ctx.input(|i| i.stable_dt) as f64).min(0.1);
    if est.t >= fim {
        est.t = 0.;
    }
    est.mostrado = m.animacao.em(est.t).map(|(p, l)| (m.id, p, l));
    ctx.request_repaint();
}

fn passo_animar(ui: &mut egui::Ui, m: &mut Manequim, est: &mut Estado) {
    passo(ui, 5, "Sequência no tempo", None);
    // sequência pronta: tocar e ver as ações não pode ficar escondido nas opções
    if m.animacao.quadros.len() > 1 {
        let texto = if est.tocando { tr("⏸ Parar a simulação") } else { tr("▶ Tocar a simulação") };
        if crate::barra_comando::botao_principal(ui, texto.to_string(), 180.).clicked() {
            if est.tocando {
                est.parar();
            } else {
                est.tocando = true;
            }
        }
        if est.calculo.is_some() {
            fraco(ui, tr("Calculando as peças que se movem…"));
        }
        acoes(ui, m, est);
    }
    crate::simulacao_ui::recolhido(ui, "erg_sequencia", |ui| corpo_animar(ui, m, est));
}

fn corpo_animar(ui: &mut egui::Ui, m: &mut Manequim, est: &mut Estado) {
    fraco(ui, tr("Guarde a postura de agora em cada instante. O programa faz o caminho entre elas."));
    ui.horizontal_wrapped(|ui| {
        ui.add(dv(&mut est.t).range(0. ..=3600.).speed(0.05).suffix(" s").rotulo(tr("Instante")));
        if ui.button(tr("Guardar neste instante")).clicked() {
            est.parar();
            m.animacao.guardar(est.t, m.postura, m.lugar);
            est.t += 1.;
        }
    });
    let mut tira = None;
    let mut mexeu = false;
    // sequência simulada tem centenas de quadros: quem lê quer as ações
    const LISTA: usize = 40;
    let quadros = m.animacao.quadros.len();
    if quadros > LISTA {
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{quadros} {}", tr("instantes guardados")));
            if ui.button(tr("Limpar a sequência")).on_hover_text(tr("Apaga os instantes, as ações e o movimento das peças. A postura gravada fica.")).clicked() {
                m.animacao = Default::default();
                est.parar();
            }
        });
    }
    let na_lista = if quadros > LISTA { 0 } else { quadros };
    for i in 0..na_lista {
        let mut volta = None;
        ui.horizontal(|ui| {
            let q = &mut m.animacao.quadros[i];
            mexeu |= ui.add(dv(&mut q.t).range(0. ..=3600.).speed(0.05).suffix(" s").rotulo(format!("{}", i + 1))).changed();
            if ui.button(tr("Editar")).on_hover_text(tr("Volta a esta postura. Depois de mudar, guarde de novo no mesmo instante.")).clicked() {
                volta = Some(*q);
            }
            if ui.small_button("✕").on_hover_text(tr("Tira da lista.")).clicked() {
                tira = Some(i);
            }
        });
        if let Some(q) = volta {
            est.parar();
            est.t = q.t;
            m.assumir(q.postura);
            m.lugar = q.lugar;
        }
    }
    if let Some(i) = tira {
        m.animacao.quadros.remove(i);
        est.parar();
    }
    // reordena só ao soltar, para a linha não fugir do mouse
    if !m.animacao.quadros.is_sorted_by(|a, b| a.t <= b.t) && !mexeu && !ui.input(|i| i.pointer.any_down()) {
        m.animacao.ordenar();
    }
    egui::CollapsingHeader::new(tr("Caminhar até um ponto")).id_salt("erg_caminhar").show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.add(dv(&mut est.destino[0]).speed(10.).suffix(" mm").rotulo("X"));
            ui.add(dv(&mut est.destino[1]).speed(10.).suffix(" mm").rotulo("Y"));
        });
        fraco(ui, tr("Passos de 600 mm a 1 m/s, valores de partida. O balanço das pernas é só figura."));
        if ui.button(tr("Acrescentar a caminhada")).clicked() {
            est.parar();
            if let Err(e) = animacao::caminhar(m, est.destino, VELOCIDADE_PADRAO, PASSO_PADRAO) {
                ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("erg_caminhar_erro"), e));
            } else {
                ui.ctx().data_mut(|d| d.remove::<&'static str>(egui::Id::new("erg_caminhar_erro")));
            }
        }
        if let Some(e) = ui.ctx().data(|d| d.get_temp::<&'static str>(egui::Id::new("erg_caminhar_erro"))) {
            ui.label(RichText::new(crate::i18n::tr_msg(&e).to_string()).color(crate::theme::st_err()));
        }
    });
    if m.animacao.quadros.len() < 2 {
        fraco(ui, tr("Com dois instantes guardados aparecem a reprodução e o gráfico."));
        return;
    }
    ui.horizontal(|ui| {
        if est.mostrado.is_some() && !est.tocando && ui.button(tr("Voltar à postura de trabalho")).clicked() {
            est.parar();
        }
    });
    let velha = est.serie.as_ref().is_none_or(|(a, _)| a.id != m.id || a.animacao != m.animacao || a.tarefa != m.tarefa || a.medidas != m.medidas || a.ajustes != m.ajustes);
    if velha {
        est.serie = Some((Box::new(m.clone()), animacao::serie(m, 120)));
    }
    let Some((_, s)) = est.serie.as_ref() else { return };
    let novo = grafico(ui, s, est.t);
    let v = animacao::tempo_no_vermelho(s);
    let ruins: Vec<String> = Seg::TODOS.iter().filter(|g| v[**g as usize] > 0.).map(|g| format!("{} {} s", tr(g.nome()), fmt((v[*g as usize] * 10.).round() / 10.))).collect();
    if ruins.is_empty() {
        fraco(ui, tr("Nenhuma parte passa pelo vermelho."));
    } else {
        ui.label(format!("{}: {}", tr("Tempo no vermelho"), ruins.join(", ")));
    }
    if let Some(t) = novo {
        est.tocando = false;
        est.t = t;
        est.mostrado = m.animacao.em(t).map(|(p, l)| (m.id, p, l));
    }
}

/// Ações da sequência simulada, com o começo de cada uma. Clicar mostra esse instante.
fn acoes(ui: &mut egui::Ui, m: &Manequim, est: &mut Estado) {
    let agora = est.mostrado.and_then(|_| m.animacao.marca_em(est.t)).map(|x| x.t);
    let mut vai = None;
    for x in &m.animacao.marcas {
        let texto = format!("{} s  {}", fmt((x.t * 10.).round() / 10.), x.nome);
        if ui.selectable_label(agora == Some(x.t), texto).clicked() {
            vai = Some(x.t);
        }
    }
    if let Some(t) = vai {
        (est.tocando, est.t) = (false, t);
        est.mostrado = m.animacao.em(t).map(|(p, l)| (m.id, p, l));
    }
}

/// Índice, RULA e REBA no tempo. Clicar ou arrastar escolhe o instante; devolve o novo.
fn grafico(ui: &mut egui::Ui, s: &[Amostra], t: f64) -> Option<f64> {
    let (a, b) = (s.first()?.t, s.last()?.t);
    let (area, r) = ui.allocate_exact_size(Vec2::new(crate::ui_ext::sobra(ui).max(160.), 120.), Sense::click_and_drag());
    let v = ui.visuals().clone();
    let p = ui.painter_at(area);
    p.rect(area, 3., v.extreme_bg_color, v.widgets.noninteractive.bg_stroke, egui::StrokeKind::Inside);
    let q = area.shrink2(egui::vec2(6., 8.));
    let ponto = |t: f64, k: f64| Pos2::new(q.left() + q.width() * ((t - a) / (b - a).max(1e-9)) as f32, q.bottom() - q.height() * k as f32);
    for k in [0.25, 0.5, 0.75] {
        p.line_segment([ponto(a, k), ponto(b, k)], Stroke::new(1., v.weak_text_color().gamma_multiply(0.3)));
    }
    let linhas: [(&str, Color32, &dyn Fn(&Amostra) -> f64); 3] = [
        ("Índice de conforto", crate::theme::accent(&v), &|x| x.indice / 100.),
        ("RULA", crate::theme::st_err(), &|x| x.rula as f64 / 7.),
        ("REBA", v.text_color(), &|x| (x.reba as f64 / 15.).min(1.)),
    ];
    for (i, (_, cor, f)) in linhas.iter().enumerate() {
        let pts: Vec<Pos2> = s.iter().map(|x| ponto(x.t, f(x))).collect();
        let traco = Stroke::new(1.8, *cor);
        // traço diferente além da cor, para quem não distingue as cores
        match i {
            0 => {
                p.add(egui::Shape::line(pts, traco));
            }
            _ => {
                p.extend(egui::Shape::dashed_line(&pts, traco, if i == 1 { 8. } else { 3. }, 4.));
            }
        }
    }
    let x = ponto(t.clamp(a, b), 0.).x;
    p.line_segment([Pos2::new(x, area.top()), Pos2::new(x, area.bottom())], Stroke::new(1., v.strong_text_color()));
    let k = s.partition_point(|x| x.t < t).min(s.len() - 1);
    ui.horizontal_wrapped(|ui| {
        for (i, (n, cor, _)) in linhas.iter().enumerate() {
            let valor = [s[k].indice.round(), s[k].rula as f64, s[k].reba as f64][i];
            ui.label(RichText::new(format!("{} {} {}", ["━", "╌", "┄"][i], tr(n), fmt(valor))).small().color(*cor));
        }
    });
    let em = r.interact_pointer_pos().filter(|_| r.clicked() || r.dragged())?;
    Some((a + (b - a) * ((em.x - q.left()) / q.width()).clamp(0., 1.) as f64).clamp(a, b))
}

// ------------------------------------------------------------------ saída

fn passo_relatorio(ui: &mut egui::Ui, sequencia: bool, pedido: &mut Option<Pedido>) {
    passo(ui, 6, "Saída", None);
    ui.horizontal_wrapped(|ui| {
        if ui.button(tr("Página para imprimir")).on_hover_text(tr("Postura, notas, levantamento, gráfico e campos em branco para o profissional.")).clicked() {
            *pedido = Some(Pedido::Pagina);
        }
        if ui.button(tr("Tabela da sequência (CSV)")).clicked() {
            *pedido = Some(Pedido::Tabela);
        }
        if ui.add_enabled(sequencia, egui::Button::new(tr("Quadros para vídeo"))).on_hover_text(tr("Grava uma imagem da área 3D por quadro da sequência, para juntar num vídeo.")).clicked() {
            *pedido = Some(Pedido::Imagens);
        }
    });
    aviso(ui);
}

fn nome_de_arquivo(t: &str) -> String {
    let t: String = t.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    if t.trim().is_empty() {
        "ergonomia".into()
    } else {
        t.trim().to_string()
    }
}

fn gravar(app: &mut App, m: &Manequim, csv: bool) {
    if let Some(e) = m.medidas.erro() {
        app.toast(crate::i18n::tr_msg(&e).to_string(), true);
        return;
    }
    if csv && m.animacao.quadros.len() < 2 {
        app.toast(tr("A tabela precisa de dois instantes guardados na sequência."), true);
        return;
    }
    let id = Idioma { t: &|s: &str| tr(s).to_string(), virgula: !crate::i18n::english() };
    let montagem = app.asm.as_ref().map(|s| s.asm.name.clone()).unwrap_or_default();
    let (texto, ext, filtro) = if csv { (relatorio::tabela(m, &id), "csv", "CSV") } else { (relatorio::pagina(m, &montagem, &id), "html", tr("Página web")) };
    let nome = format!("{} - {}.{ext}", nome_de_arquivo(&m.nome), tr("ergonomia"));
    let Some(p) = crate::dialogo_dono::novo().add_filter(filtro, &[ext]).set_file_name(nome).save_file() else { return };
    match std::fs::write(&p, texto) {
        Ok(()) => {
            app.toast(format!("{}: {}", tr("Gravado"), p.display()), false);
            if !csv {
                if let Err(e) = crate::app::abrir_no_navegador(&p) {
                    app.toast(format!("{}: {e}", p.display()), true);
                }
            }
        }
        Err(e) => app.toast(format!("{}: {e}", p.display()), true),
    }
}

// ------------------------------------------------------------------ 3D

/// O corpo de cada manequim visível entra na cena como superfície comum, com luz e profundidade.
pub fn na_cena(st: Option<&crate::asm_ui::AsmState>, v: &egui::Visuals, cena: &mut Scene) {
    let Some(st) = st else { return };
    ST.with(|s| {
        let est = s.borrow();
        for m in st.asm.manequins.iter().filter(|m| m.visivel && m.medidas.erro().is_none()) {
            let (postura, lugar) = est.mostrado.filter(|x| x.0 == m.id).map_or((m.postura, m.lugar), |x| (x.1, x.2));
            let conforto = est.conforto.then(|| m.conforto_de(&postura));
            corpo_na_cena(m, &postura, &lugar, conforto.as_ref().map(|c| c.partes), v, cena);
            if est.aberto && est.sel == Some(m.id) {
                linhas_na_cena(m, &postura, &lugar, &est, v, cena);
            }
        }
    });
}

fn cor4(c: Color32) -> [f32; 4] {
    [c.r() as f32 / 255., c.g() as f32 / 255., c.b() as f32 / 255., 1.]
}

fn corpo_na_cena(m: &Manequim, p: &Postura, l: &Lugar, cores: Option<[Cor; corpo::N_SEG]>, v: &egui::Visuals, cena: &mut Scene) {
    let e = corpo::esqueleto(&m.medidas, p).no_mundo(&l.placement());
    let (mut lo, mut hi) = cena.bounds.unwrap_or((Vec3::INFINITY, Vec3::NEG_INFINITY));
    for f in corpo::formas(&m.medidas, &e) {
        let col = cor4(cores.map_or_else(|| roupa(f.seg, v), |c| cor_da(c[f.seg as usize], v)));
        for (pos, nrm) in f.malha().into_iter().flatten() {
            let pos = p3(pos);
            lo = lo.min(Vec3::from(pos));
            hi = hi.max(Vec3::from(pos));
            cena.indices.push(cena.mesh.len() as u32);
            // fosco, sem metal, opaco e sem textura
            cena.mesh.push(MeshVertex { pos, nrm: p3(nrm), col, mat: [0.85, 0., 1., 0.] });
        }
    }
    cena.bounds = Some((lo, hi));
    cena.sem_corpos = false;
}

fn linhas_na_cena(m: &Manequim, p: &Postura, l: &Lugar, est: &Estado, v: &egui::Visuals, cena: &mut Scene) {
    let e = corpo::esqueleto(&m.medidas, p).no_mundo(&l.placement());
    let cor = cor4(crate::theme::accent(v));
    if est.visao {
        let d = e.olhar();
        push_wide(&mut cena.wide, &[p3(e.olhos), p3([0, 1, 2].map(|i| e.olhos[i] + 1500. * d[i]))], cor, 1.5, 1);
    }
    if est.alcance {
        // da pegada ao ombro com o braço esticado; os arcos param nos limites do ombro
        let raio = m.medidas.braco + m.medidas.antebraco + m.medidas.mao / 2.;
        for lado in [ESQ, DIR] {
            let o = e.braco[lado].origin;
            let arco = |de: f64, ate: f64, dir: &dyn Fn(f64, f64) -> [f64; 3]| -> Vec<[f32; 3]> {
                (0..=40)
                    .map(|i| {
                        let (s, c) = (de + (ate - de) * i as f64 / 40.).to_radians().sin_cos();
                        let d = e.tronco.dir(dir(s, c));
                        p3([0, 1, 2].map(|k| o[k] + raio * d[k]))
                    })
                    .collect()
            };
            let (tras, frente) = m.limites(BRACO[lado]);
            push_wide(&mut cena.wide, &arco(tras, frente, &|s, c| [s, 0., -c]), cor, 1.5, 0);
            let fora = corpo::sinal(lado);
            push_wide(&mut cena.wide, &arco(-40., 90., &|s, c| [c, fora * s, 0.]), cor, 1.5, 0);
        }
    }
}

/// Alças do manequim escolhido: as mãos (o braço segue) e o lugar no piso.
pub fn overlay(app: &mut App, ui: &mut egui::Ui, rect: Rect, cam: &Camera) {
    if app.settings.bench != Bench::Ergonomia || !app.in_asm() {
        return;
    }
    let mut est = ST.with(|s| s.take());
    let acao = est.mostrado.and_then(|x| app.asm.as_ref()?.asm.manequim(x.0)?.animacao.marca_em(est.t));
    if est.calculo.is_some() {
        nome_da_acao(ui, rect, tr("Calculando as peças que se movem…"));
    } else if let Some(x) = acao {
        nome_da_acao(ui, rect, &x.nome);
    }
    if est.aberto && !est.tocando && est.mostrado.is_none() {
        if let Some(m) = escolhido(app, &est).filter(|m| m.visivel && m.medidas.erro().is_none()) {
            alcas(app, ui, rect, cam, &mut est, m);
        }
    }
    ST.with(|s| s.replace(est));
}

/// Nome da ação que está acontecendo, no alto da área 3D.
fn nome_da_acao(ui: &egui::Ui, rect: Rect, nome: &str) {
    let v = ui.visuals();
    let p = ui.painter_at(rect);
    let g = p.layout_no_wrap(nome.to_string(), egui::FontId::proportional(18.), v.strong_text_color());
    let caixa = Rect::from_center_size(Pos2::new(rect.center().x, rect.top() + 34.), g.size() + egui::vec2(24., 12.));
    p.rect(caixa, 6., v.panel_fill.gamma_multiply(0.88), v.widgets.noninteractive.bg_stroke, egui::StrokeKind::Inside);
    p.galley(caixa.center() - g.size() / 2., g, v.strong_text_color());
}

fn alcas(app: &mut App, ui: &mut egui::Ui, rect: Rect, cam: &Camera, est: &mut Estado, mut m: Manequim) {
    let e = m.no_mundo();
    let borda = ui.visuals().extreme_bg_color;
    let mut mudou = false;
    let alca = |ui: &mut egui::Ui, nome: &str, p: [f64; 3], piso: bool, dica: &str| -> Option<[f64; 3]> {
        let at = cam.project(rect, Vec3::from(p3(p))).filter(|q| rect.contains(*q))?;
        let r = ui.interact(Rect::from_center_size(at, Vec2::splat(20.)), egui::Id::new(("erg_alca", nome)), Sense::drag()).on_hover_text(tr(dica));
        let estado = EstadoAlca::de(r.hovered(), r.dragged(), false, false);
        ui.painter_at(rect).circle(at, 5. + estado.espessura(), estado.cor(ui.visuals()), Stroke::new(2., borda));
        let d = r.drag_delta();
        if !r.dragged() || d == Vec2::ZERO {
            return None;
        }
        andar(cam, rect, p, d, piso)
    };
    for l in [ESQ, DIR] {
        if let Some(p) = alca(ui, LADOS[l], e.pega[l], false, "Arraste: o braço acompanha, dentro dos limites das juntas.") {
            m.alcancar(l, p);
            // presa, a mão continua presa, agora no ponto novo
            if let Some(a) = &mut m.alvos[l] {
                let base = app.asm.as_ref().and_then(|s| a.comp.and_then(|c| s.asm.lugar(c)));
                a.ponto = base.map_or(p, |b| b.to_local(p));
            }
            mudou = true;
        }
    }
    if let Some(p) = alca(ui, "piso", m.lugar.pos, true, "Arraste para andar com o manequim pelo piso.") {
        m.lugar.pos = p;
        mudou = true;
    }
    if est.conforto {
        let c = m.conforto();
        // o pior ponto do corpo, dito em palavras
        if let Some(i) = (0..corpo::N).find(|i| c.juntas[*i] == Cor::Vermelha) {
            let s = GDL[i].seg;
            let onde = match s {
                Seg::Tronco => e.tronco.point([0., 0., 0.6 * (m.medidas.altura_ombro - m.medidas.altura_quadril)]),
                Seg::Cabeca => e.olhos,
                Seg::BracoE => e.braco[ESQ].origin,
                Seg::BracoD => e.braco[DIR].origin,
                Seg::AntebracoE => e.antebraco[ESQ].origin,
                Seg::AntebracoD => e.antebraco[DIR].origin,
                Seg::MaoE => e.mao[ESQ].origin,
                Seg::MaoD => e.mao[DIR].origin,
                Seg::CoxaE => e.coxa[ESQ].origin,
                Seg::CoxaD => e.coxa[DIR].origin,
                Seg::PernaE => e.perna[ESQ].origin,
                Seg::PernaD => e.perna[DIR].origin,
                Seg::PeE => e.pe[ESQ].origin,
                Seg::PeD => e.pe[DIR].origin,
            };
            if let Some(at) = cam.project(rect, Vec3::from(p3(onde))).filter(|q| rect.contains(*q)) {
                balao(&ui.painter_at(rect), ui, at, &format!("{}: {}°", tr(s.nome()), fmt(m.postura.g[i].round())), crate::theme::st_err());
            }
        }
    }
    if mudou {
        let ctx = ui.ctx().clone();
        aplicar(app, &ctx, est, m);
        // a mão solta que não chega para no limite: nada a avisar; a presa conta a falta no painel
        if let (Some(st), Some(id)) = (app.asm.as_mut(), est.sel) {
            est.faltas = st.asm.alcancar_alvos(id);
        }
    }
}

/// Ponto que anda `d` pixels na tela com o menor deslocamento no espaço (ou só no piso).
fn andar(cam: &Camera, rect: Rect, p: [f64; 3], d: Vec2, piso: bool) -> Option<[f64; 3]> {
    let em = |q: [f64; 3]| cam.project(rect, Vec3::from(p3(q)));
    let a = em(p)?;
    let n = if piso { 2 } else { 3 };
    let mut col = [[0f64; 2]; 3];
    for (i, c) in col.iter_mut().enumerate().take(n) {
        let mut q = p;
        q[i] += 10.;
        let b = em(q)?;
        *c = [(b.x - a.x) as f64 / 10., (b.y - a.y) as f64 / 10.];
    }
    // d = J·x com |x| mínimo: x = Jᵀ·(J·Jᵀ)⁻¹·d
    let g = |r: usize, s: usize| col.iter().map(|c| c[r] * c[s]).sum::<f64>();
    let (m00, m01, m11) = (g(0, 0), g(0, 1), g(1, 1));
    let det = m00 * m11 - m01 * m01;
    // piso visto de lado: o arrasto não diz para onde ir
    if det.abs() < 1e-6 * (m00 + m11).powi(2) {
        return None;
    }
    let (dx, dy) = (d.x as f64, d.y as f64);
    let y = [(m11 * dx - m01 * dy) / det, (m00 * dy - m01 * dx) / det];
    let mut q = p;
    for (i, c) in col.iter().enumerate() {
        q[i] += c[0] * y[0] + c[1] * y[1];
    }
    Some(q)
}

// ------------------------------------------------------------------ exemplo e capturas

/// Posto de exemplo: o operador na frente de uma mesa, com as mãos presas nela e uma sequência curta de
/// pegar no chão e pousar na mesa. `mesa` é o arquivo da peça.
pub fn posto(mesa: &str) -> Assembly {
    use fenkra_montagem::{NodeKind, Placement};
    let mut a = Assembly::new(crate::curso_exemplos::POSTO);
    let c = a.add_component("Mesa", NodeKind::Part { path: mesa.into() }, Placement { origin: [250., -600., 0.], ..Default::default() }, None);
    let id = a.novo_manequim("Operador", Sexo::Masculino, Percentil::P50, [0.; 3]);
    if let Some(m) = a.manequim_mut(id) {
        m.assumir(Postura::prontas()[1].1);
        m.tarefa.carga = 5.;
        m.tarefa.repetida = true;
        // a mesa começa em Y = −600: 750 e 450 nela são 150 para cada lado do operador
        m.alvos = [Some(Alvo { comp: Some(c), ponto: [120., 750., 920.] }), Some(Alvo { comp: Some(c), ponto: [120., 450., 920.] })];
    }
    a.alcancar_alvos(id);
    if let Some(m) = a.manequim_mut(id) {
        let (na_mesa, l) = (m.postura, m.lugar);
        m.animacao.guardar(0., Postura::prontas()[0].1, l);
        m.animacao.guardar(1.5, Postura::prontas()[4].1, l);
        m.animacao.guardar(2.5, Postura::prontas()[4].1, l);
        m.animacao.guardar(4., na_mesa, l);
    }
    a
}

/// Desenvolvimento: `FENKRA_DEMO_ERGONOMIA=<caso>` arruma o posto de exemplo para a captura.
fn demo(app: &mut App, est: &mut Estado) {
    if est.demo_feita {
        return;
    }
    // FENKRA_DEMO_PESSOA: a sequência do primeiro manequim da montagem aberta, tocando ou em imagens
    if let Ok(q) = std::env::var("FENKRA_DEMO_PESSOA") {
        let com_sequencia = |st: &crate::asm_ui::AsmState| st.vista_em_dia().then(|| st.asm.manequins.iter().find(|m| m.animacao.quadros.len() > 1).cloned())?;
        let Some(m) = app.asm.as_ref().and_then(com_sequencia) else { return };
        (est.demo_feita, est.aberto, est.sel, est.rolar) = (true, true, Some(m.id), Some(5));
        app.settings.bench = Bench::Ergonomia;
        if q == "tocar" {
            est.tocando = true;
        } else {
            exportar(app, est, &m, PathBuf::from(q));
        }
        return;
    }
    est.demo_feita = true;
    let Ok(q) = std::env::var("FENKRA_DEMO_ERGONOMIA") else { return };
    est.aberto = true;
    let Some(st) = app.asm.as_mut() else { return };
    let Some(m) = st.asm.manequins.first_mut() else { return };
    est.sel = Some(m.id);
    match q.as_str() {
        "vazio" => {
            st.asm.manequins.clear();
            est.sel = None;
        }
        "corpo" => est.rolar = Some(1),
        "postura" => (est.parte, est.rolar) = (Seg::BracoD as usize, Some(2)),
        "alcance" => (est.alcance, est.visao, est.rolar) = (true, true, Some(3)),
        "longe" => {
            let id = m.id;
            m.alvos[DIR] = Some(Alvo { comp: None, ponto: [1300., -150., 1000.] });
            est.faltas = st.asm.alcancar_alvos(id);
            est.rolar = Some(3);
        }
        "conforto" => {
            m.assumir(Postura::prontas()[4].1);
            (est.conforto, est.rolar) = (true, Some(4));
        }
        "avaliacao" => est.rolar = Some(4),
        "animacao" => {
            est.conforto = true;
            est.t = 2.;
            est.mostrado = m.animacao.em(2.).map(|(p, l)| (m.id, p, l));
            est.rolar = Some(5);
        }
        _ => {}
    }
    app.scene_dirty = true;
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Posto montado em código: as duas mãos chegam à mesa e tudo volta igual do arquivo.
    #[test]
    fn posto_de_exemplo_alcanca_a_mesa_e_volta_do_arquivo() {
        let mut a = posto("mesa.fkp");
        let id = a.manequins[0].id;
        assert!(a.alcancar_alvos(id).is_empty());
        // mesa em (250, -600): 250+120 = 370; -600+750 = 150 e -600+450 = -150; altura 920
        let p = a.manequins[0].no_mundo().pega;
        for (l, alvo) in [(ESQ, [370., 150., 920.]), (DIR, [370., -150., 920.])] {
            let d = (0..3).map(|i| (p[l][i] - alvo[i]).powi(2)).sum::<f64>().sqrt();
            assert!(d <= fenkra_montagem::ergonomia::CHEGOU, "mão {l} a {d} mm");
        }
        assert_eq!(a.manequins[0].animacao.quadros.len(), 4);
        let volta = Assembly::from_json(&a.to_json()).unwrap();
        // o último dígito do número pode mudar na leitura: compara a posição da mão, e o resto igual
        let q = volta.manequins[0].no_mundo().pega;
        assert!((0..3).all(|i| (p[DIR][i] - q[DIR][i]).abs() < 1e-6));
        assert_eq!((&volta.manequins[0].nome, volta.manequins[0].alvos, volta.manequins[0].medidas), (&a.manequins[0].nome, a.manequins[0].alvos, a.manequins[0].medidas));
    }

    fn app_com(a: Assembly) -> App {
        std::env::set_var("FENKRA_DEMO_TESTE", "1");
        let mut app = App::new(&eframe::CreationContext::_new_kittest(egui::Context::default()));
        app.asm = Some(crate::asm_ui::AsmState::new(a, None));
        app.settings.bench = Bench::Ergonomia;
        app.started = true;
        app
    }

    /// O comando põe o manequim numa montagem vazia, com um passo no desfazer; refazer traz o mesmo.
    #[test]
    fn por_manequim_desfaz_e_refaz() {
        let _g = crate::pmi_nota_cmd::tests::SERIE.lock().unwrap_or_else(|e| e.into_inner());
        ST.with(|s| s.take());
        let mut app = app_com(Assembly::new("Teste"));
        acao(&mut app, AcaoErg::Manequim);
        let st = app.asm.as_mut().unwrap();
        assert_eq!((st.asm.manequins.len(), st.undo.len()), (1, 1));
        let feito = std::mem::replace(&mut st.asm, st.undo.pop().unwrap());
        assert!(st.asm.manequins.is_empty());
        let nome = feito.manequins[0].nome.clone();
        st.asm = feito;
        assert_eq!(st.asm.manequins[0].nome, nome);
        // o botão de novo fecha o painel e não deixa nada aceso
        ST.with(|s| s.borrow_mut().conforto = true);
        acao(&mut app, AcaoErg::Manequim);
        assert!(!aberto() && !mapa_ligado());
        assert_eq!(app.asm.as_ref().unwrap().asm.manequins.len(), 1);
    }

    /// Mover a mesa leva as mãos junto; abrir o arquivo não mexe em nada.
    #[test]
    fn a_mao_presa_segue_a_peca_movida() {
        let _g = crate::pmi_nota_cmd::tests::SERIE.lock().unwrap_or_else(|e| e.into_inner());
        let mut app = app_com(posto("mesa.fkp"));
        let mut est = Estado::default();
        let antes = app.asm.as_ref().unwrap().asm.manequins.clone();
        seguir(&mut app, &mut est);
        let st = app.asm.as_mut().unwrap();
        assert_eq!(st.asm.manequins, antes);
        // 50 mm para perto da pessoa: a mão direita vai de x = 370 para 320
        st.asm.nodes.iter_mut().find(|n| n.name == "Mesa").unwrap().placement.origin[0] = 200.;
        seguir(&mut app, &mut est);
        let p = app.asm.as_ref().unwrap().asm.manequins[0].no_mundo().pega[DIR];
        let d = (0..3).map(|i| (p[i] - [320., -150., 920.][i]).powi(2)).sum::<f64>().sqrt();
        assert!(est.faltas.is_empty() && d <= fenkra_montagem::ergonomia::CHEGOU, "{d}");
    }

    /// Arrastar 30 px para a direita e 20 para baixo leva o ponto a 30 e 20 px dali.
    #[test]
    fn a_alca_anda_junto_com_o_mouse() {
        let cam = Camera { target: Vec3::new(0., 0., 900.), dist: 6000., ..Default::default() };
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1200., 800.));
        for piso in [false, true] {
            let p = [100., 50., if piso { 0. } else { 1000. }];
            let q = andar(&cam, rect, p, egui::vec2(30., 20.), piso).unwrap();
            let tela = |p: [f64; 3]| cam.project(rect, Vec3::from(p3(p))).unwrap();
            let d = tela(q) - tela(p);
            // a perspectiva deixa menos de 1 px de resto num passo destes
            assert!((d.x - 30.).abs() < 1. && (d.y - 20.).abs() < 1., "{d:?}");
            assert!(!piso || q[2] == 0.);
        }
    }

    /// A porta da sequência anda com o instante mostrado e volta ao lugar quando ele some.
    #[test]
    fn a_porta_anda_com_a_sequencia_e_volta() {
        use fenkra_montagem::kin::{Grau, JFrame, JRef, JointKind};
        use fenkra_montagem::NodeKind;
        ST.with(|s| s.take());
        let mut a = Assembly::new("Porta");
        // peças, e não grupos: grupo é pasta da árvore e o solucionador não o move; a primeira entra fixa
        let batente = a.add_component("Batente", NodeKind::Part { path: "batente.fkp".into() }, Placement::default(), None);
        let folha = a.add_component("Folha", NodeKind::Part { path: "folha.fkp".into() }, Placement::default(), None);
        let frame = JFrame::from_axis([0.; 3], [0., 0., 1.]);
        let junta = a.add_joint(JointKind::Revolute, JRef { comp: batente, frame }, JRef { comp: folha, frame });
        let id = a.novo_manequim("Ana", Sexo::Feminino, Percentil::P5, [0.; 3]);
        let m = a.manequim_mut(id).unwrap();
        let (p, l) = (m.postura, m.lugar);
        m.animacao.guardar(0., p, l);
        m.animacao.guardar(2., p, l);
        m.animacao.trilhas = vec![Trilha { junta, grau: Grau::Giro, pontos: vec![(0., 0.), (1., 30.), (2., 60.)] }];
        let m = a.manequim(id).unwrap().clone();
        let parada = a.lugar(folha).unwrap();
        let mut app = app_com(a);
        let ponta = |app: &App| app.asm.as_ref().unwrap().asm.lugar(folha).unwrap().point([900., 0., 0.]);
        let mut est = Estado { t: 1., mostrado: Some((id, p, l)), ..Default::default() };
        let ctx = egui::Context::default();
        mover_pecas(&ctx, &mut app, &mut est);
        est.tocando = true;
        while est.calculo.is_some() {
            // o relógio espera a conta: a pessoa não anda com a porta parada
            tocar(&ctx, &m, &mut est);
            assert_eq!(est.t, 1.);
            std::thread::yield_now();
            mover_pecas(&ctx, &mut app, &mut est);
        }
        assert!((ponta(&app)[0] - 900. * 30f64.to_radians().cos()).abs() < 0.1, "{:?}", ponta(&app));
        est.tocando = false;
        est.t = 2.;
        mover_pecas(&ctx, &mut app, &mut est);
        assert!((ponta(&app)[0] - 450.).abs() < 0.1, "{:?}", ponta(&app));
        est.parar();
        mover_pecas(&ctx, &mut app, &mut est);
        assert_eq!(app.asm.as_ref().unwrap().asm.lugar(folha).unwrap(), parada);
    }

    /// O corpo entra na cena como malha fechada nos índices e cresce a caixa; escondido, não entra.
    #[test]
    fn o_corpo_entra_na_cena() {
        ST.with(|s| s.take());
        let mut st = crate::asm_ui::AsmState::new(posto("mesa.fkp"), None);
        let mut cena = Scene::default();
        na_cena(Some(&st), &egui::Visuals::dark(), &mut cena);
        assert!(!cena.mesh.is_empty() && cena.mesh.len() == cena.indices.len());
        let (lo, hi) = cena.bounds.unwrap();
        // de pé na origem: pé no piso e topo da cabeça entre 85% e 105% da estatura (o corpo se inclina um pouco)
        let estatura = st.asm.manequins[0].medidas.estatura as f32;
        assert!(lo.z > -20. && (0.85 * estatura..1.05 * estatura).contains(&hi.z), "{lo} {hi}");
        st.asm.manequins[0].visivel = false;
        let mut vazia = Scene::default();
        na_cena(Some(&st), &egui::Visuals::dark(), &mut vazia);
        assert!(vazia.mesh.is_empty());
    }
}
