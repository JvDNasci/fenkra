// SPDX-License-Identifier: LGPL-2.1-or-later
//! Bancada Simulação (B159): o painel do estudo, em seis passos numerados, e o resultado no 3D.
//!
//! O painel é livre e encaixável. As condições ficam na peça (`Document::estudos`); o resultado fica só
//! na sessão, amarrado à identidade do modelo (`simulacao::hash_do_modelo`): mudou a peça, o material ou
//! uma carga, ele aparece como desatualizado e o 3D volta à peça. O cálculo roda num fio próprio e se
//! cancela.

use crate::app::{fmt, App};
use crate::i18n::tr;
use crate::render::{Camera, MeshVertex, Scene};
use crate::simulacao::{self as sim, Falta, Montado};
use crate::simulacao_avancada::{Avancada, Dados, Ver};
use crate::simulacao_fisica_ui::{self as fisica, Dados as DadosFisica, Fisica};
use crate::simulacao_relatorio::{self as relatorio, nivel, Nivel, Relatorio, ALVO};
use crate::simulacao_sondas::{Grandeza, Sondas};
use crate::sup_analise::{paradas, rampa};
use crate::ui_ext::dv;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke, Vec2};
use fenkra_core::estudo::{Condicao, DirecaoCarga, Estudo, FaceEstudo, MaterialProprio, TamanhoElemento, TipoCondicao};
use fenkra_simulacao::contato::resolver_contato;
use fenkra_simulacao::medidas::{medir, tamanho_automatico, Medidas};
use fenkra_simulacao::verificar::avisos;
use fenkra_simulacao::{Aviso, Controle, ErroSim, Interno, Resolvedor, Resultado};
use fenkra_solidos::RecomputeResult;
use glam::Vec3;
use std::cell::RefCell;
use std::sync::mpsc::{channel, Receiver};

/// Comandos da bancada, na ordem do trabalho.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AcaoSim {
    Estudo,
    Fixar,
    Forca,
    Pressao,
    Peso,
    Calcular,
    Resultado,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Mapa {
    #[default]
    Tensao,
    Deslocamento,
    Fator,
}

impl Mapa {
    const TODOS: [Mapa; 3] = [Mapa::Tensao, Mapa::Deslocamento, Mapa::Fator];
    fn rotulo(self) -> &'static str {
        match self {
            Mapa::Tensao => "Tensão de von Mises",
            Mapa::Deslocamento => "Deslocamentos",
            Mapa::Fator => "Fator de segurança",
        }
    }
    fn dica(self) -> &'static str {
        match self {
            Mapa::Tensao => "Tensão de von Mises: junta todos os esforços do ponto num número só, para comparar com o escoamento do material.",
            Mapa::Deslocamento => "Quanto cada ponto saiu do lugar, em mm.",
            Mapa::Fator => "Escoamento dividido pela tensão do ponto. Abaixo de 1 o material escoa ali; 2 quer dizer que aguenta o dobro da carga.",
        }
    }
}

impl Mapa {
    fn unidade(self) -> &'static str {
        match self {
            Mapa::Tensao => " MPa",
            Mapa::Deslocamento => " mm",
            Mapa::Fator => "",
        }
    }
    /// O valor do mapa a partir da tensão e do deslocamento do ponto.
    fn valor(self, vm: f64, desloc: f64, escoamento: f64) -> f64 {
        match self {
            Mapa::Tensao => vm,
            Mapa::Deslocamento => desloc,
            Mapa::Fator => escoamento / vm.max(1e-9),
        }
    }
    fn texto(self, v: f64) -> String {
        if self == Mapa::Fator { texto_fator(v) } else { format!("{}{}", n3(v), self.unidade()) }
    }
    /// Valor do vértice `i` do resultado.
    fn no_vertice(self, r: &Resultado, i: usize, escoamento: f64) -> f64 {
        self.valor(f64::from(r.vm[i]), r.desloc[i].iter().map(|v| f64::from(*v).powi(2)).sum::<f64>().sqrt(), escoamento)
    }
}

/// Acima de 100 o número do fator não quer dizer mais nada.
pub(crate) fn texto_fator(v: f64) -> String {
    if v >= 100. { "≥ 100".into() } else { n3(v) }
}

/// Onde o valor cai na legenda, de 0 a 1.
fn posicao([a, b]: [f64; 2], v: f64) -> f32 {
    if (b - a).abs() < 1e-12 { 0. } else { ((v - a) / (b - a)).clamp(0., 1.) as f32 }
}

/// O estudo resolvido na peça de agora, refeito só quando um dos dois muda.
struct Vista {
    gen: u64,
    estudo: Estudo,
    material: String,
    montado: Result<Montado, Falta>,
    /// identidade do corpo e do modelo
    hash_corpo: u64,
    hash: u64,
    simbolos: Vec<Simbolo>,
}

/// Desenho de uma condição num ponto da face.
struct Simbolo {
    cond: usize,
    p: Vec3,
    n: Vec3,
    /// sentido da carga; `None` = fixação
    d: Option<Vec3>,
}

struct Rodando {
    ctl: Controle,
    /// resultado e, com face que só encosta, a parte da área dela que continua encostada
    rx: Receiver<Result<(Resultado, Option<f64>), ErroSim>>,
    hash: u64,
    h: f64,
    escoamento: f64,
    inicio: std::time::Instant,
}

struct Rodada {
    res: Resultado,
    encostada: Option<f64>,
    hash: u64,
    h: f64,
    escoamento: f64,
}

/// Uma linha da conferência de malha.
#[derive(Clone, Copy)]
struct Passada {
    h: f64,
    vm: f64,
    longe: f64,
    desloc: f64,
}

struct Estado {
    aberto: bool,
    /// documento a que o estado se refere
    dono: (String, Option<std::path::PathBuf>),
    vista: Option<Vista>,
    /// condição aberta para editar
    sel: Option<usize>,
    medidas: Option<(u64, Medidas)>,
    medindo: Option<(u64, Receiver<Medidas>)>,
    rodando: Option<Rodando>,
    rodada: Option<Rodada>,
    passadas: Vec<Passada>,
    erro: Option<String>,
    /// resultado à vista no 3D
    ver: bool,
    mapa: Mapa,
    /// deformada: 1 = a escala automática; 0 = parada
    exagero: f32,
    real: bool,
    animar: bool,
    contorno: bool,
    calcular_logo: bool,
    /// contas que o refino automático ainda pode fazer
    auto: u8,
    confere: crate::simulacao_confere::Conferencia,
    fisica: Fisica,
    sondas: Sondas,
    /// flambagem, fadiga, forma mais leve e CalculiX
    avancada: Avancada,
    /// faixa da legenda escolhida à mão, para tensão e deslocamento; `None` = de zero ao maior valor
    faixas: [Option<[f64; 2]>; 2],
    demo: u8,
    midia: Option<Midia>,
}

/// Cena de um GIF da dica: caso e andamento de 0 a 1 (B257).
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
            vista: None,
            sel: None,
            medidas: None,
            medindo: None,
            rodando: None,
            rodada: None,
            passadas: vec![],
            erro: None,
            ver: false,
            mapa: Mapa::Tensao,
            exagero: 1.,
            real: false,
            animar: false,
            contorno: true,
            calcular_logo: false,
            auto: 0,
            confere: Default::default(),
            fisica: Default::default(),
            sondas: Default::default(),
            avancada: Default::default(),
            faixas: [None; 2],
            demo: 0,
            midia: None,
        }
    }
}

impl Estado {
    fn em_dia(&self) -> bool {
        matches!((&self.rodada, &self.vista), (Some(r), Some(v)) if r.hash == v.hash && v.montado.is_ok())
    }
    fn mostrando(&self) -> bool {
        self.aberto && self.ver && self.em_dia()
    }
    /// O 3D mostra uma das análises extras, e não o resultado comum.
    fn extra(&self) -> bool {
        self.aberto && self.midia.is_none() && self.vista.as_ref().is_some_and(|v| self.avancada.a_vista(v.hash, self.em_dia(), &v.estudo))
    }
    /// Fator de segurança pedido: mínimo e máximo.
    fn alvo(&self) -> [f64; 2] {
        self.vista.as_ref().and_then(|v| v.estudo.alvo).unwrap_or(ALVO)
    }
    /// Valores no começo e no fim da legenda. No fator, o começo é o folgado e o fim é o insuficiente.
    fn faixa(&self, m: Mapa, r: &Resultado) -> [f64; 2] {
        match m {
            Mapa::Tensao => self.faixas[0].unwrap_or([0., r.vm_max]),
            Mapa::Deslocamento => self.faixas[1].unwrap_or([0., r.desloc_max]),
            Mapa::Fator => {
                let [min, max] = self.alvo();
                [max, min]
            }
        }
    }
    /// As cinco marcas da legenda. A ponta que corta valores leva ≤ ou ≥.
    fn marcas(&self, m: Mapa, r: &Resultado) -> [String; 5] {
        let [a, b] = self.faixa(m, r);
        let topo = if m == Mapa::Deslocamento { r.desloc_max } else { r.vm_max };
        [0, 1, 2, 3, 4].map(|i| {
            let v = a + (b - a) * i as f64 / 4.;
            let sinal = match (m, i) {
                (Mapa::Fator, 0) => "≥ ",
                (Mapa::Fator, 4) => "≤ ",
                (Mapa::Fator, _) => "",
                (_, 0) if a > 0. => "≤ ",
                (_, 4) if b < topo * (1. - 1e-9) => "≥ ",
                _ => "",
            };
            format!("{sinal}{}{}", n3(v), if i == 4 { m.unidade() } else { "" })
        })
    }
}

thread_local! {
    static ST: RefCell<Estado> = RefCell::new(Estado::default());
}

pub fn aberto() -> bool {
    ST.with(|s| s.borrow().aberto)
}

/// O 3D está mostrando o resultado (estado ligado do botão).
pub fn mostrando() -> bool {
    ST.with(|s| s.borrow().mostrando())
}

fn garantir(app: &mut App) -> bool {
    if app.sem_peca_em_edicao() {
        app.toast(tr("A simulação analisa uma peça: abra uma peça primeiro.").to_string(), true);
        return false;
    }
    true
}

/// O corpo da face clicada, quando o estudo ainda não escolheu um.
fn adotar_corpo(e: &mut Estudo, app: &App) {
    if let Some(r) = &app.result {
        if sim::corpo(e, r).is_none() {
            let clicado = app.picks.iter().find_map(|p| if let crate::picking::Pick::Face { body, .. } = p { r.bodies.get(*body) } else { None });
            e.corpo = clicado.or(r.bodies.first().filter(|_| r.bodies.len() == 1)).map(|b| b.collector);
        }
    }
}

/// Faces selecionadas no 3D que são do corpo do estudo.
pub(crate) fn faces_clicadas(app: &App, e: &Estudo) -> Vec<FaceEstudo> {
    let Some(r) = &app.result else { return vec![] };
    let Some((ib, b)) = sim::corpo(e, r) else { return vec![] };
    app.picks
        .iter()
        .filter_map(|p| match p {
            crate::picking::Pick::Face { body, face, point, .. } if *body == ib => Some(FaceEstudo { ponto: point.map(|v| v as f64), chave: b.face_key(*face) }),
            _ => None,
        })
        .collect()
}

/// Botão da barra.
pub fn acao(app: &mut App, a: AcaoSim) {
    if !garantir(app) {
        return;
    }
    let tipo = match a {
        AcaoSim::Fixar => Some(TipoCondicao::Fixacao),
        AcaoSim::Forca => Some(TipoCondicao::Forca { valor: 100., direcao: DirecaoCarga::Normal }),
        AcaoSim::Pressao => Some(TipoCondicao::Pressao { valor: 1. }),
        AcaoSim::Peso => Some(TipoCondicao::Peso { g: 1., direcao: DirecaoCarga::Z }),
        _ => None,
    };
    let antes = app.open.doc.clone();
    if app.open.doc.estudos.is_empty() {
        app.open.doc.estudos.push(Estudo { nome: format!("{} 1", tr("Estudo")), ..Default::default() });
    }
    let mut e = app.open.doc.estudos[0].clone();
    adotar_corpo(&mut e, app);
    let mut sel = None;
    if let Some(t) = tipo {
        let faces = if matches!(t, TipoCondicao::Peso { .. }) { vec![] } else { faces_clicadas(app, &e) };
        let c = sim::nova(&e, t, faces);
        e.condicoes.push(c);
        sel = Some(e.condicoes.len() - 1);
        app.picks.clear();
    }
    app.open.doc.estudos[0] = e;
    if app.open.doc != antes {
        app.push_undo_pub(antes);
    }
    ST.with(|s| {
        let mut s = s.borrow_mut();
        // o botão Estudo de novo fecha; os outros só abrem
        s.aberto = a != AcaoSim::Estudo || !s.aberto;
        if sel.is_some() {
            s.sel = sel;
            s.ver = false;
            s.avancada.ver = Ver::Nada;
        }
        match a {
            AcaoSim::Calcular => s.calcular_logo = true,
            AcaoSim::Resultado => {
                s.ver = !s.ver;
                s.avancada.ver = Ver::Nada;
                if s.rodada.is_none() {
                    s.ver = false;
                    s.erro = Some(tr("Ainda não há resultado: use Calcular.").into());
                }
            }
            _ => {}
        }
    });
    app.scene_dirty = true;
}

fn v3(p: [f64; 3]) -> Vec3 {
    Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32)
}

fn montar_vista(app: &App) -> Option<Vista> {
    let (e, r) = (app.open.doc.estudos.first()?, app.result.as_ref()?);
    let montado = sim::montar(&app.open.doc, e, r);
    let mut v = Vista { gen: app.geracao(), estudo: e.clone(), material: String::new(), hash_corpo: 0, hash: 0, simbolos: vec![], montado };
    if let Ok(m) = &v.montado {
        let b = &r.bodies[m.corpo];
        v.material = fenkra_core::materiais::material_do_corpo(&app.open.doc, b.collector);
        v.hash_corpo = sim::hash_do_corpo(b);
        v.hash = sim::com_encostos(sim::hash_do_modelo(b, &m.modelo), &m.encostos);
        for (i, c) in e.condicoes.iter().enumerate() {
            let sinal = if c.inverter { -1. } else { 1. };
            let eixo = |d: DirecaoCarga| match d {
                DirecaoCarga::Normal => None,
                DirecaoCarga::X => Some(Vec3::X * sinal),
                DirecaoCarga::Y => Some(Vec3::Y * sinal),
                DirecaoCarga::Z => Some(Vec3::Z * sinal),
            };
            if let TipoCondicao::Peso { direcao, .. } = c.tipo {
                v.simbolos.push(Simbolo { cond: i, p: v3(b.mass.center), n: Vec3::ZERO, d: Some(eixo(direcao).unwrap_or(-Vec3::Z)) });
                continue;
            }
            for f in m.faces[i].iter().flatten() {
                for (p, n) in sim::amostras(b, *f, 7) {
                    let n = v3(n);
                    let d = match c.tipo {
                        TipoCondicao::Fixacao => None,
                        TipoCondicao::Forca { direcao, .. } => Some(eixo(direcao).unwrap_or(-n * sinal)),
                        _ => Some(-n * sinal),
                    };
                    v.simbolos.push(Simbolo { cond: i, p: v3(p), n, d });
                }
            }
        }
    }
    Some(v)
}

/// Mantém o estado em dia com a peça e recolhe o que os fios terminaram.
fn atualizar(app: &mut App, ctx: &egui::Context, st: &mut Estado) {
    let dono = (app.open.doc.name.clone(), app.open.file.clone());
    if st.dono != dono {
        if let Some(r) = &st.rodando {
            r.ctl.cancelar();
        }
        let (aberto, demo, calcular_logo, midia) = (st.aberto, st.demo, st.calcular_logo, st.midia);
        let confere = std::mem::take(&mut st.confere);
        let fisica = st.fisica.renovada();
        *st = Estado { aberto, demo, dono, calcular_logo, midia, confere, fisica, ..Default::default() };
        app.scene_dirty = true;
    }
    let gen = app.geracao();
    let velha = match (&st.vista, app.open.doc.estudos.first()) {
        (None, None) => false,
        (Some(v), Some(e)) => v.gen != gen || v.estudo != *e,
        _ => true,
    };
    // enquanto a peça recalcula, a vista antiga ainda vale: não pisca
    if velha && !app.calculando() {
        let antes = st.vista.as_ref().map(|v| v.hash);
        st.vista = montar_vista(app);
        app.scene_dirty = true;
        if st.vista.as_ref().map(|v| v.hash) != antes {
            if st.rodada.as_ref().map(|r| r.hash) != st.vista.as_ref().map(|v| v.hash) {
                st.passadas.clear();
            }
            if let (Some(r), Some(v)) = (&st.rodando, &st.vista) {
                if r.hash != v.hash {
                    r.ctl.cancelar();
                    st.rodando = None;
                    st.erro = Some(tr("A peça ou o estudo mudou durante o cálculo, e ele foi cancelado.").into());
                }
            }
        }
    }
    // medidas da peça (espessura e vão) em fio próprio
    if let Some(v) = &st.vista {
        let falta = v.montado.is_ok() && st.medidas.as_ref().is_none_or(|m| m.0 != v.hash_corpo) && st.medindo.as_ref().is_none_or(|m| m.0 != v.hash_corpo);
        if let (true, Ok(m)) = (falta, &v.montado) {
            let (tx, rx) = channel();
            let (malha, c) = (m.modelo.malha.clone(), ctx.clone());
            std::thread::spawn(move || {
                let _ = tx.send(medir(&malha));
                c.request_repaint();
            });
            st.medindo = Some((v.hash_corpo, rx));
        }
    }
    if let Some((h, rx)) = &st.medindo {
        if let Ok(m) = rx.try_recv() {
            st.medidas = Some((*h, m));
            st.medindo = None;
        }
    }
    let fim = st.rodando.as_ref().and_then(|r| match r.rx.try_recv() {
        Ok(x) => Some(x),
        Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Err(ErroSim::Incompleto(tr("o cálculo parou sem responder").into()))),
        Err(_) => None,
    });
    if let Some(x) = fim {
        let r = st.rodando.take().expect("há cálculo");
        match x {
            Ok((res, encostada)) => {
                let p = Passada { h: r.h, vm: res.vm_max, longe: res.vm_longe, desloc: res.desloc_max };
                st.passadas.retain(|q| (q.h - p.h).abs() > 1e-9 * p.h);
                st.passadas.push(p);
                st.passadas.sort_by(|a, b| b.h.total_cmp(&a.h));
                st.sondas.refazer(&res);
                st.rodada = Some(Rodada { res, encostada, hash: r.hash, h: r.h, escoamento: r.escoamento });
                st.ver = true;
                st.avancada.ver = Ver::Nada;
                st.sel = None;
                st.erro = None;
            }
            Err(ErroSim::Cancelado) => st.erro = Some(tr("Cálculo cancelado.").into()),
            Err(e) => st.erro = Some(texto_do_erro(&e)),
        }
        app.scene_dirty = true;
    }
    if st.rodando.is_some() {
        ctx.request_repaint_after(std::time::Duration::from_millis(120));
    }
}

pub(crate) fn texto_do_erro(e: &ErroSim) -> String {
    match e {
        ErroSim::MalhaAberta => tr("A superfície do corpo não está fechada: confira a peça em Reparo antes de simular.").into(),
        ErroSim::MalhaGrande { .. } => tr("Elemento pequeno demais para esta peça: a conta passaria do limite de memória. Aumente o elemento.").into(),
        ErroSim::Incompleto(x) => x.clone(),
        ErroSim::ParteSolta => tr("Uma parte da peça não está ligada a nenhuma fixação e sairia voando. Prenda também essa parte.").into(),
        ErroSim::ElementoGrande => tr("O elemento é grande demais para esta peça. Diminua o elemento.").into(),
        ErroSim::NaoConvergiu { .. } => tr("A conta não convergiu. Mude o tamanho do elemento ou confira se a peça está bem presa.").into(),
        ErroSim::Cancelado => tr("Cálculo cancelado.").into(),
    }
}

fn iniciar(st: &mut Estado, ctx: &egui::Context) {
    let (Some(v), Some((hm, med))) = (&st.vista, &st.medidas) else { return };
    let Ok(m) = &v.montado else { return };
    if !m.faltas.is_empty() || *hm != v.hash_corpo || st.rodando.is_some() {
        return;
    }
    let (mut modelo, encostos) = (m.modelo.clone(), m.encostos.clone());
    modelo.tamanho = sim::tamanho(v.estudo.tamanho, med);
    let (h, escoamento, hash) = (modelo.tamanho, modelo.material.escoamento.unwrap_or(0.), v.hash);
    let ctl = Controle::default();
    let (tx, rx) = channel();
    let (c2, ctx) = (ctl.clone(), ctx.clone());
    std::thread::spawn(move || {
        let r = if encostos.is_empty() {
            Interno.resolver(&modelo, &c2).map(|r| (r, None))
        } else {
            resolver_contato(&modelo, &[], &encostos, &c2).map(|c| (c.resultado, Some(c.encostada)))
        };
        let _ = tx.send(r);
        ctx.request_repaint();
    });
    st.erro = None;
    st.rodando = Some(Rodando { ctl, rx, hash, h, escoamento, inicio: std::time::Instant::now() });
}

pub(crate) fn passo(ui: &mut egui::Ui, n: u8, titulo: &str, pronto: Option<bool>) {
    ui.add_space(6.);
    ui.horizontal(|ui| {
        ui.label(RichText::new(n.to_string()).strong().color(crate::theme::accent(ui.visuals())));
        ui.label(RichText::new(tr(titulo)).strong());
        match pronto {
            Some(true) => ui.label(RichText::new("✔").color(crate::theme::st_ok())),
            Some(false) => ui.label(RichText::new("•").strong().color(crate::theme::st_warn())),
            None => ui.label(""),
        };
    });
}

/// Corpo de um passo secundário de painel longo: fechado até a pessoa pedir, com o título do passo à vista.
pub(crate) fn recolhido(ui: &mut egui::Ui, id: &str, corpo: impl FnOnce(&mut egui::Ui)) {
    egui::CollapsingHeader::new(tr("Mostrar opções")).id_salt(id).show(ui, corpo);
}

pub(crate) fn fraco(ui: &mut egui::Ui, t: impl Into<String>) {
    ui.label(RichText::new(t).small().weak());
}

/// Três algarismos bastam: a conta não tem mais precisão do que isso.
pub(crate) fn n3(v: f64) -> String {
    let c = if v == 0. { 0 } else { (2 - v.abs().log10().floor() as i32).clamp(0, 6) };
    fmt(format!("{v:.*}", c as usize).parse().unwrap_or(v))
}

fn painel_material(ui: &mut egui::Ui, e: &mut Estudo, v: Option<&Vista>) {
    let m = v.and_then(|v| v.montado.as_ref().ok()).map(|m| m.modelo.material);
    passo(ui, 1, "Material", m.map(|m| m.e.is_some() && m.escoamento.is_some()));
    let (nome, tabela) = v.map(|v| (v.material.clone(), fenkra_simulacao::mecanica(&v.material))).unwrap_or_default();
    let mut liga = e.material.is_some();
    ui.horizontal(|ui| {
        ui.label(if nome.is_empty() { tr("(sem material)").to_string() } else { tr(&nome).to_string() }).on_hover_text(tr("É o material da peça ou do corpo; troque em Propriedades."));
        if ui.checkbox(&mut liga, tr("Digitar valores")).on_hover_text(tr("Use os números do certificado do fornecedor no lugar dos da tabela. Exemplo: aço com escoamento de 350 MPa.")).changed() {
            let t = tabela.and_then(|t| Some((t.e?, t.nu, t.escoamento.unwrap_or(0.)))).unwrap_or((200_000., 0.3, 0.));
            e.material = liga.then_some(MaterialProprio { e: t.0, nu: t.1, escoamento: t.2 });
        }
    });
    if let Some(p) = &mut e.material {
        ui.add(dv(&mut p.e).speed(500.).range(0.0..=1e6).rotulo(tr("E")).suffix(" MPa").dica(tr("Módulo de elasticidade: quanto o material resiste a esticar. Exemplo: aço 205000, alumínio 69000.")));
        ui.add(dv(&mut p.nu).speed(0.01).range(0.0..=0.49).rotulo("ν").dica(tr("Coeficiente de Poisson: quanto afina quando estica. Exemplo: 0,3 para a maioria dos metais.")));
        ui.add(dv(&mut p.escoamento).speed(1.).range(0.0..=5000.).rotulo(tr("Escoamento")).suffix(" MPa").dica(tr("Tensão em que o material começa a ficar torto de vez. Exemplo: aço 1020 laminado, perto de 210.")));
    } else if let Some(m) = m {
        let x = |v: Option<f64>, u: &str| v.map_or("?".to_string(), |v| format!("{}{u}", n3(v)));
        fraco(ui, format!("E {} · ν {} · {} {}", x(m.e.map(|e| e / 1000.), " GPa"), fmt(m.nu), tr("escoamento"), x(m.escoamento, " MPa")));
        if let Some(t) = tabela.filter(|t| !t.condicao.is_empty()) {
            let antes = if t.escoamento.is_some() { tr("Valor típico para:").to_string() } else { format!("{}:", tr("escoamento")) };
            fraco(ui, format!("{antes} {}. {}", tr(t.condicao), tr("Confira no certificado.")));
        }
    }
}

fn resumo(c: &Condicao) -> String {
    let sinal = |d: DirecaoCarga| match d {
        DirecaoCarga::Normal => tr(if c.inverter { "puxando a face" } else { "contra a face" }).to_string(),
        d => format!("{}{d:?}", if c.inverter { "−" } else { "+" }),
    };
    let faces = |n: usize| if n == 1 { tr("1 face").to_string() } else { format!("{n} {}", tr("faces")) };
    match c.tipo {
        TipoCondicao::Fixacao if c.so_encosta => format!("{}, {}", tr("só encosta"), faces(c.faces.len())),
        TipoCondicao::Fixacao => faces(c.faces.len()),
        TipoCondicao::Forca { valor, direcao } => format!("{} N, {}, {}", fmt(valor), sinal(direcao), faces(c.faces.len())),
        TipoCondicao::Pressao { valor } => format!("{} MPa, {}", fmt(valor), faces(c.faces.len())),
        TipoCondicao::Peso { g, direcao } => format!("{} g, {}", fmt(g), sinal(direcao)),
    }
}

fn direcoes(ui: &mut egui::Ui, d: &mut DirecaoCarga, inverter: &mut bool, normal: bool) {
    ui.horizontal(|ui| {
        if normal {
            ui.selectable_value(d, DirecaoCarga::Normal, tr("Contra a face")).on_hover_text(tr("Empurra a face de fora para dentro."));
        }
        for (x, t) in [(DirecaoCarga::X, "X"), (DirecaoCarga::Y, "Y"), (DirecaoCarga::Z, "Z")] {
            ui.selectable_value(d, x, t).on_hover_text(tr("Na direção deste eixo da peça."));
        }
        ui.checkbox(inverter, tr("Inverter")).on_hover_text(tr("Troca o sentido. A seta no 3D mostra para onde vai."));
    });
}

const VAZIA: [f64; 3] = [f64::MAX; 3];

/// Campos da condição aberta: valor, direção e a caixa de faces, que recebe o clique do 3D.
fn campos_da_condicao(ui: &mut egui::Ui, app: &App, c: &mut Condicao, achadas: &[Option<usize>], clicadas: &[FaceEstudo]) {
    let mut faces = true;
    match &mut c.tipo {
        TipoCondicao::Fixacao => {
            ui.checkbox(&mut c.so_encosta, tr("Só encosta")).on_hover_text(tr("A face se apoia numa base rígida e lisa: a base empurra, mas não puxa nem segura de lado. Outra face da peça precisa estar presa."));
            fraco(ui, tr(if c.so_encosta { "A base só empurra. Onde a peça quer sair, ela solta." } else { "Estas faces não se movem em nenhuma direção, como soldadas numa parede." }));
        }
        TipoCondicao::Forca { valor, direcao } => {
            ui.horizontal(|ui| {
                ui.add(dv(valor).speed(5.).range(0.0..=1e9).rotulo(tr("Força")).suffix(" N").dica(tr("Força total, dividida pela área das faces. Exemplo: 500 N é o peso de uns 50 kg.")));
                fraco(ui, format!("≈ {} kgf", n3(*valor / 9.80665)));
            });
            direcoes(ui, direcao, &mut c.inverter, true);
        }
        TipoCondicao::Pressao { valor } => {
            ui.horizontal(|ui| {
                ui.add(dv(valor).speed(0.1).range(0.0..=1e5).rotulo(tr("Pressão")).suffix(" MPa").dica(tr("Empurra cada ponto da face, sempre de frente para ela. Exemplo: 1 MPa são 10 bar; um pneu de carro tem 0,2 MPa.")));
                fraco(ui, format!("= {} bar", n3(*valor * 10.)));
            });
            ui.checkbox(&mut c.inverter, tr("Puxar em vez de empurrar")).on_hover_text(tr("Vácuo do lado de fora: a face é puxada."));
        }
        TipoCondicao::Peso { g, direcao } => {
            ui.add(dv(g).speed(0.1).range(0.0..=1000.).rotulo(tr("Gravidade")).suffix(" g").dica(tr("1 é a peça parada. Exemplo: 3 para uma peça que leva trancos de 3 vezes o próprio peso.")));
            direcoes(ui, direcao, &mut c.inverter, false);
            faces = false;
        }
    }
    if !faces {
        return;
    }
    let vazia = FaceEstudo { ponto: VAZIA, chave: None };
    let corpo = app.open.doc.estudos.first().zip(app.result.as_ref()).and_then(|(e, r)| sim::corpo(e, r)).map(|x| x.1);
    let antes = c.faces.clone();
    let mut itens = c.faces.clone();
    if itens.is_empty() {
        itens.push(vazia);
    }
    let perdida = |f: &FaceEstudo| antes.iter().position(|x| x == f).is_some_and(|i| achadas.get(i) == Some(&None));
    let doc = &app.open.doc;
    crate::geo_ui::bag(
        ui,
        "sim_faces",
        "Faces",
        &mut itens,
        clicadas,
        1,
        |f| {
            if f.ponto == VAZIA {
                return tr("clique uma face no 3D").to_string();
            }
            let nome = match &f.chave {
                Some(k) => crate::ref_nome::face(doc, k),
                None => format!("{} ({})", tr("Face"), f.ponto.map(fmt).join("; ")),
            };
            if perdida(f) { format!("⚠ {nome} ({})", tr("perdida")) } else { nome }
        },
        |ui, _, _| fraco(ui, tr("Clique outra face no 3D para somar; clique de novo numa escolhida para tirar.")),
        || vazia,
        Some(vazia),
        |a, b| a == b || corpo.is_some_and(|k| sim::achar_face(k, a).is_some_and(|i| sim::achar_face(k, b) == Some(i))),
    );
    itens.retain(|f| f.ponto != VAZIA);
    c.faces = itens;
}

/// Lista das condições de um passo (fixações ou cargas).
fn lista(ui: &mut egui::Ui, app: &App, e: &mut Estudo, st: &mut Estado, fixacoes: bool, clicadas: &[FaceEstudo], pedido: &mut Option<AcaoSim>) {
    let mut tirar = None;
    let achadas: Vec<Vec<Option<usize>>> = st.vista.as_ref().and_then(|v| v.montado.as_ref().ok()).map(|m| m.faces.clone()).unwrap_or_default();
    for i in 0..e.condicoes.len() {
        if (e.condicoes[i].tipo == TipoCondicao::Fixacao) != fixacoes {
            continue;
        }
        let aberta = st.sel == Some(i);
        let ach = achadas.get(i).cloned().unwrap_or_default();
        ui.push_id(("sim_cond", i), |ui| {
            ui.horizontal(|ui| {
                let ruim = ach.iter().any(Option::is_none) && !ach.is_empty();
                let nome = RichText::new(&e.condicoes[i].nome).color(if ruim { crate::theme::st_err() } else { ui.visuals().text_color() });
                if ui.selectable_label(aberta, nome).on_hover_text(tr("Abre os campos. Com eles abertos, o clique numa face do 3D entra aqui.")).clicked() {
                    st.sel = (!aberta).then_some(i);
                    st.ver = false;
                }
                fraco(ui, resumo(&e.condicoes[i]));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("✕").on_hover_text(tr("Tirar do estudo")).clicked() {
                        tirar = Some(i);
                    }
                });
            });
            if aberta {
                ui.indent("campos", |ui| campos_da_condicao(ui, app, &mut e.condicoes[i], &ach, clicadas));
            }
        });
    }
    if let Some(i) = tirar {
        e.condicoes.remove(i);
        st.sel = None;
    }
    ui.horizontal(|ui| {
        let botoes: &[(AcaoSim, &str, &str)] = if fixacoes {
            &[(AcaoSim::Fixar, "+ Fixar", "Acrescenta faces que não se movem.")]
        } else {
            &[(AcaoSim::Forca, "+ Força", "Acrescenta uma força em newtons."), (AcaoSim::Pressao, "+ Pressão", "Acrescenta uma pressão contra as faces."), (AcaoSim::Peso, "+ Peso", "Acrescenta o peso da própria peça.")]
        };
        for (a, t, d) in botoes {
            if ui.button(tr(t)).on_hover_text(tr(d)).clicked() {
                *pedido = Some(*a);
            }
        }
    });
}

fn painel_elemento(ui: &mut egui::Ui, e: &mut Estudo, med: Option<&Medidas>) {
    passo(ui, 4, "Elemento", med.map(|_| true));
    recolhido(ui, "sim_elemento", |ui| corpo_elemento(ui, e, med));
}

fn corpo_elemento(ui: &mut egui::Ui, e: &mut Estudo, med: Option<&Medidas>) {
    let atual = med.map(|m| sim::tamanho(e.tamanho, m));
    ui.horizontal(|ui| {
        for (t, n) in [(TamanhoElemento::Grosso, "Grosso"), (TamanhoElemento::Medio, "Intermediário"), (TamanhoElemento::Fino, "Fino")] {
            ui.selectable_value(&mut e.tamanho, t, tr(n)).on_hover_text(tr("A peça é cortada em blocos pequenos, os elementos. Grosso responde rápido; fino demora mais e erra menos."));
        }
        let mm = matches!(e.tamanho, TamanhoElemento::Valor(_));
        if ui.selectable_label(mm, tr("Em mm")).on_hover_text(tr("Digite o lado do elemento.")).clicked() && !mm {
            e.tamanho = TamanhoElemento::Valor(atual.unwrap_or(5.));
        }
        if let TamanhoElemento::Valor(h) = &mut e.tamanho {
            ui.add(dv(h).speed(0.1).range(0.05..=1000.).suffix(" mm").dica(tr("Lado máximo do elemento. Exemplo: numa parede de 6 mm, use 3 mm para ter dois elementos na espessura.")));
        }
    });
    let (Some(m), Some(h)) = (med, atual) else {
        fraco(ui, tr("Medindo a espessura da peça…"));
        return;
    };
    fraco(ui, format!("{} {} mm · {} {} mm: {} {}", tr("Elemento de até"), fmt(h), tr("parede mais fina"), n3(m.espessura), fmt((m.espessura / h * 10.).round() / 10.), tr("elemento(s) na espessura")));
    for a in avisos(m, h) {
        ui.label(RichText::new(format!("⚠ {}", texto_do_aviso(&a))).small().color(crate::theme::st_warn()));
    }
}

fn texto_do_aviso(a: &Aviso) -> String {
    match *a {
        Aviso::Grosseira { espessura, .. } => format!("{} {} mm.", tr("Malha grosseira para a espessura: a tensão pode estar longe da real. Para dois elementos na parede, use"), n3(espessura / 2.)),
        Aviso::VaoEstreito { vao, .. } => format!("{} {} mm.", tr("Há um vão mais estreito que o elemento, e a conta pode colar os dois lados. Use menos de"), n3(vao)),
        Aviso::RaioPequeno { raio, .. } => format!("{} {} mm. {} {} mm.", tr("O elemento é maior que o menor raio de furo ou canto por dentro, de"), n3(raio), tr("O pico de tensão ali sai menor que o real. Use até"), n3(a.sugerido().unwrap_or(raio))),
        Aviso::CantoVivo => tr("Há canto vivo por dentro da peça. A tensão ali cresce sem parar com elementos menores e nunca chega a um valor certo: arredonde o canto.").to_string(),
    }
}

/// Barra de cores com cinco marcas.
pub(crate) fn legenda(ui: &mut egui::Ui, p: &[[f32; 3]; 4], marcas: [String; 5]) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.), egui::Sense::hover());
    let n = 64;
    for i in 0..n {
        let c = crate::theme::cor_da_escala(rampa(p, i as f32 / (n - 1) as f32));
        let x = |k: usize| r.left() + r.width() * k as f32 / n as f32;
        ui.painter().rect_filled(Rect::from_min_max(egui::pos2(x(i), r.top()), egui::pos2(x(i + 1) + 0.5, r.top() + 12.)), 0., c);
    }
    for (i, m) in marcas.iter().enumerate() {
        let al = [egui::Align2::LEFT_TOP, egui::Align2::CENTER_TOP, egui::Align2::CENTER_TOP, egui::Align2::CENTER_TOP, egui::Align2::RIGHT_TOP][i];
        ui.painter().text(egui::pos2(r.left() + r.width() * i as f32 / 4., r.top() + 14.), al, m, egui::TextStyle::Small.resolve(ui.style()), ui.visuals().text_color());
    }
}

/// O pico pode ser maior que o mostrado: furo ou canto que a malha não enxerga.
fn incerto(st: &Estado, h: f64) -> bool {
    st.em_dia() && st.medidas.as_ref().is_some_and(|m| avisos(&m.1, h).iter().any(Aviso::pico_incerto))
}

fn painel_resultado(ui: &mut egui::Ui, st: &mut Estado, e: &mut Estudo, refinar: &mut Option<f64>, gravar: &mut bool) {
    passo(ui, 6, "Resultado", st.rodada.as_ref().map(|_| st.em_dia()));
    let em_dia = st.em_dia();
    let Some(r) = &st.rodada else {
        fraco(ui, tr("Aparece aqui e no 3D depois de Calcular."));
        return;
    };
    let res = &r.res;
    if !em_dia {
        ui.label(RichText::new(format!("⚠ {}", tr("Desatualizado: a peça, o material ou as cargas mudaram. Os números abaixo são do modelo anterior; calcule de novo."))).color(crate::theme::st_warn()));
    }
    let fs = res.fator(r.escoamento);
    // furo ou canto que a malha não enxerga: o fator não pode aparecer como certo
    let incerto = incerto(st, r.h);
    let mut alvo = e.alvo.unwrap_or(ALVO);
    let n = nivel(fs, alvo);
    let (cor, frase) = if incerto && n != Nivel::Escoa {
        (crate::theme::st_warn(), "Não dá para confiar neste fator.")
    } else {
        let cor = match n {
            Nivel::Escoa => crate::theme::st_err(),
            Nivel::Insuficiente => crate::theme::st_warn(),
            Nivel::Atende | Nivel::Folgada => crate::theme::st_ok(),
        };
        (cor, n.frase())
    };
    let forte = |t: String| RichText::new(t).strong().color(if em_dia { cor } else { ui.visuals().weak_text_color() });
    ui.label(forte(format!("{} {}", tr("Fator de segurança"), texto_fator(fs)))).on_hover_text(tr(Mapa::Fator.dica()));
    if em_dia {
        fraco(ui, format!("{} {}", tr(frase), tr("O mínimo aceito vem da norma do seu produto.")));
        if incerto {
            ui.label(RichText::new(format!("⚠ {}", tr("O pico de tensão no furo ou no canto pode ser maior que o mostrado, e o fator real, menor. Veja o aviso no passo 4."))).small().color(crate::theme::st_warn()));
        }
    }
    ui.horizontal(|ui| {
        let a = ui.add(dv(&mut alvo[0]).speed(0.05).range(1.0..=20.).rotulo(tr("Fator mínimo")).dica(tr("Menor fator que você aceita. Vem da norma do produto; 1,5 é só uma sugestão. Exemplo: 2 para carga bem conhecida.")));
        let b = ui.add(dv(&mut alvo[1]).speed(0.05).range(1.0..=100.).rotulo(tr("máximo")).dica(tr("Acima deste fator a peça tem material sobrando. Exemplo: 3.")));
        if a.changed() || b.changed() {
            alvo[1] = alvo[1].max(alvo[0] + 0.1);
            e.alvo = Some(alvo);
        }
    });
    egui::Grid::new("sim_nums").num_columns(2).spacing([12., 2.]).show(ui, |ui| {
        let mut l = |a: &str, b: String, d: &str| {
            ui.label(tr(a)).on_hover_text(tr(d));
            ui.label(b);
            ui.end_row();
        };
        l("Maior tensão", format!("{} MPa ({} {})", n3(res.vm_max), tr("escoamento"), n3(r.escoamento)), Mapa::Tensao.dica());
        l("Maior deslocamento", format!("{} mm", n3(res.desloc_max)), Mapa::Deslocamento.dica());
        let v = |x: [f64; 3]| x.map(|k| fmt((k * 10.).round() / 10.)).join("; ");
        l("Soma das cargas", format!("{} N", v(res.carga_total)), "Força total em X, Y e Z.");
        l("Soma das reações", format!("{} N", v(res.reacao_total)), "O que os apoios devolvem. Tem de ser igual às cargas, com o sinal trocado.");
        let ok = res.desequilibrio < 0.01;
        l("Diferença", format!("{} % {}", fmt((res.desequilibrio * 1e5).round() / 1e3), if ok { "✔" } else { "⚠" }), "Diferença entre cargas e reações, em força e em momento. Perto de zero, a conta fechou.");
    });
    if let Some(f) = r.encostada {
        fraco(ui, format!("{} {} %", tr("Área que continua encostada na base:"), n3(f * 100.)));
    }
    if res.pico_na_fixacao {
        let mut t = tr("A maior tensão está na borda da face presa. Ali a conta exagera, e cresce sem parar com elementos menores.").to_string();
        if res.vm_longe > 0. {
            t += &format!(" {} {} MPa.", tr("Longe da fixação, a maior é"), n3(res.vm_longe));
        }
        ui.label(RichText::new(format!("⚠ {t}")).small().color(crate::theme::st_warn()));
    }
    if res.erro_volume > 0.01 {
        ui.label(RichText::new(format!("⚠ {} {} %.", tr("Os elementos não cobrem a peça inteira: o volume difere em"), n3(res.erro_volume * 100.))).small().color(crate::theme::st_warn()));
    }
    if em_dia {
        ui.horizontal(|ui| {
            ui.checkbox(&mut st.ver, tr("Mostrar no 3D")).on_hover_text(tr("Pinta a peça com o resultado. Desligado, volta a peça com as cargas."));
        });
        ui.horizontal_wrapped(|ui| {
            for m in Mapa::TODOS {
                if ui.selectable_label(st.ver && st.mapa == m, tr(m.rotulo())).on_hover_text(tr(m.dica())).clicked() {
                    st.mapa = m;
                    st.ver = true;
                }
            }
        });
    }
    let r = st.rodada.as_ref().expect("há resultado");
    if em_dia && st.ver {
        let p = paradas(ui.visuals());
        legenda(ui, &p, st.marcas(st.mapa, &r.res));
        if st.mapa == Mapa::Fator {
            fraco(ui, tr("As pontas da escala são o fator máximo e o mínimo pedidos."));
        } else {
            let (k, topo) = if st.mapa == Mapa::Tensao { (0, r.res.vm_max) } else { (1, r.res.desloc_max) };
            let faixa = &mut st.faixas[k];
            ui.horizontal(|ui| {
                let mut liga = faixa.is_some();
                if ui.checkbox(&mut liga, tr("Faixa da legenda")).on_hover_text(tr("Escolha onde as cores começam e acabam. Serve para comparar duas peças na mesma escala.")).changed() {
                    *faixa = liga.then_some([0., topo]);
                }
                if let Some([a, b]) = faixa {
                    let passo = (topo / 200.).max(1e-6);
                    let u = st.mapa.unidade();
                    let x = ui.add(dv(a).speed(passo).range(0.0..=1e9).rotulo(tr("De")).suffix(u).dica(tr("Daqui para baixo, a primeira cor.")));
                    let y = ui.add(dv(b).speed(passo).range(0.0..=1e9).rotulo(tr("Até")).suffix(u).dica(tr("Daqui para cima, a última cor. Exemplo: o escoamento do material.")));
                    if x.changed() || y.changed() {
                        *b = b.max(*a + passo);
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            ui.checkbox(&mut st.real, tr("Tamanho real")).on_hover_text(tr("Mostra a deformação sem aumentar. Quase sempre é pequena demais para ver."));
            ui.checkbox(&mut st.animar, tr("Animar")).on_hover_text(tr("Vai e volta da peça parada à peça carregada."));
            ui.checkbox(&mut st.contorno, tr("Contorno original")).on_hover_text(tr("Deixa as arestas da peça sem carga, para comparar."));
        });
        if !st.real {
            let t = format!("{} ×{}", tr("Deformação aumentada"), n3(escala_auto(&r.res) * st.exagero as f64));
            ui.add(crate::ui_ext::slider(&mut st.exagero, 0.0..=3.).show_value(false).text(t));
        }
        let (m, esc) = (st.mapa, r.escoamento);
        st.sondas.painel(ui, &r.res, esc, &Grandeza { valor: &|l| m.valor(l.vm, l.deslocamento(), esc).min(if m == Mapa::Fator { 100. } else { f64::MAX }), texto: &|v| m.texto(v), titulo: tr(m.rotulo()) });
    }
    let r = st.rodada.as_ref().expect("há resultado");
    ui.add_space(4.);
    ui.label(RichText::new(tr("O resultado mudou com a malha?")).strong()).on_hover_text(tr("A conta só merece confiança quando diminuir o elemento quase não muda a resposta."));
    egui::Grid::new("sim_passadas").num_columns(4).spacing([10., 2.]).striped(true).show(ui, |ui| {
        for t in ["Elemento", "Maior tensão", "Longe do apoio", "Maior deslocamento"] {
            fraco(ui, tr(t));
        }
        ui.end_row();
        for (i, p) in st.passadas.iter().enumerate() {
            let var = |a: f64, b: f64| if i == 0 || b == 0. { String::new() } else { format!(" ({:+.0} %)", (a / b - 1.) * 100.) };
            let q = st.passadas[i.saturating_sub(1)];
            ui.label(format!("{} mm", fmt(p.h)));
            ui.label(format!("{}{}", n3(p.vm), var(p.vm, q.vm)));
            ui.label(format!("{}{}", n3(p.longe), var(p.longe, q.longe)));
            ui.label(format!("{}{}", n3(p.desloc), var(p.desloc, q.desloc)));
            ui.end_row();
        }
    });
    fraco(ui, tr(conselho(&st.passadas)));
    ui.horizontal_wrapped(|ui| {
        let livre = em_dia && st.rodando.is_none() && st.auto == 0;
        if ui.add_enabled(livre, egui::Button::new(tr("Refinar e comparar"))).on_hover_text(tr("Calcula de novo com o elemento 30 % menor e põe a nova linha na tabela.")).clicked() {
            *refinar = Some(mais_fino(&st.passadas, r.h));
            crate::curso::anotar(crate::curso::REFINAR_MALHA);
        }
        if ui.add_enabled(livre && !estavel(&st.passadas), egui::Button::new(tr("Refinar até estabilizar"))).on_hover_text(tr("Repete o refino sozinho, até quatro vezes, e para quando a resposta mudar menos de 5 %. Cada conta demora mais que a anterior.")).clicked() {
            *refinar = Some(mais_fino(&st.passadas, r.h));
            st.auto = 3;
        }
    });
    if ui.add_enabled(em_dia && st.rodando.is_none(), egui::Button::new(tr("Gravar relatório"))).on_hover_text(tr("Grava uma página com as figuras, o material, as cargas, a malha, os pontos de leitura e os avisos. Abre no navegador e imprime.")).clicked() {
        *gravar = true;
    }
    fraco(ui, format!("{} {} · {} {} · {} mm · {} s", r.res.elementos, tr("elementos"), r.res.nos, tr("nós"), n3(r.res.lado_max), n3(r.res.segundos)));
}

/// Contas seguidas em que nem o deslocamento nem a tensão (ou a longe do apoio) mudam mais de 5 %.
fn estavel(p: &[Passada]) -> bool {
    let [.., a, b] = p else { return false };
    let muda = |x: f64, y: f64| (y / x.max(1e-12) - 1.).abs() >= 0.05;
    !muda(a.desloc, b.desloc) && (!muda(a.vm, b.vm) || a.longe > 0. && !muda(a.longe, b.longe))
}

/// Elemento 30 % menor que o mais fino já calculado.
fn mais_fino(p: &[Passada], h: f64) -> f64 {
    (p.last().map_or(h, |p| p.h) * 70.).round() / 100.
}

/// O que a tabela de passadas diz.
fn conselho(p: &[Passada]) -> &'static str {
    let [.., a, b] = p else { return "Com uma conta só não dá para saber. Use Refinar e comparar." };
    let muda = |x: f64, y: f64| (y / x.max(1e-12) - 1.).abs();
    if muda(a.desloc, b.desloc) < 0.05 && muda(a.vm, b.vm) < 0.05 {
        "Mudou menos de 5 %: o resultado estabilizou."
    } else if muda(a.desloc, b.desloc) < 0.05 && a.longe > 0. && muda(a.longe, b.longe) < 0.05 {
        "O deslocamento e a tensão longe do apoio estabilizaram; só o pico junto da fixação ainda muda."
    } else if b.vm > a.vm * 1.05 && muda(a.desloc, b.desloc) < 0.05 {
        "O deslocamento estabilizou, mas a tensão continua subindo. Refine mais; se não parar de subir, há um canto vivo por dentro: arredonde o canto."
    } else {
        "Ainda muda mais de 5 %: refine de novo."
    }
}

/// Escala em que o maior deslocamento vira 8 % do tamanho da peça.
pub(crate) fn escala_auto(r: &Resultado) -> f64 {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in &r.pos {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let d = (0..3).map(|k| ((hi[k] - lo[k]) as f64).powi(2)).sum::<f64>().sqrt();
    0.08 * d / r.desloc_max.max(1e-12)
}

/// Estado vazio: ensina o caminho inteiro e abre a peça de exemplo.
fn primeiro_passo(ui: &mut egui::Ui, pedido: &mut Option<AcaoSim>, exemplo: &mut bool) {
    ui.label(tr("Veja se a peça aguenta a carga antes de fabricar."));
    for (n, t) in [(1, "Confira o material da peça."), (2, "Fixar: clique nas faces presas."), (3, "Força, pressão ou peso: diga o que empurra."), (4, "Calcular."), (5, "Leia o fator de segurança e refine até parar de mudar.")] {
        ui.horizontal(|ui| {
            ui.label(RichText::new(n.to_string()).strong().color(crate::theme::accent(ui.visuals())));
            ui.label(tr(t));
        });
    }
    ui.horizontal(|ui| {
        if ui.button(RichText::new(tr("Começar por Fixar")).strong()).on_hover_text(tr("Acrescenta faces que não se movem.")).clicked() {
            *pedido = Some(AcaoSim::Fixar);
        }
        if ui.button(tr("Abrir o exemplo")).on_hover_text(tr("Abre um suporte de aço com 500 N na ponta, já preso, pronto para calcular.")).clicked() {
            *exemplo = true;
        }
    });
}

/// Aviso fixo do painel: vale para todo resultado.
fn responsabilidade(ui: &mut egui::Ui) {
    ui.separator();
    ui.label(RichText::new(tr("Estimativa para orientar o projeto. Não substitui a análise e a responsabilidade de um engenheiro.")).small().strong());
    fraco(ui, tr("Vale para uma peça só, com deformação pequena e carga parada. O fator de segurança não conta vibração, calor, flambagem nem fadiga: confira cada um na seção dele. Não há impacto, contato entre peças nem solda."));
}

/// O que vibração e calor usam do estudo; `None` sem peça montada.
fn dados_da_fisica<'a>(st: &'a Estado, e: &Estudo) -> Option<DadosFisica<'a>> {
    let v = st.vista.as_ref()?;
    let m = v.montado.as_ref().ok()?;
    let fixacao_perdida = v.estudo.condicoes.iter().zip(&m.faces).any(|(c, f)| c.tipo == TipoCondicao::Fixacao && (f.is_empty() || f.iter().any(Option::is_none)));
    let tamanho = st.medidas.as_ref().filter(|x| x.0 == v.hash_corpo).map(|x| sim::tamanho(e.tamanho, &x.1));
    Some(DadosFisica { modelo: &m.modelo, hash_corpo: v.hash_corpo, tamanho, fixacao_perdida, encosta: !m.encostos.is_empty(), material: &v.material })
}

/// Com a leitura ligada, cada clique na peça vira um ponto e sai da seleção.
fn ler_cliques(app: &mut App, st: &mut Estado, ja_ligada: bool) {
    if !st.mostrando() {
        st.sondas.ligada = false;
    }
    if !st.sondas.ligada || app.session.is_some() || app.picks.is_empty() {
        return;
    }
    // o que já estava selecionado ao ligar não é ponto pedido
    if ja_ligada {
        if let (Some(rod), Some(v)) = (&st.rodada, &st.vista) {
            for f in faces_clicadas(app, &v.estudo) {
                st.sondas.acrescentar(&rod.res, f.ponto);
            }
        }
    }
    app.picks.clear();
    app.scene_dirty = true;
}

/// Junta o que o relatório mostra; `None` se o resultado não é da peça de agora.
fn montar_relatorio(app: &App, st: &Estado) -> Option<Result<Relatorio, String>> {
    let (true, Some(rod), Some(v)) = (st.em_dia(), &st.rodada, &st.vista) else { return None };
    let m = v.montado.as_ref().ok()?;
    let (r, mat) = (&rod.res, m.modelo.material);
    let par = |a: &str, b: String| [tr(a).to_string(), b];
    let v3 = |x: [f64; 3]| x.map(|k| fmt((k * 100.).round() / 100.)).join("; ");
    let fs = r.fator(rod.escoamento);
    let alvo = st.alvo();
    let duvida = incerto(st, rod.h);
    let mut avisos_txt: Vec<String> = st.medidas.iter().flat_map(|m| avisos(&m.1, rod.h)).map(|a| texto_do_aviso(&a)).collect();
    if duvida {
        avisos_txt.insert(0, tr("O pico de tensão no furo ou no canto pode ser maior que o mostrado, e o fator real, menor.").into());
    }
    if r.pico_na_fixacao {
        avisos_txt.push(tr("A maior tensão está na borda da face presa. Ali a conta exagera, e cresce sem parar com elementos menores.").into());
    }
    if r.erro_volume > 0.01 {
        avisos_txt.push(format!("{} {} %.", tr("Os elementos não cobrem a peça inteira: o volume difere em"), n3(r.erro_volume * 100.)));
    }
    let pal = paradas(&egui::Visuals::light());
    let mut figuras = vec![];
    for mapa in Mapa::TODOS {
        let faixa = st.faixa(mapa, r);
        let png = match relatorio::figura(r, &|i| posicao(faixa, mapa.no_vertice(r, i, rod.escoamento)), &pal, 1000, 640) {
            Ok(p) => p,
            Err(e) => return Some(Err(e)),
        };
        figuras.push(relatorio::Figura { titulo: tr(mapa.rotulo()).into(), png, marcas: st.marcas(mapa, r) });
    }
    let s = &st.sondas;
    let reta = (!s.reta.is_empty()).then(|| {
        let valores = s.reta.iter().map(|(d, l)| (*d, l.map(|l| l.vm))).collect();
        (format!("{} {} → {}: {}", tr("Do ponto"), s.pontos.len() - 1, s.pontos.len(), tr("Tensão (MPa)")), valores)
    });
    let nada = || "?".to_string();
    Some(Ok(Relatorio {
        peca: app.open.doc.name.clone(),
        estudo: v.estudo.nome.clone(),
        identidade: rod.hash,
        fator: texto_fator(fs),
        veredito: format!("{} {} {} · {} {}", tr(if duvida && fs >= 1. { "Não dá para confiar neste fator." } else { nivel(fs, alvo).frase() }), tr("Fator mínimo"), fmt(alvo[0]), tr("máximo"), fmt(alvo[1])),
        avisos: avisos_txt,
        material: vec![
            par("Material", tr(&v.material).to_string()),
            par("Módulo de elasticidade (MPa)", mat.e.map_or_else(nada, n3)),
            par("Coeficiente de Poisson", fmt(mat.nu)),
            par("Escoamento (MPa)", mat.escoamento.map_or_else(nada, n3)),
            par("Densidade (g/cm³)", fmt(mat.densidade)),
        ],
        condicoes: v.estudo.condicoes.iter().map(|c| [c.nome.clone(), resumo(c)]).collect(),
        malha: vec![
            par("Tipo de elemento", tr("bloco de 20 nós, cortado pela superfície da peça").into()),
            par("Lado máximo pedido (mm)", fmt(rod.h)),
            par("elementos", r.elementos.to_string()),
            par("nós", r.nos.to_string()),
            par("Diferença de volume (%)", n3(r.erro_volume.abs() * 100.)),
        ],
        resultados: vec![
            par("Maior tensão", format!("{} MPa ({})", n3(r.vm_max), v3(r.onde_vm))),
            par("Longe do apoio", format!("{} MPa", n3(r.vm_longe))),
            par("Maior deslocamento", format!("{} mm ({})", n3(r.desloc_max), v3(r.onde_desloc))),
            par("Soma das cargas", format!("{} N", v3(r.carga_total))),
            par("Soma das reações", format!("{} N", v3(r.reacao_total))),
        ],
        refino: st.passadas.iter().map(|p| [format!("{} mm", fmt(p.h)), format!("{} MPa", n3(p.vm)), format!("{} MPa", n3(p.longe)), format!("{} mm", n3(p.desloc))]).collect(),
        conselho: tr(conselho(&st.passadas)).into(),
        figuras,
        cores: pal.map(|c| c.map(|x| (x.clamp(0., 1.) * 255.) as u8)),
        pontos: s.pontos.iter().enumerate().map(|(i, p)| [(i + 1).to_string(), v3(p.lida.pos), n3(p.lida.vm), n3(p.lida.deslocamento()), texto_fator(rod.escoamento / p.lida.vm.max(1e-9))]).collect(),
        reta,
    }))
}

fn gravar_relatorio(app: &mut App, st: &Estado) {
    let r = match montar_relatorio(app, st) {
        Some(Ok(r)) => r,
        Some(Err(e)) => return app.toast(format!("{}: {e}", tr("O relatório não foi gravado")), true),
        None => return app.toast(tr("O resultado é de uma peça anterior: calcule de novo antes de gravar o relatório.").to_string(), true),
    };
    let nome: String = r.peca.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let Some(p) = crate::dialogo_dono::novo().add_filter(tr("Página web"), &["html"]).set_file_name(format!("{nome} - {}.html", tr("simulação"))).save_file() else { return };
    match std::fs::write(&p, relatorio::pagina(&r)) {
        Ok(()) => app.toast(format!("{}: {}", tr("Gravado"), p.display()), false),
        Err(e) => app.toast(format!("{}: {}: {e}", tr("O relatório não foi gravado"), p.display()), true),
    }
}

/// Painel livre da bancada. Chamado a cada quadro; também recolhe os cálculos.
pub fn painel(app: &mut App, ctx: &egui::Context, area: Rect) {
    use crate::paineis::{self, Parte};
    let mut st = ST.with(|s| s.take());
    demo(app, ctx, &mut st);
    if !st.aberto || app.sem_peca_em_edicao() {
        ST.with(|s| s.replace(st));
        return;
    }
    atualizar(app, ctx, &mut st);
    if st.midia.is_some() {
        // gravação de GIF: só a cena, sem painel
        if std::mem::take(&mut st.calcular_logo) {
            iniciar(&mut st, ctx);
            st.calcular_logo = st.rodando.is_none();
        }
        ST.with(|s| s.replace(st));
        ctx.request_repaint();
        return;
    }
    let foto_antes = (st.ver, st.mapa, st.exagero, st.real, st.contorno, st.sel, st.animar, st.faixas, st.sondas.ligada);
    let extra_antes = (st.avancada.ver, st.avancada.animar, st.avancada.ocupada());
    let mut calculix = app.settings.calculix.clone();
    let antes = app.open.doc.clone();
    let mut estudo = app.open.doc.estudos.first().cloned();
    // o clique no 3D entra na condição aberta, se não houver outro comando nem resultado na frente
    let recebe = app.session.is_none() && !st.ver && !st.extra() && st.sel.is_some();
    let clicadas = match (&estudo, recebe) {
        (Some(e), true) => faces_clicadas(app, e),
        _ => vec![],
    };
    if recebe {
        crate::campos::inicio(ctx, 0x51_u64 << 32 | st.sel.unwrap_or(0) as u64, crate::campos::assinatura(&app.picks));
    }
    // vibração e calor: faces soltas da seleção servem às condições de calor
    let soltas = match &estudo {
        Some(e) if app.session.is_none() && st.sel.is_none() => faces_clicadas(app, e),
        _ => vec![],
    };
    let mut fis = std::mem::take(&mut st.fisica);
    fis.parado = app.settings.acessibilidade.reduzir_movimento;
    let fisica_antes = fis.foto();
    fis.atualizar(estudo.as_ref(), estudo.as_ref().and_then(|e| dados_da_fisica(&st, e)).as_ref());
    st.fisica = fis;
    let posicao = app.settings.painel("simulacao", paineis::Encaixe::Direita);
    let (mut pedido, mut exemplo, mut refinar, mut calcular, mut fechar) = (None, false, None, std::mem::take(&mut st.calcular_logo), false);
    let mut gravar = false;
    // refino automático: um passo por conta terminada, e para no erro, na mudança da peça ou quando estabiliza
    if st.auto > 0 && st.rodando.is_none() && !calcular {
        match (&st.rodada, st.em_dia() && st.erro.is_none() && !estavel(&st.passadas)) {
            (Some(r), true) => {
                refinar = Some(mais_fino(&st.passadas, r.h));
                st.auto -= 1;
            }
            _ => st.auto = 0,
        }
    }
    let saida = paineis::mostrar_bancada(ctx, area, "simulacao", tr("Simulação").to_string(), posicao, |ui, parte| {
        if parte == Parte::Rodape {
            // B601: a ação principal fica fixa embaixo
            if let Some(r) = &st.rodando {
                ui.horizontal(|ui| {
                    ui.add(egui::ProgressBar::new(r.ctl.fracao()).desired_width(220.).show_percentage());
                    ui.label(format!("{:.0} s", r.inicio.elapsed().as_secs_f32()));
                    if ui.button(tr("Cancelar")).on_hover_text(tr("Para a conta. O resultado anterior continua.")).clicked() {
                        st.auto = 0;
                        r.ctl.cancelar();
                    }
                });
            } else {
                let medido = st.medidas.as_ref().is_some_and(|m| st.vista.as_ref().is_some_and(|v| v.hash_corpo == m.0));
                let pronto = estudo.is_some() && medido && st.vista.as_ref().is_some_and(|v| v.montado.as_ref().is_ok_and(|m| m.faltas.is_empty()));
                ui.horizontal(|ui| {
                    if estudo.is_some() {
                        let r = ui.add_enabled_ui(pronto, |ui| crate::barra_comando::botao_principal(ui, tr("Calcular").to_string(), 140.)).inner;
                        if r.on_hover_text(tr("Resolve o equilíbrio da peça. Você pode continuar trabalhando enquanto a conta roda.")).clicked() {
                            calcular = true;
                        }
                    }
                    if ui.button(tr("Fechar")).clicked() {
                        fechar = true;
                    }
                });
            }
            return;
        }
            let corpo_do_estudo = app.result.as_ref().and_then(|r| r.bodies.get(st.vista.as_ref()?.montado.as_ref().ok()?.corpo));
            let Some(e) = &mut estudo else {
                primeiro_passo(ui, &mut pedido, &mut exemplo);
                responsabilidade(ui);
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
            painel_material(ui, e, st.vista.as_ref());
            let tem = |e: &Estudo, fix: bool| Some(e.condicoes.iter().any(|c| (c.tipo == TipoCondicao::Fixacao) == fix));
            passo(ui, 2, "Onde está presa", tem(e, true));
            lista(ui, app, e, &mut st, true, &clicadas, &mut pedido);
            passo(ui, 3, "O que empurra", tem(e, false));
            lista(ui, app, e, &mut st, false, &clicadas, &mut pedido);
            let med = st.medidas.as_ref().filter(|m| st.vista.as_ref().is_some_and(|v| v.hash_corpo == m.0)).map(|m| m.1.clone());
            painel_elemento(ui, e, med.as_ref());

            let faltas: Vec<Falta> = match st.vista.as_ref().map(|v| &v.montado) {
                Some(Ok(m)) => m.faltas.clone(),
                Some(Err(f)) => vec![f.clone()],
                None => vec![],
            };
            let pronto = faltas.is_empty() && med.is_some();
            // o visto é de calculado; pronto para calcular ainda não marca nada
            let marca = if st.em_dia() { Some(true) } else if pronto { None } else { Some(false) };
            passo(ui, 5, "Calcular", marca);
            for f in &faltas {
                ui.label(RichText::new(format!("✖ {}", sim::texto_da_falta(f))).small().color(crate::theme::st_err()));
            }
            if let Some(m) = &st.erro {
                ui.label(RichText::new(crate::i18n::tr_msg(&m).to_string()).small().color(crate::theme::st_warn()));
                crate::ajudar::botao(ui, "Simulação", m);
            }
            painel_resultado(ui, &mut st, e, &mut refinar, &mut gravar);
            let mut fis = std::mem::take(&mut st.fisica);
            let d = dados_da_fisica(&st, e);
            fis.painel(ui, e, d, corpo_do_estudo, &soltas);
            st.fisica = fis;
            let mut extras = std::mem::take(&mut st.avancada);
            let h = med.as_ref().map(|m| sim::tamanho(e.tamanho, m));
            let d = Dados {
                montado: st.vista.as_ref().and_then(|v| v.montado.as_ref().ok()).filter(|m| m.faltas.is_empty()),
                hash: st.vista.as_ref().map_or(0, |v| v.hash),
                h,
                h_forma: h.zip(med.as_ref()).map(|(h, m)| h.max(tamanho_automatico(m, 4_000.))),
                rodada: st.rodada.as_ref().filter(|_| st.em_dia()).map(|r| (&r.res, r.escoamento)),
            };
            extras.painel(ui, e, &d, &mut calculix);
            st.avancada = extras;
            st.confere.painel(ui);
            responsabilidade(ui);
    });
    if let Some(m) = saida.movido {
        app.settings.guardar_painel("simulacao", m);
    }
    if app.settings.calculix != calculix {
        app.settings.calculix = calculix;
    }
    // escolher um mapa do resultado ou abrir uma condição tira a análise extra da frente
    if (st.ver, st.mapa) != (foto_antes.0, foto_antes.1) || st.sel != foto_antes.5 {
        st.avancada.ver = Ver::Nada;
    }
    if app.settings.acessibilidade.reduzir_movimento {
        st.avancada.animar = false;
    }
    if extra_antes != (st.avancada.ver, st.avancada.animar, st.avancada.ocupada()) {
        app.scene_dirty = true;
    }
    if st.avancada.animar && matches!(st.avancada.ver, Ver::Modo(_)) && st.extra() {
        app.scene_dirty = true;
        ctx.request_repaint();
    }
    if recebe && crate::campos::fim(ctx) {
        app.picks.clear();
        app.scene_dirty = true;
    }
    if let (Some(h), Some(e)) = (refinar, &mut estudo) {
        e.tamanho = TamanhoElemento::Valor(h.max(0.05));
        calcular = true;
    }
    if let Some(e) = estudo {
        if app.open.doc.estudos.first() != Some(&e) {
            app.open.doc.estudos[0] = e;
            app.push_undo_pub(antes);
            // só o tamanho mudou: a vista já serve para calcular agora
            if let Some(v) = &mut st.vista {
                v.estudo.tamanho = app.open.doc.estudos[0].tamanho;
            }
        }
    }
    if calcular {
        if st.vista.is_none() || st.medidas.is_none() || app.calculando() && refinar.is_none() {
            st.calcular_logo = true;
        } else {
            iniciar(&mut st, ctx);
        }
        ctx.request_repaint();
    }
    if fechar {
        st.aberto = false;
    }
    ler_cliques(app, &mut st, foto_antes.8);
    if gravar {
        gravar_relatorio(app, &st);
    }
    // um resultado de cada vez no 3D
    if std::mem::take(&mut st.fisica.ligou) {
        st.ver = false;
        st.sel = None;
        st.avancada.ver = Ver::Nada;
    } else if st.mostrando() || st.extra() || st.sel.is_some() {
        st.fisica.esconder();
    }
    if std::mem::take(&mut st.fisica.usou_faces) {
        app.picks.clear();
        app.scene_dirty = true;
    }
    if fechar {
        st.fisica.parar();
    }
    let animando = st.mostrando() && st.animar && !app.settings.acessibilidade.reduzir_movimento || st.fisica.anima();
    if animando {
        ctx.request_repaint();
    }
    if animando || fechar || fisica_antes != st.fisica.foto() || foto_antes != (st.ver, st.mapa, st.exagero, st.real, st.contorno, st.sel, st.animar, st.faixas, st.sondas.ligada) {
        app.scene_dirty = true;
    }
    ST.with(|s| s.replace(st));
    if exemplo {
        // pela mesma porta dos exemplos do curso: pergunta antes de trocar uma peça não gravada
        app.abrir_exemplo_nomeado(sim::EXEMPLO);
        ST.with(|s| s.borrow_mut().demo = 2);
    }
    if let Some(a) = pedido {
        acao(app, a);
    }
}

/// `FENKRA_DEMO_SIMULACAO=<vazio|condicoes|resultado|deslocamento|seguranca|velho|validacao|sondas|
/// modos|calor|flambagem|fadiga|topologia|calculix>`: abre a bancada com o
/// exemplo, para a captura sem mouse. O botão "Abrir o exemplo" usa a mesma fila.
fn demo(app: &mut App, ctx: &egui::Context, st: &mut Estado) {
    let quer = || std::env::var("FENKRA_DEMO_SIMULACAO").unwrap_or_default();
    match st.demo {
        0 => {
            st.demo = 255;
            let q = quer();
            if q.is_empty() {
                return;
            }
            st.aberto = true;
            st.demo = if q == "vazio" { 255 } else { 1 };
            if q == "validacao" {
                st.confere.abrir = true;
                st.confere.iniciar(ctx);
            }
        }
        // espera a peça calculada e põe o estudo pronto
        1 | 2 if !app.calculando() && app.open.doc.name == sim::EXEMPLO && app.open.doc.estudos.is_empty() => {
            let q = if st.demo == 1 { quer() } else { String::new() };
            let Some(b) = app.result.as_ref().and_then(|r| r.bodies.first()) else { return };
            let mut e = sim::estudo_de_exemplo(b);
            if q == "calor" {
                e.termico = Some(fisica::exemplo(b, &fenkra_core::materiais::material_do_corpo(&app.open.doc, b.collector)));
            }
            let antes = app.open.doc.clone();
            app.open.doc.estudos = vec![e];
            app.push_undo_pub(antes);
            st.aberto = true;
            st.demo = 255;
            match q.as_str() {
                "" => {}
                "condicoes" => st.sel = Some(1),
                "modos" => st.fisica.demo = 1,
                "calor" => st.fisica.demo = 2,
                _ => {
                    st.calcular_logo = true;
                    st.mapa = match q.as_str() {
                        "deslocamento" => Mapa::Deslocamento,
                        "seguranca" => Mapa::Fator,
                        _ => Mapa::Tensao,
                    };
                    st.demo = match q.as_str() {
                        "velho" => 3,
                        "sondas" => 4,
                        "flambagem" | "fadiga" | "topologia" | "calculix" => 5,
                        _ => 255,
                    };
                }
            }
        }
        // dois pontos em cima do braço (Z = 60, no meio dos 40 mm de largura) e o gráfico entre eles
        4 if st.mostrando() => {
            if let Some(rod) = &st.rodada {
                for x in [20., 110.] {
                    st.sondas.acrescentar(&rod.res, [x, -20., 60.]);
                }
            }
            st.demo = 255;
        }
        // com o resultado pronto, abre a análise extra e começa a conta. A curva é só para a imagem
        5 if st.em_dia() => {
            let q = quer();
            if q == "fadiga" {
                if let Some(e) = app.open.doc.estudos.first_mut() {
                    e.fadiga = Some(fenkra_core::estudo::FadigaEstudo { curva: vec![[1e3, 400.], [1e6, 100.]], repeticoes: 1e5, ..Default::default() });
                }
            }
            st.avancada.demonstrar(&q);
            st.demo = 255;
        }
        // com o resultado pronto, muda a peça para mostrar o aviso de desatualizado
        3 if st.rodada.is_some() && !app.calculando() => {
            let antes = app.open.doc.clone();
            for f in &mut app.open.doc.features {
                if let fenkra_core::FeatureKind::Extrude(x) = &mut f.kind {
                    x.extent = fenkra_core::Extent::Blind("30".into());
                }
            }
            app.push_undo_pub(antes);
            st.demo = 255;
        }
        _ => {}
    }
}

// ------------------------------------------------------------------ GIFs da dica

/// Casos que a esteira de mídia grava: um por comando da bancada.
pub const CASOS_MIDIA: [&str; 7] = ["sim_estudo", "sim_fixar", "sim_forca", "sim_pressao", "sim_peso", "sim_calcular", "sim_resultado"];

/// Prepara o caso (estudo e resultado de verdade, do mesmo cálculo da bancada). Devolve se já dá para
/// gravar; é chamado a cada quadro até dar.
pub fn midia_pronta(app: &mut App, caso: &str) -> bool {
    let Some(caso) = CASOS_MIDIA.into_iter().find(|c| *c == caso) else { return false };
    if app.open.doc.estudos.is_empty() {
        let Some(b) = app.result.as_ref().and_then(|r| r.bodies.first()) else { return false };
        let mut e = sim::estudo_de_exemplo(b);
        let cima = b.mesh.face_info.iter().enumerate().filter(|(_, f)| f.kind == 0 && f.dir[2] > 0.99).max_by(|x, y| x.1.point[2].total_cmp(&y.1.point[2]));
        match caso {
            "sim_pressao" => {
                let faces = cima.map(|(j, f)| FaceEstudo { ponto: f.point, chave: b.face_key(j) }).into_iter().collect();
                e.condicoes[1] = sim::nova(&e, TipoCondicao::Pressao { valor: 0.2 }, faces);
            }
            "sim_peso" => e.condicoes[1] = sim::nova(&e, TipoCondicao::Peso { g: 1., direcao: DirecaoCarga::Z }, vec![]),
            _ => {}
        }
        app.open.doc.estudos = vec![e];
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
        let caso = m.caso;
        let trecho = |a: f32, b: f32| ((t - a) / (b - a)).clamp(0., 1.);
        // de quando em diante o resultado aparece e quanto da deformada já se vê
        let (quando, deforma) = match caso {
            "sim_fixar" => (2., 0.),
            "sim_calcular" => (0.7, trecho(0.7, 1.)),
            "sim_resultado" => (0.15, trecho(0.15, 0.9)),
            _ => (0.65, trecho(0.65, 1.)),
        };
        s.ver = t >= quando;
        s.exagero = deforma * 1.5;
    });
}

impl Estado {
    /// Quantas condições a cena mostra. No GIF elas entram uma a uma; fora dele, todas.
    fn visiveis(&self) -> usize {
        let Some(m) = self.midia else { return usize::MAX };
        match m.caso {
            "sim_estudo" => usize::from(m.t > 0.2) + usize::from(m.t > 0.42),
            "sim_fixar" => usize::from(m.t > 0.5),
            "sim_calcular" | "sim_resultado" => 2,
            _ => 1 + usize::from(m.t > 0.4),
        }
    }
}

/// Cursor que vai até a face, no GIF, e a barra do cálculo.
fn midia_por_cima(st: &Estado, p: &egui::Painter, ui: &egui::Ui, rect: Rect, cam: &Camera) {
    let (Some(m), Some(v)) = (st.midia, &st.vista) else { return };
    if m.caso == "sim_calcular" && (0.1..0.7).contains(&m.t) {
        let f = (m.t - 0.1) / 0.6;
        let centro = cam.project(rect, Vec3::new(60., -20., 0.)).unwrap_or(rect.center());
        let b = Rect::from_center_size(centro, egui::vec2(190., 14.));
        p.rect_filled(b, 4., ui.visuals().extreme_bg_color);
        p.rect_filled(Rect::from_min_size(b.min, egui::vec2(b.width() * f, b.height())), 4., crate::theme::accent(ui.visuals()));
    }
    let (cond, fim) = match m.caso {
        "sim_fixar" => (0, 0.5),
        "sim_forca" | "sim_pressao" => (1, 0.4),
        _ => return,
    };
    if m.t > fim + 0.15 {
        return;
    }
    let pts: Vec<Vec3> = v.simbolos.iter().filter(|s| s.cond == cond).map(|s| s.p).collect();
    let Some(at) = pts.get(pts.len() / 2).and_then(|q| cam.project(rect, *q)) else { return };
    let k = (m.t / fim).clamp(0., 1.);
    let k = k * k * (3. - 2. * k);
    let q = at + egui::vec2(110., 120.) * (1. - k);
    let c = [[0., 0.], [0., 19.], [4.5, 15.], [7.5, 22.], [10.5, 20.5], [7.5, 14.], [13.5, 13.5]].map(|x| q + Vec2::from(x));
    let cor = ui.visuals().strong_text_color();
    p.add(egui::Shape::Path(egui::epaint::PathShape { points: c.to_vec(), closed: true, fill: cor, stroke: Stroke::new(1.2, ui.visuals().extreme_bg_color).into() }));
    if m.t > fim {
        p.circle_stroke(q, 16., Stroke::new(2., crate::theme::accent(ui.visuals())));
    }
}

fn rgba(c: Color32, a: f32) -> [f32; 4] {
    [c.r() as f32 / 255., c.g() as f32 / 255., c.b() as f32 / 255., a]
}

/// Cor de uma condição: a fixação na cor de destaque, a carga na de ferramenta (laranja é só aviso).
fn cor_da(c: &Condicao, v: &egui::Visuals) -> Color32 {
    if c.tipo == TipoCondicao::Fixacao { crate::theme::accent(v) } else { crate::theme::papel_ferramenta() }
}

/// Posição do vértice `i` deformado.
fn deformado(r: &Resultado, i: usize, escala: f32) -> [f32; 3] {
    [0, 1, 2].map(|k| r.pos[i][k] + r.desloc[i][k] * escala)
}

/// Quanto do deslocamento mostrar agora (a animação vai e volta em 2,4 s).
fn escala_agora(st: &Estado, r: &Resultado, t: f64) -> f32 {
    // o clique acha a peça sem deformar: enquanto lê valores, ela fica parada
    if st.sondas.ligada {
        return 0.;
    }
    let base = if st.real { 1. } else { escala_auto(r) * st.exagero as f64 };
    let f = if st.animar { 0.5 - 0.5 * (t * std::f64::consts::TAU / 2.4).cos() } else { 1. };
    (base * f) as f32
}

/// Pinta a cena: o resultado no lugar da peça ou, sem ele, as faces das condições.
pub fn decorar(r: &RecomputeResult, v: &egui::Visuals, t: f64, s: &mut Scene) {
    ST.with(|st| {
        let st = st.borrow();
        if !st.aberto {
            return;
        }
        if let (true, Some(vista)) = (st.extra(), &st.vista) {
            st.avancada.decorar(st.rodada.as_ref().map(|r| &r.res), &vista.estudo, v, t, s);
            return;
        }
        if let (true, Some(rod)) = (st.mostrando(), &st.rodada) {
            let (res, pal) = (&rod.res, paradas(v));
            let esc = escala_agora(&st, res, t);
            let faixa = st.faixa(st.mapa, res);
            s.mesh.clear();
            s.indices.clear();
            if !st.contorno {
                s.edges.clear();
            }
            for i in 0..res.pos.len() {
                let x = posicao(faixa, st.mapa.no_vertice(res, i, rod.escoamento));
                let c = rampa(&pal, x);
                s.mesh.push(MeshVertex { pos: deformado(res, i, esc), nrm: res.nrm[i], col: [c[0], c[1], c[2], 1.], mat: [1., 0., 1., 0.] });
            }
            s.indices.extend(res.tri.iter().flatten());
            return;
        }
        if st.fisica.decorar(v, t, s) {
            return;
        }
        let Some(vista) = &st.vista else { return };
        let Ok(m) = &vista.montado else { return };
        let Some(b) = r.bodies.get(m.corpo) else { return };
        for (i, c) in vista.estudo.condicoes.iter().enumerate().take(st.visiveis()) {
            let cor = rgba(cor_da(c, v), if st.sel == Some(i) { 0.7 } else { 0.35 });
            for f in m.faces.get(i).into_iter().flatten().flatten() {
                let Some(l) = b.mesh.indices.get(sim::faixa(&b.mesh, *f)) else { continue };
                for &k in l {
                    let k = k as usize * 3;
                    let at = |v: &[f32]| [v[k], v[k + 1], v[k + 2]];
                    s.ghost.push(MeshVertex { pos: at(&b.mesh.positions), nrm: at(&b.mesh.normals), col: cor, mat: [1., 0., 1., 0.] });
                }
            }
        }
    });
}

pub(crate) fn seta(p: &egui::Painter, a: Pos2, b: Pos2, cor: Color32) {
    let d = (b - a).normalized();
    let n = Vec2::new(-d.y, d.x);
    p.line_segment([a, b - d * 6.], Stroke::new(2., cor));
    p.add(egui::Shape::convex_polygon(vec![b, b - d * 9. + n * 4.5, b - d * 9. - n * 4.5], cor, Stroke::NONE));
}

pub(crate) fn balao(p: &egui::Painter, ui: &egui::Ui, at: Pos2, texto: &str, cor: Color32) {
    let g = p.layout_no_wrap(texto.into(), egui::FontId::proportional(crate::acessibilidade::fonte_3d(12.)), ui.visuals().text_color());
    let caixa = Rect::from_min_size(at + egui::vec2(14., -30.), g.size() + egui::vec2(10., 6.));
    p.line_segment([at, caixa.left_bottom()], Stroke::new(1.5, cor));
    p.circle(at, 4., cor, Stroke::new(1.5, ui.visuals().extreme_bg_color));
    p.rect(caixa, 3., ui.visuals().extreme_bg_color, Stroke::new(1., cor), egui::StrokeKind::Inside);
    p.galley(caixa.min + egui::vec2(5., 3.), g, ui.visuals().text_color());
}

/// Símbolos sobre o 3D: triângulo de apoio nas faces presas, setas nas cargas, e o ponto de máximo no
/// resultado. O tamanho é de tela, então continua legível em qualquer zoom.
pub fn overlay(ui: &egui::Ui, rect: Rect, cam: &Camera) {
    ST.with(|st| {
        let st = st.borrow();
        if !st.aberto {
            return;
        }
        let p = ui.painter_at(rect);
        if st.extra() {
            st.avancada.overlay(ui, &p, rect, cam, st.rodada.as_ref().map(|r| &r.res));
            return;
        }
        if let (true, Some(rod)) = (st.mostrando(), &st.rodada) {
            let r = &rod.res;
            let (onde, texto) = match st.mapa {
                Mapa::Tensao => (r.onde_vm, format!("{} {} MPa", tr("máx."), n3(r.vm_max))),
                Mapa::Deslocamento => (r.onde_desloc, format!("{} {} mm", tr("máx."), n3(r.desloc_max))),
                Mapa::Fator => (r.onde_vm, format!("{} {}", tr("mín."), texto_fator(r.fator(rod.escoamento)))),
            };
            if st.midia.is_some_and(|m| m.caso != "sim_resultado") {
                return;
            }
            let quanto = escala_agora(&st, r, ui.input(|i| i.time));
            let (m, esc) = (st.mapa, rod.escoamento);
            st.sondas.overlay(ui, &p, rect, cam, &|i| deformado(r, i, quanto), &Grandeza { valor: &|l| m.valor(l.vm, l.deslocamento(), esc), texto: &|v| m.texto(v), titulo: "" });
            // o vértice mais perto do ponto, já deformado
            let d2 = |q: &[f32; 3]| (0..3).map(|k| (q[k] as f64 - onde[k]).powi(2)).sum::<f64>();
            if let Some(i) = (0..r.pos.len()).min_by(|a, b| d2(&r.pos[*a]).total_cmp(&d2(&r.pos[*b]))) {
                let q = deformado(r, i, quanto);
                if let Some(at) = cam.project(rect, Vec3::from(q)) {
                    balao(&p, ui, at, &texto, crate::theme::st_err());
                }
            }
            return;
        }
        if st.fisica.mostrando() {
            return st.fisica.overlay(ui, &p, rect, cam);
        }
        let Some(v) = &st.vista else { return };
        let olho = cam.eye();
        midia_por_cima(&st, &p, ui, rect, cam);
        for s in v.simbolos.iter().filter(|s| s.cond < st.visiveis()) {
            let Some(c) = v.estudo.condicoes.get(s.cond) else { continue };
            let Some(at) = cam.project(rect, s.p) else { continue };
            // face virada para trás: o símbolo aparece apagado
            let frente = s.n == Vec3::ZERO || s.n.dot(olho - s.p) > 0.;
            let cor = cor_da(c, ui.visuals()).gamma_multiply(if frente { 1. } else { 0.3 });
            // direção na tela de um passo pequeno no espaço
            let passo = (olho - s.p).length() * 0.02;
            let na_tela = |d: Vec3| cam.project(rect, s.p + d * passo).map(|q| q - at).filter(|d| d.length() > 1.).map(|d| d.normalized());
            match s.d {
                Some(d) => {
                    let l = if s.n == Vec3::ZERO { 46. } else { 28. };
                    match na_tela(d) {
                        // empurrando, a ponta toca a face; puxando, a seta sai dela
                        Some(t) if d.dot(s.n) <= 0. && s.n != Vec3::ZERO => seta(&p, at - t * l, at, cor),
                        Some(t) => seta(&p, at, at + t * l, cor),
                        None => {
                            p.circle_filled(at, 3.5, cor);
                        }
                    }
                }
                None => {
                    // apoio: triângulo com a ponta na face e a base tracejada do lado de fora
                    let t = na_tela(s.n).unwrap_or(Vec2::new(0., 1.));
                    let n = Vec2::new(-t.y, t.x);
                    let base = at + t * 11.;
                    p.add(egui::Shape::convex_polygon(vec![at, base + n * 6., base - n * 6.], cor.gamma_multiply(0.4), Stroke::new(1.5, cor)));
                    for k in [-6., 0., 6.] {
                        p.line_segment([base + n * k, base + n * (k - 3.) + t * 4.], Stroke::new(1.2, cor));
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn numeros_com_tres_algarismos() {
        let p = |v| n3(v).replace(',', ".");
        assert_eq!(p(0.012345), "0.012");
        assert_eq!(p(1.2345), "1.23");
        assert_eq!(p(56.78), "56.8");
        assert_eq!(p(12345.6), "12346");
        assert_eq!(p(0.), "0");
    }

    /// Fator pedido de 2 a 4: 4 ou mais fica na primeira cor, 2 ou menos na última, 3 no meio.
    #[test]
    fn legenda_segue_a_faixa_e_os_alvos() {
        let r = Resultado { vm_max: 100., desloc_max: 0.5, vm: vec![50.], desloc: vec![[0.3, 0.4, 0.]], ..Default::default() };
        let mut st = Estado::default();
        assert_eq!(st.faixa(Mapa::Fator, &r), [ALVO[1], ALVO[0]]);
        let f = [4., 2.];
        assert_eq!([5., 4., 3., 2., 0.5].map(|v| posicao(f, v)), [0., 0., 0.5, 1., 1.]);
        assert_eq!(st.faixa(Mapa::Tensao, &r), [0., 100.]);
        assert_eq!(st.marcas(Mapa::Tensao, &r)[4], "100 MPa");
        st.faixas[0] = Some([20., 60.]);
        let m = st.marcas(Mapa::Tensao, &r);
        assert_eq!((m[0].as_str(), m[2].as_str(), m[4].as_str()), ("≤ 20", "40", "≥ 60 MPa"));
        assert_eq!(posicao(st.faixa(Mapa::Tensao, &r), 40.), 0.5);
        // deslocamento 0,3 e 0,4: 0,5; escoamento 250 com tensão 50: fator 5
        assert!((Mapa::Deslocamento.no_vertice(&r, 0, 250.) - 0.5).abs() < 1e-6);
        assert_eq!(Mapa::Fator.no_vertice(&r, 0, 250.), 5.);
        assert_eq!(texto_fator(1e6), "≥ 100");
    }

    #[test]
    fn alvo_do_fator_desfaz_e_refaz() {
        let mut d = sim::suporte();
        d.estudos.push(Estudo::default());
        let antes = d.clone();
        d.estudos[0].alvo = Some([2., 4.]);
        let mut h = crate::historico::Historico::new(64);
        h.registrar(antes, &d);
        let (volta, _) = h.desfazer(d.clone()).unwrap();
        assert_eq!(volta.estudos[0].alvo, None);
        let (de_novo, _) = h.refazer(volta).unwrap();
        assert_eq!(de_novo.estudos[0].alvo, Some([2., 4.]));
    }

    #[test]
    fn refino_automatico_para_quando_estabiliza() {
        let q = |h: f64, vm: f64, longe: f64, desloc: f64| Passada { h, vm, longe, desloc };
        assert!(!estavel(&[q(5., 10., 5., 1.)]));
        assert!(estavel(&[q(5., 10., 5., 1.), q(3.5, 10.2, 5., 1.01)]));
        // pico na fixação sobe sem parar, mas longe dela já parou
        assert!(estavel(&[q(5., 10., 5., 1.), q(3.5, 14., 5.1, 1.01)]));
        assert!(!estavel(&[q(5., 10., 5., 1.), q(3.5, 14., 7., 1.01)]));
        assert!(!estavel(&[q(5., 10., 5., 1.), q(3.5, 10., 5., 1.2)]));
        assert_eq!(mais_fino(&[q(5., 10., 5., 1.)], 8.), 3.5);
        assert_eq!(mais_fino(&[], 8.), 5.6);
    }

    #[test]
    fn conselho_segue_a_mudanca_entre_malhas() {
        let q = |vm: f64, longe: f64, desloc: f64| Passada { h: 1., vm, longe, desloc };
        assert!(conselho(&[q(10., 5., 1.)]).starts_with("Com uma conta só"));
        assert!(conselho(&[q(10., 5., 1.), q(10.2, 5., 1.01)]).contains("estabilizou."));
        assert!(conselho(&[q(10., 5., 1.), q(14., 5.1, 1.01)]).contains("só o pico"));
        assert!(conselho(&[q(10., 5., 1.), q(14., 7., 1.01)]).contains("canto vivo"));
        assert!(conselho(&[q(10., 5., 1.), q(14., 7., 1.5)]).starts_with("Ainda muda"));
    }
}
