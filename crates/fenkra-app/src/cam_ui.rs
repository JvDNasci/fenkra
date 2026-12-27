// SPDX-License-Identifier: LGPL-2.1-or-later
//! Bancada CAM 2.5D (B308): painel em quatro etapas, na ordem do trabalho: preparação, operações,
//! simulação e G-code. O cálculo é de `fenkra-cam`, numa thread e cancelável; aqui só há interface.
//!
//! O que a pessoa define fica na peça (`Document::cam`) e entra no desfazer. O programa calculado fica
//! na memória: ao reabrir a peça, calcule de novo para simular e gravar.

use crate::app::App;
use crate::i18n::tr;
use crate::picking::Pick;
use crate::ui_ext::dv;
use eframe::egui::{self, Rect, RichText};
use fenkra_cam::biblioteca::{sugerir, validar, Biblioteca};
use fenkra_cam::simula::Mapa;
use fenkra_cam::{assinaturas, calcular, estado, exportar, Caixa, Estado as EstadoOp, MalhaPeca, Problema, Programa, Situacao};
use fenkra_core::cam::*;
use fenkra_core::trabalho::Controle;
use fenkra_core::Document;
use fenkra_solidos::cam_geo;
use std::cell::RefCell;
use std::sync::{mpsc, Arc};

/// Botões da bancada.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AcaoCam {
    Preparo,
    Facear,
    Contorno,
    Bolsao,
    Furar,
    Corte2d,
    /// passes paralelos com ponta esférica (B588)
    Superficie,
    /// torneamento externo, num painel próprio (B587)
    Tornear,
    Simular,
    Gcode,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Etapa {
    #[default]
    Preparo,
    Operacoes,
    Simular,
    Gcode,
}

pub(crate) const ETAPAS: [(Etapa, &str, &str); 4] = [
    (Etapa::Preparo, "1 Preparação", "Bloco, zero e máquina."),
    (Etapa::Operacoes, "2 Operações", "O que cada ferramenta corta."),
    (Etapa::Simular, "3 Simulação", "Veja o corte antes de cortar."),
    (Etapa::Gcode, "4 G-code", "Avisos e arquivo da máquina."),
];

/// Desvio e ângulo da malha usada para conferir o caminho.
pub(crate) const DESVIO: f64 = 0.01;
pub(crate) const ANGULO: f64 = 0.2;
const LARGURA: f32 = 350.;
/// Velocidades da reprodução.
pub(crate) const VELOCIDADES: [f64; 6] = [1., 4., 16., 64., 256., 1024.];

struct Trabalho {
    rx: mpsc::Receiver<Result<Option<Programa>, String>>,
    controle: Controle,
}

/// Reprodução: instante, material já cortado e o que mostrar.
pub struct Reproducao {
    pub t: f64,
    pub tocando: bool,
    pub velocidade: f64,
    pub parar: bool,
    pub rapidos: bool,
    pub ferramenta: bool,
    pub comparar: bool,
    /// só o caminho da operação escolhida
    pub so_ela: bool,
    /// material no instante `em`; `None` = refazer pelo marco mais perto
    pub mapa: Option<(Mapa, (usize, f64))>,
}

impl Default for Reproducao {
    fn default() -> Self {
        Reproducao { t: 0., tocando: false, velocidade: 16., parar: true, rapidos: true, ferramenta: true, comparar: false, so_ela: false, mapa: None }
    }
}

#[derive(Default)]
pub struct Estado {
    pub aberto: bool,
    pub etapa: Etapa,
    pub op: Option<u32>,
    lib: Option<Biblioteca>,
    lib_erro: Option<String>,
    material: usize,
    pub situacao: Option<Situacao>,
    pub atuais: Vec<(u32, String)>,
    lido: Option<(u64, Cam, String)>,
    pub programa: Option<Arc<Programa>>,
    trabalho: Option<Trabalho>,
    falha: Option<String>,
    /// começar a reprodução quando o cálculo chegar
    tocar: bool,
    /// a vista já foi ajustada para caber a ferramenta
    enquadrado: bool,
    pub rep: Reproducao,
    /// desenvolvimento: valores à espera do cálculo, para a captura
    pub demo: Option<crate::cam_demo::Pose>,
}

thread_local! {
    static ST: RefCell<Estado> = RefCell::new(Estado::default());
}

/// Acesso ao estado para a cena e a demonstração.
pub fn com<R>(f: impl FnOnce(&mut Estado) -> R) -> R {
    ST.with(|s| f(&mut s.borrow_mut()))
}

impl Estado {
    /// O programa vale para a peça como ela está agora?
    pub fn em_dia(&self) -> bool {
        self.programa.as_ref().is_some_and(|p| p.assinaturas == self.atuais && !p.assinaturas.is_empty())
    }
    pub fn calculando(&self) -> bool {
        self.trabalho.is_some()
    }
    fn biblioteca(&mut self) -> Biblioteca {
        if self.lib.is_none() {
            let (b, e) = arquivo_da_biblioteca().map_or((Biblioteca::default(), None), |a| Biblioteca::carregar(&a));
            (self.lib, self.lib_erro) = (Some(b), e);
        }
        self.lib.clone().unwrap_or_default()
    }
    /// Leva a reprodução ao instante `t`.
    pub fn ir(&mut self, t: f64) {
        let Some(p) = self.programa.clone() else { return };
        let r = &mut self.rep;
        r.t = t.clamp(0., p.simulacao.duracao());
        let em = p.simulacao.em(r.t);
        match &mut r.mapa {
            Some((m, de)) if *de <= em => {
                p.simulacao.percorrer(m, *de, em);
                *de = em;
            }
            m => *m = Some((p.simulacao.mapa(r.t), em)),
        }
    }
}

/// Biblioteca da pessoa, ao lado das preferências.
fn arquivo_da_biblioteca() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").or_else(|| std::env::var_os("HOME")).map(|a| std::path::Path::new(&a).join("Fenkra").join("cam").join("biblioteca.json"))
}

pub(crate) fn cam_de(d: &Document) -> Cam {
    d.cam.clone().unwrap_or_default()
}

/// Grava os dados na peça com desfazer.
pub(crate) fn gravar(app: &mut App, c: Cam) {
    let antes = app.open.doc.clone();
    app.open.doc.cam = Some(c);
    app.push_undo_sem_recalculo(antes);
    app.scene_dirty = true;
}

/// Peça calculada agora, com os alvos resolvidos.
fn situacao(app: &App) -> Option<Situacao> {
    let r = app.result.as_ref()?;
    let cam = cam_de(&app.open.doc);
    let b = cam_geo::corpo(r, cam.preparo.coletor)?;
    let [min, max] = cam_geo::caixa(b)?;
    let alvos = cam.operacoes.iter().map(|o| (o.id, cam_geo::da_operacao(r, o).map_err(|e| crate::app::loc(e)))).collect();
    Some(Situacao { nome: app.open.doc.name.clone(), caixa: Caixa { min, max }, impressao: cam_geo::impressao(b), alvos, cam })
}

/// Faces e arestas selecionadas no 3D que servem para a operação.
fn escolhidos(app: &App, tipo: &TipoOp) -> Vec<AlvoCam> {
    let Some(r) = app.result.as_ref() else { return vec![] };
    let dono = cam_de(&app.open.doc).preparo.coletor;
    let f3 = |p: [f32; 3]| p.map(f64::from);
    app.picks.iter().filter_map(|p| match *p {
        Pick::Face { body, face, point, .. } => {
            let b = r.bodies.get(body).filter(|b| dono.is_none_or(|d| d == b.collector))?;
            let kind = b.mesh.face_info.get(face)?.kind;
            let serve = match tipo {
                TipoOp::Superficie { .. } => true,
                TipoOp::Furacao { .. } => kind == 1,
                _ => kind == 0,
            };
            serve.then(|| AlvoCam::Face { coletor: b.collector, chave: b.face_key(face), ponto: f3(point) })
        }
        Pick::Edge { body, edge, mid } if matches!(tipo, TipoOp::Contorno { .. } | TipoOp::Bolsao) => {
            let b = r.bodies.get(body).filter(|b| dono.is_none_or(|d| d == b.collector))?;
            Some(AlvoCam::Aresta { coletor: b.collector, chave: b.edge_key(edge), ponto: f3(mid) })
        }
        _ => None,
    }).collect()
}

/// Uma operação só mistura faces ou arestas do mesmo corpo; o primeiro alvo fixa o corpo usinado.
fn fixar_corpo(c: &mut Cam, alvos: &[AlvoCam]) {
    if let (None, Some(AlvoCam::Face { coletor, .. } | AlvoCam::Aresta { coletor, .. })) = (c.preparo.coletor, alvos.first()) {
        c.preparo.coletor = Some(*coletor);
    }
}

fn precisa_de_alvo(o: &Operacao) -> bool {
    !matches!(o.tipo, TipoOp::Faceamento { .. } | TipoOp::Superficie { .. })
}

/// Ferramenta da biblioteca que combina com a operação, com a rotação dentro da máquina.
fn ferramenta_para(lib: &Biblioteca, acao: AcaoCam, furo: Option<f64>, maq: &Maquina) -> Ferramenta {
    let quer = match acao {
        AcaoCam::Furar => TipoFerramenta::Broca,
        AcaoCam::Corte2d => TipoFerramenta::Feixe,
        AcaoCam::Superficie => TipoFerramenta::Esferica,
        _ => TipoFerramenta::Topo,
    };
    let do_tipo = || lib.ferramentas.iter().filter(move |f| f.tipo == quer);
    let f = match acao {
        AcaoCam::Facear => do_tipo().max_by(|a, b| a.diametro.total_cmp(&b.diametro)),
        AcaoCam::Furar => furo.and_then(|d| do_tipo().filter(|f| f.diametro <= d + 0.02).max_by(|a, b| a.diametro.total_cmp(&b.diametro))).or_else(|| do_tipo().next()),
        _ => do_tipo().next(),
    };
    let mut f = f.cloned().unwrap_or(Ferramenta { tipo: quer, ..Default::default() });
    f.corte.rpm = f.corte.rpm.clamp(maq.rpm_min, maq.rpm_max.max(maq.rpm_min));
    f
}

/// Botão da barra.
pub fn acionar(app: &mut App, a: AcaoCam) {
    app.started = true;
    app.scene_dirty = true;
    // o torno tem painel próprio, com as mesmas etapas: preparação, simulação e G-code seguem o que está aberto
    if a == AcaoCam::Tornear || (crate::torno_ui::aberto() && matches!(a, AcaoCam::Preparo | AcaoCam::Simular | AcaoCam::Gcode)) {
        com(|e| {
            e.aberto = false;
            e.rep.tocando = false;
        });
        return crate::torno_ui::acionar(app, a);
    }
    crate::torno_ui::fechar();
    let etapa = match a {
        AcaoCam::Preparo => Etapa::Preparo,
        AcaoCam::Simular => Etapa::Simular,
        AcaoCam::Gcode => Etapa::Gcode,
        _ => Etapa::Operacoes,
    };
    com(|e| (e.aberto, e.etapa) = (true, etapa));
    match a {
        AcaoCam::Preparo => {}
        AcaoCam::Simular | AcaoCam::Gcode => {
            com(|e| {
                e.tocar = a == AcaoCam::Simular;
                if e.em_dia() && e.tocar {
                    e.ir(0.);
                    (e.rep.tocando, e.rep.comparar, e.tocar) = (true, false, false);
                }
            });
        }
        _ => nova_operacao(app, a),
    }
}

/// Cria a operação com o que está selecionado e a abre no painel.
pub fn nova_operacao(app: &mut App, a: AcaoCam) {
    let mut c = cam_de(&app.open.doc);
    let lib = com(|e| e.biblioteca());
    let tipo = match a {
        AcaoCam::Facear => TipoOp::Faceamento { ao_longo_de_y: false },
        AcaoCam::Bolsao => TipoOp::Bolsao,
        AcaoCam::Furar => TipoOp::Furacao { bicada: None, ponta_alem: false },
        AcaoCam::Superficie => TipoOp::Superficie { crista: 0.02, ao_longo_de_y: false, camadas: true },
        _ => TipoOp::Contorno { lado: Lado::Automatico, aneis: if a == AcaoCam::Contorno { Aneis::Externo } else { Aneis::Todos } },
    };
    // laser e fresa não dividem a máquina: sem operação ainda, a máquina acompanha o primeiro comando
    let quer = if a == AcaoCam::Corte2d { TipoMaquina::CorteTermico } else { TipoMaquina::Fresadora };
    if c.operacoes.is_empty() && c.maquina.tipo != quer {
        if let Some(m) = lib.maquinas.iter().find(|m| m.tipo == quer) {
            c.maquina = m.clone();
            app.toast(format!("{} {}", tr("Máquina trocada para"), m.nome), false);
        }
    }
    let alvos = escolhidos(app, &tipo);
    fixar_corpo(&mut c, &alvos);
    let furo = app.result.as_ref().and_then(|r| cam_geo::resolver(r, &alvos).ok()).and_then(|g| g.iter().find_map(|g| if let AlvoGeo::Cilindro { raio, .. } = g { Some(2. * raio) } else { None }));
    let f = ferramenta_para(&lib, a, furo, &c.maquina);
    let base = if a == AcaoCam::Corte2d { "Corte 2D" } else { tipo.rotulo() };
    let n = (1..).find(|n| !c.operacoes.iter().any(|o| o.nome == format!("{} {n}", tr(base)))).unwrap_or(1);
    let id = c.proximo_id();
    let o = Operacao { alvos, ..Operacao::nova(id, &format!("{} {n}", tr(base)), tipo, f) };
    c.operacoes.push(o);
    com(|e| e.op = Some(id));
    gravar(app, c);
}

/// Começa o cálculo numa thread.
pub fn calcular_agora(app: &mut App, ctx: &egui::Context) {
    if app.calculando() {
        return;
    }
    let Some(s) = situacao(app) else { return };
    let doc = app.open.doc.clone();
    let coletor = app.result.as_ref().and_then(|r| cam_geo::corpo(r, s.cam.preparo.coletor)).map(|b| b.collector);
    let controle = Controle::novo();
    let bandeira = controle.clone();
    let (tx, rx) = mpsc::channel();
    let acordar = ctx.clone();
    let nasceu = std::thread::Builder::new().name("cam".into()).spawn(move || {
        fenkra_kernel::reduzir_prioridade_da_thread();
        let r = fenkra_solidos::corpo_malha::corpos_coloridos(&doc, DESVIO, ANGULO).map(|v| {
            let tris = v.iter().filter(|c| Some(c.coletor) == coletor).flat_map(|c| &c.partes).flat_map(|(m, _)| m.tris.iter().map(|t| t.map(|i| m.pos[i as usize]))).collect();
            calcular(&s, &MalhaPeca { tris, desvio: DESVIO }, &|| bandeira.cancelado())
        });
        let _ = tx.send(r);
        acordar.request_repaint();
    });
    com(|e| match nasceu {
        Ok(_) => (e.trabalho, e.falha) = (Some(Trabalho { rx, controle }), None),
        Err(x) => e.falha = Some(x.to_string()),
    });
}

/// Recolhe o cálculo pronto e grava a assinatura de cada operação na peça.
fn receber(app: &mut App, ctx: &egui::Context) {
    let r = com(|e| e.trabalho.as_ref().and_then(|t| match t.rx.try_recv() {
        Ok(r) => Some(r),
        Err(mpsc::TryRecvError::Empty) => None,
        Err(mpsc::TryRecvError::Disconnected) => Some(Err(tr("o cálculo parou sem resposta").to_string())),
    }));
    let Some(r) = r else {
        if com(|e| e.trabalho.is_some()) {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        }
        return;
    };
    com(|e| e.trabalho = None);
    match r {
        Ok(None) => {}
        Err(x) => com(|e| e.falha = Some(x)),
        Ok(Some(p)) => {
            if let Some(c) = app.open.doc.cam.as_mut() {
                for o in &mut c.operacoes {
                    let nova = p.assinaturas.iter().find(|(i, _)| *i == o.id).map(|(_, s)| s.clone());
                    if nova.is_some() && nova != o.assinatura {
                        o.assinatura = nova;
                        app.open.modified = true;
                    }
                }
            }
            com(|e| {
                e.rep.mapa = None;
                e.programa = Some(Arc::new(p));
                e.ir(if e.tocar { 0. } else { f64::MAX });
                (e.rep.tocando, e.rep.comparar) = (e.tocar, false);
                e.tocar = false;
                if let Some(d) = e.demo.take() {
                    d.aplicar(e);
                }
            });
        }
    }
    app.scene_dirty = true;
}

/// Refaz o que depende da peça quando ela ou os dados da bancada mudam.
fn atualizar(app: &mut App) {
    if app.calculando() {
        return;
    }
    let c = cam_de(&app.open.doc);
    let igual = com(|e| e.lido.as_ref().is_some_and(|(g, x, n)| *g == app.geracao() && *x == c && *n == app.open.doc.name));
    if !igual {
        let s = situacao(app);
        com(|e| {
            e.atuais = s.as_ref().map(assinaturas).unwrap_or_default();
            e.situacao = s;
            e.lido = Some((app.geracao(), c, app.open.doc.name.clone()));
        });
        app.scene_dirty = true;
    }
}

pub(crate) fn numero(ui: &mut egui::Ui, nome: &str, v: &mut f64, passo: f64, faixa: std::ops::RangeInclusive<f64>, sufixo: &str, dica: &'static str) -> bool {
    ui.horizontal(|ui| {
        ui.add_sized([128., 18.], egui::Label::new(tr(nome)).truncate()).on_hover_text(tr(dica));
        ui.add(dv(v).speed(passo).range(faixa).suffix(sufixo).dica(tr(dica))).changed()
    }).inner
}

pub(crate) fn escolha<T: PartialEq + Copy>(ui: &mut egui::Ui, nome: &str, v: &mut T, opcoes: &[(T, &'static str)], dica: &'static str) -> bool {
    let antes = *v;
    ui.horizontal(|ui| {
        ui.add_sized([128., 18.], egui::Label::new(tr(nome)).truncate()).on_hover_text(tr(dica));
        let atual = opcoes.iter().find(|o| o.0 == *v).map_or("", |o| o.1);
        egui::ComboBox::from_id_salt(("cam", nome, ui.id())).selected_text(tr(atual)).show_ui(ui, |ui| {
            for (o, r) in opcoes {
                ui.selectable_value(v, *o, tr(r));
            }
        }).response.on_hover_text(tr(dica));
    });
    *v != antes
}

pub(crate) fn marca(ui: &mut egui::Ui, nome: &str, v: &mut bool, dica: &'static str) -> bool {
    ui.checkbox(v, tr(nome)).on_hover_text(tr(dica)).changed()
}

pub(crate) fn fraco(ui: &mut egui::Ui, t: &str) {
    ui.label(RichText::new(tr(t)).small().weak());
}

pub fn tempo(s: f64) -> String {
    let s = s.round() as u64;
    if s >= 3600 { format!("{} h {:02} min", s / 3600, s % 3600 / 60) } else if s >= 60 { format!("{} min {:02} s", s / 60, s % 60) } else { format!("{s} s") }
}

pub(crate) fn mm(v: f64) -> String {
    crate::app::fmt((v * 1000.).round() / 1000.)
}

// ------------------------------------------------------------------ etapa 1

fn preparo(ui: &mut egui::Ui, c: &mut Cam, lib: &Biblioteca, s: Option<&Situacao>) -> bool {
    let mut m = false;
    fraco(ui, "O bloco aparece em volta da peça e as três setas mostram o zero: o ponto em que você encosta a ferramenta na máquina.");
    ui.add_space(4.);
    let p = &mut c.preparo;
    ui.label(RichText::new(tr("Bloco bruto")).strong());
    let eixos = EixoFerramenta::TODOS.map(|e| (e, e.rotulo()));
    m |= escolha(ui, "Ferramenta vem de", &mut p.eixo, &eixos, "O lado da peça que fica para cima na máquina. Exemplo: +Z, quando a peça foi modelada com o topo para cima.");
    for (i, (nome, dica)) in [
        ("Sobra em X", "Material a mais nas laterais esquerda e direita. Exemplo: 5 mm de cada lado para o contorno ter onde passar."),
        ("Sobra em Y", "Material a mais na frente e atrás. Exemplo: 5 mm de cada lado."),
        ("Sobra em Z", "Material a mais embaixo e em cima. Exemplo: 0 embaixo e 1 mm em cima, que o faceamento tira."),
    ].into_iter().enumerate() {
        ui.horizontal(|ui| {
            ui.add_sized([128., 18.], egui::Label::new(tr(nome))).on_hover_text(tr(dica));
            for (k, r) in [(2 * i, "− "), (2 * i + 1, "+ ")] {
                m |= ui.add(dv(&mut p.sobra[k]).speed(0.1).range(0.0..=500.).prefix(r).suffix(" mm").dica(tr(dica))).changed();
            }
        });
    }
    if let Some(s) = s {
        let b = fenkra_cam::preparo::montar(p, s.caixa).bloco.tamanho();
        ui.label(RichText::new(format!("{} {} × {} × {} mm", tr("Bloco:"), mm(b[0]), mm(b[1]), mm(b[2]))).small());
    }
    ui.add_space(4.);
    ui.label(RichText::new(tr("Zero da peça")).strong());
    m |= escolha(ui, "Medir a partir de", &mut p.zero_base, &[(BaseZero::Bloco, "Bloco bruto"), (BaseZero::Peca, "Peça pronta"), (BaseZero::Modelo, "Origem do modelo")], "De onde o programa conta X, Y e Z. O bloco é o mais prático, porque é ele que você encosta na máquina.");
    if p.zero_base != BaseZero::Modelo {
        ui.horizontal(|ui| {
            let dica = "Canto do zero em X e Y. Exemplo: canto da frente à esquerda, ou o centro para peça redonda.";
            ui.add_sized([128., 18.], egui::Label::new(tr("Canto em X e Y"))).on_hover_text(tr(dica));
            egui::Grid::new("cam_canto").spacing([2., 2.]).show(ui, |ui| {
                for y in [1, 0, -1] {
                    for x in [-1, 0, 1] {
                        if ui.radio(p.zero_canto == [x, y], "").on_hover_text(tr(dica)).clicked() {
                            p.zero_canto = [x, y];
                            m = true;
                        }
                    }
                    ui.end_row();
                }
            });
        });
        m |= escolha(ui, "Altura zero", &mut p.zero_topo, &[(true, "No topo"), (false, "Na base")], "Z zero no topo ou na base. No topo, os cortes têm Z negativo; na base, é mais fácil quando a altura do bloco varia.");
    }
    egui::CollapsingHeader::new(tr("Ajustes")).id_salt("cam_prep_mais").show(ui, |ui| {
        for (k, e) in ["Ajuste em X", "Ajuste em Y", "Ajuste em Z"].into_iter().enumerate() {
            m |= numero(ui, e, &mut p.zero_ajuste[k], 0.1, -1000.0..=1000., " mm", "Desloca o zero nesse eixo. Exemplo: 0 deixa no canto escolhido.");
        }
        m |= numero(ui, "Altura segura", &mut p.altura_segura, 0.5, 0.5..=200., " mm", "Quanto a ferramenta sobe acima do bloco para andar rápido. Passe por cima das garras. Exemplo: 10 mm.");
        m |= numero(ui, "Aproximação", &mut p.aproximacao, 0.1, 0.2..=20., " mm", "Distância do material em que o rápido vira avanço de corte. Exemplo: 2 mm.");
        m |= numero(ui, "Tolerância", &mut p.tolerancia, 0.001, 0.001..=0.5, " mm", "Quanto o caminho pode se afastar da peça exata. Exemplo: 0,01 mm.");
    });
    ui.add_space(4.);
    ui.label(RichText::new(tr("Máquina")).strong());
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("cam_maquina").width(crate::ui_ext::largura_lista(ui, 230.)).truncate().selected_text(c.maquina.nome.clone()).show_ui(ui, |ui| {
            for x in &lib.maquinas {
                if ui.selectable_label(x.nome == c.maquina.nome, &x.nome).clicked() {
                    c.maquina = x.clone();
                    m = true;
                }
            }
        }).response.on_hover_text(tr("Máquina que vai cortar. O programa é conferido contra o curso e a rotação dela."));
    });
    egui::CollapsingHeader::new(tr("Medidas da máquina")).id_salt("cam_maq").show(ui, |ui| {
        let q = &mut c.maquina;
        for (k, e) in ["Curso em X", "Curso em Y", "Curso em Z"].into_iter().enumerate() {
            m |= numero(ui, e, &mut q.curso[k], 1., 1.0..=20000., " mm", "Quanto a máquina anda nesse eixo. Exemplo: 600 mm. O programa que passa disso é bloqueado.");
        }
        m |= numero(ui, "Rotação mínima", &mut q.rpm_min, 10., 0.0..=100000., " rpm", "Menor rotação do fuso. Exemplo: 6000 rpm numa router.");
        m |= numero(ui, "Rotação máxima", &mut q.rpm_max, 10., 1.0..=100000., " rpm", "Maior rotação do fuso (no laser, o maior valor de S). Exemplo: 24000 rpm.");
        m |= numero(ui, "Avanço máximo", &mut q.avanco_max[0], 10., 1.0..=100000., " mm/min", "Maior avanço no plano. Exemplo: 3000 mm/min.");
        m |= numero(ui, "Avanço máximo em Z", &mut q.avanco_max[1], 10., 1.0..=100000., " mm/min", "Maior avanço na descida. Exemplo: 1000 mm/min.");
        m |= numero(ui, "Rápido", &mut q.rapido[0], 10., 1.0..=200000., " mm/min", "Velocidade do deslocamento sem corte, usada no tempo. Exemplo: 3000 mm/min.");
        m |= numero(ui, "Rápido em Z", &mut q.rapido[1], 10., 1.0..=200000., " mm/min", "Velocidade de subida e descida sem corte, usada no tempo. Exemplo: 1000 mm/min.");
        let mut liga = q.zero_na_maquina.is_some();
        if marca(ui, "Sei onde o zero fica na máquina", &mut liga, "Ligado, cada movimento é conferido contra o fim do curso, e não só o tamanho do programa.") {
            q.zero_na_maquina = liga.then_some([0.; 3]);
            m = true;
        }
        if let Some(z) = q.zero_na_maquina.as_mut() {
            for (k, e) in ["Zero em X", "Zero em Y", "Zero em Z"].into_iter().enumerate() {
                m |= numero(ui, e, &mut z[k], 1., -20000.0..=20000., " mm", "Distância do começo do curso até o zero da peça nesse eixo. Exemplo: 120 mm.");
            }
        }
    });
    m
}

// ------------------------------------------------------------------ etapa 2

fn cor_do_estado(e: EstadoOp, ui: &egui::Ui) -> (egui::Color32, &'static str, &'static str) {
    match e {
        EstadoOp::EmDia => (crate::theme::st_ok(), "✔", "Em dia: o caminho vale para a peça como ela está."),
        EstadoOp::Desatualizada => (crate::theme::st_warn(), "⟳", "Desatualizada: a peça ou a operação mudou. Calcule de novo para exportar."),
        EstadoOp::SemCaminho => (ui.visuals().weak_text_color(), "○", "Nada mudou desde o último cálculo. Calcule para simular e exportar."),
        EstadoOp::NaoCalculada => (ui.visuals().weak_text_color(), "○", "Ainda não calculada."),
    }
}

#[derive(Default)]
struct PedidoOp {
    nova: Option<AcaoCam>,
    usar_selecao: bool,
    furos_iguais: bool,
}

fn alvo_escrito(g: &AlvoGeo, z0: &fenkra_cam::Montado) -> String {
    match g {
        AlvoGeo::Face { aneis, .. } => format!("{} Z {}", tr("Face plana em"), mm(aneis.first().and_then(|l| l.first()).map_or(0., |p| z0.quadro.para_maquina(*p)[2]))),
        AlvoGeo::Cilindro { raio, interno: true, .. } => format!("{} Ø{}", tr("Furo"), mm(2. * raio)),
        AlvoGeo::Cilindro { raio, .. } => format!("{} Ø{}", tr("Cilindro externo"), mm(2. * raio)),
        AlvoGeo::Aresta(_) => tr("Aresta").to_string(),
        AlvoGeo::Malha(t) => {
            let z = |f: fn(f64, f64) -> f64, i: f64| mm(t.iter().flatten().map(|p| z0.quadro.para_maquina(*p)[2]).fold(i, f));
            format!("{} Z {} {} {}", tr("Face em"), z(f64::min, f64::MAX), tr("até"), z(f64::max, f64::MIN))
        }
    }
}

/// Botão que cria uma operação sem sair do painel.
fn botao_nova(ui: &mut egui::Ui) -> Option<AcaoCam> {
    let mut quer = None;
    ui.menu_button(RichText::new(tr("+ Operação")).strong(), |ui| {
        for (a, nome, dica) in [
            (AcaoCam::Facear, "Faceamento", "Aplaina o topo do bloco. Não pede seleção."),
            (AcaoCam::Bolsao, "Bolsão", "Esvazia um rebaixo. Escolha a face do fundo."),
            (AcaoCam::Furar, "Furação", "Fura com broca. Escolha a parede do furo."),
            (AcaoCam::Contorno, "Contorno", "Corta em volta da peça. Escolha a face com o contorno."),
            (AcaoCam::Superficie, "Superfície 3D", "Acaba superfície curva com ponta esférica. Sem seleção, faz a peça inteira."),
            (AcaoCam::Corte2d, "Corte 2D", "Laser ou plasma em chapa. Escolha a face da chapa."),
        ] {
            if ui.button(tr(nome)).on_hover_text(tr(dica)).clicked() {
                quer = Some(a);
                ui.close();
            }
        }
    }).response.on_hover_text(tr("Acrescenta um corte à lista. O que estiver selecionado no 3D já entra."));
    quer
}

fn operacoes(ui: &mut egui::Ui, c: &mut Cam, e: &mut Estado, lib: &Biblioteca, tem_selecao: bool, ped: &mut PedidoOp) -> bool {
    let mut m = false;
    if c.operacoes.is_empty() {
        ui.label(RichText::new(tr("Comece por aqui")).strong());
        for t in [
            "1. Se o bloco tem sobra em cima, use Faceamento: ele não pede seleção.",
            "2. Clique no fundo de um rebaixo e use Bolsão, ou na parede de um furo e use Furação.",
            "3. Por último, clique no topo da peça e use Contorno para soltar a peça do bloco.",
        ] {
            ui.label(tr(t));
        }
        ui.add_space(4.);
        ped.nova = botao_nova(ui);
        return false;
    }
    fraco(ui, "A máquina faz as operações de cima para baixo.");
    let (mut tirar, mut mover) = (None, None);
    let n = c.operacoes.len();
    for (i, o) in c.operacoes.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            m |= ui.checkbox(&mut o.ativa, "").on_hover_text(tr("Desligada, a operação fica na lista e não entra no programa.")).changed();
            let (cor, simbolo, dica) = cor_do_estado(estado(o, &e.atuais, e.programa.as_deref()), ui);
            let erro = e.em_dia() && e.programa.as_ref().is_some_and(|p| p.graves().any(|x| x.op == Some(o.id)));
            let (cor, simbolo, dica) = if erro { (crate::theme::st_err(), "✖", "Tem erro grave: veja a lista na etapa G-code.") } else { (cor, simbolo, dica) };
            ui.label(RichText::new(simbolo).color(cor).strong()).on_hover_text(tr(dica));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("✕").on_hover_text(tr("Apagar esta operação")).clicked() {
                    tirar = Some(i);
                }
                if ui.add_enabled(i + 1 < n, egui::Button::new("↓").small()).on_hover_text(tr("Fazer depois")).clicked() {
                    mover = Some((i, i + 1));
                }
                if ui.add_enabled(i > 0, egui::Button::new("↑").small()).on_hover_text(tr("Fazer antes")).clicked() {
                    mover = Some((i, i - 1));
                }
                // o nome fica com o que sobra da linha e encurta com reticências
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let nome = format!("{}  ·  T{} {}", o.nome, o.ferramenta.numero, o.ferramenta.nome);
                    if ui.add(egui::Button::selectable(e.op == Some(o.id), nome.as_str()).truncate()).on_hover_text(nome.as_str()).clicked() {
                        e.op = if e.op == Some(o.id) { None } else { Some(o.id) };
                    }
                });
            });
        });
    }
    if let Some(i) = tirar {
        c.operacoes.remove(i);
        m = true;
    }
    if let Some((a, b)) = mover {
        c.operacoes.swap(a, b);
        m = true;
    }
    ped.nova = botao_nova(ui);
    ui.separator();
    let maq = c.maquina.clone();
    let Some(o) = c.operacoes.iter_mut().find(|o| Some(o.id) == e.op) else {
        fraco(ui, "Clique numa operação da lista para mudar a ferramenta e os valores.");
        return m;
    };
    m | editor(ui, o, e, lib, &maq, tem_selecao, ped)
}

fn editor(ui: &mut egui::Ui, o: &mut Operacao, e: &mut Estado, lib: &Biblioteca, maq: &Maquina, tem_selecao: bool, ped: &mut PedidoOp) -> bool {
    let mut m = false;
    ui.horizontal(|ui| {
        ui.add_sized([128., 18.], egui::Label::new(tr("Nome")));
        m |= ui.add(egui::TextEdit::singleline(&mut o.nome).desired_width(170.)).on_hover_text(tr("Nome da operação, que também vai no arquivo.")).changed();
    });
    let feixe = o.ferramenta.tipo == TipoFerramenta::Feixe;
    let superficie = matches!(o.tipo, TipoOp::Superficie { .. });
    if precisa_de_alvo(o) || superficie {
        ui.label(RichText::new(tr("O que cortar")).strong());
        let guia = match o.tipo {
            TipoOp::Furacao { .. } => "Clique na parede do furo, no 3D.",
            TipoOp::Bolsao => "Clique na face do fundo do rebaixo, no 3D.",
            TipoOp::Superficie { .. } => "Sem face escolhida, acaba a peça inteira. Para acabar só uma parte, clique nas faces no 3D.",
            _ => "Clique na face que tem o contorno, no 3D. Arestas em volta fechada também servem.",
        };
        if o.alvos.is_empty() {
            // na superfície é informação, não falta nada
            ui.label(if superficie { RichText::new(tr(guia)).small().weak() } else { RichText::new(tr(guia)).color(crate::theme::st_warn()) });
        }
        let geo = e.situacao.as_ref().map(|s| (fenkra_cam::preparo::montar(&s.cam.preparo, s.caixa), s.alvos.get(&o.id).cloned()));
        match geo {
            Some((mt, Some(Ok(g)))) if g.len() == o.alvos.len() => {
                let mut fora = None;
                for (i, a) in g.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("• {}", alvo_escrito(a, &mt))).small());
                        if ui.small_button("✕").on_hover_text(tr("Tirar da operação")).clicked() {
                            fora = Some(i);
                        }
                    });
                }
                if let Some(i) = fora {
                    o.alvos.remove(i);
                    m = true;
                }
            }
            Some((_, Some(Err(x)))) => {
                ui.label(RichText::new(format!("{} {x}", tr("A geometria escolhida se perdeu:"))).small().color(crate::theme::st_err()));
            }
            _ => {}
        }
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(tem_selecao, egui::Button::new(tr("Usar a seleção"))).on_hover_text(tr("Acrescenta as faces ou arestas selecionadas no 3D.")).on_disabled_hover_text(tr(guia)).clicked() {
                ped.usar_selecao = true;
            }
            if matches!(o.tipo, TipoOp::Furacao { .. }) && !o.alvos.is_empty() && ui.button(tr("Todos os furos iguais")).on_hover_text(tr("Acrescenta os furos da peça com o mesmo diâmetro e a mesma direção.")).clicked() {
                ped.furos_iguais = true;
            }
            if !o.alvos.is_empty() && ui.button(tr("Limpar")).on_hover_text(tr("Tira tudo para escolher de novo.")).clicked() {
                o.alvos.clear();
                m = true;
            }
        });
    }
    ui.add_space(2.);
    ui.label(RichText::new(tr("Ferramenta")).strong());
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("cam_ferramenta").width(crate::ui_ext::largura_lista(ui, 230.)).truncate().selected_text(format!("T{} {}", o.ferramenta.numero, o.ferramenta.nome)).show_ui(ui, |ui| {
            let furo = matches!(o.tipo, TipoOp::Furacao { .. });
            for f in lib.ferramentas.iter().filter(|f| match f.tipo {
                TipoFerramenta::Topo => !superficie,
                TipoFerramenta::Esferica => superficie,
                TipoFerramenta::Broca => furo,
                TipoFerramenta::Feixe => matches!(o.tipo, TipoOp::Contorno { .. }),
            }) {
                if ui.selectable_label(f.nome == o.ferramenta.nome, format!("T{} {}", f.numero, f.nome)).clicked() {
                    o.ferramenta = f.clone();
                    o.corte = f.corte;
                    o.corte.rpm = o.corte.rpm.clamp(maq.rpm_min, maq.rpm_max.max(maq.rpm_min));
                    if f.tipo == TipoFerramenta::Feixe {
                        o.sobrepasse = 0.;
                    }
                    m = true;
                }
            }
        }).response.on_hover_text(tr("Ferramenta da biblioteca. A operação guarda uma cópia: mexer na biblioteca depois não muda este programa."));
    });
    egui::CollapsingHeader::new(tr("Medidas da ferramenta")).id_salt("cam_fer").show(ui, |ui| {
        let f = &mut o.ferramenta;
        if feixe {
            m |= numero(ui, "Largura do corte", &mut f.diametro, 0.01, 0.01..=20., " mm", "Quanto material o feixe tira na largura. Meça num corte de teste. Exemplo: 0,2 mm no laser e 1,5 mm no plasma.");
        } else {
            m |= numero(ui, "Diâmetro", &mut f.diametro, 0.1, 0.05..=200., " mm", "Diâmetro que corta. Exemplo: 6 mm.");
            m |= numero(ui, "Comprimento de corte", &mut f.corte_util, 0.5, 0.1..=500., " mm", "Altura da parte que corta. Corte mais fundo que isso é bloqueado. Exemplo: 20 mm.");
            m |= numero(ui, "Diâmetro do cabo", &mut f.cabo_diametro, 0.1, 0.05..=200., " mm", "Diâmetro da haste acima do corte. Exemplo: 6 mm.");
            m |= numero(ui, "Fora do porta-ferramenta", &mut f.balanco, 0.5, 0.1..=500., " mm", "Da ponta até o porta-ferramenta. Exemplo: 35 mm.");
            m |= numero(ui, "Diâmetro do porta-ferramenta", &mut f.suporte_diametro, 0.5, 0.1..=300., " mm", "Diâmetro da pinça e da porca, para conferir se batem na peça. Exemplo: 28 mm.");
            if f.tipo == TipoFerramenta::Broca {
                m |= numero(ui, "Ângulo da ponta", &mut f.angulo_ponta, 1., 30.0..=180., "°", "Ângulo da ponta da broca. Exemplo: 118°.");
            } else {
                m |= marca(ui, "Corta no centro", &mut f.corta_centro, "Só a fresa que corta no centro pode descer reto. Na dúvida, deixe desligado.");
                m |= ui.horizontal(|ui| {
                    let dica = tr("Número de arestas de corte. Entra na sugestão de avanço. Exemplo: 2.");
                    ui.add_sized([128., 18.], egui::Label::new(tr("Dentes"))).on_hover_text(dica);
                    ui.add(dv(&mut f.dentes).speed(0.1).range(1..=20).dica(dica)).changed()
                }).inner;
            }
        }
        m |= ui.horizontal(|ui| {
            let dica = tr("Número da ferramenta na máquina, o T do programa. Exemplo: 1.");
            ui.add_sized([128., 18.], egui::Label::new(tr("Número T"))).on_hover_text(dica);
            ui.add(dv(&mut f.numero).speed(0.1).range(1..=999).dica(dica)).changed()
        }).inner;
        if let Err(x) = validar(f) {
            ui.label(RichText::new(crate::i18n::tr_msg(&x).to_string()).small().color(crate::theme::st_err()));
        }
    });
    ui.add_space(2.);
    ui.label(RichText::new(tr("Corte")).strong());
    if feixe {
        m |= numero(ui, "Potência (S)", &mut o.corte.rpm, 10., 0.0..=100000., "", "Valor de S que a máquina espera. Em muitas, 1000 é a potência cheia.");
    } else {
        ui.horizontal(|ui| {
            let dica = tr("Calcula rotação, avanço e passe de partida para o material. São valores conservadores: ouça a máquina e ajuste.");
            egui::ComboBox::from_id_salt("cam_material").selected_text(lib.materiais.get(e.material).map_or("", |x| tr_material(&x.nome))).show_ui(ui, |ui| {
                for (i, x) in lib.materiais.iter().enumerate() {
                    ui.selectable_value(&mut e.material, i, tr_material(&x.nome));
                }
            }).response.on_hover_text(dica);
            if ui.button(tr("Sugerir valores")).on_hover_text(dica).clicked() {
                if let Some(x) = lib.materiais.get(e.material) {
                    o.corte = sugerir(x, &o.ferramenta, maq);
                    m = true;
                }
            }
        });
        m |= numero(ui, "Rotação", &mut o.corte.rpm, 50., 1.0..=100000., " rpm", "Voltas por minuto do fuso. Exemplo: 10000 rpm para fresa de 6 em madeira.");
    }
    m |= numero(ui, "Avanço", &mut o.corte.avanco, 10., 1.0..=100000., " mm/min", "Velocidade da ferramenta cortando para os lados. Exemplo: 600 mm/min.");
    if !feixe {
        m |= numero(ui, "Avanço de descida", &mut o.corte.avanco_z, 5., 1.0..=100000., " mm/min", "Velocidade cortando para baixo, mais lenta que para os lados. Exemplo: 150 mm/min.");
        if !matches!(o.tipo, TipoOp::Furacao { .. }) {
            m |= numero(ui, "Passe em Z", &mut o.corte.passe_z, 0.05, 0.01..=100., " mm", "Quanto desce a cada volta. Exemplo: 1 mm. Menor é mais leve e mais demorado.");
        }
        if matches!(o.tipo, TipoOp::Bolsao | TipoOp::Faceamento { .. } | TipoOp::Superficie { camadas: true, .. }) {
            let mut pc = o.corte.passo_lateral * 100.;
            if numero(ui, "Passo lateral", &mut pc, 1., 5.0..=50., " %", "Quanto a ferramenta anda para o lado a cada passada, em parte do diâmetro. Exemplo: 40 %.") {
                o.corte.passo_lateral = pc / 100.;
                m = true;
            }
        }
    }
    match &mut o.tipo {
        TipoOp::Faceamento { ao_longo_de_y } => m |= escolha(ui, "Direção das faixas", ao_longo_de_y, &[(false, "Ao longo de X"), (true, "Ao longo de Y")], "Direção em que a fresa vai e volta. Use a mais comprida do bloco."),
        TipoOp::Contorno { lado, aneis } => {
            m |= escolha(ui, "Lado da linha", lado, &[(Lado::Automatico, "Automático"), (Lado::Fora, "Por fora"), (Lado::Dentro, "Por dentro"), (Lado::Sobre, "Sobre a linha")], "Automático passa por fora do contorno de fora e por dentro dos recortes, para a peça sair na medida.");
            m |= escolha(ui, "Quais contornos", aneis, &[(Aneis::Todos, "Todos"), (Aneis::Externo, "Só o de fora"), (Aneis::Internos, "Só os recortes")], "Que linhas da face seguir. Exemplo: só o de fora, para soltar a peça do bloco.");
            let mut pontes = o.pontes as f64;
            if numero(ui, "Pontes de fixação", &mut pontes, 0.1, 0.0..=20.0, "", "Trechos que não são cortados até o fundo e seguram a peça na chapa. 0 = nenhuma; 4 costuma bastar.") {
                o.pontes = pontes.round() as u32;
                m = true;
            }
            if o.pontes > 0 {
                m |= numero(ui, "Largura da ponte", &mut o.ponte_largura, 0.1, 0.2..=100., " mm", "Material que sobra em cada ponte, ao longo do contorno.");
                if !feixe {
                    m |= numero(ui, "Altura da ponte", &mut o.ponte_altura, 0.1, 0.1..=50., " mm", "Do fundo da peça para cima. A ponte é quebrada ou cortada à mão depois.");
                }
            }
        }
        TipoOp::Furacao { bicada, ponta_alem } => {
            let mut liga = bicada.is_some();
            if marca(ui, "Quebrar o cavaco", &mut liga, "A broca desce um pouco, sobe para soltar o cavaco e volta. Use em furo mais fundo que três diâmetros.") {
                *bicada = liga.then_some(o.ferramenta.diametro);
                m = true;
            }
            if let Some(q) = bicada.as_mut() {
                m |= numero(ui, "Descer por vez", q, 0.1, 0.1..=100., " mm", "Quanto desce antes de subir. Exemplo: o diâmetro da broca.");
            }
            m |= marca(ui, "Diâmetro cheio até o fundo", ponta_alem, "No furo cego, a ponta da broca passa do fundo para a parede sair inteira. Confira se há material embaixo.");
        }
        TipoOp::Bolsao => {}
        TipoOp::Superficie { crista, ao_longo_de_y, camadas } => {
            m |= numero(ui, "Altura de crista", crista, 0.005, 0.001..=5., " mm", "Altura dos riscos que ficam entre um passe e outro. Menor é mais liso e mais demorado. Exemplo: 0,02 mm para acabar e 0,2 mm para conferir a forma.");
            let r = 0.5 * o.ferramenta.diametro;
            if *crista < r {
                ui.label(RichText::new(format!("{} {} mm", tr("Distância entre os passes no plano:"), mm(fenkra_cam::superficie::passo_da_crista(r, *crista)))).small().weak()).on_hover_text(tr("Na ladeira de lado os passes se aproximam sozinhos para manter a crista."));
            }
            m |= escolha(ui, "Direção das faixas", ao_longo_de_y, &[(false, "Ao longo de X"), (true, "Ao longo de Y")], "Direção em que a esfera vai e volta. Prefira a que sobe e desce a curva de frente.");
            m |= marca(ui, "Tirar em camadas antes", camadas, "Tira o material de cima em camadas que seguem a superfície, cada uma com o passe em Z. Desligue se outra operação já desbastou.");
        }
    }
    egui::CollapsingHeader::new(tr("Mais opções")).id_salt("cam_op_mais").show(ui, |ui| {
        let mut manual = matches!(o.fundo, Fundo::Profundidade(_));
        if !feixe {
            if marca(ui, "Digitar a profundidade", &mut manual, "Desligado, o fundo vem da peça. Ligado, conta do começo da operação para baixo.") {
                o.fundo = if manual { Fundo::Profundidade(1.) } else { Fundo::Automatico };
                m = true;
            }
            if let Fundo::Profundidade(d) = &mut o.fundo {
                m |= numero(ui, "Profundidade", d, 0.1, 0.01..=1000., " mm", "Do começo da operação até o fundo. Exemplo: 5 mm.");
            }
            let mut liga = o.inicio.is_some();
            if marca(ui, "Começar mais baixo", &mut liga, "Use quando o material de cima já foi tirado de outro jeito. Desligado, começa no topo do bloco ou no plano já faceado.") {
                o.inicio = liga.then_some(0.);
                m = true;
            }
            if let Some(z) = o.inicio.as_mut() {
                m |= numero(ui, "Abaixo do topo", z, 0.1, 0.0..=1000., " mm", "Quanto abaixo do topo do bloco a operação começa. Exemplo: 1 mm.");
            }
            if matches!(o.tipo, TipoOp::Contorno { .. } | TipoOp::Furacao { .. }) {
                m |= numero(ui, "Passar da base", &mut o.sobrepasse, 0.1, 0.0..=20., " mm", "Quanto passa da base da peça para não deixar rebarba. Ponha uma placa de sacrifício embaixo. Exemplo: 0,5 mm.");
            }
        }
        if superficie {
            m |= numero(ui, "Deixar na superfície", &mut o.sobremetal, 0.01, 0.0..=20., " mm", "Material que fica em toda a superfície para lixar ou polir depois. Exemplo: 0,1 mm; 0 já sai na medida.");
        }
        if matches!(o.tipo, TipoOp::Contorno { .. } | TipoOp::Bolsao) {
            m |= numero(ui, "Deixar na parede", &mut o.sobremetal, 0.01, 0.0..=20., " mm", "Material que fica na parede para um acabamento depois. Exemplo: 0,2 mm; 0 já sai na medida.");
            if !feixe {
                m |= escolha(ui, "Entrada no material", &mut o.entrada, &[(Entrada::Rampa, "Em rampa"), (Entrada::Espiral, "Em espiral"), (Entrada::Mergulho, "Reta para baixo")], "Como a fresa desce. Rampa e espiral poupam a ferramenta; descer reto só com fresa que corta no centro.");
                if o.entrada != Entrada::Mergulho {
                    m |= numero(ui, "Ângulo da descida", &mut o.angulo_rampa, 0.1, 0.5..=45., "°", "Inclinação da rampa ou da espiral. Exemplo: 3°.");
                }
                let mut c = o.concordante;
                if escolha(ui, "Sentido do corte", &mut c, &[(true, "Concordante"), (false, "Discordante")], "Concordante dá o melhor acabamento em máquina firme. Discordante, em máquina antiga com folga no fuso.") {
                    o.concordante = c;
                    m = true;
                }
            }
        }
        if feixe {
            m |= numero(ui, "Entrada fora da peça", &mut o.entrada_feixe, 0.1, 0.0..=50., " mm", "O feixe perfura fora da peça e entra nesta distância, para não marcar a borda. Exemplo: 3 mm.");
            m |= numero(ui, "Tempo de perfuração", &mut o.perfuracao, 0.05, 0.0..=30., " s", "Espera com o feixe parado para atravessar a chapa. Exemplo: 0,5 s.");
        }
    });
    m
}

// ------------------------------------------------------------------ etapas 3 e 4

/// Linha do tempo: um trecho por operação, risco vermelho onde há batida e o cursor. Clique ou arraste.
fn linha_do_tempo(ui: &mut egui::Ui, p: &Programa, t: f64) -> Option<f64> {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.), egui::Sense::click_and_drag());
    let resp = resp.on_hover_text(tr("Linha do tempo: clique ou arraste para ir a um instante. Cada trecho é uma operação; o risco na cor de erro é uma batida."));
    let total = p.simulacao.duracao().max(1e-9);
    let x = |t: f64| r.left() + r.width() * (t / total) as f32;
    let v = ui.visuals();
    let q = ui.painter();
    q.rect_filled(r, 3., v.extreme_bg_color);
    let acento = crate::theme::accent(v);
    let (mut ini, mut op, mut n) = (0., None, 0);
    let mut trecho = |a: f64, b: f64, op: Option<u32>| {
        if op.is_some() && b > a {
            q.rect_filled(Rect::from_x_y_ranges(x(a)..=x(b), r.top() + 6.0..=r.bottom() - 6.), 1., acento.gamma_multiply(if n % 2 == 0 { 0.55 } else { 0.3 }));
            n += 1;
        }
    };
    for (i, s) in p.simulacao.passos.iter().enumerate() {
        if s.op != op {
            let antes = if i == 0 { 0. } else { p.simulacao.passos[i - 1].fim };
            trecho(ini, antes, op);
            (ini, op) = (antes, s.op);
        }
    }
    trecho(ini, total, op);
    for e in &p.eventos {
        q.vline(x(e.t).clamp(r.left() + 1., r.right() - 1.), r.y_range(), egui::Stroke::new(2., crate::theme::st_err()));
    }
    q.vline(x(t), r.y_range(), egui::Stroke::new(2., v.strong_text_color()));
    let ir = resp.is_pointer_button_down_on() || resp.dragged() || resp.clicked();
    resp.interact_pointer_pos().filter(|_| ir).map(|m| f64::from((m.x - r.left()) / r.width()).clamp(0., 1.) * total)
}

/// Corte dentro da peça, no alto do resultado. Devolve se a pessoa pediu para ver.
fn destaque_da_invasao(ui: &mut egui::Ui, p: &Programa) -> bool {
    let c = &p.comparacao;
    if c.invasao <= 0. {
        return false;
    }
    let cor = crate::theme::st_err();
    egui::Frame::new().stroke(egui::Stroke::new(1.5, cor)).fill(cor.gamma_multiply(0.10)).inner_margin(8.).corner_radius(4.).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(format!("✖ {}: {} mm³", tr("Cortou demais"), mm((c.invasao * 10.).round() / 10.))).strong().size(16.).color(cor));
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{} {} mm.", tr("O corte entrou na peça até"), mm(c.invasao_max)));
            ui.button(tr("Ver em cores")).on_hover_text(tr("Mostra o resultado final com o corte a mais pintado.")).clicked()
        }).inner
    }).inner
}

/// Que caminho aparece no 3D: a operação em destaque, só ela, e os rápidos.
fn filtro_do_caminho(ui: &mut egui::Ui, ops: &[Operacao], e: &mut Estado) -> bool {
    let antes = (e.op, e.rep.so_ela, e.rep.rapidos);
    ui.horizontal(|ui| {
        let dica = tr("Operação com o caminho em destaque no 3D. As outras ficam mais finas e apagadas.");
        ui.label(tr("Caminho")).on_hover_text(dica);
        let atual = ops.iter().find(|o| Some(o.id) == e.op).map_or(tr("Todas"), |o| o.nome.as_str());
        egui::ComboBox::from_id_salt("cam_caminho").width(crate::ui_ext::largura_lista(ui, 150.)).truncate().selected_text(atual).show_ui(ui, |ui| {
            ui.selectable_value(&mut e.op, None, tr("Todas"));
            for o in ops.iter().filter(|o| o.ativa) {
                ui.selectable_value(&mut e.op, Some(o.id), o.nome.as_str());
            }
        }).response.on_hover_text(dica);
    });
    ui.horizontal_wrapped(|ui| {
        ui.add_enabled_ui(e.op.is_some(), |ui| marca(ui, "Só esta operação", &mut e.rep.so_ela, "Esconde o caminho das outras operações."));
        marca(ui, "Rápidos", &mut e.rep.rapidos, "Mostra o caminho sem corte, em linha tracejada.");
    });
    antes != (e.op, e.rep.so_ela, e.rep.rapidos)
}

fn simulacao(ui: &mut egui::Ui, ops: &[Operacao], e: &mut Estado) -> bool {
    let Some(p) = e.programa.clone().filter(|_| e.em_dia()) else { return false };
    let mut m = false;
    if destaque_da_invasao(ui, &p) {
        e.ir(f64::MAX);
        (e.rep.tocando, e.rep.comparar, m) = (false, true, true);
    }
    if let Some(t) = linha_do_tempo(ui, &p, e.rep.t) {
        e.ir(t);
        (e.rep.tocando, e.rep.comparar, m) = (false, false, true);
    }
    let fim = p.simulacao.duracao();
    let mut ir = None;
    ui.horizontal(|ui| {
        if ui.button("⏮").on_hover_text(tr("Voltar ao começo")).clicked() {
            ir = Some(0.);
        }
        if ui.button("⏪").on_hover_text(tr("Movimento anterior")).clicked() {
            let (i, _) = p.simulacao.em(e.rep.t);
            ir = Some(i.checked_sub(2).map_or(0., |k| p.simulacao.passos[k].fim));
        }
        let (rot, dica) = if e.rep.tocando { ("⏸", "Pausar") } else { ("▶", "Reproduzir") };
        if ui.add(egui::Button::new(RichText::new(rot).size(18.)).min_size(egui::vec2(38., 24.))).on_hover_text(tr(dica)).clicked() {
            if !e.rep.tocando && e.rep.t >= fim {
                e.ir(0.);
            }
            (e.rep.tocando, e.rep.comparar, m) = (!e.rep.tocando, false, true);
        }
        if ui.button("⏩").on_hover_text(tr("Próximo movimento")).clicked() {
            let (i, _) = p.simulacao.em(e.rep.t);
            let k = if p.simulacao.passos.get(i).is_some_and(|s| s.fim <= e.rep.t) { i + 1 } else { i };
            ir = Some(p.simulacao.passos.get(k).map_or(fim, |s| s.fim));
        }
        if ui.button("⏭").on_hover_text(tr("Ir para o fim")).clicked() {
            ir = Some(fim);
        }
        egui::ComboBox::from_id_salt("cam_vel").width(64.).selected_text(format!("{}×", e.rep.velocidade)).show_ui(ui, |ui| {
            for v in VELOCIDADES {
                ui.selectable_value(&mut e.rep.velocidade, v, format!("{v}×"));
            }
        }).response.on_hover_text(tr("Velocidade da reprodução. 1× é o tempo da máquina."));
    });
    if let Some(t) = ir {
        e.ir(t);
        (e.rep.tocando, e.rep.comparar, m) = (false, false, true);
    }
    ui.label(format!("{} / {}", tempo(e.rep.t), tempo(fim))).on_hover_text(tr("Tempo de movimento pelo avanço programado. Não conta pausas, aceleração nem troca de ferramenta: na máquina demora mais."));
    let (i, _) = p.simulacao.em(e.rep.t);
    let linha = p.simulacao.passos.get(i).or(p.simulacao.passos.last()).map_or(1, |s| s.linha);
    if let Some(s) = p.simulacao.passos.get(i) {
        let nome = s.op.and_then(|o| e.situacao.as_ref()?.cam.operacoes.iter().find(|x| x.id == o).map(|o| o.nome.clone())).unwrap_or_default();
        let z = p.simulacao.posicao(e.rep.t).unwrap_or_default();
        ui.label(RichText::new(format!("{nome}   X {}  Y {}  Z {}", mm(z[0]), mm(z[1]), mm(z[2]))).small());
    }
    trecho_do_codigo(ui, &p, linha);
    if let Some(x) = batida(&p, e.rep.t) {
        ui.label(RichText::new(format!("✖ {}", x.mensagem(tr))).color(crate::theme::st_err()).strong());
    }
    ui.horizontal_wrapped(|ui| {
        m |= marca(ui, "Parar na batida", &mut e.rep.parar, "A reprodução pausa no instante em que a ferramenta bate.");
        m |= marca(ui, "Ferramenta", &mut e.rep.ferramenta, "Mostra a ferramenta, o cabo e o porta-ferramenta.");
    });
    m |= filtro_do_caminho(ui, ops, e);
    ui.separator();
    ui.label(RichText::new(tr("Peça usinada × peça modelada")).strong());
    let c = &p.comparacao;
    m |= marca(ui, "Mostrar a comparação em cores", &mut e.rep.comparar, "Pinta o resultado final: na medida, material que sobrou e corte que entrou na peça.");
    if e.rep.comparar && m {
        e.ir(f64::MAX);
        e.rep.tocando = false;
    }
    for (cor, nome, v, h, dica) in [
        (crate::theme::st_err(), "Cortou demais", c.invasao, c.invasao_max, "Material tirado da peça: volume e maior profundidade. Tem de ser zero."),
        (crate::theme::st_warn(), "Sobrou", c.sobra, c.sobra_max, "Material que ficou sobre a peça: volume e maior altura. Canto de dentro sempre deixa um pouco, porque a fresa é redonda."),
    ] {
        ui.horizontal(|ui| {
            ui.label(RichText::new("■").color(cor));
            ui.label(format!("{}: {} mm³ · {} {} mm", tr(nome), mm((v * 10.).round() / 10.), tr("até"), mm(h)));
        }).response.on_hover_text(tr(dica));
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new("■").color(crate::theme::st_ok()));
        ui.label(tr("Na medida"));
    });
    ui.label(RichText::new(format!("{} {} cm³ · {} {} mm", tr("Tirado:"), mm((p.removido / 100.).round() / 10.), tr("célula de"), mm(p.resto.cel))).small().weak()).on_hover_text(tr("A comparação usa uma grade de quadradinhos deste tamanho. A conferência que bloqueia o arquivo é exata e não depende dela."));
    m
}

/// Problema grave em andamento no instante `t`.
pub fn batida(p: &Programa, t: f64) -> Option<&Problema> {
    let (i, _) = p.simulacao.em(t);
    let l = p.simulacao.passos.get(i)?.linha;
    p.graves().find(|x| x.linha == Some(l))
}

/// Instante em que a ferramenta passa mais perto do lugar do problema, na linha dele. Sem lugar escrito
/// na mensagem, o começo da linha.
fn instante_do_problema(p: &Programa, x: &Problema) -> Option<f64> {
    let l = x.linha?;
    let s = &p.simulacao;
    // um fio depois do começo: no próprio instante a linha em andamento ainda é a anterior
    let ini = s.instante(l)? + 1e-6;
    let n: Vec<f64> = x.args.iter().filter_map(|a| a.parse().ok()).collect();
    let (&[px, py, pz], 3) = (n.as_slice(), x.args.len()) else { return Some(ini) };
    let lugar = glam::DVec3::new(px, py, pz);
    let mut melhor = (f64::MAX, ini);
    for (i, q) in s.passos.iter().enumerate().filter(|(_, q)| q.linha == l) {
        let (a, d) = (glam::DVec3::from(q.a), glam::DVec3::from(q.b) - glam::DVec3::from(q.a));
        let k = if d.length_squared() > 0. { ((lugar - a).dot(d) / d.length_squared()).clamp(0., 1.) } else { 1. };
        let dist = (a + d * k).distance(lugar);
        if dist < melhor.0 {
            let de = if i == 0 { 0. } else { s.passos[i - 1].fim };
            melhor = (dist, (de + (q.fim - de) * k).max(de + 1e-6).min(q.fim));
        }
    }
    Some(melhor.1)
}

/// Cinco linhas do programa em volta da atual.
fn trecho_do_codigo(ui: &mut egui::Ui, p: &Programa, linha: u32) {
    let ini = (linha as usize).saturating_sub(3);
    egui::Frame::new().fill(ui.visuals().extreme_bg_color).inner_margin(4.).corner_radius(3.).show(ui, |ui| {
        ui.set_width(ui.available_width());
        for (i, l) in p.gcode.texto.lines().enumerate().skip(ini).take(5) {
            let aqui = i + 1 == linha as usize;
            let t = RichText::new(format!("{:>5}  {l}", i + 1)).monospace().small();
            ui.add(egui::Label::new(if aqui { t.strong().color(crate::theme::accent(ui.visuals())) } else { t.weak() }).truncate());
        }
    });
}

#[derive(PartialEq)]
enum PedidoG {
    Nada,
    Gravar,
    Ver(f64),
    Comparar,
    Redesenhar,
    IrPara(u32),
}

fn gcode(ui: &mut egui::Ui, c: &mut Cam, e: &mut Estado, lib: &Biblioteca, m: &mut bool) -> PedidoG {
    let mut ped = PedidoG::Nada;
    let programa = e.programa.clone().filter(|_| e.em_dia());
    if let Some(p) = &programa {
        let (g, a) = (p.graves().count(), p.problemas.iter().filter(|x| !x.grave).count());
        let (cor, t) = if g > 0 { (crate::theme::st_err(), "Não dá para gravar: resolva os erros.") } else if a > 0 { (crate::theme::st_warn(), "Pode gravar. Leia os avisos.") } else { (crate::theme::st_ok(), "Nenhum erro encontrado.") };
        ui.label(RichText::new(tr(t)).strong().color(cor));
        if destaque_da_invasao(ui, p) {
            ped = PedidoG::Comparar;
        }
        egui::ScrollArea::vertical().id_salt("cam_prob").max_height(200.).show(ui, |ui| {
            for x in &p.problemas {
                let nome = x.op.and_then(|o| c.operacoes.iter().find(|y| y.id == o)).map_or(String::new(), |o| format!("{}: ", o.nome));
                let linha = x.linha.map_or(String::new(), |l| format!(" ({} {l})", tr("linha")));
                let (s, cor) = if x.grave { ("✖", crate::theme::st_err()) } else { ("⚠", crate::theme::st_warn()) };
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(s).color(cor).strong());
                    // sublinha com o mouse em cima, como um link, na cor do texto
                    let t = RichText::new(format!("{nome}{}{linha}", x.mensagem(tr))).color(ui.visuals().text_color());
                    if ui.link(t).on_hover_text(tr("Clique para ver o lugar na simulação ou abrir a operação.")).clicked() {
                        ped = match (instante_do_problema(p, x), x.op) {
                            (Some(t), _) => PedidoG::Ver(t),
                            (None, Some(o)) => PedidoG::IrPara(o),
                            _ => PedidoG::Nada,
                        };
                    }
                });
            }
        });
        ui.label(format!("{} {} · {} {}", tr("Tempo"), tempo(p.tempo), p.gcode.texto.lines().count(), tr("linhas"))).on_hover_text(tr("Movimento e pausas. Não conta aceleração nem troca de ferramenta: na máquina demora mais."));
        for (id, t) in &p.tempo_da_op {
            if let Some(o) = c.operacoes.iter().find(|o| o.id == *id) {
                ui.label(RichText::new(format!("• {}: {}", o.nome, tempo(*t))).small().weak());
            }
        }
        if filtro_do_caminho(ui, &c.operacoes, e) {
            ped = PedidoG::Redesenhar;
        }
    }
    ui.add_space(4.);
    ui.horizontal(|ui| {
        ui.add_sized([128., 18.], egui::Label::new(tr("Formato")));
        egui::ComboBox::from_id_salt("cam_pos").width(crate::ui_ext::largura_lista(ui, 190.)).truncate().selected_text(c.pos.nome.clone()).show_ui(ui, |ui| {
            for x in &lib.pos {
                if ui.selectable_label(x.nome == c.pos.nome, &x.nome).clicked() {
                    c.pos = x.clone();
                    *m = true;
                }
            }
        }).response.on_hover_text(tr("Pós-processador: como o programa é escrito para a sua máquina."));
    });
    egui::CollapsingHeader::new(tr("Ajustar o formato")).id_salt("cam_pos_mais").show(ui, |ui| {
        let p = &mut c.pos;
        *m |= marca(ui, "Usar arcos (G2 e G3)", &mut p.arcos, "Desligue se a máquina não entende arcos: tudo sai em retas curtas.");
        *m |= marca(ui, "Numerar as linhas", &mut p.numerar, "Põe N10, N20… em cada linha. Algumas máquinas antigas pedem.");
        *m |= marca(ui, "Pausa em milissegundos", &mut p.pausa_ms, "Muda o P do G4. Leia o manual: errado, a pausa sai mil vezes maior ou menor.");
        *m |= escolha(ui, "Troca de ferramenta", &mut p.troca, &[(Troca::Manual, "Parar e trocar à mão"), (Troca::Trocador, "Trocador automático")], "À mão, o programa para em M0 e você troca e mede a ferramenta. Com trocador, sai T e M6.");
        *m |= numero(ui, "Espera do fuso", &mut p.espera_fuso, 0.5, 0.0..=60., " s", "Tempo para o fuso chegar na rotação. Exemplo: 3 s.");
        let dica = tr("Texto do começo e do fim do arquivo. Campos: {programa}, {maquina}, {aviso}, {bloco}, {ferramentas} e {z_seguro}. O aviso de segurança entra mesmo que você o tire.");
        for (r, t) in [("Começo do arquivo", &mut p.cabecalho), ("Fim do arquivo", &mut p.rodape)] {
            ui.label(tr(r));
            *m |= ui.add(egui::TextEdit::multiline(t).font(egui::TextStyle::Monospace).desired_rows(3).desired_width(f32::INFINITY)).on_hover_text(dica).changed();
        }
    });
    if let Some(p) = &programa {
        egui::CollapsingHeader::new(tr("Ver o arquivo")).id_salt("cam_ver").show(ui, |ui| {
            let ls: Vec<&str> = p.gcode.texto.lines().collect();
            egui::ScrollArea::both().id_salt("cam_txt").max_height(180.).show_rows(ui, 14., ls.len(), |ui, faixa| {
                for i in faixa {
                    ui.label(RichText::new(ls[i]).monospace().small());
                }
            });
        });
    }
    ui.add_space(4.);
    aviso(ui);
    let pode = programa.as_ref().is_some_and(|p| p.graves().next().is_none());
    let motivo = if programa.is_none() { "Calcule antes: a peça ou as operações mudaram." } else { "Há erro grave no programa: resolva para gravar." };
    if ui.add_enabled(pode, egui::Button::new(RichText::new(tr("Gravar G-code…")).strong()).min_size(egui::vec2(ui.available_width(), 28.))).on_hover_text(tr("Grava o arquivo que a máquina lê.")).on_disabled_hover_text(tr(motivo)).clicked() {
        ped = PedidoG::Gravar;
    }
    ped
}

/// Aviso de segurança, sempre à vista nas etapas de simulação e G-code.
pub(crate) fn aviso(ui: &mut egui::Ui) {
    let cor = crate::theme::st_warn();
    egui::Frame::new().stroke(egui::Stroke::new(1., cor)).inner_margin(6.).corner_radius(4.).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(tr("Simule na máquina, sem material, antes de cortar.")).strong().color(cor));
        ui.label(RichText::new(tr("Confira o zero, as garras e o comprimento da ferramenta. Esta simulação não conhece as garras nem a máquina.")).small());
    });
}

/// Painel da bancada.
pub fn painel(app: &mut App, ctx: &egui::Context, area: Rect) {
    use crate::paineis::{self, Encaixe, Parte};
    crate::torno_ui::painel(app, ctx, area);
    receber(app, ctx);
    if !com(|e| e.aberto) || app.sem_peca_em_edicao() {
        return;
    }
    atualizar(app);
    reproduzir(app, ctx);
    let posicao = app.settings.painel("cam", Encaixe::Direita);
    let mut c = cam_de(&app.open.doc);
    let lib = com(|e| e.biblioteca());
    let op = com(|e| e.op).and_then(|i| c.operacoes.iter().find(|o| o.id == i)).cloned();
    let selecao = op.as_ref().map(|o| escolhidos(app, &o.tipo)).unwrap_or_default();
    let ocupado = app.calculando();
    let (mut mudou, mut fechar, mut calc, mut cena) = (false, false, false, false);
    let mut ped = PedidoOp::default();
    let mut pedg = PedidoG::Nada;
    let saida = paineis::mostrar_bancada(ctx, area, "cam", tr("Usinagem").to_string(), posicao, |ui, parte| com(|e| {
        if parte == Parte::Corpo {
        // B601: as quatro etapas numa linha, com a mesma largura
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            ui.spacing_mut().button_padding.x = 2.;
            let w = (ui.available_width() - 6.) / ETAPAS.len() as f32;
            for (x, nome, dica) in ETAPAS {
                let b = egui::Button::selectable(e.etapa == x, RichText::new(tr(nome)).small()).min_size(egui::vec2(w, 26.));
                if ui.add(b).on_hover_text(tr(dica)).clicked() {
                    e.etapa = x;
                    cena = true;
                }
            }
        });
        ui.separator();
        if e.situacao.is_none() && !ocupado {
            ui.label(RichText::new(tr("Falta a peça")).strong());
            ui.label(tr("Modele ou abra uma peça sólida. A bancada lê as faces dela para criar os cortes."));
        } else {
            egui::ScrollArea::vertical().id_salt(("cam", e.etapa as u8)).max_height(f32::INFINITY).show(ui, |ui| match e.etapa {
                Etapa::Preparo => {
                    let s = e.situacao.take();
                    mudou |= preparo(ui, &mut c, &lib, s.as_ref());
                    e.situacao = s;
                }
                Etapa::Operacoes => {
                    let antes = e.op;
                    mudou |= operacoes(ui, &mut c, e, &lib, !selecao.is_empty(), &mut ped);
                    cena |= antes != e.op;
                }
                Etapa::Simular => {
                    cena |= simulacao(ui, &c.operacoes, e);
                    if !e.em_dia() {
                        ui.label(tr(if c.operacoes.is_empty() { "Ainda não há operação. Volte à etapa 2 e crie a primeira." } else { "Calcule para ver a ferramenta cortar." }));
                    }
                    ui.add_space(4.);
                    aviso(ui);
                }
                Etapa::Gcode => pedg = gcode(ui, &mut c, e, &lib, &mut mudou),
            });
        }
        return;
        }
        if let Some(x) = &e.lib_erro {
            ui.label(RichText::new(format!("{} {x}", tr("Biblioteca da pessoa não abriu; usando a de fábrica."))).small().color(crate::theme::st_warn()));
        }
        if let Some(x) = &e.falha {
            ui.label(RichText::new(crate::i18n::tr_msg(&x).to_string()).small().color(crate::theme::st_err()));
        }
        ui.horizontal(|ui| {
            if let Some(t) = &e.trabalho {
                ui.spinner();
                ui.label(tr("Calculando…"));
                if ui.button(tr("Cancelar")).on_hover_text(tr("Para o cálculo. Nada muda na peça.")).clicked() {
                    t.controle.cancelar();
                }
            } else {
                let ha = c.operacoes.iter().any(|o| o.ativa);
                let rot = if e.programa.is_some() && !e.em_dia() { "Calcular de novo" } else { "Calcular" };
                let r = ui.add_enabled_ui(ha && !ocupado, |ui| {
                    if e.em_dia() {
                        ui.button(tr(rot))
                    } else {
                        crate::barra_comando::botao_principal(ui, tr(rot).to_string(), 140.)
                    }
                }).inner;
                if r.on_hover_text(tr("Gera os caminhos, escreve o G-code, lê de volta e confere.")).on_disabled_hover_text(tr("Crie uma operação antes.")).clicked() {
                    calc = true;
                }
            }
            if ui.button(tr("Fechar")).on_hover_text(tr("Fecha o painel. As operações ficam na peça.")).clicked() {
                fechar = true;
            }
            ui.menu_button("⋯", |ui| {
                if ui.button(tr("Editar a biblioteca…")).on_hover_text(tr("Abre o arquivo de ferramentas, máquinas, materiais e formatos. É texto JSON; a primeira vez cria uma cópia da de fábrica.")).clicked() {
                    e.falha = abrir_biblioteca(&lib).err();
                    ui.close();
                }
                if ui.button(tr("Reler a biblioteca")).on_hover_text(tr("Use depois de mudar o arquivo.")).clicked() {
                    e.lib = None;
                    ui.close();
                }
            }).response.on_hover_text(tr("Biblioteca de ferramentas e máquinas"));
        });
        // abrir a simulação ou o G-code já calcula, sem mais um clique
        let auto = matches!(e.etapa, Etapa::Simular | Etapa::Gcode) && !e.em_dia() && e.trabalho.is_none() && e.falha.is_none() && !ocupado && e.situacao.is_some();
        // só com o ponteiro solto: arrastar um valor não dispara um cálculo por quadro
        calc |= auto && !mudou && c.operacoes.iter().any(|o| o.ativa) && !ctx.input(|i| i.pointer.any_down()) && !ctx.egui_wants_keyboard_input();
    }));
    if let Some(p) = saida.movido {
        app.settings.guardar_painel("cam", p);
    }
    // operação recém-criada sem geometria: o próximo clique que serve já entra
    let vazia = op.as_ref().is_some_and(|o| precisa_de_alvo(o) && o.alvos.is_empty());
    let na_lista = com(|e| e.etapa == Etapa::Operacoes);
    if let Some(o) = op.as_ref().filter(|_| na_lista && !selecao.is_empty() && (ped.usar_selecao || vazia)) {
        fixar_corpo(&mut c, &selecao);
        if let Some(x) = c.operacoes.iter_mut().find(|x| x.id == o.id) {
            for a in selecao {
                if !x.alvos.contains(&a) {
                    x.alvos.push(a);
                    mudou = true;
                }
            }
        }
    }
    if ped.furos_iguais {
        if let (Some(r), Some(x)) = (app.result.as_ref(), op.as_ref().and_then(|o| c.operacoes.iter_mut().find(|x| x.id == o.id))) {
            let v = x.alvos.first().map(|a| cam_geo::furos_iguais(r, a)).unwrap_or_default();
            if !v.is_empty() {
                x.alvos = v;
                mudou = true;
            }
        }
    }
    if mudou {
        com(|e| e.falha = None);
        gravar(app, c);
    }
    if let Some(a) = ped.nova {
        nova_operacao(app, a);
    }
    // na primeira simulação a vista se ajusta para a ferramenta inteira caber
    if com(|e| e.etapa == Etapa::Simular && e.em_dia() && !std::mem::replace(&mut e.enquadrado, true)) {
        app.fit_now();
    }
    match pedg {
        PedidoG::Nada => {}
        PedidoG::Gravar => gravar_arquivo(app),
        PedidoG::Redesenhar => cena = true,
        PedidoG::Comparar => com(|e| {
            e.etapa = Etapa::Simular;
            e.ir(f64::MAX);
            (e.rep.tocando, e.rep.comparar, cena) = (false, true, true);
        }),
        PedidoG::Ver(t) => {
            let caixa = com(|e| {
                e.etapa = Etapa::Simular;
                e.enquadrado = true;
                e.ir(t);
                (e.rep.tocando, e.rep.comparar) = (false, false);
                e.programa.as_ref().and_then(|p| crate::cam_cena::em_volta(p, t))
            });
            if let Some(b) = caixa {
                app.enquadrar_caixa(b);
            }
            cena = true;
        }
        PedidoG::IrPara(o) => com(|e| (e.etapa, e.op) = (Etapa::Operacoes, Some(o))),
    }
    if calc {
        calcular_agora(app, ctx);
    }
    if fechar {
        com(|e| {
            e.aberto = false;
            e.enquadrado = false;
            e.rep.tocando = false;
            if let Some(t) = &e.trabalho {
                t.controle.cancelar();
            }
        });
        cena = true;
    }
    app.scene_dirty |= cena;
}

/// Anda com a reprodução e para na batida ou no fim.
fn reproduzir(app: &mut App, ctx: &egui::Context) {
    let dt = f64::from(ctx.input(|i| i.stable_dt)).min(0.1);
    let andou = com(|e| {
        if !e.rep.tocando || e.etapa != Etapa::Simular {
            return false;
        }
        let Some(p) = e.programa.clone().filter(|_| e.em_dia()) else {
            e.rep.tocando = false;
            return false;
        };
        let de = e.rep.t;
        let mut ate = de + dt * e.rep.velocidade;
        if let Some(x) = p.eventos.iter().find(|x| e.rep.parar && x.t + 1e-6 > de && x.t < ate) {
            // um fio depois do começo: o movimento que bate é o que está na tela
            ate = x.t + 1e-4;
            // já parado aqui, segue em frente
            if de < ate - 1e-9 {
                e.rep.tocando = false;
            } else {
                ate = de + dt * e.rep.velocidade;
            }
        }
        e.ir(ate);
        if e.rep.t >= p.simulacao.duracao() {
            e.rep.tocando = false;
        }
        true
    });
    if andou {
        app.scene_dirty = true;
        ctx.request_repaint();
    }
}

/// Grava o arquivo, passando de novo pela porta de `fenkra_cam::exportar`.
fn gravar_arquivo(app: &mut App) {
    if app.calculando() {
        return app.toast(tr("Espere a peça terminar de calcular."), true);
    }
    // relê a peça agora: nada entre o clique e o arquivo pode ter mudado
    let atuais = situacao(app).as_ref().map(assinaturas).unwrap_or_default();
    let c = cam_de(&app.open.doc);
    let Some(p) = com(|e| e.programa.clone()) else { return };
    let texto = match exportar(&p, &atuais, &c) {
        Ok(t) => t,
        Err(v) => return app.toast(v.first().map_or(String::new(), |x| x.mensagem(tr)), true),
    };
    let ext = if c.pos.extensao.is_empty() { "nc" } else { &c.pos.extensao };
    let demo = std::env::var("FENKRA_DEMO_CAM_ARQUIVO").ok().map(std::path::PathBuf::from);
    let Some(arq) = demo.or_else(|| crate::dialogo_dono::novo().add_filter("G-code", &[ext]).set_file_name(format!("{}.{ext}", app.open.doc.name)).save_file()) else { return };
    match std::fs::write(&arq, texto) {
        Ok(()) => app.toast(format!("{} {}", tr("G-code gravado. Rode primeiro sem material:"), arq.display()), false),
        Err(e) => app.toast(format!("{}: {e}", tr("Falha ao exportar")), true),
    }
}

/// Cria a cópia editável, se ainda não existe, e abre no programa padrão do sistema.
fn abrir_biblioteca(lib: &Biblioteca) -> Result<(), String> {
    let a = arquivo_da_biblioteca().ok_or("APPDATA")?;
    if !a.exists() {
        if let Some(p) = a.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        std::fs::write(&a, lib.para_json()).map_err(|e| e.to_string())?;
    }
    crate::app::abrir_no_sistema(&a).map_err(|e| e.to_string())
}

/// Nome do material da biblioteca de fábrica no idioma; o da pessoa fica como ela escreveu.
fn tr_material(n: &str) -> &str {
    ["MDF e compensado", "Acrílico", "Alumínio", "Aço baixo carbono"].into_iter().find(|x| *x == n).map_or(n, tr)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Todo texto fixo entre aspas depois de `chama` no código.
    fn textos<'a>(fonte: &'a str, chama: &str) -> Vec<&'a str> {
        let mut v = vec![];
        for (i, _) in fonte.match_indices(chama) {
            let r = &fonte[i + chama.len()..];
            if let Some(r) = r.strip_prefix('"') {
                v.push(&r[..r.find('"').unwrap_or(0)]);
            }
        }
        v
    }

    #[test]
    fn todo_texto_da_bancada_tem_traducao() {
        let ui = include_str!("cam_ui.rs").split("#[cfg(test)]").next().unwrap();
        let mut faltam = vec![];
        for t in textos(ui, "tr(").into_iter().chain(textos(ui, "fraco(ui, ")) {
            if !crate::i18n::tem_traducao(t) {
                faltam.push(t.to_string());
            }
        }
        // rótulos, dicas e opções: qualquer frase do módulo com espaço ou acento
        for t in ui.split('"').skip(1).step_by(2).filter(|t| t.chars().next().is_some_and(|c| c.is_uppercase() || c.is_ascii_digit()) && t.contains(' ') && !t.contains('{')) {
            if !crate::i18n::tem_traducao(t) {
                faltam.push(t.to_string());
            }
        }
        // problemas do cálculo
        for f in [include_str!("../../fenkra-cam/src/operacoes.rs"), include_str!("../../fenkra-cam/src/verifica.rs"), include_str!("../../fenkra-cam/src/programa.rs"), include_str!("../../fenkra-cam/src/interprete.rs")] {
            for t in f.split('"').skip(1).step_by(2).filter(|t| t.ends_with('.') && t.contains(' ')) {
                if !crate::i18n::tem_traducao(t) {
                    faltam.push(t.to_string());
                }
            }
        }
        faltam.sort();
        faltam.dedup();
        assert!(faltam.is_empty(), "sem tradução: {faltam:#?}");
    }

    #[test]
    fn ferramenta_escolhida_combina_com_a_operacao_e_com_a_maquina() {
        let l = Biblioteca::default();
        let m = &l.maquinas[0];
        assert_eq!(ferramenta_para(&l, AcaoCam::Furar, Some(5.), m).diametro, 5.);
        assert_eq!(ferramenta_para(&l, AcaoCam::Furar, Some(8.5), m).diametro, 8.);
        assert_eq!(ferramenta_para(&l, AcaoCam::Facear, None, m).diametro, 20.);
        assert!(ferramenta_para(&l, AcaoCam::Facear, None, m).corte.rpm >= m.rpm_min);
        assert_eq!(ferramenta_para(&l, AcaoCam::Corte2d, None, &l.maquinas[2]).tipo, TipoFerramenta::Feixe);
    }

    #[test]
    fn erro_clicado_leva_ao_ponto_e_a_linha() {
        if !fenkra_kernel::AVAILABLE {
            return; // sem o OpenCASCADE não há sólido para conferir
        }
        // peça de exemplo com o porta-ferramenta curto: bate no bolsão
        let p = crate::cam_demo::programa_com_erro();
        let x = p.graves().find(|x| x.codigo == fenkra_cam::Codigo::CaboNoMaterial).expect("tinha de bater");
        let t = instante_do_problema(&p, x).unwrap();
        let (i, _) = p.simulacao.em(t);
        assert_eq!(Some(p.simulacao.passos[i].linha), x.linha);
        let q = p.simulacao.posicao(t).unwrap();
        let quer: Vec<f64> = x.args.iter().map(|a| a.parse().unwrap()).collect();
        assert!((0..3).all(|k| (q[k] - quer[k]).abs() < 0.02), "{q:?} x {quer:?}");
        assert_eq!(batida(&p, t), Some(x), "a marca da batida aparece ali");
    }

    #[test]
    fn tempo_legivel() {
        assert_eq!((tempo(42.), tempo(130.), tempo(3720.)), ("42 s".into(), "2 min 10 s".into(), "1 h 02 min".into()));
    }
}
