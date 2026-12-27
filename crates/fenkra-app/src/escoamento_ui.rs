// SPDX-License-Identifier: LGPL-2.1-or-later
//! Bancada Simulação, escoamento (B603): o painel em cinco passos numerados e o desenho no 3D.
//!
//! O estudo fica na peça (`Document::escoamento`); a grade e o resultado ficam só na sessão, amarrados à
//! identidade do que os gerou: mudou a peça, o fluido ou a velocidade, o resultado aparece como
//! desatualizado e some do 3D. Montar a grade e calcular rodam em fios próprios, e o cálculo se cancela.
//! Número fora da faixa conferida não aparece como resposta (ADR 0120).

use crate::app::{fmt, App};
use crate::escoamento_dominio_ui::{Agora, Saida};
use crate::i18n::tr;
use crate::render::{push_wide, Camera, MeshVertex, Scene};
use crate::simulacao_ui::{balao, fraco, legenda, n3, passo, seta};
use crate::sup_analise::{paradas, rampa};
use crate::ui_ext::dv;
use eframe::egui::{self, Rect, RichText};
use fenkra_core::estudo::{CaminhoFluido, EstudoEscoamento, TamanhoElemento};
use fenkra_core::Document;
use fenkra_escoamento::{Controle, Dominio, ErroEsc, Fluido, Grade, Linha, Pedido, Ressalva, Resultado, Superficie, FLUIDOS, RE_MAX_DENTRO, RE_MAX_FORA};
use fenkra_solidos::{BodyResult, RecomputeResult};
use glam::Vec3;
use std::cell::RefCell;
use std::hash::{Hash, Hasher};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Comandos do escoamento, na ordem do trabalho.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AcaoEsc {
    Estudo,
    Calcular,
    Resultado,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Mapa {
    #[default]
    Velocidade,
    Pressao,
}

/// O corpo analisado, refeito quando a peça ou a escolha muda.
struct Corpo {
    gen: u64,
    escolha: Option<fenkra_core::Id>,
    /// `None` = não há corpo ou falta escolher um
    dados: Option<(u64, Arc<Superficie>)>,
}

struct Rodada {
    res: Resultado,
    linhas: Vec<Linha>,
    chave: u64,
    fora: bool,
}

struct Rodando {
    ctl: Controle,
    rx: Receiver<Result<(Resultado, Vec<Linha>), ErroEsc>>,
    chave: u64,
    fora: bool,
    inicio: Instant,
}

struct Estado {
    aberto: bool,
    dono: (String, Option<std::path::PathBuf>),
    corpo: Option<Corpo>,
    /// grade pronta (ou por que não deu) e a chave dela
    grade: Option<(u64, Result<Arc<Grade>, ErroEsc>)>,
    preparando: Option<(u64, Receiver<Result<Grade, ErroEsc>>)>,
    rodando: Option<Rodando>,
    rodada: Option<Rodada>,
    erro: Option<String>,
    ver: bool,
    mapa: Mapa,
    animar: bool,
    corte: bool,
    /// posição do corte, de 0 a 1
    onde: f32,
    so_desenho: bool,
    calcular_logo: bool,
    demo: u8,
    /// o cálculo cabe na faixa e na grade (o rodapé consulta)
    cabe: bool,
    /// metas, domínio de fluido e caso para o OpenFOAM
    saida: Saida,
    /// gravação do GIF de ajuda
    midia: Option<Midia>,
}

/// Quadro do GIF de ajuda: o comando e o andamento, de 0 a 1.
#[derive(Clone, Copy)]
struct Midia {
    caso: &'static str,
    t: f32,
}

impl Default for Estado {
    fn default() -> Self {
        Estado {
            aberto: false,
            dono: Default::default(),
            corpo: None,
            grade: None,
            preparando: None,
            rodando: None,
            rodada: None,
            erro: None,
            ver: false,
            mapa: Mapa::Velocidade,
            animar: true,
            corte: false,
            onde: 0.5,
            so_desenho: false,
            calcular_logo: false,
            demo: 0,
            cabe: false,
            saida: Default::default(),
            midia: None,
        }
    }
}

thread_local! {
    static ST: RefCell<Estado> = RefCell::new(Estado::default());
    /// chave do que está na tela agora: decide se o resultado ainda vale
    static AGORA: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

impl Estado {
    fn em_dia(&self) -> bool {
        self.rodada.as_ref().is_some_and(|r| r.chave == AGORA.get())
    }
    fn mostrando(&self) -> bool {
        self.aberto && self.ver && self.em_dia()
    }
    fn hash_corpo(&self) -> Option<u64> {
        self.corpo.as_ref()?.dados.as_ref().map(|d| d.0)
    }
}

pub fn aberto() -> bool {
    ST.with(|s| s.borrow().aberto)
}

pub fn mostrando() -> bool {
    ST.with(|s| s.borrow().mostrando())
}

/// Estudo de partida: água devagar em volta da peça ou, no exemplo, óleo por dentro.
pub fn novo(dentro: bool) -> EstudoEscoamento {
    let (nome, f) = FLUIDOS[if dentro { 2 } else { 0 }];
    EstudoEscoamento {
        corpo: None,
        fluido: nome.into(),
        densidade: f.densidade,
        viscosidade: f.viscosidade,
        velocidade: if dentro { 1. } else { 0.001 },
        caminho: if dentro { CaminhoFluido::Dentro } else { CaminhoFluido::Fora { eixo: 0, inverter: false } },
        aberturas: vec![],
        grade: TamanhoElemento::Medio,
        metas: vec![],
    }
}

/// Botão da barra.
pub fn acao(app: &mut App, a: AcaoEsc) {
    if app.sem_peca_em_edicao() {
        app.toast(tr("O escoamento usa uma peça: abra uma peça primeiro.").to_string(), true);
        return;
    }
    if a != AcaoEsc::Estudo && app.open.doc.escoamento.is_none() {
        let antes = app.open.doc.clone();
        app.open.doc.escoamento = Some(novo(false));
        app.push_undo_pub(antes);
    }
    ST.with(|s| {
        let mut s = s.borrow_mut();
        s.aberto = a != AcaoEsc::Estudo || !s.aberto;
        match a {
            AcaoEsc::Estudo => {}
            AcaoEsc::Calcular => s.calcular_logo = true,
            AcaoEsc::Resultado => {
                s.ver = !s.ver && s.rodada.is_some();
                if s.rodada.is_none() {
                    s.erro = Some(tr("Ainda não há resultado: use Calcular escoamento.").into());
                }
            }
        }
    });
    app.scene_dirty = true;
}

fn superficie(b: &BodyResult) -> Superficie {
    let m = crate::simulacao::malha(b);
    Superficie { pos: m.pos, tri: m.tri }
}

fn hash_de(f: impl FnOnce(&mut std::collections::hash_map::DefaultHasher)) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    f(&mut h);
    h.finish()
}

fn na_menor(e: &EstudoEscoamento) -> f64 {
    let fora = matches!(e.caminho, CaminhoFluido::Fora { .. });
    match (e.grade, fora) {
        (TamanhoElemento::Grosso, true) => 12.,
        (TamanhoElemento::Fino, true) => 18.,
        (_, true) => 15.,
        (TamanhoElemento::Grosso, false) => 16.,
        (TamanhoElemento::Fino, false) => 32.,
        (_, false) => 24.,
    }
}

/// Identidade da grade: o corpo, o caminho e o nível.
fn chave_da_grade(corpo: u64, e: &EstudoEscoamento) -> u64 {
    hash_de(|h| {
        corpo.hash(h);
        format!("{:?}{:?}", e.caminho, e.aberturas).hash(h);
        (na_menor(e) as u32).hash(h);
    })
}

/// Identidade do resultado: a grade, o fluido e a velocidade.
fn chave_do_caso(grade: u64, e: &EstudoEscoamento, so_desenho: bool) -> u64 {
    hash_de(|h| {
        grade.hash(h);
        [e.densidade, e.viscosidade, e.velocidade].map(f64::to_bits).hash(h);
        so_desenho.hash(h);
    })
}

fn montar_grade(s: &Superficie, e: &EstudoEscoamento) -> Result<Grade, ErroEsc> {
    match e.caminho {
        CaminhoFluido::Fora { eixo, inverter } => Grade::tunel(s, eixo.min(2) as usize, if inverter { -1. } else { 1. }, na_menor(e)),
        CaminhoFluido::Dentro => Grade::duto(s, na_menor(e), &e.aberturas),
    }
}

fn dominio(e: &EstudoEscoamento, g: &Grade) -> Option<Dominio> {
    match e.caminho {
        CaminhoFluido::Fora { eixo, inverter } => Some(Dominio::Fora { eixo: eixo.min(2) as usize, sentido: if inverter { -1. } else { 1. } }),
        CaminhoFluido::Dentro => g.dominio(&e.aberturas),
    }
}

fn pedido(e: &EstudoEscoamento, g: &Grade, so_desenho: bool) -> Option<Pedido> {
    let fluido = Fluido { densidade: e.densidade, viscosidade: e.viscosidade };
    Some(Pedido { dominio: dominio(e, g)?, fluido, velocidade: e.velocidade, so_desenho, tempo_max: Duration::from_secs(600) })
}

fn texto_do_erro(e: &ErroEsc) -> String {
    match e {
        ErroEsc::MalhaAberta => tr("A superfície do corpo não está fechada: confira a peça em Reparo antes de calcular.").into(),
        ErroEsc::GradeGrande { .. } => tr("Grade grande demais para a memória. Use um nível mais grosso; peça muito comprida e fina pode não caber.").into(),
        ErroEsc::SemBoca => tr("Não achei abertura. Por dentro, a peça precisa de um furo que saia num dos lados retos dela.").into(),
        ErroEsc::SemPassagem => tr("A entrada não chega à saída. Escolha outra abertura.").into(),
        ErroEsc::Vaza => tr("O fluido escapa para fora da peça. A parede é fina demais para esta grade, ou há uma abertura fora dos lados retos.").into(),
        ErroEsc::ReynoldsAlto { .. } => tr("Reynolds acima da faixa conferida. Diminua a velocidade ou ligue Só o desenho.").into(),
        ErroEsc::Incompleto(_) => tr("Faltam dados: confira o fluido, a velocidade e as aberturas.").into(),
        ErroEsc::Instavel => tr("A conta ficou instável. Use uma grade mais fina ou menos velocidade.").into(),
        ErroEsc::Cancelado => tr("Cálculo cancelado.").into(),
    }
}

/// Mantém o corpo, a grade e o resultado em dia com a peça.
fn atualizar(app: &mut App, ctx: &egui::Context, st: &mut Estado) {
    let dono = (app.open.doc.name.clone(), app.open.file.clone());
    if st.dono != dono {
        if let Some(r) = &st.rodando {
            r.ctl.cancelar();
        }
        *st = Estado { aberto: st.aberto, demo: st.demo, calcular_logo: st.calcular_logo, corte: st.corte, mapa: st.mapa, midia: st.midia, saida: st.saida.renovada(), dono, ..Default::default() };
        app.scene_dirty = true;
    }
    let estudo = app.open.doc.escoamento.clone();
    let (gen, escolha) = (app.geracao(), estudo.as_ref().and_then(|e| e.corpo));
    if !app.calculando() && st.corpo.as_ref().is_none_or(|c| c.gen != gen || c.escolha != escolha) {
        let b = app.result.as_ref().and_then(|r| match escolha {
            Some(id) => r.bodies.iter().find(|b| b.collector == id),
            None => r.bodies.first().filter(|_| r.bodies.len() == 1),
        });
        let dados = b.map(|b| (crate::simulacao::hash_do_corpo(b), b));
        // a mesma peça recalculada não refaz a cópia da malha
        let dados = dados.map(|(h, b)| match st.corpo.take().and_then(|c| c.dados) {
            Some(d) if d.0 == h => d,
            _ => (h, Arc::new(superficie(b))),
        });
        st.corpo = Some(Corpo { gen, escolha, dados });
        app.scene_dirty = true;
    }
    if let (Some(e), Some((h, sup))) = (&estudo, st.corpo.as_ref().and_then(|c| c.dados.as_ref())) {
        let k = chave_da_grade(*h, e);
        if st.grade.as_ref().is_none_or(|g| g.0 != k) && st.preparando.is_none() {
            let (tx, rx) = channel();
            let (sup, e, c) = (sup.clone(), e.clone(), ctx.clone());
            std::thread::spawn(move || {
                let _ = tx.send(montar_grade(&sup, &e));
                c.request_repaint();
            });
            st.preparando = Some((k, rx));
        }
        AGORA.set(chave_do_caso(k, e, st.so_desenho));
    } else {
        AGORA.set(0);
    }
    if let Some((k, rx)) = &st.preparando {
        match rx.try_recv() {
            Ok(g) => {
                st.grade = Some((*k, g.map(Arc::new)));
                st.preparando = None;
                app.scene_dirty = true;
                ctx.request_repaint();
            }
            Err(TryRecvError::Disconnected) => {
                st.grade = Some((*k, Err(ErroEsc::Instavel)));
                st.preparando = None;
            }
            Err(TryRecvError::Empty) => {}
        }
    }
    if let Some(r) = st.rodando.as_ref().filter(|r| r.chave != AGORA.get() && !app.calculando()) {
        r.ctl.cancelar();
        st.rodando = None;
        st.erro = Some(tr("A peça ou o estudo mudou durante o cálculo, e ele foi cancelado.").into());
    }
    let fim = st.rodando.as_ref().and_then(|r| match r.rx.try_recv() {
        Ok(x) => Some(x),
        Err(TryRecvError::Disconnected) => Some(Err(ErroEsc::Instavel)),
        Err(TryRecvError::Empty) => None,
    });
    if let Some(x) = fim {
        let r = st.rodando.take().expect("há cálculo");
        match x {
            Ok((res, linhas)) => {
                st.rodada = Some(Rodada { res, linhas, chave: r.chave, fora: r.fora });
                st.ver = true;
                st.erro = None;
            }
            Err(e) => st.erro = Some(texto_do_erro(&e)),
        }
        app.scene_dirty = true;
    }
    if st.rodando.is_some() {
        ctx.request_repaint_after(Duration::from_millis(120));
    }
}

/// A grade que corresponde ao estudo de agora.
fn grade_atual(st: &Estado, e: &EstudoEscoamento) -> Option<Result<Arc<Grade>, ErroEsc>> {
    let k = chave_da_grade(st.hash_corpo()?, e);
    st.grade.as_ref().filter(|g| g.0 == k).map(|g| g.1.clone())
}

fn iniciar(st: &mut Estado, e: &EstudoEscoamento, ctx: &egui::Context) {
    let Some(Ok(g)) = grade_atual(st, e) else { return };
    let Some(p) = pedido(e, &g, st.so_desenho).filter(|_| st.rodando.is_none()) else { return };
    let (chave, fora) = (chave_do_caso(chave_da_grade(st.hash_corpo().unwrap_or(0), e), e, st.so_desenho), g.tunel.is_some());
    let ctl = Controle::default();
    let (tx, rx) = channel();
    let (c2, ctx) = (ctl.clone(), ctx.clone());
    // no GIF, poucas linhas: lê melhor em 360 pontos e o arquivo fica pequeno
    let quantas = if st.midia.is_some() { 26 } else if fora { 130 } else { 60 };
    std::thread::spawn(move || {
        let r = g.resolver(&p, &c2).map(|r| {
            let l = r.linhas(quantas);
            (r, l)
        });
        let _ = tx.send(r);
        ctx.request_repaint();
    });
    st.erro = None;
    st.rodando = Some(Rodando { ctl, rx, chave, fora, inicio: Instant::now() });
}

fn aviso(ui: &mut egui::Ui, t: impl std::fmt::Display) {
    ui.label(RichText::new(format!("⚠ {}", crate::i18n::tr_msg(&t.to_string()))).small().color(crate::theme::st_warn()));
}

fn painel_fluido(ui: &mut egui::Ui, e: &mut EstudoEscoamento) {
    passo(ui, 1, "Fluido", Some(e.densidade > 0. && e.viscosidade > 0.));
    egui::ComboBox::from_id_salt("esc_fluido").selected_text(tr(&e.fluido).to_string()).show_ui(ui, |ui| {
        for (nome, f) in FLUIDOS {
            if ui.selectable_label(e.fluido == nome, tr(nome)).clicked() {
                (e.fluido, e.densidade, e.viscosidade) = (nome.into(), f.densidade, f.viscosidade);
            }
        }
    }).response.on_hover_text(tr("Valores a 20 °C. A viscosidade do óleo e da glicerina muda muito com a temperatura."));
    ui.horizontal(|ui| {
        ui.label(tr("Densidade"));
        let a = ui.add(dv(&mut e.densidade).speed(1.).range(0.01..=20_000.).suffix(" kg/m³").dica(tr("Massa de um metro cúbico. Exemplo: água 998, ar 1,2.")));
        ui.label(tr("Viscosidade"));
        let mut mpas = e.viscosidade * 1e3;
        let b = ui.add(dv(&mut mpas).speed(0.1).range(0.001..=1e6).suffix(" mPa·s").dica(tr("Quanto o fluido resiste a escorrer. Exemplo: água 1, óleo de motor perto de 290, mel perto de 10000.")));
        if b.changed() {
            e.viscosidade = mpas / 1e3;
        }
        if (a.changed() || b.changed()) && FLUIDOS.iter().any(|f| f.0 == e.fluido && (f.1.densidade != e.densidade || f.1.viscosidade != e.viscosidade)) {
            e.fluido = "Outro".into();
        }
    });
}

/// Lista de aberturas com o papel de cada uma.
fn painel_aberturas(ui: &mut egui::Ui, e: &mut EstudoEscoamento, g: &Grade) {
    let Some(Dominio::Dentro { mut entrada, mut saidas }) = g.dominio(&e.aberturas) else {
        if g.aberturas.len() < 2 {
            aviso(ui, tr("Achei só uma abertura: o fluido precisa entrar por uma e sair por outra."));
        } else {
            aviso(ui, tr("As aberturas escolhidas não existem mais nesta peça."));
            if ui.button(tr("Escolher de novo")).on_hover_text(tr("Volta às maiores aberturas da peça.")).clicked() {
                e.aberturas.clear();
            }
        }
        return;
    };
    let mut mudou = false;
    for (i, a) in g.aberturas.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(format!("{} {}", i + 1, ["−X", "+X", "−Y", "+Y", "−Z", "+Z"][a.lado]));
            fraco(ui, format!("Ø {} mm", n3(a.diametro)));
            if ui.selectable_label(i == entrada, tr("Entra")).on_hover_text(tr("O fluido entra por aqui, com a velocidade média escolhida.")).clicked() && i != entrada {
                saidas.retain(|s| *s != i);
                if saidas.is_empty() {
                    saidas.push(entrada);
                }
                entrada = i;
                mudou = true;
            }
            let sai = saidas.contains(&i);
            if ui.selectable_label(sai, tr("Sai")).on_hover_text(tr("O fluido sai por aqui. Pode haver mais de uma saída.")).clicked() && i != entrada {
                if !sai {
                    saidas.push(i);
                    mudou = true;
                } else if saidas.len() > 1 {
                    saidas.retain(|s| *s != i);
                    mudou = true;
                }
            }
            if i != entrada && !saidas.contains(&i) {
                fraco(ui, tr("tampada"));
            }
        });
    }
    if mudou {
        e.aberturas = [entrada].iter().chain(&saidas).map(|i| g.aberturas[*i].centro).collect();
    }
}

fn painel_caminho(ui: &mut egui::Ui, e: &mut EstudoEscoamento, g: Option<&Grade>) {
    passo(ui, 2, "Entrada e saída", Some(g.is_some_and(|g| dominio(e, g).is_some()) && e.velocidade > 0.));
    let fora = matches!(e.caminho, CaminhoFluido::Fora { .. });
    ui.horizontal(|ui| {
        if ui.selectable_label(fora, tr("Em volta da peça")).on_hover_text(tr("A peça fica parada num túnel e o fluido passa por ela. Dá a força de arrasto.")).clicked() && !fora {
            e.caminho = CaminhoFluido::Fora { eixo: 0, inverter: false };
        }
        if ui.selectable_label(!fora, tr("Por dentro da peça")).on_hover_text(tr("A peça é o duto: o fluido entra por uma abertura e sai por outra. Dá a queda de pressão.")).clicked() && fora {
            e.caminho = CaminhoFluido::Dentro;
        }
    });
    if let CaminhoFluido::Fora { eixo, inverter } = &mut e.caminho {
        ui.horizontal(|ui| {
            ui.label(tr("Direção"));
            for (k, t) in ["X", "Y", "Z"].iter().enumerate() {
                ui.selectable_value(eixo, k as u8, *t).on_hover_text(tr("O fluido corre ao longo deste eixo da peça."));
            }
            ui.checkbox(inverter, tr("Inverter")).on_hover_text(tr("Troca o sentido. A seta no 3D mostra para onde vai."));
        });
    } else if let Some(g) = g {
        painel_aberturas(ui, e, g);
    }
    ui.horizontal(|ui| {
        ui.label(tr("Velocidade"));
        // passo proporcional: a faixa útil vai de décimos de milímetro a metros por segundo
        let v = (e.velocidade * 0.02).max(1e-6);
        ui.add(dv(&mut e.velocidade).speed(v).range(1e-7..=1000.).max_decimals(6).suffix(" m/s").dica(tr("Em volta: a do fluido longe da peça. Por dentro: a média na entrada. Exemplo: 1 m/s é o passo de uma pessoa.")));
        if let Some(a) = g.and_then(|g| match g.dominio(&e.aberturas) {
            Some(Dominio::Dentro { entrada, .. }) if g.tunel.is_none() => Some(g.aberturas[entrada].area),
            _ => None,
        }) {
            fraco(ui, format!("= {} L/min", n3(e.velocidade * a * 0.06)));
        }
    });
}

/// Reynolds do pedido e se ele cabe na faixa conferida. Devolve se dá para calcular com números.
fn painel_reynolds(ui: &mut egui::Ui, e: &EstudoEscoamento, g: &Grade, so_desenho: &mut bool) -> bool {
    let Some(p) = pedido(e, g, false) else { return false };
    let (Some(re), Some(l)) = (g.reynolds(&p), g.comprimento(&p.dominio)) else { return false };
    let maximo = if g.tunel.is_some() { RE_MAX_FORA } else { RE_MAX_DENTRO };
    ui.label(format!("{} {} ({} {} mm)", tr("Reynolds"), n3(re), tr("medida"), n3(l))).on_hover_text(tr("Compara a pressa do fluido com a viscosidade. Baixo: as camadas deslizam em ordem. Alto: aparecem redemoinhos e turbulência, que esta conta não enxerga."));
    if re <= maximo {
        return true;
    }
    aviso(ui, format!("{} {}. {} {} m/s.", tr("Não vale para este caso: a conta só foi conferida até Reynolds"), fmt(maximo), tr("Com este fluido e esta peça, use até"), n3(e.velocidade * maximo / re)));
    ui.checkbox(so_desenho, tr("Só o desenho")).on_hover_text(tr("Calcula no maior Reynolds conferido, só para ver por onde o fluido passa. Não mostra força nem pressão, porque não seriam as do seu caso."));
    *so_desenho
}

fn painel_grade(ui: &mut egui::Ui, e: &mut EstudoEscoamento, g: Option<&Result<Arc<Grade>, ErroEsc>>) {
    passo(ui, 3, "Grade", g.map(Result::is_ok));
    ui.horizontal(|ui| {
        for (t, n) in [(TamanhoElemento::Grosso, "Grossa"), (TamanhoElemento::Medio, "Intermediária"), (TamanhoElemento::Fino, "Fina")] {
            ui.selectable_value(&mut e.grade, t, tr(n)).on_hover_text(tr("O espaço do fluido é cortado em cubos iguais. Grossa responde logo; fina demora mais e erra menos. Compare duas para ver se a resposta parou de mudar."));
        }
    });
    match g {
        None => fraco(ui, tr("Montando a grade…")),
        Some(Err(x)) => {
            ui.label(RichText::new(format!("✖ {}", texto_do_erro(x))).small().color(crate::theme::st_err()));
        }
        Some(Ok(g)) => {
            let n = g.vazias();
            // duas cópias de 19 populações, endereços e campo: perto de 260 bytes por célula
            fraco(ui, format!("{} {} mm · {} {} · {} {} MB", tr("cubos de"), n3(g.passo), tr("até"), format_args!("{} {}", n3(n as f64 / 1e3), tr("mil cubos")), tr("até"), n3(n as f64 * 260. / 1e6)));
        }
    }
}

fn pressao(p: f64) -> String {
    if p.abs() >= 1000. { format!("{} kPa ({} bar)", n3(p / 1e3), n3(p / 1e5)) } else { format!("{} Pa", n3(p)) }
}

fn texto_da_ressalva(r: &Ressalva) -> String {
    match r {
        Ressalva::SoDesenho { usado } => format!("{} {}. {}", tr("Só o desenho, feito com Reynolds"), fmt(*usado), tr("No seu caso o fluido é mais agitado; força e pressão não aparecem porque não seriam as dele.")),
        Ressalva::LentoDemais => tr("Reynolds abaixo de 1: as paredes do túnel seguram o fluido e a força sai maior que a real. Os números abaixo não servem como resposta.").into(),
        Ressalva::NaoEstabilizou => tr("O escoamento não parou de mudar no tempo dado. Pode ser que ele oscile de verdade: os números abaixo não servem como resposta.").into(),
        Ressalva::GradeGrossa { celulas } => format!("{} {} {}", tr("Só"), fmt(celulas.floor()), tr("cubos na passagem mais estreita: use uma grade mais fina antes de confiar nos números.")),
        Ressalva::RefluxoNaSaida => tr("Há fluido voltando pela saída. Alongue o duto depois da curva ou do degrau; os números abaixo não servem como resposta.").into(),
    }
}

fn painel_resultado(ui: &mut egui::Ui, st: &mut Estado) {
    let em_dia = st.em_dia();
    passo(ui, 5, "Resultado", st.rodada.as_ref().map(|r| em_dia && r.res.vale()));
    let Some(r) = &st.rodada else {
        fraco(ui, tr("Aparece aqui e no 3D depois de Calcular."));
        return;
    };
    let res = &r.res;
    if !em_dia {
        aviso(ui, tr("Desatualizado: a peça, o fluido ou a velocidade mudaram. Os números abaixo são do caso anterior; calcule de novo."));
    }
    res.ressalvas.iter().for_each(|x| aviso(ui, texto_da_ressalva(x)));
    if !res.ressalvas.iter().any(|x| matches!(x, Ressalva::SoDesenho { .. })) {
        let vale = em_dia && res.vale();
        egui::Grid::new("esc_nums").num_columns(2).spacing([12., 2.]).show(ui, |ui| {
            let mut l = |a: &str, b: String, d: &str| {
                ui.label(tr(a)).on_hover_text(tr(d));
                let b = RichText::new(if vale { b } else { format!("⚠ {b}") });
                ui.label(if vale { b.strong() } else { b.weak() });
                ui.end_row();
            };
            if let Some(cd) = res.arrasto {
                let f = res.forca.iter().map(|x| x * x).sum::<f64>().sqrt();
                let (v, u) = if f >= 0.1 { (f, "N") } else if f >= 1e-4 { (f * 1e3, "mN") } else { (f * 1e6, "µN") };
                l("Força na peça", format!("{} {u}", n3(v)), "Empurrão total do fluido na peça parada.");
                l("Coeficiente de arrasto", n3(cd), "Compara formas: quanto menor, mais fácil o fluido passa. Usa a área de frente da peça.");
                l("Túnel tapado", format!("{} %", n3(res.bloqueio * 100.)), "Quanto da passagem a peça tapa. As paredes do túnel aumentam um pouco a força em relação ao espaço livre.");
            }
            if let Some(dp) = res.queda {
                l("Queda de pressão", pressao(dp), "Pressão média na entrada menos a da saída: é o que a bomba precisa vencer nesta peça.");
                l("Vazão", format!("{} L/min", n3(res.vazao)), "Volume que passa por minuto.");
            }
            l("Maior velocidade", format!("{} m/s", n3(res.veloc_max)), "No ponto mais rápido do fluido.");
            l("Entra menos sai", format!("{} %", n3(res.desvio_massa * 100.)), "Todo o fluido que entra tem de sair. Perto de zero, a conta fechou.");
        });
        if r.fora {
            fraco(ui, tr("A força sai um pouco alta, por causa das paredes do túnel. Na esfera de conferência passou da real em 5 a 9 % com Reynolds de 20 a 100, e em 14 % com Reynolds 1."));
        }
    }
    if em_dia {
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut st.ver, tr("Mostrar no 3D")).on_hover_text(tr("Desenha as linhas de corrente: o caminho de cada gota."));
            ui.checkbox(&mut st.animar, tr("Animar")).on_hover_text(tr("Gotas andam pelas linhas, mais rápidas onde o fluido corre mais."));
            ui.checkbox(&mut st.corte, tr("Plano de corte")).on_hover_text(tr("Pinta uma fatia do fluido."));
        });
        // sem número em caso fora da faixa: a escala vira só devagar e rápido
        let numeros = !res.ressalvas.iter().any(|x| matches!(x, Ressalva::SoDesenho { .. }));
        ui.horizontal(|ui| {
            ui.selectable_value(&mut st.mapa, Mapa::Velocidade, tr("Velocidade")).on_hover_text(tr("Cor pela rapidez do fluido em cada ponto."));
            ui.selectable_value(&mut st.mapa, Mapa::Pressao, tr("Pressão")).on_hover_text(tr("Cor pela pressão em relação à saída."));
        });
        if st.corte {
            ui.add(crate::ui_ext::slider(&mut st.onde, 0.0..=1.).show_value(false).text(tr("Posição do corte")));
        }
        if st.ver {
            let r = st.rodada.as_ref().expect("há resultado");
            let [a, b] = faixa(&r.res, st.mapa);
            let marca = |i: usize| {
                let v = a + (b - a) * i as f64 / 4.;
                match (numeros, i) {
                    (true, 4) => format!("{} {}", n3(v), if st.mapa == Mapa::Velocidade { "m/s" } else { "Pa" }),
                    (true, _) => n3(v),
                    (false, 0) => tr("menor").into(),
                    (false, 4) => tr("maior").into(),
                    _ => String::new(),
                }
            };
            legenda(ui, &paradas(ui.visuals()), std::array::from_fn(marca));
        }
    }
    let r = st.rodada.as_ref().expect("há resultado");
    fraco(ui, format!("{} {} · {} {} · {} s", n3(r.res.celulas as f64 / 1e3), tr("mil cubos"), r.res.passos, tr("passos"), n3(r.res.segundos)));
}

fn faixa(r: &Resultado, m: Mapa) -> [f64; 2] {
    if m == Mapa::Velocidade { [0., r.veloc_max] } else { r.pressao }
}

/// Estado vazio: ensina o caminho inteiro e abre a peça de exemplo.
fn primeiro_passo(ui: &mut egui::Ui, comecar: &mut bool, exemplo: &mut bool) {
    ui.label(tr("Veja por onde o fluido passa e quanto ele empurra a peça."));
    for (n, t) in [(1, "Escolha o fluido."), (2, "Diga se ele passa em volta ou por dentro, e a velocidade."), (3, "Escolha a grade."), (4, "Calcular."), (5, "Leia a força ou a queda de pressão e siga as linhas no 3D.")] {
        ui.horizontal(|ui| {
            ui.label(RichText::new(n.to_string()).strong().color(crate::theme::accent(ui.visuals())));
            ui.label(tr(t));
        });
    }
    ui.horizontal(|ui| {
        *comecar = ui.button(RichText::new(tr("Começar")).strong()).on_hover_text(tr("Cria o estudo com água passando devagar em volta da peça.")).clicked();
        *exemplo = ui.button(tr("Abrir o exemplo")).on_hover_text(tr("Abre um bocal com garganta e óleo passando por dentro, pronto para calcular.")).clicked();
    });
}

/// Aviso fixo do painel: vale para todo resultado.
fn limites(ui: &mut egui::Ui) {
    ui.separator();
    ui.label(RichText::new(tr("Conta didática, para comparar opções. Não substitui a análise e a responsabilidade de um engenheiro.")).small().strong());
    fraco(ui, tr("Vale para fluido lento ou viscoso, que não se comprime, em regime parado no tempo. Não vê turbulência, calor, gás em alta velocidade, superfície livre nem peça em movimento. Ar em velocidade de carro ou de ventilador fica fora da faixa."));
}

/// Painel livre. Chamado a cada quadro; também recolhe os cálculos.
pub fn painel(app: &mut App, ctx: &egui::Context, area: Rect) {
    use crate::paineis::{self, Parte};
    let mut st = ST.with(|s| s.take());
    demo(app, &mut st);
    if !st.aberto || app.sem_peca_em_edicao() {
        // painel fechado não gasta processador
        if let Some(r) = st.rodando.take() {
            r.ctl.cancelar();
        }
        ST.with(|s| s.replace(st));
        return;
    }
    atualizar(app, ctx, &mut st);
    if st.midia.is_some() {
        // gravação de GIF: só a cena, sem painel
        if let (true, Some(e)) = (st.calcular_logo && !app.calculando(), app.open.doc.escoamento.clone()) {
            if let Some(Ok(_)) = grade_atual(&st, &e) {
                iniciar(&mut st, &e, ctx);
                st.calcular_logo = st.rodando.is_none();
            }
        }
        ST.with(|s| s.replace(st));
        ctx.request_repaint();
        return;
    }
    let foto = |s: &Estado| (s.ver, s.mapa, s.corte, s.onde.to_bits(), s.em_dia());
    let foto_antes = foto(&st);
    let antes = app.open.doc.clone();
    let mut estudo = antes.escoamento.clone();
    let posicao = app.settings.painel("escoamento", paineis::Encaixe::Direita);
    let (mut comecar, mut exemplo, mut fechar) = (false, false, false);
    let saida = paineis::mostrar_bancada(ctx, area, "escoamento", tr("Escoamento").to_string(), posicao, |ui, parte| {
        if parte == Parte::Rodape {
            if let Some(r) = &st.rodando {
                ui.horizontal(|ui| {
                    ui.add(egui::ProgressBar::new(r.ctl.fracao()).desired_width(220.).show_percentage());
                    ui.label(format!("{:.0} s", r.inicio.elapsed().as_secs_f32()));
                    if ui.button(tr("Cancelar")).on_hover_text(tr("Para a conta. O resultado anterior continua.")).clicked() {
                        r.ctl.cancelar();
                    }
                });
            } else {
                ui.horizontal(|ui| {
                    if estudo.is_some() {
                        let r = ui.add_enabled_ui(st.cabe, |ui| crate::barra_comando::botao_principal(ui, tr("Calcular").to_string(), 140.)).inner;
                        if r.on_hover_text(tr("Faz o fluido andar até o caminho parar de mudar, por no máximo 10 minutos. Você pode continuar trabalhando.")).clicked() {
                            st.calcular_logo = true;
                        }
                    }
                    if ui.button(tr("Fechar")).clicked() {
                        fechar = true;
                    }
                });
            }
            return;
        }
        let Some(e) = &mut estudo else {
            primeiro_passo(ui, &mut comecar, &mut exemplo);
            limites(ui);
            return;
        };
        if let Some(r) = app.result.as_ref().filter(|r| r.bodies.len() > 1) {
            let nome = |id: fenkra_core::Id| app.open.doc.name_of(id);
            egui::ComboBox::from_label(tr("Corpo")).selected_text(e.corpo.map_or(tr("escolha").to_string(), nome)).show_ui(ui, |ui| {
                for b in &r.bodies {
                    ui.selectable_value(&mut e.corpo, Some(b.collector), nome(b.collector));
                }
            }).response.on_hover_text(tr("A conta analisa um corpo de cada vez."));
        }
        painel_fluido(ui, e);
        let g = grade_atual(&st, e);
        let boa = g.as_ref().and_then(|g| g.as_ref().ok()).cloned();
        painel_caminho(ui, e, boa.as_deref());
        let cabe = boa.as_ref().is_some_and(|g| painel_reynolds(ui, e, g, &mut st.so_desenho));
        let sem_corpo = st.corpo.as_ref().is_some_and(|c| c.dados.is_none());
        painel_grade(ui, e, g.as_ref().or(sem_corpo.then_some(&Err(ErroEsc::Incompleto("corpo")))));
        if sem_corpo {
            aviso(ui, tr("A peça precisa de um corpo sólido; se houver mais de um, escolha qual analisar."));
        }
        st.cabe = cabe;
        passo(ui, 4, "Calcular", Some(cabe));
        if let Some(m) = &st.erro {
            aviso(ui, m);
            crate::ajudar::botao(ui, "Escoamento", m);
        }
        painel_resultado(ui, &mut st);
        if let Some((h, sup)) = st.corpo.as_ref().and_then(|c| c.dados.clone()) {
            let p = boa.as_ref().and_then(|g| pedido(e, g, false));
            let mut s = std::mem::take(&mut st.saida);
            let agora = Agora {
                chave: hash_de(|x| (chave_da_grade(h, e), boa.is_some()).hash(x)),
                sup: &sup,
                grade: boa.as_deref(),
                reynolds: p.as_ref().zip(boa.as_ref()).and_then(|(p, g)| g.reynolds(p)),
                dominio: p.map(|p| p.dominio),
                res: st.rodada.as_ref().filter(|_| st.em_dia()).map(|r| &r.res),
            };
            s.painel(ui, e, &agora);
            st.saida = s;
        }
        limites(ui);
    });
    if let Some(m) = saida.movido {
        app.settings.guardar_painel("escoamento", m);
    }
    if comecar {
        estudo = Some(novo(false));
    }
    if app.open.doc.escoamento != estudo {
        app.open.doc.escoamento = estudo.clone();
        app.push_undo_pub(antes);
        ctx.request_repaint();
    }
    if let Some(e) = &estudo {
        st.saida.gravar(app, e);
    }
    // o pedido de calcular espera a peça e a grade ficarem prontas
    if let (true, Some(e)) = (st.calcular_logo, &estudo) {
        match grade_atual(&st, e) {
            Some(Ok(g)) if !app.calculando() => {
                st.calcular_logo = false;
                let maximo = if g.tunel.is_some() { RE_MAX_FORA } else { RE_MAX_DENTRO };
                match pedido(e, &g, false).and_then(|p| g.reynolds(&p)) {
                    Some(re) if re <= maximo || st.so_desenho => iniciar(&mut st, e, ctx),
                    Some(re) => st.erro = Some(texto_do_erro(&ErroEsc::ReynoldsAlto { re, maximo })),
                    None => st.erro = Some(texto_do_erro(&ErroEsc::Incompleto("entrada"))),
                }
                ctx.request_repaint();
            }
            Some(Err(_)) => st.calcular_logo = false,
            _ if st.corpo.as_ref().is_some_and(|c| c.dados.is_none()) && !app.calculando() => st.calcular_logo = false,
            _ => ctx.request_repaint_after(Duration::from_millis(60)),
        }
    }
    if fechar {
        st.aberto = false;
    }
    // só as gotas se mexem: a cena não é refeita, basta redesenhar por cima
    if st.mostrando() && st.animar && !app.settings.acessibilidade.reduzir_movimento {
        ctx.request_repaint();
    }
    if app.settings.acessibilidade.reduzir_movimento {
        st.animar = false;
    }
    if fechar || foto_antes != foto(&st) {
        app.scene_dirty = true;
    }
    ST.with(|s| s.replace(st));
    if exemplo {
        app.abrir_exemplo_nomeado(EXEMPLO);
        ST.with(|s| s.borrow_mut().demo = 2);
    }
}

/// `FENKRA_DEMO_ESCOAMENTO=<vazio|condicoes|resultado|pressao|corte|fora|limite|dominio>`: abre a bancada com o
/// exemplo, para a captura sem mouse. O botão "Abrir o exemplo" usa a mesma fila.
fn demo(app: &mut App, st: &mut Estado) {
    let quer = || std::env::var("FENKRA_DEMO_ESCOAMENTO").unwrap_or_default();
    if st.demo == 0 {
        st.demo = 255;
        let q = quer();
        if !q.is_empty() {
            st.aberto = true;
            st.demo = if q == "vazio" { 255 } else { 1 };
        }
    }
    if matches!(st.demo, 1 | 2) && !app.calculando() && app.open.doc.name == EXEMPLO && app.result.is_some() {
        let q = if st.demo == 1 { quer() } else { String::new() };
        st.demo = 255;
        st.aberto = true;
        if app.open.doc.escoamento.is_none() {
            let antes = app.open.doc.clone();
            let mut e = novo(!matches!(q.as_str(), "fora" | "limite"));
            if q == "limite" {
                e.velocidade = 1.;
            }
            app.open.doc.escoamento = Some(e);
            app.push_undo_pub(antes);
        }
        st.calcular_logo = matches!(q.as_str(), "resultado" | "pressao" | "corte" | "fora" | "dominio");
        st.saida.abrir = q == "dominio";
        st.corte = q == "corte";
        if q == "pressao" {
            st.mapa = Mapa::Pressao;
        }
    }
}

// ------------------------------------------------------------------ GIFs da dica

/// Casos que a esteira de mídia grava: um por comando do escoamento.
pub const CASOS_MIDIA: [&str; 3] = ["esc_estudo", "esc_calcular", "esc_resultado"];

/// Prepara o caso no bocal de exemplo, com a grade mais leve e o cálculo de verdade, feito uma vez.
/// Devolve se já dá para gravar; é chamado a cada quadro até dar.
pub fn midia_pronta(app: &mut App, caso: &str) -> bool {
    let Some(caso) = CASOS_MIDIA.into_iter().find(|c| *c == caso) else { return false };
    if app.open.doc.escoamento.is_none() {
        app.open.doc.escoamento = Some(EstudoEscoamento { grade: TamanhoElemento::Grosso, ..novo(true) });
        ST.with(|s| {
            let mut s = s.borrow_mut();
            s.aberto = true;
            s.calcular_logo = true;
            s.midia = Some(Midia { caso, t: 0. });
        });
        return false;
    }
    ST.with(|s| s.borrow().em_dia())
}

pub fn midia_quadro(t: f32) {
    ST.with(|s| {
        let mut s = s.borrow_mut();
        let Some(m) = &mut s.midia else { return };
        m.t = t;
        let (caso, [de, _]) = (m.caso, m.linhas());
        s.ver = t >= de;
        s.corte = caso == "esc_resultado" && t >= 0.6;
    });
}

impl Midia {
    /// Quando as linhas começam a aparecer e quando estão inteiras.
    fn linhas(&self) -> [f32; 2] {
        match self.caso {
            "esc_estudo" => [0.6, 0.95],
            "esc_calcular" => [0.65, 0.95],
            _ => [0.05, 0.5],
        }
    }
}

impl Estado {
    /// Quantos pontos de uma linha de `n` a cena mostra. No GIF ela cresce; fora dele, todos.
    fn pontos(&self, n: usize) -> usize {
        let Some(m) = self.midia else { return n };
        let [a, b] = m.linhas();
        ((n as f32 * (m.t - a) / (b - a)) as usize).clamp(1, n)
    }
}

/// Barra do cálculo, no GIF.
fn midia_barra(m: Midia, ui: &egui::Ui, p: &egui::Painter, rect: Rect, cam: &Camera) {
    if m.caso != "esc_calcular" || !(0.1..0.65).contains(&m.t) {
        return;
    }
    let centro = cam.project(rect, Vec3::new(30., 0., -20.)).unwrap_or(rect.center());
    let b = Rect::from_center_size(centro, egui::vec2(190., 14.));
    p.rect_filled(b, 4., ui.visuals().extreme_bg_color);
    p.rect_filled(Rect::from_min_size(b.min, egui::vec2(b.width() * (m.t - 0.1) / 0.55, b.height())), 4., crate::theme::accent(ui.visuals()));
}

fn v3(p: [f64; 3]) -> Vec3 {
    Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32)
}

/// Pinta a cena: linhas de corrente, o plano de corte e, no caso por dentro, a peça transparente.
pub fn decorar(_r: &RecomputeResult, v: &egui::Visuals, s: &mut Scene) {
    ST.with(|st| {
        let st = st.borrow();
        let Some(rod) = st.rodada.as_ref().filter(|_| st.mostrando()) else { return };
        let (res, pal) = (&rod.res, paradas(v));
        let [a, b] = faixa(res, st.mapa);
        let cor = |x: f64, alfa: f32| {
            let c = rampa(&pal, ((x - a) / (b - a).max(1e-30)) as f32);
            [c[0], c[1], c[2], alfa]
        };
        if !rod.fora {
            // o fluido está lá dentro: a peça vira vidro
            for i in std::mem::take(&mut s.indices) {
                let mut m = s.mesh[i as usize];
                m.col[3] = 0.16;
                m.mat = [1., 0., 1., 0.];
                s.ghost.push(m);
            }
            s.mesh.clear();
        }
        for l in &rod.linhas {
            // um trecho a cada dois pontos: meia célula de passo é mais do que a tela precisa
            let n = st.pontos(l.pontos.len());
            for i in (0..n - 1).step_by(2) {
                let j = (i + 2).min(n - 1);
                let x = match st.mapa {
                    Mapa::Velocidade => l.veloc[i] as f64,
                    Mapa::Pressao => res.em(l.pontos[i].map(f64::from)).map_or(a, |c| c[3]),
                };
                push_wide(&mut s.wide, &[l.pontos[i], l.pontos[j]], cor(x, 1.), 2., 0);
            }
        }
        if st.corte {
            fatia(res, st.mapa, st.onde, |x| cor(x, 0.85), &mut s.fill);
        }
    });
}

/// Fatia do fluido ao longo da corrente, um quadradinho por célula.
fn fatia(r: &Resultado, m: Mapa, onde: f32, cor: impl Fn(f64) -> [f32; 4], out: &mut Vec<MeshVertex>) {
    // perpendicular ao lado mais curto da caixa: é onde o corte mostra mais
    let n = (0..3).min_by_key(|k| (r.dims[*k], *k == 2)).unwrap_or(1);
    let (a, b) = ((n + 1) % 3, (n + 2) % 3);
    let k = ((onde * r.dims[n] as f32) as usize).min(r.dims[n] - 1);
    let mut nrm = [0.; 3];
    nrm[n] = 1.;
    for j in 0..r.dims[b] {
        for i in 0..r.dims[a] {
            let mut q = [0; 3];
            (q[n], q[a], q[b]) = (k, i, j);
            let Some(c) = r.campo.get(r.mapa[q[0] + r.dims[0] * (q[1] + r.dims[1] * q[2])] as usize) else { continue };
            let x = if m == Mapa::Velocidade { ((c[0] * c[0] + c[1] * c[1] + c[2] * c[2]) as f64).sqrt() } else { c[3] as f64 };
            let col = cor(x);
            for (da, db) in [(0, 0), (1, 0), (1, 1), (0, 0), (1, 1), (0, 1)] {
                let mut p = [0f32; 3];
                p[n] = (r.origem[n] + (k as f64 + 0.5) * r.passo) as f32;
                p[a] = (r.origem[a] + (i + da) as f64 * r.passo) as f32;
                p[b] = (r.origem[b] + (j + db) as f64 * r.passo) as f32;
                out.push(MeshVertex { pos: p, nrm, col, mat: [1., 0., 1., 0.] });
            }
        }
    }
}

/// Por cima do 3D: as gotas andando pelas linhas ou, sem resultado, por onde o fluido entra e sai.
pub fn overlay(app: &App, ui: &egui::Ui, rect: Rect, cam: &Camera) {
    ST.with(|st| {
        let st = st.borrow();
        if !st.aberto {
            return;
        }
        let p = ui.painter_at(rect);
        if let Some(rod) = st.rodada.as_ref().filter(|_| st.mostrando()) {
            if st.animar {
                gotas(&st, rod, ui, &p, rect, cam);
            }
            return;
        }
        if let Some(m) = st.midia {
            midia_barra(m, ui, &p, rect, cam);
            // no estudo, as aberturas aparecem depois da peça; no resultado, a cena já começa calculada
            if m.caso == "esc_resultado" || (m.caso == "esc_estudo" && m.t < 0.2) {
                return;
            }
        }
        let Some(e) = &app.open.doc.escoamento else { return };
        let Some(Ok(g)) = grade_atual(&st, e) else { return };
        let v = ui.visuals();
        let (entra, sai) = (crate::theme::accent(v), crate::theme::st_ok());
        let ponta = |de: Vec3, dir: Vec3, cor| {
            // comprimento de tela fixo, na direção certa
            let passo = (cam.eye() - de).length() * 0.02;
            if let (Some(a), Some(b)) = (cam.project(rect, de), cam.project(rect, de + dir * passo)) {
                let d = b - a;
                if d.length() > 1. {
                    seta(&p, a, a + d.normalized() * 40., cor);
                }
            }
        };
        match dominio(e, &g) {
            Some(Dominio::Fora { eixo, sentido }) => {
                let Some((lo, hi)) = st.corpo.as_ref().and_then(|c| c.dados.as_ref()).and_then(|d| d.1.caixa()) else { return };
                let (a, b) = ((eixo + 1) % 3, (eixo + 2) % 3);
                let mut dir = Vec3::ZERO;
                dir[eixo] = sentido as f32;
                for (ka, kb) in [(0.1, 0.1), (0.9, 0.1), (0.5, 0.5), (0.1, 0.9), (0.9, 0.9)] {
                    let mut q = [0.; 3];
                    q[a] = lo[a] + ka * (hi[a] - lo[a]);
                    q[b] = lo[b] + kb * (hi[b] - lo[b]);
                    let folga = 0.4 * (hi[a] - lo[a]).max(hi[b] - lo[b]);
                    q[eixo] = if sentido > 0. { lo[eixo] - folga } else { hi[eixo] + folga };
                    ponta(v3(q), dir, entra);
                }
            }
            Some(Dominio::Dentro { entrada, saidas }) => {
                for (i, a) in g.aberturas.iter().enumerate() {
                    let (c, mut fora) = (v3(a.centro), Vec3::ZERO);
                    fora[a.lado / 2] = if a.lado % 2 == 0 { -1. } else { 1. };
                    let (texto, cor) = if i == entrada {
                        ponta(c + fora * a.diametro as f32, -fora, entra);
                        (tr("entra"), entra)
                    } else if saidas.contains(&i) {
                        ponta(c, fora, sai);
                        (tr("sai"), sai)
                    } else {
                        (tr("tampada"), crate::theme::st_warn())
                    };
                    if let Some(at) = cam.project(rect, c) {
                        balao(&p, ui, at, &format!("{} {texto}", i + 1), cor);
                    }
                }
            }
            None => {}
        }
    });
}

/// Onde a gota está no instante `t` da linha.
fn na_linha(l: &Linha, t: f32) -> [f32; 3] {
    let j = l.tempo.partition_point(|x| *x <= t).clamp(1, l.tempo.len() - 1);
    let (a, b) = (l.tempo[j - 1], l.tempo[j]);
    let f = ((t - a) / (b - a).max(1e-30)).clamp(0., 1.);
    std::array::from_fn(|k| l.pontos[j - 1][k] + f * (l.pontos[j][k] - l.pontos[j - 1][k]))
}

fn gotas(st: &Estado, rod: &Rodada, ui: &egui::Ui, p: &egui::Painter, rect: Rect, cam: &Camera) {
    // a linha do meio leva três segundos para ser percorrida, qualquer que seja a velocidade real
    let mut totais: Vec<f32> = rod.linhas.iter().filter_map(|l| l.tempo.last().copied()).collect();
    if totais.is_empty() {
        return;
    }
    totais.sort_by(f32::total_cmp);
    let volta = totais[totais.len() / 2].max(1e-12);
    // no GIF o relógio é o andamento do roteiro: a gravação não corre em tempo real
    let agora = st.midia.map_or_else(|| (ui.input(|i| i.time) / 3.).fract() as f32, |m| m.t * 0.95);
    let (cor, borda, olho) = (ui.visuals().strong_text_color(), ui.visuals().extreme_bg_color, cam.eye());
    for (i, l) in rod.linhas.iter().enumerate() {
        let fim = l.tempo[st.pontos(l.tempo.len()) - 1];
        // cada linha começa num instante diferente; a mais lenta mostra mais de uma gota
        let mut t = (agora + (i as f32 * 0.618_034).fract()).fract() * volta;
        while t < fim {
            let q = na_linha(l, t);
            if !(rod.fora && tapada(&rod.res, q, olho)) {
                if let Some(at) = cam.project(rect, Vec3::from(q)) {
                    p.circle(at, 2.5, cor, egui::Stroke::new(1., borda));
                }
            }
            t += volta;
        }
    }
}

/// A peça fica entre o ponto e o olho.
fn tapada(r: &Resultado, q: [f32; 3], olho: Vec3) -> bool {
    let q = Vec3::from(q);
    let d = (olho - q).normalize_or_zero() * r.passo as f32;
    (2..600).map(|k| q + d * k as f32).map_while(|x| {
        let g: [f64; 3] = std::array::from_fn(|k| (x[k] as f64 - r.origem[k]) / r.passo);
        (0..3).all(|k| g[k] >= 0. && g[k] < r.dims[k] as f64).then(|| r.mapa[g[0] as usize + r.dims[0] * (g[1] as usize + r.dims[1] * g[2] as usize)] == fenkra_escoamento::nucleo::FORA)
    }).any(|x| x)
}

/// Nome da peça de exemplo do escoamento.
pub const EXEMPLO: &str = "Bocal com garganta";

/// Bocal de revolução em X, 60 mm de comprimento: passagem de Ø16 que aperta para Ø10 no meio.
pub fn bocal() -> Document {
    use fenkra_core::*;
    let mut d = Document::new(EXEMPLO);
    let mut data = SketchData::default();
    let mut n = 9_800_000u64;
    let mut al = || {
        n += 1;
        Id(n)
    };
    let p = [[0., 8.], [14., 8.], [26., 5.], [34., 5.], [46., 8.], [60., 8.], [60., 14.], [0., 14.]].map(|p| data.add_point(&mut al, p[0], p[1]));
    for i in 0..p.len() {
        data.add_curve(&mut al, sketch::Curve::Line { a: p[i], b: p[(i + 1) % p.len()] }, false);
    }
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    let ex = d.add_feature(FeatureKind::Revolve(Revolve { end: None, sketch: sk, axis: AxisRef::Origin(OriginAxis::X), angle: "360".into(), symmetric: false, op: BoolOp::Add, thin: None, thin_side: 0, angle2: None, regioes: vec![] }));
    d.hide_consumed(ex);
    d
}

#[cfg(test)]
mod testes {
    use super::*;

    /// O exemplo da bancada, da peça ao número. Volume de revolução, à mão: π·14²·60 menos a passagem
    /// π·(8²·28 + 5²·8 + 2·12·(8² + 8·5 + 5²)/3).
    #[test]
    fn exemplo_acha_as_duas_aberturas_e_calcula() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let r = fenkra_solidos::recompute(&bocal());
        assert_eq!(r.bodies.len(), 1);
        let certo = std::f64::consts::PI * (196. * 60. - (64. * 28. + 25. * 8. + 8. * 129.));
        assert!((r.bodies[0].mass.volume / certo - 1.).abs() < 1e-6, "{}", r.bodies[0].mass.volume);
        let mut e = novo(true);
        e.grade = TamanhoElemento::Grosso;
        let g = montar_grade(&superficie(&r.bodies[0]), &e).unwrap();
        assert_eq!(g.aberturas.len(), 2);
        let res = g.resolver(&pedido(&e, &g, false).unwrap(), &Controle::default()).unwrap();
        assert!(res.vale(), "{:?}", res.ressalvas);
        // a queda fica acima da de Hagen e Poiseuille somada trecho a trecho (128 μ L Q / π D⁴), porque o
        // fluido também acelera, e abaixo dela mais a pressão dinâmica da garganta inteira
        let q = std::f64::consts::PI / 4. * 0.016f64.powi(2);
        let trecho = |l: f64, d: f64| 128. * e.viscosidade * l * q / (std::f64::consts::PI * d.powi(4));
        // cone: média de 1/D⁴ = (1/d³ − 1/D³) / (3 (D − d))
        let cone = 128. * e.viscosidade * 0.024 * q / std::f64::consts::PI * (0.010f64.powi(-3) - 0.016f64.powi(-3)) / (3. * 0.006);
        let atrito = trecho(0.028, 0.016) + trecho(0.008, 0.010) + cone;
        let garganta = 0.5 * e.densidade * (0.016f64 / 0.010).powi(4) * 2.;
        let dp = res.queda.unwrap();
        assert!(dp > 0.95 * atrito && dp < atrito + garganta, "{dp} contra {atrito} e {garganta}");
        assert!(res.linhas(60).len() > 20);
    }

    #[test]
    fn mudar_o_caso_muda_a_chave_e_so_o_caminho_refaz_a_grade() {
        let a = novo(false);
        let mut b = a.clone();
        b.velocidade *= 2.;
        assert_eq!(chave_da_grade(1, &a), chave_da_grade(1, &b));
        assert_ne!(chave_do_caso(7, &a, false), chave_do_caso(7, &b, false));
        b.caminho = CaminhoFluido::Fora { eixo: 1, inverter: false };
        assert_ne!(chave_da_grade(1, &a), chave_da_grade(1, &b));
        assert_ne!(chave_da_grade(1, &a), chave_da_grade(2, &a));
    }
}
