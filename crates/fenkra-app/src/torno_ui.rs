// SPDX-License-Identifier: LGPL-2.1-or-later
//! Torneamento (B587): painel próprio na bancada Usinagem, com as mesmas quatro etapas da fresa. O
//! cálculo é de `fenkra_cam::torno`, numa thread e cancelável; o que a pessoa define fica em
//! `Document::cam` e entra no desfazer.

use crate::app::App;
use crate::cam_ui::{aviso, cam_de, escolha, fraco, gravar, marca, mm, numero, tempo, AcaoCam, Etapa, ANGULO, DESVIO, ETAPAS, VELOCIDADES};
use crate::i18n::tr;
use crate::picking::Pick;
use crate::ui_ext::dv;
use eframe::egui::{self, Rect, RichText};
use fenkra_cam::torno::{assinatura, calcular, exportar, MontadoTorno, ProgramaTorno, SituacaoTorno};
use fenkra_cam::{MalhaPeca, Problema};
use fenkra_core::cam::{AlvoCam, AlvoGeo, EixoFerramenta};
use fenkra_core::torno::*;
use fenkra_core::trabalho::Controle;
use fenkra_solidos::cam_geo;
use std::cell::RefCell;
use std::sync::{mpsc, Arc};

type Saida = Result<Option<Result<ProgramaTorno, Problema>>, String>;

struct Trabalho {
    rx: mpsc::Receiver<Saida>,
    controle: Controle,
}

pub struct Estado {
    pub aberto: bool,
    pub etapa: Etapa,
    op: Option<u32>,
    situacao: Option<SituacaoTorno>,
    atual: String,
    lido: Option<(u64, Torno, String)>,
    pub programa: Option<Arc<ProgramaTorno>>,
    trabalho: Option<Trabalho>,
    falha: Option<String>,
    /// posição no tempo da reprodução (s)
    pub t: f64,
    tocando: bool,
    velocidade: f64,
    pub caminho: bool,
    tocar: bool,
    enquadrado: bool,
    /// desenvolvimento: fração do tempo a mostrar quando o cálculo chegar
    demo: Option<f64>,
}

impl Default for Estado {
    fn default() -> Self {
        Estado { aberto: false, etapa: Etapa::Preparo, op: None, situacao: None, atual: String::new(), lido: None, programa: None, trabalho: None, falha: None, t: 0., tocando: false, velocidade: 16., caminho: true, tocar: false, enquadrado: false, demo: None }
    }
}

thread_local! {
    static ST: RefCell<Estado> = RefCell::new(Estado::default());
}

pub fn com<R>(f: impl FnOnce(&mut Estado) -> R) -> R {
    ST.with(|s| f(&mut s.borrow_mut()))
}

impl Estado {
    /// O programa vale para a peça como ela está agora?
    pub fn em_dia(&self) -> bool {
        self.programa.as_ref().is_some_and(|p| p.assinatura == self.atual && !self.atual.is_empty())
    }
    /// Barra e castanha para desenhar: só existem depois do primeiro cálculo com esta preparação.
    pub fn montado(&self) -> Option<MontadoTorno> {
        self.programa.as_ref().filter(|_| self.em_dia()).map(|p| p.montado)
    }
}

pub fn aberto() -> bool {
    com(|e| e.aberto)
}

/// Fecha o painel e para o que estiver rodando; as operações ficam na peça.
pub fn fechar() {
    com(|e| {
        e.aberto = false;
        e.tocando = false;
        e.enquadrado = false;
        if let Some(t) = &e.trabalho {
            t.controle.cancelar();
        }
    });
}

/// Dados da peça; sem eles, o padrão com a ponta livre sugerida pelos cilindros da peça.
fn torno_de(app: &App) -> Torno {
    if let Some(t) = app.open.doc.cam.as_ref().and_then(|c| c.torno.clone()) {
        return t;
    }
    let lado = app.result.as_ref().and_then(|r| cam_geo::corpo(r, None)).and_then(cam_geo::lado_de_torno);
    Torno { eixo: lado.unwrap_or_default(), ..Default::default() }
}

fn guardar(app: &mut App, t: Torno) {
    let mut c = cam_de(&app.open.doc);
    c.torno = Some(t);
    gravar(app, c);
}

fn situacao(app: &App) -> Option<SituacaoTorno> {
    let r = app.result.as_ref()?;
    let torno = torno_de(app);
    let b = cam_geo::corpo(r, torno.coletor)?;
    let centro = cam_geo::eixo_de_torno(b, torno.eixo.eixos()[2]).map_err(crate::app::loc);
    let alvos = torno.operacoes.iter().filter_map(|o| {
        let a = o.alvo.as_ref()?;
        let g = cam_geo::resolver(r, std::slice::from_ref(a)).map_err(crate::app::loc);
        Some((o.id, g.and_then(|v| v.into_iter().next().ok_or_else(|| tr("a face não foi encontrada").to_string()))))
    }).collect();
    Some(SituacaoTorno { nome: app.open.doc.name.clone(), centro, impressao: cam_geo::impressao(b), alvos, torno })
}

/// Face cilíndrica selecionada no 3D, para a rosca.
fn escolhida(app: &App) -> Option<AlvoCam> {
    let r = app.result.as_ref()?;
    let dono = torno_de(app).coletor;
    app.picks.iter().find_map(|p| match *p {
        Pick::Face { body, face, point, .. } => {
            let b = r.bodies.get(body).filter(|b| dono.is_none_or(|d| d == b.collector))?;
            (b.mesh.face_info.get(face)?.kind == 1).then(|| AlvoCam::Face { coletor: b.collector, chave: b.face_key(face), ponto: point.map(f64::from) })
        }
        _ => None,
    })
}

/// Botão da barra, ou a etapa pedida com o painel aberto.
pub fn acionar(app: &mut App, a: AcaoCam) {
    com(|e| {
        e.aberto = true;
        e.falha = None;
        e.etapa = match a {
            AcaoCam::Simular => Etapa::Simular,
            AcaoCam::Gcode => Etapa::Gcode,
            _ => Etapa::Preparo,
        };
        if a == AcaoCam::Simular {
            if e.em_dia() {
                (e.t, e.tocando) = (0., true);
            } else {
                e.tocar = true;
            }
        }
    });
    app.scene_dirty = true;
}

fn nome_livre(t: &Torno, base: &str) -> String {
    (1..).map(|n| format!("{base} {n}")).find(|n| !t.operacoes.iter().any(|o| o.nome == *n)).unwrap_or_default()
}

/// Acrescenta uma operação no fim, com a ferramenta de partida e um número T para cada tipo de ponta.
fn acrescentar(t: &mut Torno, k: TipoTorno) -> u32 {
    let id = t.proximo_id();
    let numero = match k {
        TipoTorno::Facear | TipoTorno::Desbaste => 1,
        TipoTorno::Acabamento => 2,
        TipoTorno::Canal => 3,
        TipoTorno::Rosca => 4,
    };
    let mut o = OpTorno::nova(id, &nome_livre(t, tr(k.rotulo())), k, numero);
    o.rpm = o.rpm.clamp(t.maquina.rpm_min, t.maquina.rpm_max.max(t.maquina.rpm_min));
    t.operacoes.push(o);
    id
}

pub fn calcular_agora(app: &mut App, ctx: &egui::Context) {
    if app.calculando() || com(|e| e.trabalho.is_some()) {
        return;
    }
    let Some(s) = situacao(app) else { return };
    let doc = app.open.doc.clone();
    let coletor = app.result.as_ref().and_then(|r| cam_geo::corpo(r, s.torno.coletor)).map(|b| b.collector);
    let controle = Controle::novo();
    let bandeira = controle.clone();
    let (tx, rx) = mpsc::channel();
    let acordar = ctx.clone();
    let nasceu = std::thread::Builder::new().name("torno".into()).spawn(move || {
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
    com(|e| {
        e.trabalho = None;
        match r {
            // sem isto o cálculo automático recomeçaria no quadro seguinte
            Ok(None) => e.falha = Some(tr("Cálculo cancelado. Use Calcular para refazer.").to_string()),
            Ok(Some(Err(x))) => e.falha = Some(x.mensagem(tr)),
            Err(x) => e.falha = Some(x),
            Ok(Some(Ok(p))) => {
                let fim = p.simulacao.duracao();
                (e.t, e.tocando) = (if e.tocar { 0. } else { e.demo.take().map_or(fim, |k| k * fim) }, e.tocar);
                e.tocar = false;
                e.programa = Some(Arc::new(p));
            }
        }
    });
    app.scene_dirty = true;
}

fn atualizar(app: &mut App) {
    if app.calculando() {
        return;
    }
    let t = torno_de(app);
    if com(|e| e.lido.as_ref().is_some_and(|(g, x, n)| *g == app.geracao() && *x == t && *n == app.open.doc.name)) {
        return;
    }
    let s = situacao(app);
    com(|e| {
        e.atual = s.as_ref().map(assinatura).unwrap_or_default();
        e.situacao = s;
        // o aviso era da peça de antes
        e.falha = None;
        e.lido = Some((app.geracao(), t, app.open.doc.name.clone()));
    });
    app.scene_dirty = true;
}

// ------------------------------------------------------------------ etapas

fn preparo(ui: &mut egui::Ui, t: &mut Torno, e: &Estado) -> bool {
    let mut m = false;
    fraco(ui, "Diga de que lado fica a ponta livre, o tamanho da barra e quanto a castanha segura. O zero é o centro da ponta livre da peça pronta.");
    ui.add_space(4.);
    let lados = EixoFerramenta::TODOS.map(|x| (x, x.rotulo()));
    m |= escolha(ui, "Ponta livre em", &mut t.eixo, &lados, "Lado do modelo em que a peça fica solta. A castanha segura do lado oposto. Exemplo: +X num eixo desenhado ao longo de X.");
    if let Some(Err(x)) = e.situacao.as_ref().map(|s| &s.centro) {
        ui.label(RichText::new(format!("{} {x}.", tr("Sem eixo de torno:"))).small().color(crate::theme::st_err()));
    }
    ui.add_space(4.);
    ui.label(RichText::new(tr("Barra")).strong());
    let mut medida = t.bruto.is_some();
    if marca(ui, "Digitar o diâmetro da barra", &mut medida, "Desligado, a barra é a peça mais a sobra. Ligado, use o diâmetro da barra que você tem.") {
        t.bruto = medida.then(|| e.programa.as_ref().map_or(50., |p| (2. * p.peca.raio + 2.).ceil()));
        m = true;
    }
    match t.bruto.as_mut() {
        Some(d) => m |= numero(ui, "Diâmetro da barra", d, 0.5, 0.5..=2000., " mm", "Diâmetro do material antes de tornear. Exemplo: 50,8 mm para barra de duas polegadas."),
        None => m |= numero(ui, "Sobra no raio", &mut t.sobra_raio, 0.1, 0.0..=200., " mm", "Material a mais em volta da peça, medido no raio. Exemplo: 1 mm."),
    }
    m |= numero(ui, "Sobra na ponta", &mut t.sobra_face, 0.1, 0.0..=200., " mm", "Material a mais na ponta livre, que o faceamento tira. Exemplo: 1 mm.");
    m |= numero(ui, "Barra atrás da peça", &mut t.sobra_tras, 0.5, 0.0..=2000., " mm", "Barra que passa do fim da peça para a castanha segurar. Exemplo: 30 mm; 0 quando a castanha segura a própria peça.");
    ui.add_space(4.);
    ui.label(RichText::new(tr("Castanha")).strong());
    m |= numero(ui, "Comprimento preso", &mut t.preso, 0.5, 0.5..=1000., " mm", "Quanto da barra fica dentro das castanhas. Exemplo: 25 mm.");
    m |= numero(ui, "Diâmetro da castanha", &mut t.castanha, 1., 5.0..=2000., " mm", "Maior diâmetro das castanhas, para conferir se a ferramenta bate nelas. Exemplo: 125 mm.");
    if let Some(p) = &e.programa.as_ref().filter(|_| e.em_dia()) {
        let q = &p.montado;
        ui.label(RichText::new(format!("{} Ø{} × {} mm · {} {} mm", tr("Barra:"), mm(2. * q.raio_bruto), mm(q.frente - q.tras), tr("para fora da castanha"), mm(q.frente - q.castanha_z))).small());
    }
    egui::CollapsingHeader::new(tr("Ajustes")).id_salt("torno_mais").show(ui, |ui| {
        m |= numero(ui, "Aproximação", &mut t.folga, 0.1, 0.5..=50., " mm", "Distância do material em que o rápido vira avanço de corte. Exemplo: 2 mm.");
        m |= numero(ui, "Tolerância", &mut t.tolerancia, 0.001, 0.001..=0.5, " mm", "Quanto o caminho pode se afastar da peça exata. Exemplo: 0,01 mm.");
    });
    egui::CollapsingHeader::new(tr("Medidas do torno")).id_salt("torno_maq").show(ui, |ui| {
        let q = &mut t.maquina;
        m |= ui.horizontal(|ui| {
            ui.add_sized([128., 18.], egui::Label::new(tr("Nome")));
            ui.add(egui::TextEdit::singleline(&mut q.nome).desired_width(170.)).on_hover_text(tr("Nome da máquina, que também vai no arquivo.")).changed()
        }).inner;
        m |= numero(ui, "Rotação mínima", &mut q.rpm_min, 10., 0.0..=100000., " rpm", "Menor rotação da placa. Exemplo: 50 rpm.");
        m |= numero(ui, "Rotação máxima", &mut q.rpm_max, 10., 1.0..=100000., " rpm", "Maior rotação da placa. Exemplo: 2500 rpm.");
        m |= numero(ui, "Avanço máximo", &mut q.avanco_max, 10., 1.0..=100000., " mm/min", "Maior avanço de corte. Exemplo: 2000 mm/min.");
        m |= numero(ui, "Rápido no X", &mut q.rapido[0], 10., 1.0..=200000., " mm/min", "Velocidade sem corte no raio, usada no tempo. Exemplo: 3000 mm/min.");
        m |= numero(ui, "Rápido no Z", &mut q.rapido[1], 10., 1.0..=200000., " mm/min", "Velocidade sem corte ao longo do eixo, usada no tempo. Exemplo: 5000 mm/min.");
    });
    m
}

const OPERACOES: [(TipoTorno, &str); 5] = [
    (TipoTorno::Facear, "Acerta a ponta livre. Costuma ser a primeira."),
    (TipoTorno::Desbaste, "Tira o grosso em passes ao longo do eixo."),
    (TipoTorno::Acabamento, "Uma volta fina pelo contorno inteiro."),
    (TipoTorno::Canal, "Abre os rebaixos que a ferramenta externa não alcança."),
    (TipoTorno::Rosca, "Rosca externa. Escolha a face cilíndrica no 3D."),
];

/// Lista e editor. Devolve se mudou; `usar` pede a face selecionada para a rosca aberta.
fn operacoes(ui: &mut egui::Ui, t: &mut Torno, e: &mut Estado, tem_face: bool, usar: &mut bool) -> bool {
    let mut m = false;
    if t.operacoes.is_empty() {
        ui.label(RichText::new(tr("Comece por aqui")).strong());
        ui.label(tr("A sequência comum faceia a ponta, desbasta e acaba o contorno. Depois acrescente canal e rosca, se a peça tiver."));
        if crate::barra_comando::botao_principal(ui, tr("Criar a sequência comum").to_string(), 200.).on_hover_text(tr("Cria faceamento, desbaste e acabamento com valores de partida.")).clicked() {
            for k in [TipoTorno::Facear, TipoTorno::Desbaste, TipoTorno::Acabamento] {
                acrescentar(t, k);
            }
            e.op = t.operacoes.get(1).map(|o| o.id);
            return true;
        }
    }
    let (mut tirar, mut mover) = (None, None);
    let n = t.operacoes.len();
    for (i, o) in t.operacoes.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            m |= ui.checkbox(&mut o.ativa, "").on_hover_text(tr("Desligada, a operação fica na lista e não entra no programa.")).changed();
            if e.em_dia() && e.programa.as_ref().is_some_and(|p| p.graves().any(|x| x.op == Some(o.id))) {
                ui.label(RichText::new("✖").color(crate::theme::st_err()).strong()).on_hover_text(tr("Tem erro grave: veja a lista na etapa G-code."));
            }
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
        t.operacoes.remove(i);
        m = true;
    }
    if let Some((a, b)) = mover {
        t.operacoes.swap(a, b);
        m = true;
    }
    ui.menu_button(RichText::new(tr("+ Operação")).strong(), |ui| {
        for (k, dica) in OPERACOES {
            if ui.button(tr(k.rotulo())).on_hover_text(tr(dica)).clicked() {
                e.op = Some(acrescentar(t, k));
                // a face já selecionada entra na rosca
                *usar |= k == TipoTorno::Rosca && tem_face;
                m = true;
                ui.close();
            }
        }
    }).response.on_hover_text(tr("Acrescenta uma operação no fim da lista."));
    ui.separator();
    let raio = e.programa.as_ref().map(|p| p.montado.raio_bruto);
    let geo = e.op.and_then(|i| e.situacao.as_ref()?.alvos.get(&i).cloned());
    let Some(o) = t.operacoes.iter_mut().find(|o| Some(o.id) == e.op) else {
        fraco(ui, "Clique numa operação da lista para mudar a ferramenta e os valores.");
        return m;
    };
    m | editor(ui, o, raio, geo, tem_face, usar)
}

fn editor(ui: &mut egui::Ui, o: &mut OpTorno, raio: Option<f64>, geo: Option<Result<AlvoGeo, String>>, tem_face: bool, usar: &mut bool) -> bool {
    let mut m = false;
    ui.horizontal(|ui| {
        ui.add_sized([128., 18.], egui::Label::new(tr("Nome")));
        m |= ui.add(egui::TextEdit::singleline(&mut o.nome).desired_width(170.)).on_hover_text(tr("Nome da operação, que também vai no arquivo.")).changed();
    });
    if o.tipo == TipoTorno::Rosca {
        ui.label(RichText::new(tr("Face da rosca")).strong());
        match (&o.alvo, geo) {
            (None, _) => {
                ui.label(RichText::new(tr("Clique na face cilíndrica externa, no 3D.")).color(crate::theme::st_warn()));
            }
            (_, Some(Ok(AlvoGeo::Cilindro { a, b, raio, .. }))) => {
                let l = (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt();
                ui.label(RichText::new(format!("• {} Ø{} × {} mm", tr("Cilindro externo"), mm(2. * raio), mm(l))).small());
            }
            (_, Some(Err(x))) => {
                ui.label(RichText::new(format!("{} {x}", tr("A geometria escolhida se perdeu:"))).small().color(crate::theme::st_err()));
            }
            _ => {}
        }
        *usar |= ui.add_enabled(tem_face, egui::Button::new(tr("Usar a seleção"))).on_hover_text(tr("Troca pela face selecionada no 3D.")).on_disabled_hover_text(tr("Clique na face cilíndrica externa, no 3D.")).clicked();
        m |= numero(ui, "Passo", &mut o.passo, 0.05, 0.05..=50., " mm", "Distância entre dois filetes. Exemplo: 1,5 mm numa M10 comum.");
        let mut parte = o.comprimento.is_some();
        if marca(ui, "Só parte da face", &mut parte, "Desligado, a rosca vai até o fim da face. Ligado, conta da ponta livre para dentro.") {
            o.comprimento = parte.then_some(20.);
            m = true;
        }
        if let Some(l) = o.comprimento.as_mut() {
            m |= numero(ui, "Comprimento da rosca", l, 0.5, 0.1..=5000., " mm", "Comprimento com filetes, a partir da ponta livre da face. Exemplo: 20 mm.");
        }
        m |= ui.horizontal(|ui| {
            let dica = tr("Em quantas vezes a rosca chega à altura cheia. Cada passada tira a mesma área. Exemplo: 6.");
            ui.add_sized([128., 18.], egui::Label::new(tr("Passadas"))).on_hover_text(dica);
            ui.add(dv(&mut o.passadas).speed(0.1).range(1..=60).dica(dica)).changed()
        }).inner;
        let mut manual = o.profundidade.is_some();
        if marca(ui, "Digitar a altura do filete", &mut manual, "Desligado, usa 0,6134 × passo, a altura do filete métrico externo no raio.") {
            o.profundidade = manual.then(|| (o.passo * 613.4).round() / 1000.);
            m = true;
        }
        if let Some(h) = o.profundidade.as_mut() {
            m |= numero(ui, "Altura do filete", h, 0.01, 0.01..=30., " mm", "Profundidade da rosca no raio. Exemplo: 0,92 mm no passo 1,5.");
        }
    }
    ui.add_space(2.);
    ui.label(RichText::new(tr("Ferramenta")).strong());
    {
        let f = &mut o.ferramenta;
        ui.horizontal(|ui| {
            let dica = tr("Número da ferramenta na máquina, o T do programa. Exemplo: 1.");
            ui.add_sized([128., 18.], egui::Label::new(tr("Número T"))).on_hover_text(dica);
            m |= ui.add(dv(&mut f.numero).speed(0.1).range(1..=99).dica(dica)).changed();
            m |= ui.add(egui::TextEdit::singleline(&mut f.nome).desired_width(120.)).on_hover_text(tr("Nome da ferramenta, que vai como comentário no arquivo.")).changed();
        });
        match f.tipo {
            TipoInserto::Externa => {
                m |= numero(ui, "Raio da ponta", &mut f.raio_ponta, 0.05, 0.05..=20., " mm", "Raio da pastilha. Está gravado no código dela: 08 é 0,8 mm. O caminho já desconta esse raio.");
                m |= numero(ui, "Desce até", &mut f.angulo_descida, 1., 1.0..=89., "°", "Quanto a aresta de trás deixa descer andando para a castanha. Exemplo: 5° na pastilha robusta, 30° ou mais na fina.");
            }
            TipoInserto::Canal => {
                m |= numero(ui, "Largura da lâmina", &mut f.largura, 0.1, 0.2..=50., " mm", "Largura que corta. Precisa caber no canal. Exemplo: 3 mm.");
                m |= numero(ui, "Alcance da lâmina", &mut f.alcance, 0.5, 0.1..=300., " mm", "Quanto a lâmina entra antes de o suporte encostar. Exemplo: 15 mm.");
            }
            TipoInserto::Rosca => m |= numero(ui, "Largura da pastilha", &mut f.largura, 0.1, 0.2..=50., " mm", "Largura do V de 60°. Precisa ser maior que o filete. Exemplo: 3 mm."),
        }
    }
    ui.add_space(2.);
    ui.label(RichText::new(tr("Corte")).strong());
    m |= numero(ui, "Rotação", &mut o.rpm, 10., 1.0..=100000., " rpm", "Voltas por minuto da placa. Exemplo: 600 rpm. Veja abaixo a velocidade no diâmetro da barra e compare com a da caixa da pastilha.");
    if let Some(r) = raio {
        ui.label(RichText::new(format!("{} {} m/min", tr("Velocidade no diâmetro da barra:"), mm((std::f64::consts::TAU * r * o.rpm / 1000.).round()))).small().weak());
    }
    if o.tipo != TipoTorno::Rosca {
        m |= numero(ui, "Avanço por volta", &mut o.avanco, 0.01, 0.005..=5., " mm", "Quanto a ferramenta anda a cada volta. Exemplo: 0,2 mm no desbaste e 0,08 mm no acabamento.");
        if o.tipo != TipoTorno::Acabamento {
            m |= numero(ui, "Passe no raio", &mut o.passe, 0.05, 0.01..=50., " mm", "Profundidade de cada passe. Conta no raio: 1 mm tira 2 mm do diâmetro.");
        }
        m |= numero(ui, "Deixar material", &mut o.sobremetal, 0.01, 0.0..=20., " mm", "Material que fica para a próxima operação. Exemplo: 0,3 mm no desbaste e 0 no acabamento.");
    }
    if o.tipo == TipoTorno::Acabamento && o.ferramenta.raio_ponta > 0. {
        // altura teórica do risco: f² / 8r
        let h = 1000. * o.avanco * o.avanco / (8. * o.ferramenta.raio_ponta);
        ui.label(RichText::new(format!("{} {} µm", tr("Altura teórica dos riscos:"), mm((h * 100.).round() / 100.))).small().weak()).on_hover_text(tr("Só a marca do avanço com a ponta redonda. Vibração e desgaste aumentam."));
    }
    m
}

/// Problema grave em andamento no instante `t`.
pub fn batida(p: &ProgramaTorno, t: f64) -> Option<&Problema> {
    let l = p.simulacao.passos.get(p.simulacao.em(t).0)?.linha;
    p.graves().find(|x| x.linha == Some(l))
}

/// Tempo, material tirado e o que sobra contra a peça.
fn numeros(ui: &mut egui::Ui, p: &ProgramaTorno) {
    ui.label(format!("{} {} · {} {} cm³", tr("Tempo"), tempo(p.tempo), tr("Tirado:"), mm((p.removido / 10.).round() / 100.))).on_hover_text(tr("Movimento e pausas. Não conta aceleração nem troca de ferramenta: na máquina demora mais."));
    let c = &p.comparacao;
    for (cor, nome, v, h, dica) in [
        (crate::theme::st_err(), "Cortou demais", c.invasao, c.invasao_max, "Material tirado da peça: volume e maior profundidade. Tem de ser zero."),
        (crate::theme::st_warn(), "Sobrou", c.sobra, c.sobra_max, "Material que ficou sobre a peça. Canto de dentro sempre deixa um pouco, porque a ponta é redonda."),
    ] {
        // cor só quando há o que olhar
        let cor = if v > 0. { cor } else { crate::theme::st_ok() };
        ui.horizontal(|ui| {
            ui.label(RichText::new("■").color(cor));
            ui.label(format!("{}: {} mm³ · {} {} mm", tr(nome), mm((v * 10.).round() / 10.), tr("até"), mm(h)));
        }).response.on_hover_text(tr(dica));
    }
}

fn simulacao(ui: &mut egui::Ui, e: &mut Estado) -> bool {
    let Some(p) = e.programa.clone().filter(|_| e.em_dia()) else { return false };
    let mut m = false;
    let fim = p.simulacao.duracao();
    ui.spacing_mut().slider_width = (ui.available_width() - 12.).max(80.);
    if ui.add(crate::ui_ext::slider(&mut e.t, 0.0..=fim.max(1e-6)).show_value(false)).on_hover_text(tr("Arraste para ir a um instante do corte.")).changed() {
        (e.tocando, m) = (false, true);
    }
    ui.horizontal(|ui| {
        if ui.button("⏮").on_hover_text(tr("Voltar ao começo")).clicked() {
            (e.t, e.tocando, m) = (0., false, true);
        }
        let (rot, dica) = if e.tocando { ("⏸", "Pausar") } else { ("▶", "Reproduzir") };
        if ui.add(egui::Button::new(RichText::new(rot).size(18.)).min_size(egui::vec2(38., 24.))).on_hover_text(tr(dica)).clicked() {
            if !e.tocando && e.t >= fim {
                e.t = 0.;
            }
            (e.tocando, m) = (!e.tocando, true);
        }
        if ui.button("⏭").on_hover_text(tr("Ir para o fim")).clicked() {
            (e.t, e.tocando, m) = (fim, false, true);
        }
        egui::ComboBox::from_id_salt("torno_vel").width(64.).selected_text(format!("{}×", e.velocidade)).show_ui(ui, |ui| {
            for v in VELOCIDADES {
                ui.selectable_value(&mut e.velocidade, v, format!("{v}×"));
            }
        }).response.on_hover_text(tr("Velocidade da reprodução. 1× é o tempo da máquina."));
        ui.label(format!("{} / {}", tempo(e.t), tempo(fim)));
    });
    if let Some(x) = p.simulacao.passos.get(p.simulacao.em(e.t).0).or(p.simulacao.passos.last()) {
        let nome = x.op.and_then(|o| e.situacao.as_ref()?.torno.operacoes.iter().find(|y| y.id == o).map(|y| y.nome.clone())).unwrap_or_default();
        let q = p.simulacao.posicao(e.t).unwrap_or_default();
        ui.label(RichText::new(format!("{nome}   Ø{}  Z {}", mm(2. * q[1]), mm(q[0]))).small());
        if let Some(l) = p.gcode.texto.lines().nth(x.linha as usize - 1) {
            ui.label(RichText::new(format!("{:>5}  {l}", x.linha)).monospace().small().color(crate::theme::accent(ui.visuals())));
        }
    }
    if let Some(x) = batida(&p, e.t) {
        ui.label(RichText::new(format!("✖ {}", x.mensagem(tr))).color(crate::theme::st_err()).strong());
    }
    m |= marca(ui, "Mostrar o caminho", &mut e.caminho, "Linha cheia é corte; tracejada, deslocamento rápido.");
    ui.separator();
    ui.label(RichText::new(tr("Peça usinada × peça modelada")).strong());
    numeros(ui, &p);
    m
}

#[derive(PartialEq)]
enum Pedido {
    Nada,
    Gravar,
    Ver(f64),
    Abrir(u32),
}

fn gcode(ui: &mut egui::Ui, t: &mut Torno, e: &Estado, m: &mut bool) -> Pedido {
    let mut ped = Pedido::Nada;
    let programa = e.programa.clone().filter(|_| e.em_dia());
    if let Some(p) = &programa {
        let (g, a) = (p.graves().count(), p.problemas.iter().filter(|x| !x.grave).count());
        let (cor, txt) = if g > 0 { (crate::theme::st_err(), "Não dá para gravar: resolva os erros.") } else if a > 0 { (crate::theme::st_warn(), "Pode gravar. Leia os avisos.") } else { (crate::theme::st_ok(), "Nenhum erro encontrado.") };
        ui.label(RichText::new(tr(txt)).strong().color(cor));
        for x in &p.problemas {
            let nome = x.op.and_then(|o| t.operacoes.iter().find(|y| y.id == o)).map_or(String::new(), |o| format!("{}: ", o.nome));
            let linha = x.linha.map_or(String::new(), |l| format!(" ({} {l})", tr("linha")));
            let (s, cor) = if x.grave { ("✖", crate::theme::st_err()) } else { ("⚠", crate::theme::st_warn()) };
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(s).color(cor).strong());
                let texto = RichText::new(format!("{nome}{}{linha}", x.mensagem(tr))).color(ui.visuals().text_color());
                if ui.link(texto).on_hover_text(tr("Clique para ver o lugar na simulação ou abrir a operação.")).clicked() {
                    ped = match (x.linha.and_then(|l| p.simulacao.instante(l)), x.op) {
                        (Some(t), _) => Pedido::Ver(t + 1e-6),
                        (None, Some(o)) => Pedido::Abrir(o),
                        _ => Pedido::Nada,
                    };
                }
            });
        }
        numeros(ui, p);
        for (id, s) in &p.tempo_da_op {
            if let Some(o) = t.operacoes.iter().find(|o| o.id == *id) {
                ui.label(RichText::new(format!("• {}: {}", o.nome, tempo(*s))).small().weak());
            }
        }
    }
    egui::CollapsingHeader::new(tr("Ajustar o formato")).id_salt("torno_pos").show(ui, |ui| {
        let p = &mut t.pos;
        *m |= marca(ui, "X em diâmetro", &mut p.diametro, "Ligado, X20 é uma peça de 20 mm de diâmetro, como na maioria dos tornos. Desligado, X é o raio.");
        *m |= escolha(ui, "Rosca", &mut p.rosca, &[(PalavraRosca::G33K, "G33 com K"), (PalavraRosca::G32F, "G32 com F")], "Como a máquina pede a rosca. Veja no manual qual das duas ela entende.");
        *m |= escolha(ui, "Troca de ferramenta", &mut p.troca, &[(PalavraTroca::TM6, "T1 M6"), (PalavraTroca::Torre, "T0101")], "Como a máquina troca de ferramenta. A torre automática costuma usar quatro dígitos.");
        let dica = tr("Texto do começo e do fim do arquivo. Só entram códigos que o programa sabe conferir; o aviso de segurança entra sempre.");
        for (r, x) in [("Começo do arquivo", &mut p.cabecalho), ("Fim do arquivo", &mut p.rodape)] {
            ui.label(tr(r));
            *m |= ui.add(egui::TextEdit::multiline(x).font(egui::TextStyle::Monospace).desired_rows(2).desired_width(f32::INFINITY)).on_hover_text(dica).changed();
        }
    });
    if let Some(p) = &programa {
        egui::CollapsingHeader::new(tr("Ver o arquivo")).id_salt("torno_ver").show(ui, |ui| {
            let ls: Vec<&str> = p.gcode.texto.lines().collect();
            egui::ScrollArea::both().id_salt("torno_txt").max_height(180.).show_rows(ui, 14., ls.len(), |ui, faixa| {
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
        ped = Pedido::Gravar;
    }
    ped
}

pub fn painel(app: &mut App, ctx: &egui::Context, area: Rect) {
    use crate::paineis::{self, Encaixe, Parte};
    receber(app, ctx);
    if !aberto() || app.sem_peca_em_edicao() {
        return;
    }
    atualizar(app);
    reproduzir(app, ctx);
    let posicao = app.settings.painel("torno", Encaixe::Direita);
    let mut t = torno_de(app);
    let face = escolhida(app);
    let ocupado = app.calculando();
    let (mut mudou, mut fecha, mut calc, mut cena, mut usar) = (false, false, false, false, false);
    let mut ped = Pedido::Nada;
    let saida = paineis::mostrar_bancada(ctx, area, "torno", tr("Torneamento").to_string(), posicao, |ui, parte| com(|e| {
        if parte == Parte::Corpo {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                ui.spacing_mut().button_padding.x = 2.;
                let w = (ui.available_width() - 6.) / ETAPAS.len() as f32;
                for (x, nome, _) in ETAPAS {
                    if ui.add(egui::Button::selectable(e.etapa == x, RichText::new(tr(nome)).small()).min_size(egui::vec2(w, 26.))).clicked() {
                        e.etapa = x;
                        cena = true;
                    }
                }
            });
            ui.separator();
            if e.situacao.is_none() && !ocupado {
                ui.label(RichText::new(tr("Falta a peça")).strong());
                ui.label(tr("Modele ou abra uma peça redonda. O torno lê o contorno dela para criar os cortes."));
                return;
            }
            egui::ScrollArea::vertical().id_salt(("torno", e.etapa as u8)).max_height(f32::INFINITY).show(ui, |ui| match e.etapa {
                Etapa::Preparo => mudou |= preparo(ui, &mut t, e),
                Etapa::Operacoes => mudou |= operacoes(ui, &mut t, e, face.is_some(), &mut usar),
                Etapa::Simular => {
                    cena |= simulacao(ui, e);
                    if !e.em_dia() {
                        ui.label(tr(if t.operacoes.is_empty() { "Ainda não há operação. Volte à etapa 2 e crie a primeira." } else { "Calcule para ver a ferramenta cortar." }));
                    }
                    ui.add_space(4.);
                    aviso(ui);
                }
                Etapa::Gcode => ped = gcode(ui, &mut t, e, &mut mudou),
            });
            return;
        }
        if let Some(x) = &e.falha {
            ui.label(RichText::new(crate::i18n::tr_msg(&x).to_string()).small().color(crate::theme::st_err()));
        }
        ui.horizontal(|ui| {
            if let Some(x) = &e.trabalho {
                ui.spinner();
                ui.label(tr("Calculando…"));
                if ui.button(tr("Cancelar")).on_hover_text(tr("Para o cálculo. Nada muda na peça.")).clicked() {
                    x.controle.cancelar();
                }
            } else {
                let ha = t.operacoes.iter().any(|o| o.ativa);
                let rot = if e.programa.is_some() && !e.em_dia() { "Calcular de novo" } else { "Calcular" };
                let r = ui.add_enabled_ui(ha && !ocupado, |ui| if e.em_dia() { ui.button(tr(rot)) } else { crate::barra_comando::botao_principal(ui, tr(rot).to_string(), 140.) }).inner;
                calc |= r.on_hover_text(tr("Gera os caminhos, escreve o G-code, lê de volta e confere.")).on_disabled_hover_text(tr("Crie uma operação antes.")).clicked();
            }
            fecha |= ui.button(tr("Fechar")).on_hover_text(tr("Fecha o painel. As operações ficam na peça.")).clicked();
        });
        // a barra e a castanha saem do cálculo, que é rápido: ele roda sozinho com o ponteiro solto
        let auto = !e.em_dia() && e.trabalho.is_none() && e.falha.is_none() && !ocupado && e.situacao.is_some();
        calc |= auto && !mudou && !ctx.input(|i| i.pointer.any_down()) && !ctx.egui_wants_keyboard_input();
    }));
    if let Some(p) = saida.movido {
        app.settings.guardar_painel("torno", p);
    }
    // rosca recém-criada sem face: o próximo clique que serve já entra
    let na_lista = com(|e| e.etapa == Etapa::Operacoes);
    let aberta = com(|e| e.op);
    if let (true, Some(f), Some(o)) = (na_lista, face, t.operacoes.iter_mut().find(|o| Some(o.id) == aberta && o.tipo == TipoTorno::Rosca)) {
        if (usar || o.alvo.is_none()) && o.alvo.as_ref() != Some(&f) {
            o.alvo = Some(f);
            mudou = true;
        }
    }
    if mudou {
        com(|e| e.falha = None);
        guardar(app, t);
    }
    if com(|e| e.em_dia() && !std::mem::replace(&mut e.enquadrado, true)) {
        app.scene_dirty = true;
        app.fit_now();
    }
    match ped {
        Pedido::Nada => {}
        Pedido::Gravar => gravar_arquivo(app),
        Pedido::Ver(x) => com(|e| (e.etapa, e.t, e.tocando, cena) = (Etapa::Simular, x, false, true)),
        Pedido::Abrir(o) => com(|e| (e.etapa, e.op) = (Etapa::Operacoes, Some(o))),
    }
    if calc {
        calcular_agora(app, ctx);
    }
    if fecha {
        fechar();
        cena = true;
    }
    app.scene_dirty |= cena;
}

fn reproduzir(app: &mut App, ctx: &egui::Context) {
    let dt = f64::from(ctx.input(|i| i.stable_dt)).min(0.1);
    let andou = com(|e| {
        if !e.tocando || e.etapa != Etapa::Simular {
            return false;
        }
        let Some(p) = e.programa.clone().filter(|_| e.em_dia()) else {
            e.tocando = false;
            return false;
        };
        let (de, mut ate) = (e.t, e.t + dt * e.velocidade);
        // para no instante da batida; tocar de novo segue em frente
        if let Some(x) = p.eventos.iter().find(|x| x.t + 1e-4 > de + 1e-9 && x.t < ate) {
            ate = x.t + 1e-4;
            e.tocando = false;
        }
        e.t = ate.min(p.simulacao.duracao());
        e.tocando &= e.t < p.simulacao.duracao();
        true
    });
    if andou {
        app.scene_dirty = true;
        ctx.request_repaint();
    }
}

/// Grava o arquivo, passando de novo pela porta de `exportar`.
fn gravar_arquivo(app: &mut App) {
    if app.calculando() {
        return app.toast(tr("Espere a peça terminar de calcular."), true);
    }
    let atual = situacao(app).as_ref().map(assinatura).unwrap_or_default();
    let Some(p) = com(|e| e.programa.clone()) else { return };
    let texto = match exportar(&p, &atual) {
        Ok(t) => t,
        Err(v) => return app.toast(v.first().map_or(String::new(), |x| x.mensagem(tr)), true),
    };
    let ext = Some(torno_de(app).pos.extensao).filter(|x| !x.is_empty()).unwrap_or_else(|| "nc".into());
    let Some(arq) = crate::dialogo_dono::novo().add_filter("G-code", &[ext.as_str()]).set_file_name(format!("{}.{ext}", app.open.doc.name)).save_file() else { return };
    match std::fs::write(&arq, texto) {
        Ok(()) => app.toast(format!("{} {}", tr("G-code gravado. Rode primeiro sem material:"), arq.display()), false),
        Err(e) => app.toast(format!("{}: {e}", tr("Falha ao exportar")), true),
    }
}

// ------------------------------------------------------------------ peça de exemplo

pub const NOME: &str = "Eixo para tornear";

/// Eixo de Ø30 × 60 com ponta de Ø16 × 21 para rosca e alívio de Ø12 × 4, ao longo de X.
pub fn eixo_exemplo() -> fenkra_core::Document {
    use fenkra_core::sketch::Curve;
    use fenkra_core::{AxisRef, BoolOp, Document, FeatureKind, OriginAxis, OriginPlane, PlaneRef, Revolve, Sketch, SketchData};
    let mut d = Document::new(NOME);
    let mut data = SketchData::default();
    {
        let mut al = || d.alloc();
        let p: Vec<_> = [[0., 0.], [0., 15.], [35., 15.], [35., 6.], [39., 6.], [39., 8.], [60., 8.], [60., 0.]].iter().map(|q: &[f64; 2]| data.add_point(&mut al, q[0], q[1])).collect();
        for i in 0..p.len() {
            data.add_curve(&mut al, Curve::Line { a: p[i], b: p[(i + 1) % p.len()] }, false);
        }
    }
    let sketch = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    let giro = d.add_feature(FeatureKind::Revolve(Revolve { end: None, sketch, axis: AxisRef::Origin(OriginAxis::X), angle: "360".into(), symmetric: false, op: BoolOp::Add, thin: None, thin_side: 0, angle2: None, regioes: vec![] }));
    d.hide_consumed(giro);
    d
}

/// Faceamento, desbaste, acabamento, canal e rosca do eixo de exemplo.
pub fn torno_exemplo(d: &fenkra_core::Document) -> Torno {
    let r = fenkra_solidos::recompute(d);
    let mut t = Torno { eixo: EixoFerramenta::XMais, ..Default::default() };
    for k in TipoTorno::TODOS {
        acrescentar(&mut t, k);
    }
    if let (Some(o), Some(b)) = (t.operacoes.last_mut(), cam_geo::corpo(&r, None)) {
        o.passo = 2.;
        o.alvo = (0..b.mesh.face_info.len()).filter(|f| b.mesh.face_info[*f].kind == 1).map(|f| AlvoCam::Face { coletor: b.collector, chave: b.face_key(f), ponto: b.mesh.face_info[f].point }).find(|a| {
            matches!(cam_geo::resolver(&r, std::slice::from_ref(a)).as_deref(), Ok([AlvoGeo::Cilindro { raio, .. }]) if (raio - 8.).abs() < 1e-3)
        });
    }
    t
}

/// `FENKRA_DEMO_CAM=torno`, `torno_operacoes`, `torno_simular`, `torno_gcode` ou `torno_vazio`.
pub fn demo(app: &mut App, modo: &str) -> bool {
    let etapa = match modo {
        "torno" => Etapa::Preparo,
        "torno_operacoes" | "torno_vazio" => Etapa::Operacoes,
        "torno_simular" | "tornear" => Etapa::Simular,
        "torno_gcode" => Etapa::Gcode,
        _ => return false,
    };
    let mut d = eixo_exemplo();
    if modo != "torno_vazio" {
        let torno = torno_exemplo(&d);
        d.cam = Some(fenkra_core::cam::Cam { torno: Some(torno), ..Default::default() });
    }
    app.load_doc_pub(d, None);
    app.started = true;
    app.settings.bench = crate::settings::Bench::Cam;
    com(|e| *e = Estado { aberto: true, etapa, op: Some(5), demo: Some(0.45), ..Default::default() });
    true
}

/// Animação da dica: a barra inteira, o corte e a peça pronta. Devolve se já dá para fotografar.
pub fn quadro(u: f64) -> bool {
    com(|e| {
        let Some(p) = e.programa.clone().filter(|_| e.em_dia()) else { return false };
        (e.etapa, e.tocando, e.caminho) = (Etapa::Simular, false, false);
        e.t = ((u - 0.1) / 0.8).clamp(0., 1.) * p.simulacao.duracao();
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use fenkra_core::Document;

    /// O mesmo caminho do painel, sem janela.
    fn calcula(d: &Document) -> ProgramaTorno {
        let r = fenkra_solidos::recompute(d);
        let torno = d.cam.as_ref().and_then(|c| c.torno.clone()).unwrap();
        let b = cam_geo::corpo(&r, None).unwrap();
        let alvos = torno.operacoes.iter().filter_map(|o| Some((o.id, cam_geo::resolver(&r, std::slice::from_ref(o.alvo.as_ref()?)).map(|v| v[0].clone())))).collect();
        let s = SituacaoTorno { nome: d.name.clone(), centro: cam_geo::eixo_de_torno(b, torno.eixo.eixos()[2]), impressao: cam_geo::impressao(b), alvos, torno };
        let c = fenkra_solidos::corpo_malha::corpos_coloridos(d, DESVIO, ANGULO).unwrap();
        let tris = c.iter().flat_map(|c| &c.partes).flat_map(|(m, _)| m.tris.iter().map(|t| t.map(|i| m.pos[i as usize]))).collect();
        calcular(&s, &MalhaPeca { tris, desvio: DESVIO }, &|| false).unwrap().unwrap()
    }

    fn com_torno() -> Document {
        let mut d = eixo_exemplo();
        let torno = torno_exemplo(&d);
        d.cam = Some(fenkra_core::cam::Cam { torno: Some(torno), ..Default::default() });
        d
    }

    #[test]
    fn eixo_de_exemplo_tem_volume_e_caixa_da_conta() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let r = fenkra_solidos::recompute(&eixo_exemplo());
        let b = cam_geo::corpo(&r, None).unwrap();
        // π·(15²·35 + 6²·4 + 8²·21) = π·9363 = 29414,7
        assert!((b.mass.volume - std::f64::consts::PI * 9363.).abs() < 0.5, "{}", b.mass.volume);
        let [lo, hi] = cam_geo::caixa(b).unwrap();
        for (k, (a, z)) in [(0., 60.), (-15., 15.), (-15., 15.)].into_iter().enumerate() {
            assert!((lo[k] - a).abs() < 0.01 && (hi[k] - z).abs() < 0.01, "{lo:?} {hi:?}");
        }
        assert_eq!(cam_geo::lado_de_torno(b), Some(EixoFerramenta::XMais));
        let c = cam_geo::eixo_de_torno(b, [1., 0., 0.]).unwrap();
        assert!(c[1].hypot(c[2]) < 1e-3);
        assert!(cam_geo::eixo_de_torno(b, [0., 0., 1.]).is_err(), "nenhum cilindro nessa direção");
    }

    #[test]
    fn eixo_de_exemplo_torneado_confere_com_o_modelo() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let p = calcula(&com_torno());
        assert_eq!(p.graves().map(|x| x.mensagem(|t| t)).collect::<Vec<_>>(), Vec::<String>::new());
        assert_eq!(p.comparacao.invasao, 0.);
        assert!(p.comparacao.sobra_max < 0.45, "{:?}", p.comparacao);
        // a mesma conta de fenkra_cam::torno: π·6315 do contorno e 435 da rosca
        assert!((p.removido - (std::f64::consts::PI * 6315. + 435.)).abs() < 150., "{}", p.removido);
    }

    #[test]
    fn salva_abre_e_desfaz_o_torno() {
        let mut d = eixo_exemplo();
        let mut t = Torno::default();
        let id = acrescentar(&mut t, TipoTorno::Desbaste);
        assert_eq!((id, acrescentar(&mut t, TipoTorno::Desbaste)), (1, 2));
        assert_ne!(t.operacoes[0].nome, t.operacoes[1].nome);
        let antes = d.clone();
        d.cam = Some(fenkra_core::cam::Cam { torno: Some(t), ..Default::default() });
        let s = serde_json::to_string(&d).unwrap();
        assert_eq!(serde_json::from_str::<Document>(&s).unwrap(), d);
        let mut h = crate::historico::Historico::new(64);
        h.registrar(antes, &d);
        let (volta, _) = h.desfazer(d.clone()).unwrap();
        assert!(volta.cam.is_none(), "desfazer tira o torneamento");
        let (de_novo, _) = h.refazer(volta).unwrap();
        assert_eq!(de_novo.cam, d.cam);
    }

    #[test]
    fn todo_texto_do_torno_tem_traducao() {
        let mut faltam = vec![];
        for (f, so_frases) in [
            (include_str!("torno_ui.rs"), false),
            (include_str!("../../fenkra-cam/src/torno/mod.rs"), true),
            (include_str!("../../fenkra-cam/src/torno/caminho.rs"), true),
            (include_str!("../../fenkra-cam/src/torno/codigo.rs"), true),
        ] {
            let f = f.split("#[cfg(test)]").next().unwrap();
            for t in f.split('"').skip(1).step_by(2) {
                let frase = t.contains(' ') && !t.contains("{:") && t.chars().next().is_some_and(|c| c.is_uppercase() || (so_frases && c == '{'));
                if frase && (!so_frases || t.ends_with('.')) && !crate::i18n::tem_traducao(t) {
                    faltam.push(t.to_string());
                }
            }
        }
        for k in TipoTorno::TODOS {
            if !crate::i18n::tem_traducao(k.rotulo()) {
                faltam.push(k.rotulo().into());
            }
        }
        faltam.sort();
        faltam.dedup();
        assert!(faltam.is_empty(), "sem tradução: {faltam:#?}");
    }
}
