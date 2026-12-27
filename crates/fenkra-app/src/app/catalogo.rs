// SPDX-License-Identifier: LGPL-2.1-or-later
//! `FENKRA_DEMO_CATALOGO=<pasta>`: fotografa cada comando do registro com o painel que ele abre e cada
//! menu de família, e grava um índice com a explicação de cada um, para revisão visual.
//!
//! O processo iniciado com a variável é o **coordenador**: não abre janela e chama este mesmo executável
//! uma vez por passo (`FENKRA_DEMO_CATALOGO_PASSO=<n>`). Cada passo parte de um documento limpo da
//! bancada, aciona o comando por `App::act` (o caminho do botão da barra), espera a cena assentar, grava
//! a janela e sai. Um pânico ou travamento derruba só o passo dele, o índice é gravado a cada passo e
//! rodar de novo pula o que já tem foto. Nenhum passo abre diálogo de arquivo (`dialogo_bloqueado`).

use super::*;
use crate::barras_layout::Barra;
use crate::organizacao;
use crate::picking::Pick;
use crate::settings::{Bench, Dock, Group, Settings};
use crate::sketch_ui::Ent;
use crate::toolbar::{entries, Act, Entry, Item};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const VAR: &str = "FENKRA_DEMO_CATALOGO";
const VAR_PASSO: &str = "FENKRA_DEMO_CATALOGO_PASSO";
/// teto de espera depois do comando, para a cena assentar
const TETO_S: f64 = 6.;
const ASSENTAR_S: f64 = 1.2;
/// tempo de um passo inteiro antes de o coordenador encerrar o processo dele
const PRAZO_PASSO_S: u64 = 60;

const BANCADAS: [(Bench, &str); 11] = [
    (Bench::Solidos, "solidos"),
    (Bench::Superficies, "superficies"),
    (Bench::Montagem, "montagem"),
    (Bench::Chapa, "chapa"),
    (Bench::Estrutural, "estrutural"),
    (Bench::FormaLivre, "forma_livre"),
    (Bench::Simulacao, "simulacao"),
    (Bench::Cam, "usinagem"),
    (Bench::Compositos, "compositos"),
    (Bench::Ergonomia, "ergonomia"),
    (Bench::Desenho, "desenho"),
];
/// pasta dos comandos que só existem com um sketch em edição
const SKETCH: &str = "sketch";

/// Um passo do catálogo: um comando, ou o menu de uma família.
#[derive(Clone)]
pub struct Passo {
    pub pasta: &'static str,
    pub bancada: Bench,
    pub grupo: Group,
    pub item: Item,
    /// chave da família e posição do comando nela (o botão mostra essa variante)
    pub familia: Option<(&'static str, usize)>,
    /// passo de menu: fotografa as variantes em vez de acionar
    pub menu: Option<Vec<Item>>,
    /// nome do arquivo, sem extensão
    pub arquivo: String,
}

/// A bancada em que o grupo mora: a primeira que o mostra na barra, senão a primeira que o oferece.
fn casa(g: Group) -> (&'static str, Bench) {
    if g.sketch_only() {
        return (SKETCH, Bench::Solidos);
    }
    BANCADAS
        .iter()
        .find(|(b, _)| organizacao::no_contexto(*b).contains(&g))
        .or_else(|| BANCADAS.iter().find(|(b, _)| g.in_bench(*b)))
        .map_or(("solidos", Bench::Solidos), |(b, n)| (*n, *b))
}

/// Nome de arquivo livre na pasta: o ícone, com número se outro comando já o usa.
fn livre(usados: &mut Vec<(&'static str, String)>, pasta: &'static str, base: String) -> String {
    let mut nome = base.clone();
    let mut n = 2;
    while usados.iter().any(|(p, x)| *p == pasta && *x == nome) {
        nome = format!("{base}_{n}");
        n += 1;
    }
    usados.push((pasta, nome.clone()));
    nome
}

/// Todos os comandos do registro (sem repetir), seguidos dos menus de família de cada bancada.
pub fn plano() -> Vec<Passo> {
    let mut out: Vec<Passo> = vec![];
    let mut usados = vec![];
    for g in Group::ALL {
        let (pasta, bancada) = casa(g);
        for e in entries(g) {
            let (chave, itens) = match e {
                Entry::One(i) => (None, vec![i]),
                Entry::Family(k, v) => (Some(k), v),
            };
            for (k, item) in itens.into_iter().enumerate() {
                if out.iter().any(|p| p.item.icon == item.icon && p.item.name == item.name) {
                    continue;
                }
                let arquivo = livre(&mut usados, pasta, item.icon.to_string());
                out.push(Passo { pasta, bancada, grupo: g, item, familia: chave.map(|c| (c, k)), menu: None, arquivo });
            }
        }
    }
    let padrao = Settings::default();
    let mut vistas: Vec<&str> = vec![];
    for g in Group::ALL {
        let (pasta, bancada) = casa(g);
        for e in crate::toolbar::entradas_na_barra(g, &padrao) {
            // o botão de elemento (B505) não tem seta: não há menu para fotografar
            let Entry::Family(k, v) = e else { continue };
            if crate::elementos::e_elemento(k) || vistas.contains(&k) || v.len() < 2 {
                continue;
            }
            vistas.push(k);
            let arquivo = livre(&mut usados, pasta, format!("menu_{k}"));
            out.push(Passo { pasta, bancada, grupo: g, item: v[0], familia: Some((k, 0)), menu: Some(v), arquivo });
        }
    }
    out
}

// ------------------------------------------------------------------ travas do modo

static DIALOGO: AtomicBool = AtomicBool::new(false);

/// No modo catálogo nenhum diálogo nativo abre; fica anotado que o comando pediu um.
pub fn dialogo_bloqueado() -> bool {
    let sim = em_catalogo();
    if sim {
        DIALOGO.store(true, Ordering::Relaxed);
    }
    sim
}

/// O programa está fotografando o catálogo (sem caixas de mensagem nem diálogos).
pub fn em_catalogo() -> bool {
    std::env::var_os(VAR).is_some()
}

static MENU: Mutex<Option<&'static str>> = Mutex::new(None);

/// Títulos dos painéis da coluna desenhados desde o último passo (o painel fixo não é uma janela).
static TITULOS: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn titulo_visto(t: &str) {
    if em_catalogo() {
        TITULOS.lock().unwrap().push(t.to_string());
    }
}

/// A barra deve mostrar aberto o menu desta família?
pub fn abrir_menu(chave: &str) -> bool {
    MENU.lock().unwrap().is_some_and(|c| c == chave)
}

// ------------------------------------------------------------------ coordenador

/// Variáveis de demonstração que montam o documento de partida de cada bancada.
fn ambiente(b: Bench) -> &'static [(&'static str, &'static str)] {
    match b {
        Bench::Montagem => &[("FENKRA_DEMO_ASM", "1")],
        Bench::Desenho => &[("FENKRA_DEMO_DWG", "1")],
        _ => &[],
    }
}

fn ler_indice(p: &Path) -> Vec<Value> {
    std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn gravar_indice(p: &Path, itens: &[Value]) {
    let _ = std::fs::write(p, serde_json::to_string_pretty(itens).unwrap_or_default());
}

fn base_do_indice(p: &Passo) -> Value {
    json!({
        "icone": p.item.icon,
        "nome": p.item.name,
        "bancada": p.pasta,
        "grupo": format!("{:?}", p.grupo),
        "explicacao_curta": p.item.brief,
        "explicacao_avancada": p.item.advanced,
        "tipo": if p.menu.is_some() { "menu" } else { "comando" },
        "variantes": p.menu.as_ref().map(|v| v.iter().map(|i| json!({"icone": i.icon, "nome": i.name, "explicacao_curta": i.brief})).collect::<Vec<_>>()),
        "arquivo": format!("{}.png", p.arquivo),
    })
}

/// Se `FENKRA_DEMO_CATALOGO` está definida e este é o coordenador, roda o catálogo e devolve o código
/// de saída. `FENKRA_DEMO_CATALOGO_GRUPO=<bancada>[,<bancada>]` limita às pastas citadas.
pub fn coordenar() -> Option<i32> {
    let pasta = PathBuf::from(std::env::var_os(VAR)?);
    if std::env::var_os(VAR_PASSO).is_some() {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let filtro = std::env::var("FENKRA_DEMO_CATALOGO_GRUPO").unwrap_or_default();
    let filtro: Vec<&str> = filtro.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
    for (n, p) in plano().iter().enumerate() {
        if !filtro.is_empty() && !filtro.contains(&p.pasta) {
            continue;
        }
        let dir = pasta.join(p.pasta);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            eprintln!("catalogo: {}: {e}", dir.display());
            return Some(2);
        }
        let indice = dir.join("indice.json");
        let mut itens = ler_indice(&indice);
        let foto = dir.join(format!("{}.png", p.arquivo));
        let arquivo = format!("{}.png", p.arquivo);
        if foto.is_file() && itens.iter().any(|v| v["arquivo"] == arquivo.as_str()) {
            continue;
        }
        let parcial = dir.join(format!("{}.json", p.arquivo));
        let registro = dir.join(format!("{}.log", p.arquivo));
        let _ = std::fs::remove_file(&parcial);
        let saida = std::fs::File::create(&registro).ok();
        let mut c = std::process::Command::new(&exe);
        c.env(VAR_PASSO, n.to_string()).envs(ambiente(p.bancada).iter().copied());
        if let Some(f) = saida {
            c.stderr(f);
        }
        let fim = match c.spawn() {
            Ok(mut filho) => {
                let ini = std::time::Instant::now();
                loop {
                    match filho.try_wait() {
                        Ok(Some(s)) => break if s.success() { None } else { Some(format!("o programa caiu ({s})")) },
                        Ok(None) if ini.elapsed().as_secs() > PRAZO_PASSO_S => {
                            let _ = filho.kill();
                            let _ = filho.wait();
                            break Some(format!("o programa não respondeu em {PRAZO_PASSO_S} s"));
                        }
                        Ok(None) => std::thread::sleep(std::time::Duration::from_millis(100)),
                        Err(e) => break Some(e.to_string()),
                    }
                }
            }
            Err(e) => Some(format!("não iniciou: {e}")),
        };
        let mut v = base_do_indice(p);
        match std::fs::read_to_string(&parcial).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
            Some(Value::Object(m)) => m.into_iter().for_each(|(k, x)| v[k] = x),
            _ => {
                let log = std::fs::read_to_string(&registro).unwrap_or_default();
                let panico = log.lines().skip_while(|l| !l.contains("panicked")).take(3).collect::<Vec<_>>().join(" ");
                v["resultado"] = json!("erro");
                v["motivo"] = json!(format!("{} {panico}", fim.clone().unwrap_or_else(|| "saiu sem gravar".into())));
            }
        }
        if let Some(f) = &fim {
            v["queda"] = json!(f);
        } else {
            let _ = std::fs::remove_file(&registro);
        }
        let _ = std::fs::remove_file(&parcial);
        println!("{}/{}: {} {}", p.pasta, p.arquivo, v["resultado"].as_str().unwrap_or("?"), v["motivo"].as_str().unwrap_or(""));
        itens.retain(|x| x["arquivo"] != arquivo.as_str());
        itens.push(v);
        gravar_indice(&indice, &itens);
    }
    Some(0)
}

// ------------------------------------------------------------------ um passo (janela aberta)

enum Fase {
    /// documento calculado e parado desde
    Base(Option<f64>),
    /// seleção feita; espera um quadro e fotografa o "antes"
    Antes,
    AguardaAntes,
    Acionar,
    /// (acionado em, parado desde)
    Assentar(f64, f64),
    Capturando,
}

#[derive(Default, PartialEq)]
struct Estado {
    sessao: Option<Id>,
    paineis: Vec<String>,
    camadas: Vec<String>,
    outros: Vec<&'static str>,
}

pub struct Catalogo {
    passo: Passo,
    pasta: PathBuf,
    fase: Fase,
    antes: Estado,
    imagem_antes: Option<Arc<egui::ColorImage>>,
    captura: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
    avisos: Vec<String>,
    falta: Option<String>,
    /// títulos da coluna no último quadro
    titulos: Vec<String>,
}

impl Catalogo {
    pub fn de_ambiente() -> Option<Catalogo> {
        let pasta = PathBuf::from(std::env::var_os(VAR)?);
        let n: usize = std::env::var(VAR_PASSO).ok()?.parse().ok()?;
        let passo = plano().into_iter().nth(n)?;
        let pasta = pasta.join(passo.pasta);
        Some(Catalogo { passo, pasta, fase: Fase::Base(None), antes: Default::default(), imagem_antes: None, captura: Default::default(), avisos: vec![], falta: None, titulos: vec![] })
    }
}

fn ids(mut n: u64) -> impl FnMut() -> Id {
    move || {
        n += 1;
        Id(n)
    }
}

/// Sketch solto com um retângulo e um círculo: o perfil que os comandos de sketch consomem.
fn perfil(d: &mut Document, z: &str) -> Id {
    let mut s = fenkra_core::SketchData::default();
    let mut al = ids(9_300_000);
    s.add_rect(&mut al, [-22., -14.], [8., 14.], false);
    let c = s.add_point(&mut al, 24., 0.);
    s.add_curve(&mut al, fenkra_core::sketch::Curve::Circle { c, r: 7. }, false);
    let p = d.add_offset_plane(PlaneRef::Origin(OriginPlane::XY), z);
    for r in &mut d.references {
        if r.id == p {
            r.visible = false;
        }
    }
    d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Datum(p), data: s }))
}

fn linhas(d: &mut Document) -> [Id; 2] {
    [(90., 0.), (130., 20.)].map(|(x, z)| d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed([x, -30., z]), b: PointRef::Fixed([x, 30., z]), start: "0".into(), end: "0".into() }))
}

/// Peça de partida de sólidos e superfícies: placa, segundo corpo, perfil livre, linhas e superfícies.
fn peca(superficies: bool) -> Document {
    let mut d = fenkra_solidos::example_document();
    let ativo = d.active_collector;
    let outro = d.add_collector("Corpo 2");
    d.active_collector = outro;
    let s = |x: &str| x.to_string();
    let p = d.add_offset_plane(PlaneRef::Origin(OriginPlane::XY), "0");
    for r in &mut d.references {
        if r.id == p {
            r.visible = false;
        }
    }
    let mut data = fenkra_core::SketchData::default();
    data.add_rect(&mut ids(9_400_000), [-110., -20.], [-80., 20.], false);
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Datum(p), data }));
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind(s("25")), reverse: false, taper: s("0"), thin: None, thin_side: 0, dir: None, ends: Default::default() }));
    d.hide_consumed(d.features.last().unwrap().id);
    d.active_collector = ativo;
    let [la, lb] = linhas(&mut d);
    if superficies {
        let f = |d: &mut Document, l: Id, comp: &str| d.add_geometry(RefKind::SurfExtrude { curve: CurveRef::Ref(l), dir: AxisRef::Origin(OriginAxis::X), length: comp.into(), length2: "0".into(), until: None, until2: None, mais: vec![] });
        f(&mut d, la, "-20");
        f(&mut d, lb, "20");
        d.add_geometry(RefKind::SurfSphere { center: PointRef::Fixed([0., 80., 30.]), radius: s("15") });
    }
    perfil(&mut d, "45");
    d
}

impl App {
    /// Documento de partida do passo (chamado ao criar o app).
    pub(super) fn catalogo_preparar(&mut self) {
        let Some(passo) = self.catalogo.as_ref().map(|c| c.passo.clone()) else { return };
        let mut s = Settings { show_start: false, animacoes: false, ..Default::default() };
        s.bench = passo.bancada;
        if s.doca_da_barra(Barra::Grupo(passo.grupo)) == Dock::Oculta {
            s.mover_barra(Barra::Grupo(passo.grupo), Dock::Direita);
        }
        if !passo.grupo.sketch_only() && !passo.grupo.de_navegacao() {
            s.barra_fixos.push(passo.grupo);
        }
        if let Some((k, i)) = passo.familia {
            s.set_family(k, i);
        }
        self.settings = s;
        self.started = true;
        let abrir = |app: &mut App, d: Document| {
            app.load_doc(d, None, None);
            app.started = true;
        };
        if passo.pasta == SKETCH {
            let mut d = Document::new("Sketch");
            let mut data = fenkra_core::SketchData::default();
            let mut al = ids(9_600_000);
            data.add_rect(&mut al, [-30., -18.], [10., 18.], false);
            let c = data.add_point(&mut al, 28., 0.);
            data.add_curve(&mut al, fenkra_core::sketch::Curve::Circle { c, r: 9. }, false);
            let id = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
            abrir(self, d);
            self.begin_sketch_pending = Some(id);
            return;
        }
        match passo.bancada {
            Bench::Solidos => abrir(self, peca(false)),
            Bench::Superficies => abrir(self, peca(true)),
            Bench::Chapa => {
                if let Some(e) = crate::examples::all().into_iter().nth(3) {
                    let mut d = e.doc;
                    perfil(&mut d, "60");
                    abrir(self, d);
                }
            }
            Bench::Estrutural => {
                if let Some(e) = crate::examples::all().into_iter().nth(6) {
                    let mut d = e.doc;
                    linhas(&mut d);
                    abrir(self, d);
                }
            }
            Bench::Simulacao if passo.grupo == Group::Escoamento => abrir(self, crate::escoamento_ui::bocal()),
            Bench::Simulacao => abrir(self, crate::simulacao::suporte()),
            Bench::Compositos => abrir(self, crate::compositos::exemplo()),
            Bench::Cam => crate::cam_demo::abrir(self, "operacoes"),
            Bench::Ergonomia => {
                if let Some(arq) = crate::curso_exemplos::gravar_composto(crate::curso_exemplos::POSTO) {
                    self.open_path(&arq);
                }
            }
            Bench::FormaLivre => abrir(self, Document::new("Forma")),
            // montagem e desenho já vêm das variáveis de demonstração
            Bench::Montagem | Bench::Desenho => {}
        }
        self.settings.bench = passo.bancada;
    }

    fn catalogo_parado(&self) -> bool {
        let montagem = self.asm.as_ref().is_none_or(|st| st.view.is_some() && !st.dirty);
        self.result.is_some() && !self.calculando() && montagem && self.begin_sketch_pending.is_none()
    }

    /// Seleção que o comando costuma pedir.
    fn catalogo_selecionar(&mut self, passo: &Passo) {
        if let Some(e) = self.sketch.as_mut() {
            if passo.grupo != Group::SkCriacao {
                let sk = e.feature;
                if let Some(FeatureKind::Sketch(s)) = self.open.doc.feature(sk).map(|f| &f.kind) {
                    let n = if passo.grupo == Group::SkRestricoes { 2 } else { 1 };
                    e.sel = s.data.curves.iter().take(n).map(|c| Ent::Cv(c.id)).collect();
                }
            }
            return;
        }
        if self.settings.bench == Bench::Simulacao && passo.grupo != Group::Escoamento && passo.grupo != Group::SimEstudo {
            if let Some(b) = self.result.as_ref().and_then(|r| r.bodies.first()) {
                self.open.doc.estudos = vec![crate::simulacao::estudo_de_exemplo(b)];
            }
        }
        if let Some(st) = self.asm.as_mut() {
            st.sel = st.asm.nodes.iter().find(|n| !matches!(n.kind, fenkra_montagem::NodeKind::Group)).map(|n| n.id);
            return;
        }
        let ultimo_perfil = self.open.doc.features.iter().rev().find(|f| matches!(f.kind, FeatureKind::Sketch(_))).map(|f| f.id);
        let ultimo_solido = self.open.doc.features.iter().rev().find(|f| !matches!(f.kind, FeatureKind::Sketch(_))).map(|f| f.id);
        let linha = self.open.doc.references.iter().rev().find(|r| r.kind.class() == RefClass::Curve).map(|r| r.id);
        let faces = |cilindro: bool| -> Vec<Pick> {
            let Some((body, b)) = self.result.as_ref().and_then(|r| r.bodies.first().map(|b| (0, b))) else { return vec![] };
            let altura = |f: &fenkra_kernel::FaceInfo| if cilindro { f.area } else if f.dir[2] > 0.9 { 1e9 + f.point[2] * 1e6 + f.area } else { f.area };
            let melhor = b.mesh.face_info.iter().enumerate().filter(|(_, f)| (f.kind == 1) == cilindro).max_by(|a, b| altura(a.1).total_cmp(&altura(b.1)));
            melhor.map(|(i, f)| Pick::Face { body, face: i, owner: b.face_owner[i], point: f.point.map(|v| v as f32), normal: f.dir.map(|v| v as f32) }).into_iter().collect()
        };
        let arestas = || -> Vec<Pick> {
            let Some(b) = self.result.as_ref().and_then(|r| r.bodies.first()) else { return vec![] };
            let mut v: Vec<(usize, [f32; 3])> = b.mesh.edge_mids.chunks_exact(3).enumerate().filter(|(i, _)| b.mesh.edge_smooth.get(*i) != Some(&1)).map(|(i, m)| (i, [m[0], m[1], m[2]])).collect();
            v.sort_by(|a, b| b.1[2].total_cmp(&a.1[2]));
            v.into_iter().take(2).map(|(edge, mid)| Pick::Edge { body: 0, edge, mid }).collect()
        };
        match passo.item.act {
            Act::ClearPicks => self.picks = faces(false),
            Act::OcultarMostrar | Act::MaterialMenu => {
                if let Some(id) = ultimo_solido {
                    self.sel = Sel::Feature(id);
                }
            }
            _ => {}
        }
        let Act::Cmd(c) = passo.item.act else { return };
        use Cmd::*;
        match c {
            Extrude | ExtrudeMid | ExtrudeUpTo | ExtrudeDraftFillet | Cut | CutBlind | CutUpTo | Revolve | Groove | Rib | Slot | Loft | LoftCut | Stiffener | SmWall | SmProfileFlange | SmCut => {
                if let Some(id) = ultimo_perfil {
                    self.sel = Sel::Feature(id);
                }
            }
            Fillet | FilletVar | Chamfer | ChamferTwoDist | ChamferDistAngle | SmFlange | SmHem | Extract => self.picks = arestas(),
            Pmi(_) | StPlate | StGusset | Shell | Draft | Thickness | Hole | HoleCounterbore | HoleCountersink | HoleTapped | DirectEdit(_) | FilletFaceFace => self.picks = faces(false),
            Thread => self.picks = faces(true),
            PatternLinear | PatternCircular | PatternPoints | PatternCurve | Mirror | Scale => {
                if let Some(id) = ultimo_solido {
                    self.sel = Sel::Feature(id);
                }
            }
            PointRepeat | StMember | Geo(_) => {
                if let Some(id) = linha {
                    self.sel = Sel::Ref(id);
                }
            }
            _ => {}
        }
    }

    fn catalogo_estado(&self, ctx: &egui::Context, titulos: &[String]) -> Estado {
        let mut paineis: Vec<String> = crate::paineis::abertos_ou_fechados(ctx).into_iter().filter(|(n, _, p)| !self.settings.paineis.iter().find(|x| x.bancada == self.settings.bench && x.nome == *n).map_or(p.fechado, |x| x.posicao.fechado)).map(|(_, t, _)| t).collect();
        paineis.extend(titulos.iter().cloned());
        paineis.sort();
        paineis.dedup();
        // o aviso passageiro também é uma camada nova, mas não é painel
        let avisos = egui::Id::new("toasts");
        let mut camadas: Vec<String> = ctx.memory(|m| m.areas().visible_layer_ids().into_iter().filter(|l| l.id != avisos).map(|l| format!("{l:?}")).collect());
        camadas.sort();
        let outros = [
            (self.sketch_wait_plane, "esperando plano"),
            (self.pmi_pending.is_some(), "esperando elementos"),
            (self.forma.criando.is_some(), "esperando o arraste no plano"),
            (self.dwg.as_ref().is_some_and(|d| d.tool.is_some()), "esperando os cliques na folha"),
            (self.medir.is_some(), "medir"),
            (self.settings_open, "configurações"),
            (self.macro_open, "macros"),
            (self.asm.as_ref().is_some_and(|a| a.cmd.is_some()), "comando de montagem"),
        ];
        Estado { sessao: self.session.as_ref().map(|s| s.id), paineis, camadas, outros: outros.into_iter().filter(|o| o.0).map(|o| o.1).collect() }
    }

    /// Uma etapa por quadro da interface.
    pub(super) fn catalogo_passo(&mut self, ctx: &egui::Context) {
        let Some(mut g) = self.catalogo.take() else { return };
        ctx.request_repaint();
        let agora = ctx.input(|i| i.time);
        let vistos = std::mem::take(&mut *TITULOS.lock().unwrap());
        if !vistos.is_empty() || ctx.current_pass_index() == 0 {
            g.titulos = vistos;
        }
        if agora < 0.5 {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(1600., 960.)));
        }
        // comando que não pode ser acionado ganha a dica dele, como o mouse a mostraria
        if DIALOGO.load(Ordering::Relaxed) {
            let i = g.passo.item;
            egui::Area::new(egui::Id::unique("catalogo_dica")).order(egui::Order::Tooltip).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| crate::icons::conteudo_dica(ui, i.icon, crate::i18n::tr(i.name), crate::i18n::tr(i.brief), crate::i18n::tr(i.advanced), None, Some(0.), false));
            });
        }
        match g.fase {
            Fase::Base(desde) => {
                let desde = desde.filter(|_| self.catalogo_parado()).or_else(|| self.catalogo_parado().then_some(agora));
                g.fase = Fase::Base(desde);
                // a montagem e o desenho compõem fora do fio da interface; o teto evita espera sem fim
                if (desde.is_some_and(|d| agora - d >= 1.) && agora > 3.) || agora > 20. {
                    self.catalogo_selecionar(&g.passo);
                    self.scene_dirty = true;
                    g.fase = Fase::Antes;
                }
            }
            Fase::Antes => {
                let slot = g.captura.clone();
                ctx.request_screenshot(move |img| *slot.lock().unwrap() = Some(img));
                g.fase = Fase::AguardaAntes;
            }
            Fase::AguardaAntes => {
                let img = g.captura.lock().unwrap().take();
                if img.is_some() {
                    g.imagem_antes = img;
                    g.fase = Fase::Acionar;
                }
            }
            Fase::Acionar => {
                g.antes = self.catalogo_estado(ctx, &g.titulos);
                self.toasts.clear();
                if let Some(v) = &g.passo.menu {
                    let _ = v;
                    *MENU.lock().unwrap() = g.passo.familia.map(|f| f.0);
                } else if matches!(g.passo.item.act, Act::EstiloMenu | Act::MaterialMenu) {
                    *MENU.lock().unwrap() = Some(g.passo.item.icon);
                } else {
                    g.falta = crate::proximo::falta(g.passo.item.act, &crate::proximo::contexto(self)).map(|f| f.motivo.to_string());
                    self.act(g.passo.item.act);
                }
                g.fase = Fase::Assentar(agora, agora);
            }
            Fase::Assentar(ini, desde) => {
                for (t, _, erro) in &self.toasts {
                    let t = if *erro { format!("erro: {t}") } else { t.clone() };
                    if !g.avisos.contains(&t) {
                        g.avisos.push(t);
                    }
                }
                let desde = if self.catalogo_parado() || self.dwg.is_some() { desde } else { agora };
                g.fase = Fase::Assentar(ini, desde);
                if agora - desde >= ASSENTAR_S || agora - ini >= TETO_S {
                    if agora - desde < ASSENTAR_S {
                        g.avisos.push("o cálculo não terminou em 6 s".into());
                    }
                    let slot = g.captura.clone();
                    ctx.request_screenshot(move |img| *slot.lock().unwrap() = Some(img));
                    g.fase = Fase::Capturando;
                }
            }
            Fase::Capturando => {
                let img = g.captura.lock().unwrap().take();
                if let Some(img) = img {
                    let depois = self.catalogo_estado(ctx, &g.titulos);
                    self.catalogo_gravar(&g, &img, &depois);
                    std::process::exit(0);
                }
            }
        }
        self.catalogo = Some(g);
    }

    fn catalogo_gravar(&self, g: &Catalogo, img: &egui::ColorImage, depois: &Estado) {
        let [w, h] = img.size;
        let bytes: Vec<u8> = img.pixels.iter().flat_map(|p| p.to_array()).collect();
        crate::confere_textos::gravar(&g.pasta.join(&g.passo.arquivo).to_string_lossy());
        if let Some(b) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
            if let Err(e) = b.save(g.pasta.join(format!("{}.png", g.passo.arquivo))) {
                eprintln!("catalogo: {e}");
                std::process::exit(4);
            }
        }
        let mudou = g.imagem_antes.as_ref().map_or(1., |a| {
            if a.size != img.size {
                return 1.;
            }
            a.pixels.iter().zip(&img.pixels).filter(|(x, y)| x != y).count() as f64 / img.pixels.len().max(1) as f64
        });
        let novos: Vec<&String> = depois.paineis.iter().filter(|p| !g.antes.paineis.contains(p)).collect();
        let sessao = depois.sessao.is_some() && depois.sessao != g.antes.sessao;
        let janela = depois.camadas.iter().any(|c| !g.antes.camadas.contains(c));
        let outros: Vec<&&str> = depois.outros.iter().filter(|o| !g.antes.outros.contains(o)).collect();
        let painel = sessao || !novos.is_empty() || janela || outros.iter().any(|o| !o.starts_with("esperando"));
        let dialogo = DIALOGO.load(Ordering::Relaxed);
        let erros: Vec<&String> = g.avisos.iter().filter(|a| a.starts_with("erro: ")).collect();
        let status = depois.sessao.and_then(|id| self.status_of(id)).and_then(|s| match s {
            fenkra_solidos::Status::Error(e) => Some(format!("erro no comando: {e}")),
            fenkra_solidos::Status::Warning(e) => Some(format!("aviso no comando: {e}")),
            _ => None,
        });
        let (resultado, motivo) = if g.passo.menu.is_some() || matches!(g.passo.item.act, Act::EstiloMenu | Act::MaterialMenu) {
            if janela || mudou > 0.002 {
                ("menu", String::new())
            } else {
                ("nada", "o menu não apareceu na barra".into())
            }
        } else if dialogo {
            ("não acionado: diálogo do sistema", "abre diálogo de arquivo; a foto mostra a dica".into())
        } else if painel {
            ("painel", g.falta.clone().unwrap_or_default())
        } else if let Some(o) = outros.iter().find(|o| o.starts_with("esperando")) {
            ("sem painel", format!("precisa de entrada: {o}"))
        } else if let Some(f) = g.falta.clone().or_else(|| erros.first().map(|e| e.to_string())) {
            ("sem painel", format!("precisa de entrada: {f}"))
        } else if mudou > 0.0001 && !depois.paineis.is_empty() {
            ("painel já aberto", "o painel já estava na tela; o comando muda o conteúdo, a ferramenta ou a vista".into())
        } else if mudou > 0.0001 {
            ("efeito sem painel", "muda a vista, o modo ou a peça sem abrir painel".into())
        } else if !depois.paineis.is_empty() {
            ("sem efeito visível", "o painel já estava aberto e nada visível mudou".into())
        } else {
            ("nada", g.avisos.first().cloned().unwrap_or_else(|| "nada visível mudou".into()))
        };
        let v = json!({
            "resultado": resultado,
            "motivo": motivo,
            "abriu_painel": painel,
            "paineis_novos": novos,
            "paineis_na_tela": depois.paineis,
            "avisos": g.avisos,
            "status": status,
            "nada_aconteceu": resultado == "nada",
        });
        let _ = std::fs::write(g.pasta.join(format!("{}.json", g.passo.arquivo)), v.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plano_tem_todos_os_comandos_do_registro_sem_repetir() {
        let p = plano();
        let comandos: Vec<&Passo> = p.iter().filter(|p| p.menu.is_none()).collect();
        let registro = crate::checklist_comandos::todos_os_comandos();
        assert_eq!(comandos.len(), registro.len());
        for (_, i) in &registro {
            assert_eq!(comandos.iter().filter(|c| c.item.icon == i.icon && c.item.name == i.name).count(), 1, "{}", i.name);
        }
        let mut arquivos: Vec<(&str, &str)> = p.iter().map(|p| (p.pasta, p.arquivo.as_str())).collect();
        let n = arquivos.len();
        arquivos.sort();
        arquivos.dedup();
        assert_eq!(arquivos.len(), n, "dois passos gravariam a mesma foto");
        assert!(p.iter().any(|p| p.menu.is_some()));
        let mut por_pasta = std::collections::BTreeMap::new();
        for c in &comandos {
            *por_pasta.entry(c.pasta).or_insert(0) += 1;
        }
        println!("comandos {} menus {} {por_pasta:?}", comandos.len(), n - comandos.len());
    }

    #[test]
    fn documento_de_partida_recalcula() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        for sup in [false, true] {
            let r = fenkra_solidos::recompute(&peca(sup));
            assert!(r.bodies.len() >= 2, "a booleana precisa de dois corpos: {}", r.bodies.len());
        }
    }
}
