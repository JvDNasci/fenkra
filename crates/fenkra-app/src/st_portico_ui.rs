// SPDX-License-Identifier: LGPL-2.1-or-later
//! B114/B115: janela "Análise de pórtico". Os membros retos viram barras
//! (`fenkra_solidos::st_portico_doc`); aqui se marcam os apoios de cada nó, as cargas nos nós e nas
//! linhas e o peso próprio, que ficam guardados na peça. O resultado mostra, por barra, os maiores
//! esforços e a flecha, e no 3D o diagrama escolhido (N, V, M ou a deformada) desenhado sobre a barra,
//! os apoios e as cargas. A verificação pela NBR 8800 (B115) usa os mesmos esforços, e a das soldas (B631)
//! também: uma linha por cordão, com a cor do aproveitamento no 3D.

use fenkra_solidos::st_verifica_ligacao::{verificar_ligacoes, LigacaoVerificada};
use crate::app::App;
use crate::i18n::tr;
use crate::textos_envoltoria::mensagem;
use crate::render::Camera;
use eframe::egui::{self, RichText, Stroke};
use fenkra_core::Id;
use fenkra_solidos::st_portico::{Portico, Resultado};
use fenkra_solidos::st_portico_doc::{analisar_documento, secoes_aco, CasoPortico};
use fenkra_solidos::st_verifica_aco::{relatorio, verificar, Verificacao};
use fenkra_solidos::st_verifica_solda::{self as vs, SoldaVerificada};
use glam::Vec3;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Diagrama {
    Normal,
    Cortante,
    #[default]
    Momento,
    Deformada,
}

impl Diagrama {
    const TODOS: [Diagrama; 4] = [Diagrama::Normal, Diagrama::Cortante, Diagrama::Momento, Diagrama::Deformada];
    fn nome(self) -> &'static str {
        match self {
            Diagrama::Normal => "Normal (N)",
            Diagrama::Cortante => "Cortante (V)",
            Diagrama::Momento => "Momento (M)",
            Diagrama::Deformada => "Deformada",
        }
    }
}

type Analise = Result<(Portico, Vec<(Id, usize)>, Resultado), String>;

#[derive(Clone)]
struct Estado {
    aberta: bool,
    diagrama: Diagrama,
    /// nó e linha em edição
    no: usize,
    linha: usize,
    fy: f64,
    k: f64,
    verificar: bool,
    analise: Option<Arc<Analise>>,
    verif: Option<Arc<Vec<Verificacao>>>,
    chave: Option<(u64, CasoPortico, u64, u64)>,
    /// B631: eletrodo, lista calculada em outro fio e a linha destacada
    fw: f64,
    ver_soldas: bool,
    soldas: Option<Arc<OnceLock<Vec<SoldaVerificada>>>>,
    /// as ligações (placa de base, topo, emenda, cantoneira), no mesmo fio das soldas
    ligacoes: Option<Arc<OnceLock<Vec<LigacaoVerificada>>>>,
    chave_soldas: Option<(u64, CasoPortico, u64, u64)>,
    solda: Option<usize>,
    /// B636: a envoltória da plataforma (cargas, membros, conta e resultado)
    env: crate::st_envoltoria_ui::Estado,
}

impl Default for Estado {
    fn default() -> Self {
        Estado { aberta: false, diagrama: Diagrama::Momento, no: 0, linha: 0, fy: 250., k: 1., verificar: true, analise: None, verif: None, chave: None, fw: 485., ver_soldas: true, soldas: None, ligacoes: None, chave_soldas: None, solda: None, env: Default::default() }
    }
}

fn id() -> egui::Id {
    egui::Id::unique("st_portico")
}

pub fn abrir(ctx: &egui::Context) {
    let mut e: Estado = ctx.data(|d| d.get_temp(id())).unwrap_or_default();
    e.aberta = true;
    ctx.data_mut(|d| d.insert_temp(id(), e));
}

/// A lista das soldas já saiu do fio de cálculo?
#[cfg(test)]
pub(crate) fn soldas_prontas(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<Estado>(id())).and_then(|e| e.soldas).is_some_and(|s| s.get().is_some())
}

fn tipo_de(g: Option<[bool; 6]>) -> usize {
    match g {
        None => 0,
        Some([true, true, true, false, false, false]) => 1,
        Some([true, true, true, true, true, true]) => 2,
        Some([false, false, true, false, false, false]) => 3,
        Some(_) => 4,
    }
}

const TIPOS: [&str; 5] = ["Livre", "Rótula", "Engaste", "Rolete (só Z)", "Outro"];

fn graus(t: usize) -> Option<[bool; 6]> {
    match t {
        1 => Some([true, true, true, false, false, false]),
        2 => Some([true; 6]),
        3 => Some([false, false, true, false, false, false]),
        _ => None,
    }
}

fn campo(ui: &mut egui::Ui, nome: &str, v: &mut f64, sufixo: &str, dica: &str) {
    ui.label(tr(nome));
    let r = ui.add(crate::ui_ext::dv(v).speed(1.).suffix(sufixo).max_decimals(3).dica(tr(dica)));
    crate::ui_ext::wheel(ui, &r, v);
    ui.end_row();
}

/// Documento de demonstração: pórtico de dois pilares de 3 m e viga de 4 m em tubo quadrado
/// 100x5, engastado na base, com 2 N/mm na viga, 5 kN horizontais no topo e peso próprio.
pub fn demo_se_pedido(app: &mut App) {
    if std::env::var("FENKRA_DEMO_PORTICO").is_err() {
        return;
    }
    if std::env::var("FENKRA_DEMO_PORTICO").as_deref() == Ok("s") {
        demo_soldas(app);
        return;
    }
    if std::env::var("FENKRA_DEMO_PORTICO").as_deref() == Ok("g") {
        app.load_doc_pub(crate::st_envoltoria_ui::documento_da_demo(), None);
        app.settings.bench = crate::settings::Bench::Estrutural;
        app.started = true;
        return;
    }
    use fenkra_core::*;
    let s = |x: &str| x.to_string();
    let mut d = Document::new("Pórtico");
    let pts = [[0., 0., 0.], [0., 0., 3000.], [4000., 0., 3000.], [4000., 0., 0.]];
    let mut paths = vec![];
    for w in pts.windows(2) {
        paths.push(CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(w[0]), b: PointRef::Fixed(w[1]), start: s("0"), end: s("0") })));
    }
    let id = d.add_feature(FeatureKind::StructMember(StructMember {
        paths,
        family: s("Tubo quadrado"),
        designation: s("100x5"),
        kind: SectionKind::TuboQuadrado,
        dims: vec![s("100"), s("5")],
        anchor: 0,
        angle: s("0"),
        off_x: s("0"),
        off_y: s("0"),
        ext1: s("0"),
        ext2: s("0"),
        corner: CornerMode::MeiaEsquadria,
        gap: s("0"),
        joints: vec![],
        material: String::new(),
        mirror: false,
        tube_bend: None, fit: Default::default(),
    }));
    for r in &mut d.references {
        r.visible = false;
    }
    let mut c = CasoPortico { peso_proprio: true, ..Default::default() };
    c.por_apoio(pts[0], Some([true; 6]));
    c.por_apoio(pts[3], Some([true; 6]));
    c.por_q((id, 1), [0., 0., -2.]);
    c.por_carga(pts[1], [5000., 0., 0., 0., 0., 0.]);
    c.gravar(&mut d);
    app.load_doc_pub(d, None);
    app.settings.bench = crate::settings::Bench::Estrutural;
    app.started = true;
}

/// `FENKRA_DEMO_PORTICO=s`: pilar com chapa de base e dois braços soldados, um deles com perna de menos.
pub(crate) fn demo_soldas(app: &mut App) {
    use fenkra_core::*;
    let s = |x: &str| x.to_string();
    let mut d = Document::new("Pilar soldado");
    let mut barra = |nome: &str, a: [f64; 3], b: [f64; 3], dims: [&str; 2], recuo: &str| {
        let l = CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(a), b: PointRef::Fixed(b), start: s("0"), end: s("0") }));
        let id = d.add_feature(FeatureKind::StructMember(StructMember {
            paths: vec![l],
            family: s("Tubo quadrado"),
            designation: dims.join("x"),
            kind: SectionKind::TuboQuadrado,
            dims: dims.iter().map(|x| s(x)).collect(),
            anchor: 0,
            angle: s("0"),
            off_x: s("0"),
            off_y: s("0"),
            ext1: s(recuo),
            ext2: s("0"),
            corner: CornerMode::Nenhum,
            gap: s("0"),
            joints: vec![],
            material: String::new(),
            mirror: false,
            tube_bend: None,
            fit: Default::default(),
        }));
        if let Some(f) = d.feature_mut(id) {
            f.name = nome.into();
        }
    };
    barra("Pilar", [0., 0., 0.], [0., 0., 700.], ["60", "4"], "0");
    barra("Braço de cima", [0., 0., 600.], [400., 0., 600.], ["50", "4"], "-30");
    barra("Braço de baixo", [0., 0., 300.], [0., 350., 300.], ["40", "3"], "-30");
    d.add_feature(FeatureKind::StructPlate(StructPlate::nova([0.; 3], "16", "50")));
    let mut soldar = |nome: &str, perna: &str, a: &[[f64; 3]], b: [f64; 3]| {
        let mut w = StructWeld::novo(perna);
        a.iter().for_each(|p| w.adicionar(*p, None));
        w.picking_b = true;
        w.adicionar(b, None);
        let id = d.add_feature(FeatureKind::StructWeld(w));
        if let Some(f) = d.feature_mut(id) {
            f.name = nome.into();
        }
    };
    soldar("Solda da base", "5", &[[30., 0., 200.], [-30., 0., 200.], [0., 30., 200.], [0., -30., 200.]], [60., 0., 0.]);
    soldar("Solda do braço de cima", "5", &[[200., 25., 600.], [200., -25., 600.], [200., 0., 625.], [200., 0., 575.]], [30., 0., 200.]);
    soldar("Solda do braço de baixo", "2", &[[20., 200., 300.], [-20., 200., 300.], [0., 200., 320.], [0., 200., 280.]], [0., 30., 200.]);
    for r in &mut d.references {
        r.visible = false;
    }
    let mut c = CasoPortico::default();
    c.por_apoio([0.; 3], Some([true; 6]));
    c.por_carga([400., 0., 600.], [0., 0., -3000., 0., 0., 0.]);
    c.por_carga([0., 350., 300.], [0., 0., -3500., 0., 0., 0.]);
    c.gravar(&mut d);
    app.load_doc_pub(d, None);
    app.settings.bench = crate::settings::Bench::Estrutural;
    app.started = true;
}

/// Cor de um cordão pelo aproveitamento: as três cores de estado do tema.
pub(crate) fn cor_da_solda(s: &SoldaVerificada) -> egui::Color32 {
    match s.estado {
        vs::Estado::Reprovada => crate::theme::st_err(),
        vs::Estado::NaoVerificada(_) => crate::theme::st_warn(),
        vs::Estado::Verificada if s.aproveitamento.is_some_and(|u| u > 0.9) => crate::theme::st_warn(),
        vs::Estado::Verificada => crate::theme::st_ok(),
    }
}

/// B631: a lista dos cordões, o que falta primeiro.
fn soldas_ui(ui: &mut egui::Ui, e: &mut Estado) {
    egui::Grid::new("portico_soldas_campos").num_columns(2).show(ui, |ui| {
        ui.label(tr("Eletrodo"));
        let nome = vs::ELETRODOS.iter().find(|x| x.1 == e.fw).map_or("E70XX", |x| x.0);
        egui::ComboBox::from_id_salt("portico_eletrodo").selected_text(format!("{nome} · {:.0} MPa", e.fw)).show_ui(ui, |ui| {
            for (n, fw) in vs::ELETRODOS {
                ui.selectable_value(&mut e.fw, fw, format!("{n} · {fw:.0} MPa"));
            }
        }).response.on_hover_text(tr("Resistência do metal da solda. Exemplo: o eletrodo E7018 é da classe E70XX. O fy do metal base é o da verificação das barras."));
        ui.end_row();
    });
    ui.checkbox(&mut e.ver_soldas, tr("Cor das soldas no 3D")).on_hover_text(tr("Pinta cada cordão pelo aproveitamento: verde até 90 %, laranja até 100 % e vermelho acima. Tracejado é cordão não verificado."));
    // cópia do ponteiro: a lista fica emprestada enquanto a linha escolhida muda
    let soldas = e.soldas.clone();
    let Some(v) = soldas.as_ref().and_then(|s| s.get()) else {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new(tr("Verificando as soldas…")).weak());
        });
        return;
    };
    if v.is_empty() {
        ui.label(RichText::new(tr("A peça não tem cordão de solda.")).weak());
        return;
    }
    let (ok, ruins, sem) = vs::contagem(v);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(format!("{ok} {}", tr("verificadas"))).color(crate::theme::st_ok()));
        ui.label(RichText::new(format!("{ruins} {}", tr("reprovadas"))).color(if ruins > 0 { crate::theme::st_err() } else { ui.visuals().weak_text_color() }));
        ui.label(RichText::new(format!("{sem} {}", tr("NÃO VERIFICADAS"))).color(if sem > 0 { crate::theme::st_warn() } else { ui.visuals().weak_text_color() }));
    });
    let mut ordem: Vec<usize> = (0..v.len()).collect();
    let peso = |s: &SoldaVerificada| match s.estado {
        vs::Estado::Reprovada => 0,
        vs::Estado::NaoVerificada(_) => 1,
        vs::Estado::Verificada => 2,
    };
    ordem.sort_by(|a, b| peso(&v[*a]).cmp(&peso(&v[*b])).then(v[*b].aproveitamento.unwrap_or(0.).total_cmp(&v[*a].aproveitamento.unwrap_or(0.))));
    egui::ScrollArea::vertical().id_salt("portico_soldas_rol").max_height(320.).show(ui, |ui| {
        egui::Grid::new("portico_soldas_lista").num_columns(4).striped(true).show(ui, |ui| {
            for h in ["Solda", "Perna", "Precisa de", "Aproveitamento"] {
                ui.label(RichText::new(tr(h)).strong());
            }
            ui.end_row();
            for i in ordem {
                let s = &v[i];
                let mut dica = format!("{} × {}\n", s.pecas[0], s.pecas[1]);
                match &s.estado {
                    vs::Estado::NaoVerificada(m) => dica += &mensagem(m),
                    _ => dica += &mensagem(&s.conta),
                }
                s.avisos.iter().for_each(|a| dica += &format!("\n⚠ {}", mensagem(a)));
                if ui.selectable_label(e.solda == Some(i), s.nome.clone()).on_hover_text(dica.as_str()).clicked() {
                    e.solda = (e.solda != Some(i)).then_some(i);
                }
                ui.label(format!("{:.1} mm", s.perna));
                ui.label(s.perna_necessaria.map_or("-".into(), |p| format!("{p:.1} mm")));
                let t = match (&s.estado, s.aproveitamento) {
                    (vs::Estado::NaoVerificada(_), _) | (_, None) => tr("NÃO VERIFICADA").to_string(),
                    (_, Some(u)) => format!("{:.0} %{}", (100. * u).ceil(), if s.avisos.is_empty() { "" } else { " ⚠" }),
                };
                ui.label(RichText::new(t).color(cor_da_solda(s))).on_hover_text(dica.as_str());
                ui.end_row();
            }
        });
    });
    // o motivo ou a conta da linha escolhida, sem precisar da dica
    if let Some(s) = e.solda.and_then(|i| v.get(i)) {
        let t = match &s.estado {
            vs::Estado::NaoVerificada(m) => mensagem(m),
            _ => mensagem(&s.conta),
        };
        ui.label(RichText::new(format!("{}: {t}", s.nome)).small());
        for a in &s.avisos {
            ui.label(RichText::new(format!("⚠ {}", mensagem(a))).small().color(crate::theme::st_warn()));
        }
    }
    if ui.button(tr("Copiar para o memorial")).on_hover_text(tr("Copia a conta de cada cordão em texto, com os avisos e os que não foram verificados.")).clicked() {
        ui.ctx().copy_text(vs::memorial(v, &vs::Opcoes { fw: e.fw, fy: e.fy }));
    }
    ui.label(RichText::new(tr("Pré-dimensionamento com as cargas digitadas, sem majorar: quem aprova é o engenheiro.")).weak().small());
}

fn ligacoes_ui(ui: &mut egui::Ui, e: &Estado) {
    let Some(v) = e.ligacoes.as_ref().and_then(|s| s.get()) else {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new(tr("Verificando as ligações…")).weak());
        });
        return;
    };
    if v.is_empty() {
        ui.label(RichText::new(tr("A peça não tem ligação.")).weak());
        return;
    }
    egui::ScrollArea::vertical().id_salt("portico_ligacoes_rol").max_height(320.).show(ui, |ui| {
        for l in v {
            let (texto, cor) = match (&l.estado, l.aproveitamento) {
                (vs::Estado::NaoVerificada(m), _) => (format!("{}: {} — {}", l.nome, tr("NÃO VERIFICADA"), mensagem(m)), crate::theme::st_warn()),
                (estado, u) => (
                    format!("{}: {:.0} %", l.nome, (100. * u.unwrap_or(0.)).ceil()),
                    if *estado == vs::Estado::Reprovada { crate::theme::st_err() } else { crate::theme::st_ok() },
                ),
            };
            ui.label(RichText::new(texto).color(cor).small()).on_hover_text(l.contas.iter().map(|t| mensagem(t)).collect::<Vec<_>>().join("\n"));
            for a in &l.avisos {
                ui.label(RichText::new(format!("⚠ {}", mensagem(a))).small().color(crate::theme::st_warn()));
            }
        }
    });
}

pub fn window(app: &mut App, ctx: &egui::Context) {
    let mut e: Estado = ctx.data(|d| d.get_temp(id())).unwrap_or_default();
    // desenvolvimento: FENKRA_DEMO_PORTICO=<n|v|m|d> abre o pórtico de exemplo com a janela e esse diagrama
    static DEMO: std::sync::Once = std::sync::Once::new();
    DEMO.call_once(|| {
        if let Ok(v) = std::env::var("FENKRA_DEMO_PORTICO") {
            e.aberta = true;
            e.diagrama = match v.as_str() {
                "n" => Diagrama::Normal,
                "v" => Diagrama::Cortante,
                "d" => Diagrama::Deformada,
                "s" => Diagrama::Normal,
                _ => Diagrama::Momento,
            };
            if v == "g" {
                let dono = crate::st_envoltoria_ui::dono_de(app);
                e.env.demonstrar(app.doc(), dono);
            }
        }
    });
    if !e.aberta {
        e.env.cancelar();
        ctx.data_mut(|d| d.insert_temp(id(), e));
        return;
    }
    let caso = CasoPortico::ler(app.doc());
    let chave = (app.geracao(), caso.clone(), e.fy.to_bits(), e.k.to_bits());
    if e.chave.as_ref() != Some(&chave) {
        let a = analisar_documento(app.doc());
        e.verif = a.as_ref().ok().and_then(|(p, o, r)| secoes_aco(app.doc(), o, e.fy).ok().map(|s| Arc::new(verificar(p, r, &s, e.fy, e.k))));
        e.analise = Some(Arc::new(a));
        e.chave = Some(chave);
    }
    let chave = (app.geracao(), caso.clone(), e.fy.to_bits(), e.fw.to_bits());
    if e.chave_soldas.as_ref() != Some(&chave) {
        // a sondagem dos sólidos demora em estrutura grande: vai em fio próprio
        let pronto = Arc::new(OnceLock::new());
        let (doc, op, saida, c) = (app.doc().clone(), vs::Opcoes { fw: e.fw, fy: e.fy }, pronto.clone(), ctx.clone());
        let ligs = Arc::new(OnceLock::new());
        let saida_ligs = ligs.clone();
        std::thread::spawn(move || {
            let _ = saida_ligs.set(verificar_ligacoes(&doc));
            let _ = saida.set(vs::verificar_documento(&doc, &op));
            c.request_repaint();
        });
        e.soldas = Some(pronto);
        e.ligacoes = Some(ligs);
        e.chave_soldas = Some(chave);
        e.solda = None;
    }
    let mut novo = caso.clone();
    let mut aberta = true;
    let analise = e.analise.clone();
    crate::paineis::encaixado(ctx, "portico", tr("Análise de pórtico"), &mut aberta, 500., |ui| {
        // o modelo de barras sai do documento mesmo sem apoio, para listar os nós
        let modelo = fenkra_solidos::st_portico::modelo_da_estrutura(app.doc());
        let (p, origem) = match &modelo {
            Ok(m) => (&m.0, &m.1),
            Err(err) => {
                ui.label(RichText::new(mensagem(err)).color(crate::theme::st_err()));
                return;
            }
        };
        ui.label(RichText::new(format!("{} {} · {} {}", p.nos.len(), tr("nós"), p.barras.len(), tr("barras"))).weak());
        ui.checkbox(&mut novo.peso_proprio, tr("Peso próprio")).on_hover_text(tr("Soma o peso de cada barra (área × densidade do material × g), para baixo."));
        egui::CollapsingHeader::new(tr("Apoios")).id_salt("portico_apoios").default_open(true).show(ui, |ui| {
            if ui.button(tr("Apoiar os pés")).on_hover_text(tr("Põe uma rótula em cada pé de pilar, pé de escada e placa de base. Os apoios que você já marcou ficam.")).clicked() {
                if let Ok(m) = fenkra_solidos::st_portico::modelo_das_barras(app.doc(), &[], &[], &[]) {
                    for (no, _, _) in &m.pes {
                        let q = m.portico.nos[*no].p;
                        if novo.apoio_em(q).is_none() {
                            novo.por_apoio(q, graus(1));
                        }
                    }
                }
            }
            egui::ScrollArea::vertical().id_salt("portico_apoios_rol").max_height(320.).show(ui, |ui| {
                egui::Grid::new("portico_apoios_grade").num_columns(2).striped(true).show(ui, |ui| {
                    for (k, n) in p.nos.iter().enumerate() {
                        ui.label(format!("{} {}", tr("Nó"), k + 1)).on_hover_text(format!("{}: {}", tr("Ponto de referência"), crate::app::p3(n.p, 0)));
                        let atual = tipo_de(novo.apoio_em(n.p));
                        let mut t = atual;
                        egui::ComboBox::from_id_salt(("portico_apoio", k)).selected_text(tr(TIPOS[t])).show_ui(ui, |ui| {
                            for (i, nome) in TIPOS.iter().enumerate().take(4) {
                                ui.selectable_value(&mut t, i, tr(nome));
                            }
                        });
                        if t != atual {
                            novo.por_apoio(n.p, graus(t));
                        }
                        ui.end_row();
                    }
                });
            });
        });
        egui::CollapsingHeader::new(tr("Envoltória da plataforma")).id_salt("portico_envoltoria").default_open(e.env.demo).show(ui, |ui| crate::st_envoltoria_ui::painel(app, ui, &mut e.env, e.fy, e.k, e.fw));
        egui::CollapsingHeader::new(tr("Cargas")).id_salt("portico_cargas").default_open(!e.env.demo).show(ui, |ui| {
            e.no = e.no.min(p.nos.len().saturating_sub(1));
            egui::ComboBox::from_label(tr("Carga no nó")).selected_text(format!("{} {}", tr("Nó"), e.no + 1)).show_ui(ui, |ui| {
                for k in 0..p.nos.len() {
                    ui.selectable_value(&mut e.no, k, format!("{} {}", tr("Nó"), k + 1));
                }
            });
            if let Some(n) = p.nos.get(e.no) {
                let mut f = novo.carga_em(n.p);
                let antes = f;
                egui::Grid::new("portico_carga_no").num_columns(2).show(ui, |ui| {
                    campo(ui, "Fx", &mut f[0], " N", "Força no nó ao longo de X global.");
                    campo(ui, "Fy", &mut f[1], " N", "Força no nó ao longo de Y global.");
                    campo(ui, "Fz", &mut f[2], " N", "Força no nó ao longo de Z global (negativo para baixo).");
                });
                if f != antes {
                    novo.por_carga(n.p, f);
                }
            }
            // linhas de membro (uma carga por linha vale em todos os trechos dela)
            let mut linhas: Vec<(Id, usize)> = origem.clone();
            linhas.dedup();
            e.linha = e.linha.min(linhas.len().saturating_sub(1));
            let nome = |l: (Id, usize)| format!("{} · {} {}", app.doc().name_of(l.0), tr("linha"), l.1 + 1);
            egui::ComboBox::from_label(tr("Carga distribuída na linha")).selected_text(linhas.get(e.linha).map(|l| nome(*l)).unwrap_or_default()).show_ui(ui, |ui| {
                for (k, l) in linhas.iter().enumerate() {
                    ui.selectable_value(&mut e.linha, k, nome(*l));
                }
            });
            if let Some(l) = linhas.get(e.linha) {
                let mut q = novo.q_da_linha(*l);
                let antes = q;
                egui::Grid::new("portico_carga_linha").num_columns(2).show(ui, |ui| {
                    campo(ui, "qx", &mut q[0], " N/mm", "Carga distribuída ao longo de X global, por comprimento de barra.");
                    campo(ui, "qy", &mut q[1], " N/mm", "Carga distribuída ao longo de Y global, por comprimento de barra.");
                    campo(ui, "qz", &mut q[2], " N/mm", "Carga distribuída ao longo de Z global, por comprimento de barra (negativo para baixo).");
                });
                if q != antes {
                    novo.por_q(*l, q);
                }
            }
        });
        egui::CollapsingHeader::new(tr("Pontas articuladas")).id_salt("portico_pontas").default_open(!novo.articuladas.is_empty()).show(ui, |ui| {
            let mut linhas: Vec<(Id, usize)> = origem.clone();
            linhas.dedup();
            egui::ScrollArea::vertical().id_salt("portico_pontas_rol").max_height(320.).show(ui, |ui| {
                egui::Grid::new("portico_pontas_grade").num_columns(3).striped(true).show(ui, |ui| {
                    for l in linhas {
                        ui.label(format!("{} · {} {}", app.doc().name_of(l.0), tr("linha"), l.1 + 1));
                        for (fim, t) in [(false, "Início"), (true, "Fim")] {
                            let mut solta = novo.articulada(l, fim);
                            if ui.checkbox(&mut solta, tr(t)).on_hover_text(tr("Marcada, a ponta gira livre e não passa momento. Exemplo: viga presa só pela alma com cantoneira. Solda em todo o contorno é rígida: deixe desmarcada.")).changed() {
                                novo.por_articulacao(l, fim, solta);
                            }
                        }
                        ui.end_row();
                    }
                });
            });
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(tr("Diagrama no 3D"));
            for d in Diagrama::TODOS {
                ui.selectable_value(&mut e.diagrama, d, tr(d.nome()));
            }
        });
        match analise.as_deref() {
            Some(Ok((_, _, r))) => {
                egui::Grid::new("portico_resultado").striped(true).num_columns(5).show(ui, |ui| {
                    for h in ["Barra", "N máx. (N)", "V máx. (N)", "M máx. (N·m)", "Flecha (mm)"] {
                        ui.label(RichText::new(tr(h)).strong());
                    }
                    ui.end_row();
                    for (k, b) in r.barras.iter().enumerate() {
                        ui.label(format!("{}", k + 1));
                        ui.label(format!("{:.0}", b.maximo(|q| q.n)));
                        ui.label(format!("{:.0}", b.maximo(|q| q.vy.hypot(q.vz))));
                        ui.label(crate::simulacao_ui::n3(b.maximo(|q| q.my.hypot(q.mz)) / 1000.));
                        ui.label(crate::simulacao_ui::n3(b.maximo(|q| q.v.hypot(q.w))));
                        ui.end_row();
                    }
                });
                let soma = r.reacoes.iter().fold([0.; 3], |a, x| [a[0] + x[0], a[1] + x[1], a[2] + x[2]]);
                ui.label(RichText::new(format!("{}: Rx {:.0} N · Ry {:.0} N · Rz {:.0} N", tr("Soma das reações"), soma[0], soma[1], soma[2])).small());
            }
            Some(Err(err)) => {
                ui.label(RichText::new(mensagem(err)).color(crate::theme::st_warn()));
            }
            None => {}
        }
        // B115: verificação das barras
        egui::CollapsingHeader::new(tr("Verificação NBR 8800")).id_salt("portico_verif").default_open(true).show(ui, |ui| {
            egui::Grid::new("portico_verif_campos").num_columns(2).show(ui, |ui| {
                ui.label(tr("fy"));
                let r = ui.add(crate::ui_ext::dv(&mut e.fy).speed(1.).range(100.0..=700.0).suffix(" MPa").dica(tr("Resistência ao escoamento do aço (ASTM A36: 250 MPa).")));
                crate::ui_ext::wheel(ui, &r, &mut e.fy);
                ui.end_row();
                ui.label(tr("K"));
                let r = ui.add(crate::ui_ext::dv(&mut e.k).speed(0.05).range(0.5..=2.5).max_decimals(2).dica(tr("Coeficiente de flambagem: 1 biarticulada, 0,5 biengastada, 2 em balanço.")));
                crate::ui_ext::wheel(ui, &r, &mut e.k);
                ui.end_row();
            });
            ui.checkbox(&mut e.verificar, tr("Cor da utilização no 3D")).on_hover_text(tr("Pinta cada barra pela utilização: verde até 0,9, laranja até 1, vermelho acima."));
            match e.verif.as_deref() {
                Some(v) => {
                    egui::ScrollArea::vertical().id_salt("portico_verif_rol").max_height(320.).show(ui, |ui| {
                        ui.label(RichText::new(relatorio(v, e.fy)).small().monospace());
                    });
                }
                None => {
                    ui.label(RichText::new(tr("Sem verificação: a análise não rodou ou a seção não entra (U, T, cantoneira).")).weak());
                }
            }
        });
        egui::CollapsingHeader::new(tr("Verificação das soldas")).id_salt("portico_soldas").default_open(true).show(ui, |ui| soldas_ui(ui, &mut e));
        egui::CollapsingHeader::new(tr("Verificação das ligações")).id_salt("portico_ligacoes").default_open(true).show(ui, |ui| ligacoes_ui(ui, &e));
        ui.label(RichText::new(tr("Diagramas, soldas e ligações desta parte usam só as cargas digitadas; piso, guarda-corpo, degraus e plataforma entram na envoltória.")).color(crate::theme::st_warn()).small());
        ui.label(RichText::new(tr("Análise linear de barras (Euler-Bernoulli); não substitui o cálculo de um engenheiro.")).weak().small());
        ui.label(RichText::new(tr("Pré-dimensionamento: quem aprova é o engenheiro.")).weak().small());
    });
    crate::st_envoltoria_ui::aplicar(app, &mut e.env);
    if novo != caso {
        let antes = app.open.doc.clone();
        novo.gravar(&mut app.open.doc);
        app.push_undo_pub(antes);
    }
    e.aberta = aberta;
    ctx.data_mut(|d| d.insert_temp(id(), e));
}

fn v3(q: [f64; 3]) -> Vec3 {
    Vec3::new(q[0] as f32, q[1] as f32, q[2] as f32)
}

/// No 3D: os diagramas sobre as barras, os apoios e as cargas.
pub fn overlay(ui: &mut egui::Ui, rect: egui::Rect, cam: &Camera) {
    let Some(e) = ui.ctx().data(|d| d.get_temp::<Estado>(id())) else { return };
    if !e.aberta {
        return;
    }
    let painter = ui.painter_at(rect);
    let proj = |q: [f64; 3]| cam.project(rect, v3(q));
    let mut ocupados: Vec<egui::Rect> = vec![];
    // B636: com a envoltória em dia, o 3D mostra o resultado dela
    if crate::st_envoltoria_ui::overlay(&painter, &proj, &e.env, ui.visuals()) {
        return;
    }
    // B631: por baixo dos diagramas, o cordão na cor do aproveitamento; tracejado, o não verificado
    if e.ver_soldas {
        for (i, s) in e.soldas.as_ref().and_then(|s| s.get()).into_iter().flatten().enumerate() {
            let grossura = if e.solda == Some(i) { 6. } else { 3.5 };
            let traco = Stroke::new(grossura, cor_da_solda(s));
            for l in &s.linhas {
                if let (Some(a), Some(b)) = (proj(l[0]), proj(l[1])) {
                    if s.aproveitamento.is_none() {
                        painter.extend(egui::Shape::dashed_line(&[a, b], traco, 7., 5.));
                    } else {
                        painter.line_segment([a, b], traco);
                    }
                }
            }
            if let (Some(u), Some(c)) = (s.aproveitamento, proj(s.pior_ponto)) {
                let t = format!("{:.0} %", (100. * u).ceil());
                crate::corte3d_ui::etiqueta_livre(&painter, c + egui::vec2(8., 8.), &t, Some(cor_da_solda(s)), &mut ocupados);
            }
        }
    }
    let Some(Ok((p, _, r))) = e.analise.as_deref() else { return };
    let add = |a: [f64; 3], b: [f64; 3], k: f64| [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k];
    // tamanho da estrutura para a escala dos diagramas
    let (lo, hi) = p.nos.iter().fold(([f64::MAX; 3], [f64::MIN; 3]), |(lo, hi), n| ([0, 1, 2].map(|i| lo[i].min(n.p[i])), [0, 1, 2].map(|i| hi[i].max(n.p[i]))));
    let tam = (0..3).map(|i| hi[i] - lo[i]).fold(0., f64::max).max(1.);
    let valor = |q: &fenkra_solidos::st_portico::Esforcos, plano_y: bool| -> f64 {
        match e.diagrama {
            Diagrama::Normal => q.n,
            Diagrama::Cortante => if plano_y { q.vy } else { q.vz },
            Diagrama::Momento => if plano_y { q.mz } else { q.my },
            Diagrama::Deformada => 0.,
        }
    };
    // o plano de cada barra: o que tem o maior esforço do diagrama
    let planos: Vec<bool> = r.barras.iter().map(|b| b.maximo(|q| valor(q, true)) >= b.maximo(|q| valor(q, false))).collect();
    let maximo = r.barras.iter().zip(&planos).map(|(b, &py)| b.maximo(|q| valor(q, py))).fold(0., f64::max);
    let flecha_max = r.barras.iter().map(|b| b.maximo(|q| q.v.hypot(q.w))).fold(0., f64::max);
    let cor = crate::theme::accent(ui.visuals());
    for (k, (b, rb)) in p.barras.iter().zip(&r.barras).enumerate() {
        let a = p.nos[b.i].p;
        let [ex, ey, ez] = rb.eixos;
        // barra pintada pela utilização
        if e.verificar {
            if let Some(v) = e.verif.as_deref().and_then(|v| v.iter().find(|x| x.barra == k)) {
                let c = if v.utilizacao > 1. { crate::theme::st_err() } else if v.utilizacao > 0.9 { crate::theme::st_warn() } else { crate::theme::st_ok() };
                if let (Some(pa), Some(pb)) = (proj(a), proj(p.nos[b.j].p)) {
                    painter.line_segment([pa, pb], Stroke::new(4., c.gamma_multiply(0.7)));
                }
            }
        }
        let mut linha: Vec<egui::Pos2> = vec![];
        let plano_y = planos[k];
        for (i, q) in rb.diagrama.iter().enumerate() {
            let base = add(a, ex, q.x);
            let ponta = if e.diagrama == Diagrama::Deformada {
                let esc = if flecha_max > 1e-12 { 0.08 * tam / flecha_max } else { 0. };
                add(add(base, ey, q.v * esc), ez, q.w * esc)
            } else {
                let esc = if maximo > 1e-12 { 0.12 * tam / maximo } else { 0. };
                // o momento fica do lado tracionado (sinal da convenção: Mz > 0 traciona −y)
                let lado = if plano_y { geo_neg(ey) } else { ez };
                let dir = if e.diagrama == Diagrama::Momento { lado } else if plano_y { ey } else { ez };
                add(base, dir, valor(q, plano_y) * esc)
            };
            if let Some(s) = proj(ponta) {
                linha.push(s);
                if e.diagrama != Diagrama::Deformada && i % 4 == 0 {
                    if let Some(sb) = proj(base) {
                        painter.line_segment([sb, s], Stroke::new(1., cor.gamma_multiply(0.45)));
                    }
                }
            }
        }
        painter.add(egui::Shape::line(linha, Stroke::new(2., cor)));
        // rótulo do maior valor da barra
        let (mut melhor, mut onde) = (0f64, None);
        for q in &rb.diagrama {
            let v = if e.diagrama == Diagrama::Deformada { q.v.hypot(q.w) } else { valor(q, plano_y) };
            if v.abs() > melhor.abs() {
                melhor = v;
                onde = Some(add(a, ex, q.x));
            }
        }
        if let Some(s) = onde.and_then(proj) {
            let txt = match e.diagrama {
                Diagrama::Normal | Diagrama::Cortante => format!("{:.0} N", melhor),
                Diagrama::Momento => format!("{} N·m", crate::simulacao_ui::n3(melhor / 1000.)),
                Diagrama::Deformada => format!("{} mm", crate::simulacao_ui::n3(melhor)),
            };
            crate::corte3d_ui::etiqueta_livre(&painter, s + egui::vec2(6., -22.), &txt, None, &mut ocupados);
        }
    }
    // ponta articulada: bolinha vazada perto da ponta da barra
    for (b, rb) in p.barras.iter().zip(&r.barras) {
        let recuo = (0.06 * rb.comprimento).min(0.03 * tam);
        for (solta, no, sentido) in [(b.articulada[0], b.i, 1.), (b.articulada[1], b.j, -1.)] {
            if let Some(s) = solta.then(|| proj(add(p.nos[no].p, rb.eixos[0], sentido * recuo))).flatten() {
                painter.circle(s, 4.5, ui.visuals().panel_fill, Stroke::new(1.8, ui.visuals().text_color()));
            }
        }
    }
    // apoios: triângulo (rótula), quadrado (engaste), círculo (rolete)
    for n in &p.nos {
        let Some(s) = proj(n.p) else { continue };
        let c = ui.visuals().text_color();
        match tipo_de(n.apoio.iter().any(|&x| x).then_some(n.apoio)) {
            0 => {}
            1 => {
                painter.add(egui::Shape::convex_polygon(vec![s, s + egui::vec2(-8., 12.), s + egui::vec2(8., 12.)], c.gamma_multiply(0.5), Stroke::new(1.5, c)));
            }
            2 => {
                painter.rect_stroke(egui::Rect::from_center_size(s + egui::vec2(0., 6.), egui::vec2(16., 12.)), 0., Stroke::new(2., c), egui::StrokeKind::Middle);
            }
            _ => {
                painter.circle_stroke(s + egui::vec2(0., 7.), 6., Stroke::new(1.5, c));
            }
        }
        // carga no nó: seta de 10% do tamanho na direção da força
        let f = [n.carga[0], n.carga[1], n.carga[2]];
        let l = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
        if l > 1e-9 {
            if let Some(o) = proj(add(n.p, f, -0.1 * tam / l)) {
                painter.arrow(o, s - o, Stroke::new(2., crate::theme::st_warn()));
            }
        }
    }
}

fn geo_neg(v: [f64; 3]) -> [f64; 3] {
    [-v[0], -v[1], -v[2]]
}
