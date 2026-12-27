// SPDX-License-Identifier: LGPL-2.1-or-later
//! Bancada Desenho (detalhamento 2D): folha com zoom/pan, vistas associativas (projeção HLR da
//! peça ou montagem salva), cortes, detalhes, cotas com snap nos vértices, notas, símbolos,
//! tabelas, legenda e exportação PDF/SVG/DXF.

use crate::app::App;
use crate::i18n::tr;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke, Vec2};
use fenkra_core::Id;
use fenkra_desenho::layout::{self, Align, Item, Prim, Style};
use fenkra_desenho::source::Models;
use fenkra_desenho::*;
use std::path::PathBuf;

mod alcas;
mod assistentes;
mod baloes_ui;
mod bloco_ui;
mod carimbo_ui;
mod camadas_ui;
mod selecao_ui;
mod balao_manual;
mod tabelas_prontas_ui;
mod automatico_ui;
mod centros_ui;
mod cota_inteligente;
mod corte_ui;
mod vistas_ui;
mod cordao;
mod esboco_ui;
mod explosao_ui;
mod fundo_ui;
mod ghost;
mod importar_ui;
mod inspecao_ui;
mod options;
mod setas_ui;
mod simbolos;
mod soltas_ui;
mod saidas_ui;
mod soltar_2d;
pub(crate) use soltar_2d::soltar_2d;
mod tabelas_ui;
#[cfg(test)]
mod testes_centros_tabelas;
#[cfg(test)]
mod testes_corte_cota;
#[cfg(test)]
mod testes_r3c;

/// Comandos (índice do `Cmd::Dwg`).
pub mod c {
    pub const NEW: u8 = 0;
    pub const OPEN: u8 = 1;
    pub const SAVE: u8 = 2;
    pub const PDF: u8 = 3;
    pub const SVG: u8 = 4;
    pub const DXF: u8 = 5;
    pub const SET: u8 = 10;
    pub const VIEW: u8 = 11;
    pub const PROJ: u8 = 12;
    pub const SECTION: u8 = 13;
    pub const DETAIL: u8 = 14;
    pub const FLAT: u8 = 15;
    pub const ISO: u8 = 16;
    pub const SCHEMA: u8 = 17;
    pub const VIEW_CAM: u8 = 18;
    pub const DIM_H: u8 = 20;
    pub const DIM_V: u8 = 21;
    pub const DIM_A: u8 = 22;
    pub const DIM_R: u8 = 23;
    pub const DIM_D: u8 = 24;
    pub const DIM_ANG: u8 = 25;
    pub const DIM_SMART: u8 = 26;
    pub const NOTE: u8 = 30;
    pub const BALLOON: u8 = 31;
    pub const ROUGH: u8 = 32;
    pub const WELD: u8 = 33;
    pub const CENTER: u8 = 34;
    pub const AUTO_BALLOONS: u8 = 35;
    pub const GDT: u8 = 36;
    pub const DATUM: u8 = 37;
    /// esboço na vista ou na folha (B352)
    pub const ESBOCO: u8 = 38;
    /// vista interrompida, corte local, vista auxiliar e cotas em lote (B614)
    pub const QUEBRA: u8 = 52;
    pub const LOCAL: u8 = 53;
    pub const AUX: u8 = 54;
    pub const CADEIA: u8 = 55;
    pub const BASE: u8 = 56;
    pub const ORDENADA: u8 = 57;
    pub const T_BOM: u8 = 40;
    pub const T_HOLES: u8 = 41;
    pub const T_BENDS: u8 = 42;
    pub const T_CUT: u8 = 43;
    /// plano de inspeção (B117): tabela de características, balões, CSV e XLSX
    pub const T_FAI: u8 = 44;
    pub const FAI_BALOES: u8 = 45;
    pub const FAI_CSV: u8 = 6;
    pub const FAI_XLSX: u8 = 7;
    /// desenho automático por regras (B144)
    pub const AUTO: u8 = 46;
    pub const SHEET: u8 = 50;
    /// editor de bloco de título e modelo de folha (B512)
    pub const BLOCO: u8 = 51;
}

pub struct DwgState {
    pub d: Drawing,
    pub path: Option<PathBuf>,
    pub models: Models,
    pub sheet: Id,
    pub sel: Option<Id>,
    /// comando esperando cliques na folha
    pub tool: Option<u8>,
    /// cliques já dados (mm na folha) e a vista do primeiro
    clicks: Vec<V2>,
    tool_view: Option<Id>,
    /// origem da próxima vista/tabela
    pub source: Option<Source>,
    pub new_dir: Dir,
    pub new_scale: f64,
    /// canto superior esquerdo da folha na tela e px por mm (None = enquadrar)
    origin: Option<Vec2>,
    zoom: f32,
    undo: Vec<Drawing>,
    redo: Vec<Drawing>,
    last: Drawing,
    pub modified: bool,
    items: Option<Vec<Item>>,
    boxes: Vec<(Id, V2, V2)>,
    last_check: f64,
    dragging: bool,
    /// desenho de antes do arraste em curso: vira um único passo de desfazer (B250)
    drag_snap: Option<Drawing>,
    pub renaming: Option<Id>,
    /// painel com as propriedades do desenho (folha, origem, legenda) aberto
    pub props_open: bool,
    /// realçado com 1 clique (2 cliques = `sel`, em edição)
    pub focus: Option<Id>,
    /// item do menu do botão direito
    ctx_item: Option<Id>,
    /// o que o arraste move: 0 o item, 1 o texto da cota, 2 a ponta da chamada, 3 o lado de saída da seta
    drag_kind: u8,
    /// qual ponta da nota o arraste de `drag_kind` 2 move (0 = a primeira; B370)
    drag_seta: usize,
    /// nó de chamada de balão sendo arrastado (B149)
    drag_no: usize,
    /// estilo copiado (colar em outra cota/nota/vista)
    style_clip: Option<fenkra_core::pmi::PmiStyle>,
    /// direção da câmera do 3D para a próxima vista (para o observador, eixo x)
    cam: Option<(V3, V3)>,
    /// estado de atualização de cada vista (refeito de tempos em tempos e a cada mudança)
    states: std::collections::HashMap<Id, ViewState>,
    /// recarregar sozinho quando a peça ou a montagem de origem muda no disco
    pub auto_update: bool,
    /// âncoras quebradas (cota ou nota presa à vista): índices das âncoras que não existem mais
    broken: std::collections::HashMap<Id, Vec<usize>>,
    /// reatribuindo uma âncora quebrada: o objeto e o índice da âncora
    reassign: Option<(Id, usize)>,
    /// cotas e anotações sem referência em todas as folhas, e a que a faixa vai centralizar
    soltas: Vec<fenkra_desenho::soltas::Solta>,
    ir_para: Option<Id>,
    /// resultado do último conjunto de saída gerado (texto, houve falha)
    aviso_saida: Option<(String, bool)>,
    /// o clique em andamento não pegou nenhum vértice (a âncora não dá para conferir depois)
    loose: bool,
    /// caixa de edição da cota (duplo clique)
    dim_edit: Option<Id>,
    /// barra de opções (B225): escala automática, estilo e rótulo das próximas vistas
    scale_auto: bool,
    new_render: Render,
    new_hidden: bool,
    new_label: String,
    /// dados da tabela do fantasma (ferramenta, dados): refeitos quando o desenho muda
    ghost_table: Option<(u8, fenkra_desenho::source::TableData)>,
    /// marcas de centro: modo e extensão da ferramenta (B294)
    centro: centros_ui::EstadoCentro,
    /// diálogos de Novo desenho e de exportação (B252) e a mensagem para o aviso do app
    novo: Option<assistentes::NovoUi>,
    export: Option<assistentes::ExportUi>,
    toast: Option<(String, bool)>,
    /// comando Balões automáticos (B149)
    pub baloes: baloes_ui::Auto,
    /// linha de corte (ou contorno do detalhe) concluída: o próximo clique posiciona a vista (B106)
    corte_pronto: bool,
    /// Ctrl pressionado: solta a vista em corte do alinhamento com a mãe
    ctrl_livre: bool,
    /// detalhe em perfil livre em vez de círculo
    detalhe_perfil: bool,
    /// opções do próximo corte (profundidade, fatia, borda)
    corte_novo: fenkra_desenho::corte::CorteOpcoes,
    /// cota inteligente (B107): seleção, tipo e chamada do furo
    ci: cota_inteligente::Estado,
    /// esboço em edição na folha (B352)
    pub esb: esboco_ui::Estado,
    /// bloco de título em edição (B512)
    pub bloco: bloco_ui::Estado,
    /// carimbo importado em conferência (B602)
    pub carimbo: carimbo_ui::Estado,
    /// gerenciador de camadas (B607)
    pub camadas: camadas_ui::Estado,
    /// objetos marcados e linha à espera do clique (B607)
    pub lote: selecao_ui::Estado,
}

impl DwgState {
    /// Concluir: fecha a ferramenta em andamento e solta a seleção.
    pub fn conclude(&mut self) {
        esboco_ui::concluir(self);
        bloco_ui::concluir(self);
        carimbo_ui::concluir(self);
        self.tool = None;
        self.clicks.clear();
        self.tool_view = None;
        self.sel = None;
        self.focus = None;
        self.props_open = false;
    }

    /// Item em edição ou, se nenhum, o realçado.
    pub fn cur(&self) -> Option<Id> {
        self.sel.or(self.focus)
    }

    /// Há um comando em andamento (ferramenta armada ou esboço em edição), e não só um item escolhido?
    pub fn em_comando(&self) -> bool {
        self.tool.is_some() || self.esb.editando.is_some() || self.bloco.editando.is_some() || self.carimbo.editando.is_some()
    }

    /// Algo aberto no painel (ferramenta, item selecionado ou propriedades)?
    pub fn active(&self) -> bool {
        self.tool.is_some() || self.sel.is_some() || self.props_open || self.esb.editando.is_some() || self.bloco.editando.is_some() || self.carimbo.editando.is_some()
    }

    pub fn new(d: Drawing, path: Option<PathBuf>) -> Self {
        let dir = path.as_ref().and_then(|p| p.parent()).map(|p| p.to_path_buf());
        let sheet = d.sheets[0].id;
        let source = d.views.first().map(|v| v.source.clone());
        DwgState {
            last: d.clone(),
            d,
            path,
            models: Models::new(dir),
            sheet,
            sel: None,
            tool: None,
            clicks: vec![],
            tool_view: None,
            source,
            new_dir: Dir::Frente,
            new_scale: 1.,
            origin: None,
            zoom: 2.,
            undo: vec![],
            redo: vec![],
            modified: false,
            items: None,
            boxes: vec![],
            last_check: 0.,
            dragging: false,
            drag_snap: None,
            renaming: None,
            props_open: false,
            focus: None,
            ctx_item: None,
            drag_kind: 0,
            drag_seta: 0,
            drag_no: 0,
            style_clip: None,
            cam: None,
            states: Default::default(),
            auto_update: true,
            broken: Default::default(),
            reassign: None,
            soltas: vec![],
            ir_para: None,
            aviso_saida: None,
            loose: false,
            dim_edit: None,
            scale_auto: true,
            new_render: Render::Arestas,
            new_hidden: false,
            new_label: String::new(),
            ghost_table: None,
            centro: Default::default(),
            novo: None,
            export: None,
            toast: None,
            baloes: Default::default(),
            corte_pronto: false,
            ctrl_livre: false,
            detalhe_perfil: false,
            corte_novo: Default::default(),
            ci: Default::default(),
            esb: Default::default(),
            bloco: Default::default(),
            carimbo: Default::default(),
            camadas: Default::default(),
            lote: Default::default(),
        }
    }

    fn invalidate(&mut self) {
        self.items = None;
        self.states.clear();
        self.broken.clear();
        self.ghost_table = None;
    }

    /// Refaz o estado (atualizada, desatualizada, erro) de cada vista.
    fn refresh_states(&mut self) {
        let ids: Vec<Id> = self.d.views.iter().map(|v| v.id).collect();
        self.states = ids.into_iter().map(|id| (id, self.models.view_state(&self.d, id))).collect();
        self.refresh_broken();
    }

    /// Refaz a lista das cotas e notas cuja âncora não cai mais sobre um vértice da vista.
    fn refresh_broken(&mut self) {
        let mut out = std::collections::HashMap::new();
        let dims: Vec<Dim> = self.d.dims.iter().filter(|d| !d.loose).cloned().collect();
        for dm in dims {
            let p = self.models.proj(&self.d, dm.view);
            let bad: Vec<usize> = layout::dim_anchors_ok(&dm, &p).iter().enumerate().filter(|(_, ok)| !**ok).map(|(i, _)| i).collect();
            if !bad.is_empty() && self.d.view(dm.view).is_some_and(|v| v.sheet == self.sheet) {
                out.insert(dm.id, bad);
            }
        }
        let notes: Vec<Note> = self.d.notes.iter().filter(|n| n.snapped && n.sheet == self.sheet).cloned().collect();
        for n in notes {
            let (Some(v), Some(a3)) = (n.view, n.anchor3) else { continue };
            let p = self.models.proj(&self.d, v);
            if p.error.is_none() && !layout::point_on_geometry(&p, a3) {
                out.insert(n.id, vec![0]);
            }
        }
        self.broken = out;
        self.soltas = fenkra_desenho::soltas::listar(&self.d, &mut self.models);
    }

    /// Caminho da origem relativo à pasta do desenho (se der).
    fn rel(&self, p: &std::path::Path) -> String {
        if let Some(dir) = self.path.as_ref().and_then(|p| p.parent()) {
            if let Ok(r) = p.strip_prefix(dir) {
                return r.to_string_lossy().replace('\\', "/");
            }
        }
        p.to_string_lossy().to_string()
    }

    fn next_label(&self) -> String {
        let used: Vec<String> = self
            .d
            .views
            .iter()
            .filter_map(|v| match &v.kind {
                ViewKind::Section { label, .. } | ViewKind::Detail { label, .. } => Some(label.clone()),
                _ => None,
            })
            .collect();
        ('A'..='Z').map(|c| c.to_string()).find(|l| !used.contains(l)).unwrap_or_else(|| "Z".into())
    }
}

/// Estado do desenho (cria um vazio na primeira vez que a bancada abre).
pub fn ensure(app: &mut App) {
    if app.dwg.is_none() {
        let mut st = DwgState::new(Drawing::new(&tr("Desenho"), Format::A3), None);
        st.source = current_source(app);
        app.dwg = Some(st);
    }
}

/// Desenvolvimento (`FENKRA_DEMO_DWG`): deixa a folha de exemplo no estado a capturar. `ALCA` =
/// `corte`, `detalhe` ou `projetada` seleciona a vista (mostra as alças; `arrastando` finge o arraste da vista de topo); `SIMBOLO` = `rug` ou
/// `solda` cria e seleciona o símbolo (mostra o construtor); `DIALOGO` = `novo`, `exportar` abre o
/// diálogo. Nada disso grava no disco.
pub fn demo_carimbo(st: &mut DwgState, modo: &str) {
    if modo.starts_with("carimbo") {
        carimbo_ui::demo(st, modo);
    } else if modo == "explosao" {
        explosao_ui::demo(st);
    } else {
        camadas_ui::demo(st, modo);
    }
}

pub fn demo_ajustar(st: &mut DwgState) {
    let alca = std::env::var("FENKRA_DEMO_DWG_ALCA").unwrap_or_default();
    let achar = |st: &DwgState, f: &dyn Fn(&ViewKind) -> bool| st.d.views.iter().find(|v| f(&v.kind)).map(|v| v.id);
    // B106: variantes do corte para captura (degraus, fatia, serrilhada, profundidade) e detalhe em perfil
    if let (Some(id), true) = (achar(st, &|k| matches!(k, ViewKind::Section { .. })), alca.starts_with("corte_")) {
        let pts = fenkra_desenho::corte::caminho_da_vista(&st.d, id);
        if pts.len() >= 2 {
            let (a, b) = (pts[0], pts[1]);
            let xm = (a[0] + b[0]) / 2.;
            if alca == "corte_degraus" {
                fenkra_desenho::corte::definir_caminho(&mut st.d, id, &[a, [xm, a[1]], [xm, a[1] + 9.], [b[0], a[1] + 9.]]);
            }
            if let Some(v) = st.d.views.iter_mut().find(|v| v.id == id) {
                match alca.as_str() {
                    "corte_fatia" => v.corte.fatia = true,
                    "corte_serrilhada" => v.corte.borda = fenkra_desenho::corte::Borda::Serrilhada,
                    "corte_profundidade" => v.corte.profundidade = Some(6.),
                    _ => {}
                }
            }
        }
    }
    if alca == "detalhe_perfil" {
        if let Some(id) = achar(st, &|k| matches!(k, ViewKind::Detail { .. })) {
            if let Some(ViewKind::Detail { center, radius, .. }) = st.d.view(id).map(|v| v.kind.clone()) {
                let (c, r) = (center, radius);
                fenkra_desenho::corte::definir_contorno_detalhe(&mut st.d, id, vec![[c[0] - r, c[1] - r * 0.4], [c[0] + r * 0.2, c[1] - r], [c[0] + r, c[1] + r * 0.3], [c[0] - r * 0.3, c[1] + r]]);
            }
        }
    }
    st.sel = match alca.as_str() {
        a if a.starts_with("corte") => achar(st, &|k| matches!(k, ViewKind::Section { .. })),
        "detalhe_perfil" => achar(st, &|k| matches!(k, ViewKind::Detail { .. })),
        "detalhe" => achar(st, &|k| matches!(k, ViewKind::Detail { .. })),
        "projetada" => achar(st, &|k| matches!(k, ViewKind::Projected { .. })),
        // como se a vista de topo estivesse sendo arrastada: mostra a linha de alinhamento e a cota ao vizinho
        "arrastando" => achar(st, &|k| matches!(k, ViewKind::Projected { dir: Dir::Topo, .. })),
        _ => None,
    };
    if alca == "arrastando" {
        st.dragging = true;
    }
    let sheet = st.sheet;
    demo_centros_tabela(st);
    esboco_ui::demo(st);
    inspecao_ui::demo(st);
    automatico_ui::demo(st);
    vistas_ui::demo(st);
    baloes_ui::demo(st);
    match std::env::var("FENKRA_DEMO_DWG_SIMBOLO").unwrap_or_default().as_str() {
        kind @ ("rug" | "solda") => {
            let id = st.d.alloc();
            let (k, text) = if kind == "rug" { (NoteKind::Roughness, "Ra 1,6") } else { (NoteKind::Weld, "a4") };
            st.d.notes.push(Note { id, sheet, kind: k, pos: [330., 250.], leader: Some([310., 235.]), text: text.into(), ..Default::default() });
            st.sel = Some(id);
        }
        _ => {}
    }
    let fonte = Source { path: std::env::temp_dir().join("fenkra_demo_desenho").join("placa.fkp").to_string_lossy().to_string(), display_state: String::new(), hidden: vec![] };
    match std::env::var("FENKRA_DEMO_DWG_DIALOGO").unwrap_or_default().as_str() {
        "novo" => assistentes::abrir_novo(st, Some(fonte)),
        "exportar" => assistentes::abrir_exportar(st, "pdf"),
        // B107: caixa de edição da primeira cota, com as opções de exibição ligadas
        "cota" => {
            if let Some(dm) = st.d.dims.first_mut() {
                dm.opcoes = fenkra_desenho::cotas::DimOpcoes { como_diametro: true, parenteses: false, inspecao: true, precisao_tol: Some(3), ..Default::default() };
                dm.tol = "±0,1".into();
                st.dim_edit = Some(dm.id);
            }
        }
        _ => {}
    }
}

/// Desenvolvimento: `FENKRA_DEMO_DWG_CENTROS` = `simples`, `linear`, `circular` ou `todos` põe marcas
/// de centro nos furos da vista de topo; `FENKRA_DEMO_DWG_TABELA=1` tira a coluna Rosca da tabela de
/// furos, liga as etiquetas e destaca a linha A2. Nada grava no disco.
fn demo_centros_tabela(st: &mut DwgState) {
    use fenkra_desenho::centros::{self, ModoCentro};
    let modos = std::env::var("FENKRA_DEMO_DWG_CENTROS").unwrap_or_default();
    // a vista de topo do conjunto padrão é projetada da frente
    let topo = st.d.views.iter().find(|v| matches!(v.kind, ViewKind::Standard(Dir::Topo) | ViewKind::Projected { dir: Dir::Topo, .. })).map(|v| v.id);
    if let (Some(vid), false) = (topo, modos.is_empty()) {
        let p = st.models.proj(&st.d, vid);
        if let Some(ax) = p.axes {
            let arcos = centros::arcos(&p);
            // os quatro furos da placa de exemplo ficam em (±48, ±24)
            let furos: Vec<V2> = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
                .iter()
                .filter_map(|(sx, sy)| {
                    let q = ax.project([sx * 48., sy * 24., 0.]);
                    arcos.iter().find(|(c, _)| ((c[0] - q[0]).powi(2) + (c[1] - q[1]).powi(2)).sqrt() < 0.05).map(|(c, _)| *c)
                })
                .collect();
            let quer = |m: &str| modos == "todos" || modos == m;
            let mut novas = vec![];
            if quer("simples") && !furos.is_empty() {
                novas.push((ModoCentro::Simples, vec![furos[0]]));
            }
            if quer("linear") && furos.len() == 4 {
                novas.push((ModoCentro::Linear, vec![furos[1], furos[2]]));
            }
            if quer("circular") && furos.len() == 4 {
                novas.push((ModoCentro::Circular, furos.clone()));
            }
            for (modo, pts) in novas {
                let id = st.d.alloc();
                if let Some(m) = centros::montar(id, vid, modo, &pts, &p) {
                    st.d.centers.push(m);
                }
            }
        }
    }
    if std::env::var("FENKRA_DEMO_DWG_TABELA").is_ok() {
        if let Some(t) = st.d.tables.iter_mut().find(|t| t.kind == TableKind::Holes) {
            t.cfg.colunas = ["Furo", "X", "Y", "Ø", "Prof."].map(String::from).to_vec();
            t.cfg.etiquetas = true;
            t.cfg.linha_sel = Some(1);
            st.sel = Some(t.id);
        }
    }
}

/// Peça ou montagem aberta como origem (precisa estar salva).
fn current_source(app: &App) -> Option<Source> {
    let f = app.asm.as_ref().and_then(|s| s.file.clone()).filter(|_| crate::ergonomia_ui::na_montagem(app.settings.bench)).or_else(|| app.open.file.clone())?;
    Some(Source { path: f.to_string_lossy().to_string(), display_state: String::new(), hidden: vec![] })
}

fn needs_parent(tool: u8) -> bool {
    matches!(tool, c::PROJ | c::SECTION | c::DETAIL) || vistas_ui::e_daqui(tool)
}

fn needs_source(tool: u8) -> bool {
    matches!(tool, c::SET | c::VIEW | c::ISO | c::FLAT | c::SCHEMA | c::VIEW_CAM | c::T_BOM | c::T_HOLES | c::T_BENDS | c::T_CUT)
}

/// Vista selecionada que serve de mãe (o detalhe não gera outras vistas).
fn parent_of(st: &DwgState) -> Option<Id> {
    st.cur().filter(|s| st.d.view(*s).is_some_and(|v| !matches!(v.kind, ViewKind::Detail { .. })))
}

/// O que falta para a ferramenta armada funcionar, dito antes do clique (None = pronta).
pub fn block_reason(st: &DwgState) -> Option<&'static str> {
    let t = st.tool?;
    if needs_parent(t) && parent_of(st).is_none() {
        Some("Selecione uma vista mãe: clique nela na folha")
    } else if needs_source(t) && st.source.is_none() {
        Some("Falta a origem: escolha uma peça ou montagem salva")
    } else if ((c::DIM_H..=c::DIM_ANG).contains(&t) || t == c::DIM_SMART) && st.d.views.iter().all(|v| v.sheet != st.sheet) {
        Some("A folha não tem vistas para cotar")
    } else {
        None
    }
}

fn hint(tool: u8, n: usize) -> &'static str {
    match (tool, n) {
        (c::SET | c::VIEW | c::ISO | c::FLAT | c::SCHEMA, _) => "Clique na folha para posicionar a vista",
        (c::VIEW_CAM, _) => "Clique na folha para posicionar a vista (direção da câmera do 3D)",
        (c::GDT | c::DATUM, 0) => "Clique o elemento indicado (ponta da chamada; presa à vista)",
        (c::GDT | c::DATUM, _) => "Clique onde o símbolo vai ficar",
        (c::PROJ, _) => "Clique ao lado da vista selecionada: abaixo = superior, à direita = lateral esquerda (1º diedro)",
        (c::SECTION, 0) => "Clique o primeiro ponto da linha de corte na vista",
        (c::SECTION, 1) => "Clique o segundo ponto da linha de corte",
        (c::SECTION, _) => "Clique onde a vista em corte vai ficar",
        (c::DETAIL, 0) => "Clique o centro do detalhe na vista",
        (c::DETAIL, 1) => "Clique para definir o raio do detalhe",
        (c::DETAIL, _) => "Clique onde a vista de detalhe vai ficar",
        (c::DIM_R | c::DIM_D, _) => "Clique num arco ou círculo da vista",
        (c::DIM_ANG, 0) => "Clique o vértice do ângulo",
        (c::DIM_ANG, _) => "Clique um ponto de cada lado do ângulo",
        (c::DIM_H | c::DIM_V | c::DIM_A, 0) => "Clique o primeiro vértice (snap nas arestas da vista)",
        (c::DIM_H | c::DIM_V | c::DIM_A, _) => "Clique o segundo vértice",
        (c::BALLOON | c::ROUGH | c::WELD, 0) => "Clique o ponto indicado (ponta da chamada)",
        (c::BALLOON | c::ROUGH | c::WELD, _) => "Clique onde o símbolo vai ficar",
        (c::NOTE, _) => "Clique onde a nota vai ficar",
        (c::AUTO_BALLOONS, _) => "Clique dois cantos para a janela; Shift+clique tira um balão; Enter confirma",
        (c::CENTER, _) => "Clique na borda ou dentro de um furo da vista",
        (c::T_BOM | c::T_HOLES | c::T_BENDS | c::T_CUT | c::T_FAI, _) => "Clique o canto superior esquerdo da tabela",
        _ => "",
    }
}

/// Executa um comando da barra.
pub fn command(app: &mut App, i: u8) {
    ensure(app);
    match i {
        c::NEW => {
            // diálogo curto: formato, orientação, norma, projeção, escala e origem (a peça aberta)
            let aberta = current_source(app);
            if let Some(st) = app.dwg.as_mut() {
                assistentes::abrir_novo(st, aberta);
            }
        }
        c::OPEN => {
            let Some(p) = crate::dialogo_dono::novo().add_filter(tr("Desenho Fenkra"), &["fkd"]).add_filter(tr("Desenho 2D (DXF, DWG, SVG)"), &["dxf", "dwg", "svg"]).pick_file() else { return };
            if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("fkd")) {
                // B211: o arquivo 2D vira um desenho novo, sem caminho: gravar pergunta onde
                match fenkra_conversor::folha::abrir_como_desenho(&p) {
                    Ok((d, r)) => {
                        app.settings.add_recent_file(&p);
                        app.dwg = Some(DwgState::new(d, None));
                        let fora: Vec<String> = r.fora.iter().map(|(t, n)| format!("{t} ({n})")).collect();
                        let mut m = format!("{}: {} {}, {} {}", tr("Desenho aberto"), r.esbocos, tr("esboços"), r.textos, tr("textos"));
                        if r.sem_unidade {
                            m.push_str(&format!(" · {}", tr("sem unidade no arquivo: valeu milímetro")));
                        }
                        if !fora.is_empty() {
                            m.push_str(&format!(" · {}: {}", tr("fora"), fora.join(", ")));
                        }
                        app.toast(m, false);
                    }
                    Err(e) => app.toast(format!("{}: {e}", tr("Não abriu o desenho")), true),
                }
                return;
            }
            match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| Drawing::from_json(&t)) {
                Ok(d) => {
                    app.settings.add_recent_file(&p);
                    app.dwg = Some(DwgState::new(d, Some(p)));
                }
                Err(e) => app.toast(format!("{}: {e}", tr("Não abriu o desenho")), true),
            }
        }
        c::SAVE => save(app, false),
        c::PDF | c::SVG | c::DXF => {
            let ext = match i {
                c::PDF => "pdf",
                c::SVG => "svg",
                _ => "dxf",
            };
            // diálogo com as folhas, a cor, o mapeamento de espessura e a prévia
            let st = app.dwg.as_mut().unwrap();
            assistentes::abrir_exportar(st, ext);
        }
        c::SHEET => {
            // a folha nova repete a atual: formato, orientação e modelo de folha (B512)
            let st = app.dwg.as_mut().unwrap();
            st.sheet = st.d.add_sheet_como(st.sheet);
        }
        c::BLOCO => bloco_ui::abrir(app.dwg.as_mut().unwrap()),
        c::AUTO_BALLOONS => {
            // B149: prévia com lado, distância e janela antes de confirmar
            let st = app.dwg.as_mut().unwrap();
            st.tool = Some(c::AUTO_BALLOONS);
            st.clicks.clear();
            baloes_ui::rearmar(st);
        }
        c::FAI_BALOES => inspecao_ui::alternar_baloes(app.dwg.as_mut().unwrap()),
        c::AUTO => {
            let (m, e) = automatico_ui::executar(app.dwg.as_mut().unwrap());
            app.toast(m, e);
        }
        c::FAI_CSV | c::FAI_XLSX => {
            let st = app.dwg.as_mut().unwrap();
            if let Some((m, e)) = inspecao_ui::exportar(st, i == c::FAI_XLSX) {
                app.toast(m, e);
            }
        }
        c::ESBOCO => {
            // com um esboço escolhido, o comando abre a edição dele; senão pede onde criar
            let st = app.dwg.as_mut().unwrap();
            if let Some(id) = st.cur().filter(|s| st.d.esbocos.iter().any(|e| e.id == *s)) {
                esboco_ui::editar(st, id);
            } else {
                esboco_ui::concluir(st);
                st.tool = Some(c::ESBOCO);
                st.clicks.clear();
            }
        }
        _ => {
            // vista pela câmera: direção atual do 3D (peça ou montagem)
            let cam = app.viewport.as_ref().map(|v| {
                let c = v.camera;
                let t = (c.eye() - c.target).normalize_or_zero();
                let (r, _) = c.basis();
                ([t.x as f64, t.y as f64, t.z as f64], [r.x as f64, r.y as f64, r.z as f64])
            });
            if i == c::VIEW_CAM && cam.is_none() {
                app.toast(tr("Abra a peça ou a montagem no 3D e escolha a vista com a câmera"), true);
                return;
            }
            let st = app.dwg.as_mut().unwrap();
            st.cam = cam;
            // a ferramenta arma mesmo com pré-requisito faltando: a folha diz o motivo na hora
            // (`block_reason`) e o clique certo resolve, em vez de um aviso depois do clique
            if needs_parent(i) {
                st.sel = st.cur().filter(|s| st.d.view(*s).is_some());
            }
            st.tool = Some(i);
            st.clicks.clear();
            st.tool_view = None;
            st.loose = false;
            st.reassign = None;
            st.corte_pronto = false;
            st.ci.limpar();
        }
    }
}

pub fn salvar(app: &mut App, ask: bool) {
    save(app, ask)
}

fn save(app: &mut App, ask: bool) {
    let Some(st) = app.dwg.as_mut() else { return };
    let path = match (&st.path, ask) {
        (Some(p), false) => p.clone(),
        _ => {
            let Some(p) = crate::dialogo_dono::novo().add_filter(tr("Desenho Fenkra"), &["fkd"]).set_file_name(format!("{}.fkd", st.d.name)).save_file() else { return };
            p
        }
    };
    // caminhos das origens ficam relativos à pasta do desenho quando possível
    let dir = path.parent().map(|p| p.to_path_buf());
    if st.path.as_ref().and_then(|p| p.parent()) != dir.as_deref() {
        let old = st.models.dir.clone();
        let fix = |s: &mut Source| {
            let full = fenkra_montagem::load::full_path(old.as_deref(), &s.path);
            if let Some(r) = dir.as_ref().and_then(|d| full.strip_prefix(d).ok()) {
                s.path = r.to_string_lossy().replace('\\', "/");
            } else {
                s.path = full.to_string_lossy().to_string();
            }
        };
        for v in &mut st.d.views {
            fix(&mut v.source);
        }
        for t in &mut st.d.tables {
            fix(&mut t.source);
        }
        if let Some(s) = st.source.as_mut() {
            fix(s);
        }
        st.models = Models::new(dir);
        st.last = st.d.clone();
        st.invalidate();
    }
    match fenkra_project::seguro::gravar_atomico(&path, st.d.to_json().as_bytes()) {
        Ok(()) => {
            st.path = Some(path.clone());
            st.modified = false;
            app.settings.add_recent_file(&path);
            app.toast(tr("Desenho salvo"), false);
        }
        Err(e) => app.toast(e.to_string(), true),
    }
}

/// Atalhos da bancada.
pub fn keys(app: &mut App, ctx: &egui::Context, save_k: bool, undo: bool, redo: bool, del: bool) {
    ensure(app);
    if save_k {
        save(app, false);
    }
    let typing = ctx.egui_wants_keyboard_input();
    let st = app.dwg.as_mut().unwrap();
    if undo {
        if let Some(prev) = st.undo.pop() {
            st.redo.push(std::mem::replace(&mut st.d, prev.clone()));
            st.last = prev;
            st.invalidate();
        }
    }
    if redo {
        if let Some(next) = st.redo.pop() {
            st.undo.push(std::mem::replace(&mut st.d, next.clone()));
            st.last = next;
            st.invalidate();
        }
    }
    if !typing && ctx.input(|i| i.key_pressed(egui::Key::Escape)) && bloco_ui::esc(st) {
        // Esc no editor de bloco: solta o arraste, depois conclui
    } else if !typing && ctx.input(|i| i.key_pressed(egui::Key::Escape)) && carimbo_ui::esc(st) {
        // Esc na conferência do carimbo: solta o campo, depois conclui
    } else if !typing && ctx.input(|i| i.key_pressed(egui::Key::Escape)) && selecao_ui::esc(st) {
        // Esc: cancela a linha à espera ou solta os objetos marcados
    } else if !typing && ctx.input(|i| i.key_pressed(egui::Key::Escape)) && esboco_ui::esc(st) {
        // Esc dentro do esboço: passo, ferramenta e, por fim, a edição
    } else if !typing && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        st.tool = None;
        st.corte_pronto = false;
        st.ci.limpar();
        st.clicks.clear();
        st.loose = false;
        st.reassign = None;
    }
    if del && (st.bloco.editando.is_some() || st.carimbo.editando.is_some()) {
        // no editor de bloco, Delete não apaga nada da folha
    } else if del && !typing && esboco_ui::apagar(st) {
        // Delete dentro do esboço apaga a seleção dele, não o esboço
    } else if del && !typing {
        if let Some(id) = st.sel.take().or(st.focus.take()) {
            st.d.delete(id);
        }
    }
    if !typing && ctx.input(|i| i.key_pressed(egui::Key::F2)) {
        st.renaming = st.sel;
    }
    if !typing && ctx.input(|i| i.key_pressed(egui::Key::F5)) {
        st.models.clear();
        st.invalidate();
    }
}

fn style_px(s: Style, z: f32) -> f32 {
    (s.width() as f32 * z).clamp(0.6, 6.)
}

/// Faixa da esquerda que a árvore transparente ocupa sobre a folha.
fn recuo_da_arvore(s: &crate::settings::Settings, largura_da_vista: f32) -> f32 {
    if s.arvore_fechada || s.arvore_minimizada {
        return 0.;
    }
    (s.arvore_desloc[0] + s.arvore_largura).clamp(0., largura_da_vista * 0.4)
}

/// Folha na tela.
pub fn canvas(app: &mut App, root: &mut egui::Ui) {
    ensure(app);
    if let Some((m, e)) = app.dwg.as_mut().and_then(|s| s.toast.take()) {
        app.toast(m, e);
    }
    let cur_src = current_source(app);
    egui::CentralPanel::no_frame().show(root, |ui| {
        let rect = ui.max_rect();
        let resp = ui.allocate_rect(rect, egui::Sense::click_and_drag());
        let st = app.dwg.as_mut().unwrap();
        let now = ui.ctx().input(|i| i.time);
        // B427: vistas de montagem calculadas em segundo plano que ficaram prontas
        if fundo_ui::sondar(st, ui.ctx()) {
            st.invalidate();
        }
        // o 3D mudou no disco? (de tempos em tempos)
        if now - st.last_check > 1.5 {
            st.last_check = now;
            if st.auto_update && st.models.refresh() {
                st.invalidate();
                // B371: as anotações importadas do 3D acompanham o modelo
                fenkra_desenho::importar::atualizar(&mut st.d, &mut st.models);
            }
            // sem atualização automática o arquivo pode ter mudado: o selo avisa
            st.states.clear();
        }
        // mudanças no desenho: desfazer e recalcular a folha
        layout::align_views(&mut st.d);
        if st.d != st.last {
            if !st.dragging {
                st.undo.push(st.last.clone());
                if st.undo.len() > 100 {
                    st.undo.remove(0);
                }
            }
            st.redo.clear();
            st.last = st.d.clone();
            st.modified = true;
            st.invalidate();
        }
        if !st.d.sheets.iter().any(|s| s.id == st.sheet) {
            st.sheet = st.d.sheets[0].id;
        }
        let size = st.d.sheet(st.sheet).map(|s| s.size()).unwrap_or([420., 297.]);
        let (w, h) = (size[0] as f32, size[1] as f32);
        if st.origin.is_none() {
            // B601: a árvore vai sobre a vista; a folha nasce ao lado dela, não por baixo
            // embaixo ficam as abas de folha e a linha do zoom: a moldura não passa por cima delas
            let livre = Rect::from_min_max(egui::pos2(rect.left() + recuo_da_arvore(&app.settings, rect.width()), rect.top()), egui::pos2(rect.right(), (rect.bottom() - 44.).max(rect.top() + 100.)));
            st.zoom = ((livre.width() - 40.) / w).min((livre.height() - 40.) / h).max(0.2);
            st.origin = Some(livre.center().to_vec2() - Vec2::new(w, h) * st.zoom / 2.);
        }
        // navegação: roda = zoom no cursor; botão do meio/direito = arrastar
        let hover = resp.hover_pos();
        let scroll = crate::zoom_roda::ler(ui.ctx(), &app.settings);
        if let (Some(m), true) = (hover, scroll != 0.) {
            let f = (scroll * 0.0025).exp();
            let o = st.origin.unwrap();
            let nz = (st.zoom * f).clamp(0.1, 60.);
            let k = nz / st.zoom;
            st.origin = Some(m.to_vec2() - (m.to_vec2() - o) * k);
            st.zoom = nz;
        }
        if resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary) {
            st.origin = Some(st.origin.unwrap() + resp.drag_delta());
        }
        let (o, z) = (st.origin.unwrap(), st.zoom);
        let to_scr = |p: V2| Pos2::new(o.x + p[0] as f32 * z, o.y + (h - p[1] as f32) * z);
        let to_mm = |s: Pos2| [((s.x - o.x) / z) as f64, (h - (s.y - o.y) / z) as f64];
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0., ui.visuals().panel_fill);
        let sheet_r = Rect::from_min_max(to_scr([0., size[1]]), to_scr([size[0], 0.]));
        painter.rect_filled(sheet_r.translate(Vec2::new(4., 4.)), 0., Color32::from_black_alpha(70));
        painter.rect_filled(sheet_r, 0., Color32::WHITE);
        // primitivas (refeitas só quando algo muda)
        if st.items.is_none() {
            let items = layout::sheet(&st.d, st.sheet, &mut st.models);
            st.boxes = layout::owner_boxes(&items);
            // camada travada: aparece, mas não se escolhe (B607)
            st.boxes.retain(|b| !fenkra_desenho::camadas_desenho::item_travado(&st.d, b.0));
            st.items = Some(items);
        }
        if st.states.is_empty() && !st.d.views.is_empty() {
            st.refresh_states();
        }
        // B607: contorno dos objetos marcados (estilo: selecao)
        for (_, lo, hi) in st.boxes.iter().filter(|b| st.lote.marcados.contains(&b.0)) {
            let r = Rect::from_two_pos(to_scr(*lo), to_scr(*hi)).expand(3.);
            painter.rect_stroke(r, 2., Stroke::new(1.5, crate::theme::accent(ui.visuals())), egui::StrokeKind::Outside);
        }
        // seleção: menor caixa que contém o ponto
        let mouse_mm = hover.map(to_mm);
        let pick = |st: &DwgState, p: V2| -> Option<Id> {
            st.boxes
                .iter()
                .filter(|(_, lo, hi)| p[0] >= lo[0] - 1. && p[0] <= hi[0] + 1. && p[1] >= lo[1] - 1. && p[1] <= hi[1] + 1.)
                .min_by(|a, b| ((a.2[0] - a.1[0]) * (a.2[1] - a.1[1])).total_cmp(&((b.2[0] - b.1[0]) * (b.2[1] - b.1[1]))))
                .map(|x| x.0)
        };
        let hot = if st.tool.is_none() && st.esb.editando.is_none() && st.bloco.editando.is_none() && st.carimbo.editando.is_none() { mouse_mm.and_then(|p| pick(st, p)) } else { None };
        let bold_fam = if crate::pmi_draw::fonts().iter().any(|f| f == "Arial negrito") { egui::FontFamily::Name("Arial negrito".into()) } else { egui::FontFamily::Proportional };
        let active = st.cur();
        let is_dim = |id: Option<Id>| id.is_some_and(|i| st.d.dims.iter().any(|d| d.id == i));
        // alça do texto da cota em edição/realçada (centro do texto, mm) e ponta da chamada
        let mut text_handle: Option<(Id, V2, f64)> = None;
        // B370: uma alça por ponta; a primeira só solta (a presa ao modelo se refaz por `alcas`),
        // as extras sempre, e soltá-las sobre uma aresta as prende ao modelo
        let tip_handle: Vec<(Id, usize, V2)> = active
            .and_then(|a| st.d.notes.iter().find(|n| n.id == a))
            .map(|n| {
                let ancorada = |k: usize| k == 0 && n.anchor3.is_some();
                let pts = n.leader.into_iter().chain(n.leaders_extra.iter().copied());
                let mut o: Vec<(Id, usize, V2)> = pts.enumerate().filter(|(k, _)| !ancorada(*k)).map(|(k, t)| (n.id, k, t)).collect();
                // extras presas ao modelo: a alça fica onde a vista as põe hoje
                if n.anchors_extra.iter().any(|a| a.is_some()) {
                    let mut n2 = n.clone();
                    fenkra_desenho::setas_nota::acompanhar_modelo(&st.d, &mut n2, &mut st.models);
                    o = n2.leader.into_iter().chain(n2.leaders_extra.iter().copied()).enumerate().filter(|(k, _)| !ancorada(*k)).map(|(k, t)| (n.id, k, t)).collect();
                }
                o
            })
            .unwrap_or_default();
        // B149: losango em cada nó das chamadas do balão; arrastar move o nó
        let no_handle: Vec<(Id, usize, usize, V2)> = active
            .and_then(|a| st.d.notes.iter().find(|n| n.id == a))
            .and_then(|n| n.balao.as_ref().map(|b| (n.id, b.nos.clone())))
            .map(|(id, nos)| nos.iter().enumerate().flat_map(|(k, v)| v.iter().enumerate().map(move |(i, p)| (id, k, i, *p))).collect())
            .unwrap_or_default();
        // B370: quadrado no início de cada seta (onde sai da caixa do texto); arrastar troca o lado
        let saida_handle: Vec<(Id, usize, V2)> = active
            .and_then(|a| st.d.notes.iter().find(|n| n.id == a && n.style.angle == 0. && !n.style.mirror).cloned())
            .and_then(|n| {
                let (lo, hi) = layout::caixa_da_nota(&st.d, &n, &mut st.models)?;
                let mut n2 = n.clone();
                fenkra_desenho::setas_nota::acompanhar_modelo(&st.d, &mut n2, &mut st.models);
                let pts = fenkra_desenho::setas_nota::pontas(&n2);
                Some(pts.iter().enumerate().map(|(k, t)| (n.id, k, fenkra_desenho::setas_nota::ponto_de_saida(lo, hi, *t, fenkra_desenho::setas_nota::lado(&n, k)))).collect())
            })
            .unwrap_or_default();
        let items = st.items.as_ref().unwrap();
        for it in items {
            let mine = it.owner.is_some();
            let own = it.color.map(|c| Color32::from_rgb(c[0], c[1], c[2])).unwrap_or(Color32::BLACK);
            let col = if mine && it.owner == st.sel {
                Color32::from_rgb(20, 110, 230)
            } else if mine && (it.owner == hot || it.owner == st.focus) {
                Color32::from_rgb(70, 150, 255)
            } else if it.alert {
                ui.visuals().error_fg_color
            } else {
                own
            };
            match &it.prim {
                Prim::Line { pts, style } => {
                    let pts: Vec<Pos2> = pts.iter().map(|p| to_scr(*p)).collect();
                    let w = it.width.map(|w| (w as f32 * z).clamp(0.6, 14.)).unwrap_or_else(|| style_px(*style, z));
                    let stroke = Stroke::new(w, col);
                    let dash = style.dash();
                    if dash.is_empty() {
                        painter.add(egui::Shape::line(pts, stroke));
                    } else {
                        let (d, g) = ((dash[0] as f32 * z).max(3.), (dash[1] as f32 * z).max(2.));
                        painter.extend(egui::Shape::dashed_line(&pts, stroke, d, g));
                    }
                }
                Prim::Fill { pts } => {
                    // fundos e sombreado (cor própria) não mudam com o realce; pintados como malha
                    // (sem anti-serrilhado: triângulos finos não viram espinhos)
                    if it.color.is_some() {
                        let mut m = egui::Mesh::default();
                        for p in pts {
                            m.colored_vertex(to_scr(*p), own);
                        }
                        for k in 1..pts.len().saturating_sub(1) {
                            m.add_triangle(0, k as u32, k as u32 + 1);
                        }
                        painter.add(egui::Shape::mesh(m));
                    } else {
                        painter.add(egui::Shape::convex_polygon(pts.iter().map(|p| to_scr(*p)).collect(), col, Stroke::NONE));
                    }
                }
                Prim::Text { pos, text, size, angle, align } => {
                    if mine && it.owner == active && is_dim(it.owner) {
                        let a = angle.to_radians();
                        text_handle = Some((it.owner.unwrap(), [pos[0] - a.sin() * size / 2., pos[1] + a.cos() * size / 2.], *size));
                    }
                    let px = (*size as f32 * z / 0.72).max(1.);
                    if px < 2.5 {
                        continue;
                    }
                    let fam = if it.bold { bold_fam.clone() } else { egui::FontFamily::Proportional };
                    let g = painter.layout_no_wrap(text.clone(), egui::FontId::new(px, fam), col);
                    let fx = match align {
                        Align::Left => 0.,
                        Align::Center => -g.size().x / 2.,
                        Align::Right => -g.size().x,
                    };
                    // ângulo da folha (anti-horário) → tela (y para baixo)
                    let th = -(*angle as f32).to_radians();
                    let off = Vec2::new(fx, -px * 0.95);
                    let rot = Vec2::new(off.x * th.cos() - off.y * th.sin(), off.x * th.sin() + off.y * th.cos());
                    let base = to_scr(*pos);
                    painter.add(egui::epaint::TextShape::new(base + rot, g, col).with_angle(th));
                }
            }
        }
        // selo de estado no canto de cada vista (forma e texto, não só a cor)
        // vista atualizada é o normal: o selo sobre a folha só aparece quando há o que avisar (B430). O
        // estado "Atualizada" fica no painel da vista, fora da área de desenho
        for (id, state) in st.states.iter().filter(|(id, s)| crate::arvore_nomes::selo_na_folha(**s == ViewState::Atualizada) && st.d.view(**id).is_some_and(|v| v.sheet == st.sheet)) {
            let Some((_, _, hi)) = st.boxes.iter().find(|b| b.0 == *id) else { continue };
            seal(&painter, ui, to_scr(*hi), *state);
        }
        // âncora quebrada na cota ou nota em foco: alça "Reatribuir" (acende os candidatos na vista)
        if st.tool.is_none() && st.reassign.is_none() {
            if let Some((id, bad)) = active.and_then(|a| st.broken.get(&a).map(|b| (a, b.clone()))) {
                if let Some((_, _, hi)) = st.boxes.iter().find(|b| b.0 == id) {
                    let err = ui.visuals().error_fg_color;
                    let g = painter.layout_no_wrap(tr("Reatribuir").to_string(), egui::FontId::proportional(12.), err);
                    let r = Rect::from_min_size(to_scr(*hi) + Vec2::new(4., -g.size().y - 12.), g.size() + Vec2::new(10., 6.));
                    painter.rect_filled(r, 3., ui.visuals().window_fill);
                    painter.rect_stroke(r, 3., Stroke::new(1.5, err), egui::StrokeKind::Inside);
                    painter.galley(r.min + Vec2::new(5., 3.), g, err);
                    if crate::teclado::anel(ui, ui.interact(r, ui.scope_id().with(("reatribuir", id.0)), egui::Sense::click())).clicked() {
                        st.reassign = Some((id, bad[0]));
                    }
                }
            }
        }
        soltas_ui::faixa(ui.ctx(), st, rect, h);
        // alças: texto da cota (arrastar solta o texto) e ponta da chamada
        let orange = Color32::from_rgb(255, 130, 20);
        if st.tool.is_none() {
            if let Some((_, c, _)) = text_handle {
                painter.rect_stroke(Rect::from_center_size(to_scr(c), Vec2::splat(11.)), 2., Stroke::new(1.8, orange), egui::StrokeKind::Middle);
            }
            for (_, _, t) in &saida_handle {
                painter.rect_stroke(Rect::from_center_size(to_scr(*t), Vec2::splat(8.)), 1., Stroke::new(1.8, orange), egui::StrokeKind::Middle);
            }
            for (_, _, t) in &tip_handle {
                painter.circle_stroke(to_scr(*t), 5.5, Stroke::new(1.8, orange));
            }
            for (_, _, _, p) in &no_handle {
                let c = to_scr(*p);
                painter.add(egui::Shape::closed_line(vec![c + Vec2::new(0., -5.), c + Vec2::new(5., 0.), c + Vec2::new(0., 5.), c + Vec2::new(-5., 0.)], Stroke::new(1.8, orange)));
            }
        }
        // alças diretas da vista em foco (B250)
        if st.tool.is_none() && st.reassign.is_none() && st.esb.editando.is_none() && st.bloco.editando.is_none() && st.carimbo.editando.is_none() {
            // numa camada acima das janelas flutuantes (painel de comando): uma alça sob o painel
            // continua visível e clicável em vez de ficar escondida atrás dele
            let ctx = ui.ctx().clone();
            egui::Area::new(egui::Id::new("dwg_alcas")).order(egui::Order::Foreground).fixed_pos(rect.min).show(&ctx, |ui2| {
                ui2.set_clip_rect(rect);
                let pa = ui2.painter().with_clip_rect(rect);
                alcas::show(ui2, &pa, st, &to_scr, &to_mm, z);
            });
        }
        // ---------- ferramentas
        let snap = |st: &mut DwgState, p: V2, view_only: Option<Id>| -> Option<(Id, V2, V2)> {
            // vértice mais próximo (extremos das polilinhas) das vistas da folha, em mm da folha
            let tol = (10. / z) as f64;
            let mut best: Option<(f64, Id, V2, V2)> = None;
            let views: Vec<View> = st.d.views.iter().filter(|v| v.sheet == st.sheet && view_only.is_none_or(|x| x == v.id)).cloned().collect();
            for v in &views {
                let pr = st.models.proj(&st.d, v.id);
                for (pl, _) in &pr.lines {
                    let n = pl.len();
                    let mut cands = vec![pl[0], pl[n - 1]];
                    if n > 2 {
                        // ponto médio das retas (para cotar até o meio) não; centro dos arcos sim
                        if let Some((c, _)) = arc_center(pl) {
                            cands.push(c);
                        }
                    }
                    for q in cands {
                        let s = layout::to_sheet(v, &pr, q);
                        let d = ((s[0] - p[0]).powi(2) + (s[1] - p[1]).powi(2)).sqrt();
                        if d < tol && best.as_ref().is_none_or(|b| d < b.0) {
                            best = Some((d, v.id, s, q));
                        }
                    }
                }
            }
            best.map(|b| (b.1, b.2, b.3))
        };
        let view_at = |st: &DwgState, p: V2| -> Option<Id> {
            st.boxes.iter().filter(|(id, lo, hi)| st.d.view(*id).is_some() && p[0] >= lo[0] && p[0] <= hi[0] && p[1] >= lo[1] && p[1] <= hi[1]).map(|x| x.0).next()
        };
        if let Some(target) = st.reassign {
            reassign_pass(st, ui, &painter, rect, &resp, mouse_mm, &to_scr, target);
        } else if st.bloco.editando.is_some() {
            bloco_ui::tratar(ui, &painter, st, &resp, mouse_mm, &to_scr, &to_mm, z, rect);
        } else if st.carimbo.editando.is_some() {
            carimbo_ui::tratar(&painter, ui, st, &resp, mouse_mm, &to_scr);
        } else if st.lote.armado.is_some() {
            if let Some(p) = mouse_mm.filter(|_| resp.clicked_by(egui::PointerButton::Primary)) {
                selecao_ui::clique(st, p);
            }
        } else if st.esb.editando.is_some() {
            esboco_ui::tratar(ui, &painter, st, &resp, mouse_mm, &to_scr, z, rect, &snap);
        } else if st.tool == Some(c::ESBOCO) {
            esboco_ui::colocar(ui, &painter, st, &resp, mouse_mm, &to_scr, &view_at, rect);
        } else if st.tool == Some(c::DIM_SMART) {
            let dica = block_reason(st);
            if let Some(r) = dica {
                painter.text(rect.center_top() + Vec2::new(0., 10.), egui::Align2::CENTER_TOP, tr(r), egui::FontId::proportional(14.), ui.visuals().warn_fg_color);
            } else {
                cota_inteligente::tratar(ui, &painter, st, &resp, mouse_mm, &to_scr, &snap, &view_at, rect);
            }
        } else if let Some(tool) = st.tool {
            let blocked = block_reason(st);
            let passo = tr(blocked.unwrap_or_else(|| corte_ui::dica(st).or_else(|| vistas_ui::dica(st)).unwrap_or_else(|| if tool == c::CENTER { centros_ui::dica(st) } else { hint(tool, st.clicks.len()) })));
            let nome = crate::toolbar::nome_do_desenho(tool).map(|n| format!("{}: ", tr(n))).unwrap_or_default();
            let cor = if blocked.is_some() { crate::theme::st_warn() } else { crate::theme::accent(ui.visuals()) };
            crate::faixa_instrucao::propor(ui.ctx(), crate::faixa_instrucao::Prioridade::Instrucao, format!("{nome}{passo} · Esc {}", tr("cancela")), Some(cor));
            crate::faixa_instrucao::mostrar(ui, rect);
            let dim_tool = (c::DIM_H..=c::DIM_ANG).contains(&tool);
            // marcador do snap sob o mouse
            if let Some(m) = mouse_mm {
                if dim_tool && !matches!(tool, c::DIM_R | c::DIM_D) {
                    if let Some((_, s, _)) = snap(st, m, st.tool_view) {
                        painter.circle_stroke(to_scr(s), 5., Stroke::new(2., Color32::from_rgb(255, 120, 0)));
                    }
                }
                for c in &st.clicks {
                    painter.circle_filled(to_scr(*c), 3.5, Color32::from_rgb(255, 120, 0));
                }
                if let Some(last) = st.clicks.last() {
                    painter.line_segment([to_scr(*last), to_scr(m)], Stroke::new(1., Color32::from_rgb(255, 120, 0)));
                }
                corte_ui::guia(&painter, st, &to_scr, m, crate::theme::accent(ui.visuals()));
                vistas_ui::guia(&painter, st, &to_scr, m, crate::theme::accent(ui.visuals()));
            }
            // fantasma preso ao cursor (nada é criado antes da confirmação)
            st.ctrl_livre = ui.ctx().input(|i| i.modifiers.ctrl);
            if let Some(m) = mouse_mm.filter(|_| blocked.is_none()) {
                if let Some(g) = ghost::compute(st, m, &snap, &view_at) {
                    ghost::paint(ui, &painter, &g, &to_scr, z);
                }
            }
            options::bar(ui.ctx(), st, rect, cur_src.clone());
            // Enter confirma na posição do cursor, como o clique
            let enter = !ui.ctx().egui_wants_keyboard_input() && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter));
            st.baloes.shift = ui.ctx().input(|i| i.modifiers.shift);
            if tool == c::AUTO_BALLOONS {
                if let Some(aviso) = baloes_ui::barra(ui.ctx(), st, rect) {
                    st.toast = Some(aviso);
                }
            }
            if enter && tool == c::AUTO_BALLOONS {
                st.toast = Some(baloes_ui::terminar(st));
            } else if enter && (corte_ui::terminar(st) || centros_ui::terminar(st) || vistas_ui::terminar(st)) {
                // Enter conclui a linha de corte (ou o contorno do detalhe): o clique seguinte posiciona
            } else if resp.clicked_by(egui::PointerButton::Primary) || (enter && resp.hovered()) {
                if let Some(m) = mouse_mm {
                    let m = ghost::placed(st, tool, m);
                    if block_reason(st).is_some() {
                        // pré-requisito faltando: o clique numa vista a escolhe como mãe
                        if needs_parent(tool) {
                            if let Some(v) = view_at(st, m).filter(|v| st.d.view(*v).is_some_and(|x| !matches!(x.kind, ViewKind::Detail { .. }))) {
                                st.sel = Some(v);
                            }
                        }
                    } else {
                        click(app, m, &snap, &view_at);
                    }
                }
            }
        } else {
            // 1 clique realça, 2 cliques editam, clicar e arrastar move, botão direito = opções
            let near = |a: V2, b: V2, r: f64| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt() < r;
            if resp.double_clicked() {
                match mouse_mm.and_then(|p| pick(st, p)) {
                    Some(id) if st.d.esbocos.iter().any(|e| e.id == id) => esboco_ui::editar(st, id),
                    Some(id) => {
                        st.sel = Some(id);
                        st.focus = Some(id);
                        st.props_open = false;
                        if st.d.dims.iter().any(|d| d.id == id) {
                            st.dim_edit = Some(id);
                        }
                    }
                    None => {
                        // B512: dois cliques no bloco de título abrem o editor dele
                        let no_bloco = mouse_mm.zip(st.d.sheet(st.sheet)).is_some_and(|(p, sh)| {
                            let (lo, hi) = fenkra_desenho::ocupacao::legenda_da_folha(&st.d, sh);
                            p[0] >= lo[0] && p[0] <= hi[0] && p[1] >= lo[1] && p[1] <= hi[1]
                        });
                        if no_bloco {
                            bloco_ui::abrir(st);
                        } else {
                            st.origin = None;
                        }
                    }
                }
            } else if resp.clicked_by(egui::PointerButton::Primary) {
                // cabeçalho de tabela ordena; etiqueta de furo destaca a linha (B295)
                // B607: Shift+clique marca objetos para mudar de camada juntos
                let shift = ui.input(|i| i.modifiers.shift);
                if let Some(id) = mouse_mm.filter(|_| shift).and_then(|p| pick(st, p)) {
                    selecao_ui::marcar(st, id);
                }
                let usada = shift || mouse_mm.is_some_and(|q| tabelas_ui::clique(st, q));
                if !usada {
                    let p = mouse_mm.and_then(|p| pick(st, p));
                    st.focus = p;
                    if p != st.sel {
                        st.sel = None;
                    }
                }
            } else if resp.drag_started_by(egui::PointerButton::Primary) {
                let origin = ui.ctx().input(|i| i.pointer.press_origin()).map(to_mm).or(mouse_mm);
                st.drag_kind = 0;
                if let Some(o) = origin {
                    let tol = (8. / z) as f64;
                    if let Some((id, c, s)) = text_handle.filter(|(_, c, s)| near(o, *c, (s * 1.2).max(tol))) {
                        let _ = (c, s);
                        st.focus = Some(id);
                        st.drag_kind = 1;
                    } else if let Some((id, k, i, _)) = no_handle.iter().copied().find(|(_, _, _, p)| near(o, *p, tol)) {
                        st.focus = Some(id);
                        st.drag_kind = 4;
                        st.drag_seta = k;
                        st.drag_no = i;
                    } else if let Some((id, k, _)) = saida_handle.iter().copied().find(|(_, _, t)| near(o, *t, tol)) {
                        st.focus = Some(id);
                        st.drag_kind = 3;
                        st.drag_seta = k;
                    } else if let Some((id, k, t)) = tip_handle.iter().copied().find(|(_, _, t)| near(o, *t, tol)) {
                        st.focus = Some(id);
                        st.drag_kind = 2;
                        st.drag_seta = k;
                        // uma ponta extra presa ao modelo solta-se onde está para ser arrastada
                        if let Some(n) = st.d.notes.iter_mut().find(|n| n.id == id) {
                            if k >= 1 && fenkra_desenho::setas_nota::ancora(n, k).is_some() {
                                fenkra_desenho::setas_nota::mover(n, k, t);
                                fenkra_desenho::setas_nota::prender(n, k, None);
                            }
                        }
                    } else {
                        let id = pick(st, o);
                        if id != st.sel {
                            st.sel = None;
                        }
                        st.focus = id;
                    }
                }
                alcas::begin_drag(st);
            } else if resp.dragged_by(egui::PointerButton::Primary) && st.dragging {
                let dv = resp.drag_delta();
                let dm = [(dv.x / z) as f64, (-dv.y / z) as f64];
                if let Some(id) = st.focus {
                    match st.drag_kind {
                        1 => {
                            if let Some(d) = st.d.dims.iter_mut().find(|d| d.id == id) {
                                let t = d.text_pos.get_or_insert([0., 0.]);
                                *t = [t[0] + dm[0], t[1] + dm[1]];
                            }
                        }
                        2 => {
                            let k = st.drag_seta;
                            if let Some(n) = st.d.notes.iter_mut().find(|n| n.id == id) {
                                if let Some(l) = fenkra_desenho::setas_nota::pontas(n).get(k).copied() {
                                    fenkra_desenho::setas_nota::mover(n, k, [l[0] + dm[0], l[1] + dm[1]]);
                                }
                            }
                        }
                        4 => {
                            let (k, i) = (st.drag_seta, st.drag_no);
                            if let Some(p) = st.d.notes.iter_mut().find(|n| n.id == id).and_then(|n| n.balao.as_mut()).and_then(|b| b.nos.get_mut(k)).and_then(|v| v.get_mut(i)) {
                                *p = [p[0] + dm[0], p[1] + dm[1]];
                            }
                        }
                        3 => {
                            // a alça de saída escolhe o lado da caixa mais perto do cursor

                            let k = st.drag_seta;
                            if let (Some(p), Some(n)) = (mouse_mm, st.d.notes.iter().find(|n| n.id == id).cloned()) {
                                if let Some((lo, hi)) = layout::caixa_da_nota(&st.d, &n, &mut st.models) {
                                    let lado = fenkra_desenho::setas_nota::lado_pelo_ponto(lo, hi, p);
                                    if let Some(n) = st.d.notes.iter_mut().find(|n| n.id == id) {
                                        fenkra_desenho::setas_nota::definir_lado(n, k, lado);
                                    }
                                }
                            }
                        }
                        _ => move_item(st, id, dm),
                    }
                }
            }
            if resp.secondary_clicked() {
                st.ctx_item = mouse_mm.and_then(|p| pick(st, p));
                if st.ctx_item.is_some() {
                    st.focus = st.ctx_item;
                }
            }
        }
        let st = app.dwg.as_mut().unwrap();
        if resp.drag_stopped() {
            // ponta da chamada solta sobre uma aresta: fica presa à vista (associativa)
            if st.dragging && st.drag_kind == 2 {
                if let Some(id) = st.focus {
                    let k = st.drag_seta;
                    let tip = st.d.notes.iter().find(|n| n.id == id).and_then(|n| fenkra_desenho::setas_nota::pontas(n).get(k).copied());
                    if let Some(t) = tip {
                        let hit = snap(st, t, None);
                        let assoc = hit.and_then(|(vid, s, q)| {
                            let p = st.models.proj(&st.d, vid);
                            p.axes.map(|ax| (vid, s, ax.unproject(q)))
                        });
                        if let Some(n) = st.d.notes.iter_mut().find(|n| n.id == id) {
                            if let Some((vid, s, a3)) = assoc {
                                // as pontas de uma nota seguem todas a mesma vista
                                if k == 0 || n.view == Some(vid) || n.view.is_none() {
                                    n.view = Some(vid);
                                    fenkra_desenho::setas_nota::prender(n, k, Some(a3));
                                    fenkra_desenho::setas_nota::mover(n, k, s);
                                }
                            }
                        }
                    }
                }
            }
            alcas::end_drag(st);
        }
        if st.tool.is_none() && st.esb.editando.is_none() && st.bloco.editando.is_none() && st.carimbo.editando.is_none() {
            let item = st.ctx_item;
            resp.context_menu(|ui| {
                crate::acabamento_ui::menu(ui);
                ctx_menu(ui, st, item)
            });
        }
        // folha e escala no rodapé
        let info = format!("{} — {} {}   ·   {}: {:.0}%", st.d.name, st.d.sheet(st.sheet).map(|s| s.name.clone()).unwrap_or_default(), st.d.sheet(st.sheet).map(|s| s.format.label()).unwrap_or(""), tr("zoom"), z / 3.78 * 100.);
        painter.text(rect.center_bottom() + Vec2::new(0., -30.), egui::Align2::CENTER_BOTTOM, info, egui::FontId::proportional(12.), ui.visuals().weak_text_color());
        // folhas: abas no rodapé à direita
        let sheets: Vec<(Id, String)> = st.d.sheets.iter().map(|s| (s.id, s.name.clone())).collect();
        let mut x = rect.right() - 12.;
        for (id, name) in sheets.iter().rev() {
            let g = painter.layout_no_wrap(name.clone(), egui::FontId::proportional(12.), Color32::BLACK);
            let r = Rect::from_min_size(Pos2::new(x - g.size().x - 14., rect.bottom() - 50.), Vec2::new(g.size().x + 14., 20.));
            let active = *id == st.sheet;
            painter.rect_filled(r, 4., if active { Color32::WHITE } else { Color32::from_gray(200) });
            painter.galley(r.min + Vec2::new(7., 3.), g, Color32::BLACK);
            if crate::teclado::anel(ui, ui.interact(r, ui.scope_id().with(("aba_folha", id.0)), egui::Sense::click())).clicked() {
                st.sheet = *id;
                st.sel = None;
                st.invalidate();
                st.origin = None;
            }
            x = r.left() - 4.;
        }
        fundo_ui::barra(ui, st, rect);
        dim_edit_window(ui.ctx(), st);
        let (pedido, msg) = assistentes::janelas(ui.ctx(), st, cur_src.clone());
        st.toast = msg;
        if let Some(assistentes::Pedido::Criar(d, origem)) = pedido {
            let aviso = st.modified.then(|| (tr("O desenho atual tinha alterações não salvas — começando um novo.").to_string(), false));
            *st = DwgState::new(d, None);
            st.source = origem;
            st.toast = aviso;
        }
    });
}

/// Reatribuição de âncora: acende os vértices candidatos da vista (o mais perto da âncora antiga
/// maior) e o clique no escolhido recoloca a âncora; segue para a próxima quebrada, se houver.
#[allow(clippy::too_many_arguments)]
fn reassign_pass(st: &mut DwgState, ui: &egui::Ui, painter: &egui::Painter, rect: Rect, resp: &egui::Response, mouse_mm: Option<V2>, to_scr: &dyn Fn(V2) -> Pos2, target: (Id, usize)) {
    let (id, idx) = target;
    let (vid, old) = match (st.d.dims.iter().find(|d| d.id == id), st.d.notes.iter().find(|n| n.id == id)) {
        (Some(dm), _) => (dm.view, dm.anchors.get(idx).copied()),
        (_, Some(n)) => (n.view.unwrap_or(Id(0)), n.anchor3),
        _ => (Id(0), None),
    };
    let (Some(v), Some(old)) = (st.d.view(vid).cloned(), old) else {
        st.reassign = None;
        return;
    };
    let p = st.models.proj(&st.d, vid);
    let Some(ax) = p.axes else {
        st.reassign = None;
        return;
    };
    let q_old = ax.project(old);
    let cands = layout::nearest_candidates(&p, q_old, 40);
    let col = ui.visuals().selection.stroke.color;
    let err = ui.visuals().error_fg_color;
    let at_old = to_scr(layout::to_sheet(&v, &p, q_old));
    painter.line_segment([at_old + Vec2::new(-6., -6.), at_old + Vec2::new(6., 6.)], Stroke::new(2., err));
    painter.line_segment([at_old + Vec2::new(-6., 6.), at_old + Vec2::new(6., -6.)], Stroke::new(2., err));
    let scr: Vec<Pos2> = cands.iter().map(|c| to_scr(layout::to_sheet(&v, &p, *c))).collect();
    for (i, s) in scr.iter().enumerate() {
        painter.circle_stroke(*s, if i == 0 { 7. } else { 4.5 }, Stroke::new(if i == 0 { 2.2 } else { 1.4 }, col));
    }
    painter.text(
        rect.center_top() + Vec2::new(0., 10.),
        egui::Align2::CENTER_TOP,
        format!("{} {}   (Esc {})", tr("Clique o vértice que substitui a âncora"), idx + 1, tr("cancela")),
        egui::FontId::proportional(14.),
        ui.visuals().text_color(),
    );
    let _ = mouse_mm;
    if resp.clicked_by(egui::PointerButton::Primary) {
        let Some(click) = ui.ctx().input(|i| i.pointer.interact_pos()) else { return };
        let best = scr.iter().enumerate().map(|(i, s)| (i, s.distance(click))).filter(|(_, d)| *d < 16.).min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((i, _)) = best else { return };
        let q = cands[i];
        let ok = if st.d.dims.iter().any(|d| d.id == id) { layout::reassign_dim_anchor(&mut st.d, id, idx, q, &p) } else { layout::reassign_note_anchor(&mut st.d, id, q, &p) };
        if ok {
            st.refresh_broken();
            st.reassign = st.broken.get(&id).and_then(|b| b.first().copied()).map(|n| (id, n));
        }
    }
}

/// Caixa de edição da cota (duplo clique): texto com o marcador do valor medido, precisão,
/// tolerância tipada e símbolos, com o resultado ao vivo.
fn dim_edit_window(ctx: &egui::Context, st: &mut DwgState) {
    let Some(id) = st.dim_edit else { return };
    let Some(dm0) = st.d.dims.iter().find(|d| d.id == id).cloned() else {
        st.dim_edit = None;
        return;
    };
    let measured = st.d.view(dm0.view).cloned().and_then(|v| {
        let p = st.models.proj(&st.d, v.id);
        layout::dim_value(&dm0, &v, &p).map(|x| x.0)
    });
    let mut dm = dm0.clone();
    let (mut open, mut close) = (true, false);
    let decimals = st.d.decimals;
    egui::Window::new(format!("{} — {}", tr("Editar cota"), tr(dm.kind.label()))).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
        ui.label(tr("Texto"));
        ui.text_edit_singleline(&mut dm.text);
        ui.horizontal_wrapped(|ui| {
            if ui.small_button(format!("<> {}", tr("valor"))).on_hover_text(tr("insere o marcador do valor medido")).clicked() {
                dm.text.push_str("<>");
            }
            for sym in ["Ø", "°", "±", "R", "□", "×"] {
                if ui.small_button(sym).clicked() {
                    dm.text.push_str(sym);
                }
            }
        });
        ui.label(RichText::new(tr("Vazio = valor medido. O marcador <> vira o valor (ex.: 4x <> passante).")).weak().small());
        ui.horizontal(|ui| {
            let mut own = dm.precision.is_some();
            if crate::editor::check(ui, &mut own, "Precisão própria").changed() {
                dm.precision = own.then_some(decimals);
            }
            match dm.precision.as_mut() {
                Some(pr) => {
                    ui.add(crate::ui_ext::dv(pr).range(0..=4));
                }
                None => {
                    ui.label(RichText::new(format!("{}: {decimals}", tr("casas do desenho"))).weak().small());
                }
            }
        });
        ui.horizontal(|ui| {
            let mut propria = dm.opcoes.precisao_tol.is_some();
            if crate::editor::check(ui, &mut propria, "Precisão própria da tolerância").changed() {
                dm.opcoes.precisao_tol = propria.then(|| dm.precision.unwrap_or(decimals));
            }
            if let Some(pr) = dm.opcoes.precisao_tol.as_mut() {
                ui.add(crate::ui_ext::dv(pr).range(0..=4));
            }
        });
        ui.horizontal_wrapped(|ui| {
            if matches!(dm.kind, DimKind::Horizontal | DimKind::Vertical | DimKind::Aligned) {
                crate::editor::check(ui, &mut dm.opcoes.como_diametro, "Como diâmetro (Ø)");
                // B149: peça simétrica cotada do eixo; o valor é o dobro do medido
                crate::editor::check(ui, &mut dm.opcoes.meia, "Meia cota (a partir do eixo)").on_hover_text(tr("O primeiro ponto é o eixo: a cota fica só de um lado, sem a seta do eixo, e mostra o dobro da distância."));
            }
            if dm.kind == DimKind::Angle {
                crate::editor::check(ui, &mut dm.opcoes.arco, "Comprimento do arco (⌒)").on_hover_text(tr("Mostra o comprimento do arco entre os dois pontos, raio vezes ângulo, no lugar do ângulo."));
            }
            crate::editor::check(ui, &mut dm.opcoes.parenteses, "Entre parênteses (referência)");
            crate::editor::check(ui, &mut dm.opcoes.inspecao, "Inspeção (oval)");
        });
        ui.horizontal(|ui| {
            ui.label(tr("Tolerância"));
            egui::ComboBox::from_id_salt(("tol_modo", id.0)).selected_text(tr(dm.tol_mode.label())).show_ui(ui, |ui| {
                for m in TolMode::ALL {
                    ui.selectable_value(&mut dm.tol_mode, m, tr(m.label()));
                }
            });
        });
        match dm.tol_mode {
            TolMode::Livre => {
                ui.text_edit_singleline(&mut dm.tol);
                opcoes_do_ajuste(ui, &mut dm);
                ui.horizontal_wrapped(|ui| {
                    for t in ["±0,1", "+0,1/0", "H7", "h6", "g6"] {
                        if ui.small_button(t).clicked() {
                            dm.tol = t.into();
                        }
                    }
                });
            }
            TolMode::Simetrica => {
                ui.horizontal(|ui| {
                    ui.label("±");
                    ui.add(crate::ui_ext::dv(&mut dm.tol_a).range(0.0..=100.).speed(0.01));
                    ui.label("mm");
                });
            }
            TolMode::Bilateral => {
                ui.horizontal(|ui| {
                    ui.label("+");
                    ui.add(crate::ui_ext::dv(&mut dm.tol_a).range(0.0..=100.).speed(0.01));
                    ui.label("/ −");
                    ui.add(crate::ui_ext::dv(&mut dm.tol_b).range(0.0..=100.).speed(0.01));
                    ui.label("mm");
                });
            }
        }
        if let Some(val) = measured {
            ui.separator();
            ui.label(RichText::new(format!("{} {}", tr("Resultado:"), layout::dim_text(&st.d, &dm, val))).strong());
        }
        if ui.button(tr("Pronto")).clicked() {
            close = true;
        }
    });
    if dm != dm0 {
        if let Some(x) = st.d.dims.iter_mut().find(|d| d.id == id) {
            *x = dm;
        }
    }
    if !open || close {
        st.dim_edit = None;
    }
}

/// Estilo da barra de opções (renderização, ocultas, rótulo) numa vista recém-criada.
fn style_new(st: &mut DwgState, id: Id) {
    let (render, hidden, label) = (st.new_render, st.new_hidden, st.new_label.trim().to_string());
    if let Some(v) = st.d.views.iter_mut().find(|v| v.id == id) {
        v.render = render;
        v.hidden_lines = hidden;
        if !label.is_empty() {
            v.name = label;
        }
    }
}

/// Cor do estado: tokens do tema (erro, aviso, texto discreto).
fn state_color(ui: &egui::Ui, s: ViewState) -> Color32 {
    match s {
        ViewState::Atualizada => ui.visuals().weak_text_color(),
        ViewState::Desatualizada => ui.visuals().warn_fg_color,
        ViewState::Erro => ui.visuals().error_fg_color,
    }
}

/// Símbolo que acompanha a cor do estado (daltonismo: nunca só a cor).
fn state_icon(s: ViewState) -> &'static str {
    match s {
        ViewState::Atualizada => "●",
        ViewState::Desatualizada => "▲",
        ViewState::Erro => "■",
    }
}

/// Selo de estado da vista, preso ao canto superior direito dela.
fn seal(painter: &egui::Painter, ui: &egui::Ui, corner: Pos2, s: ViewState) {
    let col = state_color(ui, s);
    let g = painter.layout_no_wrap(format!("{} {}", state_icon(s), tr(s.label())), egui::FontId::proportional(11.), col);
    let r = Rect::from_min_size(corner + Vec2::new(-g.size().x - 10., -g.size().y - 8.), g.size() + Vec2::new(8., 4.));
    painter.rect_filled(r, 3., ui.visuals().window_fill);
    painter.rect_stroke(r, 3., Stroke::new(1., col), egui::StrokeKind::Inside);
    painter.galley(r.min + Vec2::new(4., 2.), g, col);
}

/// Centro e raio de uma polilinha que é um arco (três pontos e conferência dos outros).
fn arc_center(pl: &[V2]) -> Option<(V2, f64)> {
    let n = pl.len();
    if n < 5 {
        return None;
    }
    let (a, b, c) = (pl[0], pl[n / 2], pl[n - 1]);
    let (a, b, c) = if (a[0] - c[0]).abs() + (a[1] - c[1]).abs() < 1e-6 { (pl[0], pl[n / 3], pl[2 * n / 3]) } else { (a, b, c) };
    let d = 2. * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
    if d.abs() < 1e-9 {
        return None;
    }
    let sq = |p: V2| p[0] * p[0] + p[1] * p[1];
    let ux = (sq(a) * (b[1] - c[1]) + sq(b) * (c[1] - a[1]) + sq(c) * (a[1] - b[1])) / d;
    let uy = (sq(a) * (c[0] - b[0]) + sq(b) * (a[0] - c[0]) + sq(c) * (b[0] - a[0])) / d;
    let r = ((a[0] - ux).powi(2) + (a[1] - uy).powi(2)).sqrt();
    let ok = pl.iter().all(|p| (((p[0] - ux).powi(2) + (p[1] - uy).powi(2)).sqrt() - r).abs() < r * 0.02 + 1e-3);
    (ok && r < 1e5).then_some(([ux, uy], r))
}

fn move_item(st: &mut DwgState, id: Id, dm: V2) {
    if esboco_ui::mover(st, id, dm) {
        return;
    }
    // corte alinhado com a mãe só desliza na direção das setas (Ctrl solta)
    let dm = fenkra_desenho::alcas::restringir_corte(&st.d, id, dm, st.ctrl_livre);
    if let Some(v) = st.d.views.iter_mut().find(|v| v.id == id) {
        v.pos = [v.pos[0] + dm[0], v.pos[1] + dm[1]];
        // a vista mãe leva junto as projetadas (e o alinhamento mantém o resto)
        let mut kids: Vec<Id> = st.d.views.iter().filter(|c| matches!(&c.kind, ViewKind::Projected { parent, .. } if *parent == id)).map(|c| c.id).collect();
        for k in &kids {
            if let Some(c) = st.d.views.iter_mut().find(|c| c.id == *k) {
                c.pos = [c.pos[0] + dm[0], c.pos[1] + dm[1]];
            }
        }
        // as notas da vista andam junto (a ponta presa ao modelo se acerta sozinha)
        kids.push(id);
        for n in st.d.notes.iter_mut().filter(|n| n.view.is_some_and(|v| kids.contains(&v))) {
            n.pos = [n.pos[0] + dm[0], n.pos[1] + dm[1]];
            if n.anchor3.is_none() {
                if let Some(l) = n.leader.as_mut() {
                    *l = [l[0] + dm[0], l[1] + dm[1]];
                }
            }
            for (k, l) in n.leaders_extra.iter_mut().enumerate() {
                if n.anchors_extra.get(k).copied().flatten().is_none() {
                    *l = [l[0] + dm[0], l[1] + dm[1]];
                }
            }
        }
        return;
    }
    if let Some(n) = st.d.notes.iter_mut().find(|n| n.id == id) {
        n.pos = [n.pos[0] + dm[0], n.pos[1] + dm[1]];
        return;
    }
    if let Some(t) = st.d.tables.iter_mut().find(|t| t.id == id) {
        t.pos = [t.pos[0] + dm[0], t.pos[1] + dm[1]];
        return;
    }
    if let Some(dim) = st.d.dims.iter_mut().find(|d| d.id == id) {
        match dim.kind {
            DimKind::Horizontal | DimKind::Aligned => dim.offset += dm[1],
            DimKind::Vertical => dim.offset -= dm[0],
            _ => dim.offset += dm[0],
        }
    }
}

type SnapFn<'a> = dyn Fn(&mut DwgState, V2, Option<Id>) -> Option<(Id, V2, V2)> + 'a;
type ViewAt<'a> = dyn Fn(&DwgState, V2) -> Option<Id> + 'a;

fn click(app: &mut App, m: V2, snap: &SnapFn, view_at: &ViewAt) {
    let st = app.dwg.as_mut().unwrap();
    let Some(tool) = st.tool else { return };
    let sheet = st.sheet;
    let th = st.d.text_height;
    let done = |st: &mut DwgState, id: Id| {
        st.tool = None;
        st.clicks.clear();
        st.tool_view = None;
        st.loose = false;
        st.sel = Some(id);
    };
    match tool {
        c::SET | c::VIEW | c::ISO | c::FLAT | c::SCHEMA | c::VIEW_CAM => {
            // as mesmas funções do fantasma: o que se viu é o que é criado
            let Some((t, ids)) = ghost::new_views(st, tool, m) else { return };
            let novas = ghost::commit_views(st, &t, &ids);
            let Some(id) = novas.first().copied() else { return };
            done(st, id);
        }
        c::PROJ => {
            let Some(parent) = st.cur().and_then(|s| st.d.view(s).cloned()) else { return };
            // 1º diedro, a partir da frente: abaixo vê-se de cima, à direita vê-se da esquerda
            let dir = ghost::proj_dir(&parent, m, st.d.projection);
            let id = st.d.add_view(sheet, parent.source.clone(), ViewKind::Projected { parent: parent.id, dir }, m, parent.scale);
            style_new(st, id);
            done(st, id);
        }
        c::SECTION | c::DETAIL => {
            // linha de vários pontos, fantasma alinhado e criação: `corte_ui`
            corte_ui::clique(st, m);
        }
        c::AUTO_BALLOONS => baloes_ui::clique(st, m),
        t if vistas_ui::e_daqui(t) => vistas_ui::clique(st, m, snap),
        c::DIM_H | c::DIM_V | c::DIM_A | c::DIM_ANG => {
            let hit = snap(st, m, st.tool_view);
            // clique solto (sem vértice): a cota não tem âncora para conferir depois
            st.loose |= hit.is_none();
            let Some((vid, s, _)) = hit.or_else(|| view_at(st, m).filter(|v| st.tool_view.is_none_or(|x| x == *v)).map(|v| (v, m, m))) else { return };
            st.tool_view = Some(vid);
            st.clicks.push(s);
            let need = if tool == c::DIM_ANG { 3 } else { 2 };
            if st.clicks.len() < need {
                return;
            }
            let Some(v) = st.d.view(vid).cloned() else { return };
            let p = st.models.proj(&st.d, vid);
            let Some(ax) = p.axes else { return };
            let anchors = st.clicks.iter().map(|c| ax.unproject(layout::from_sheet(&v, &p, *c))).collect();
            let kind = match tool {
                c::DIM_H => DimKind::Horizontal,
                c::DIM_V => DimKind::Vertical,
                c::DIM_A => DimKind::Aligned,
                _ => DimKind::Angle,
            };
            let id = st.d.alloc();
            st.d.dims.push(Dim { id, view: vid, kind, anchors, offset: if kind == DimKind::Angle { 0. } else { 8. }, text: String::new(), tol: String::new(), loose: st.loose, ..Default::default() });
            done(st, id);
        }
        c::DIM_R | c::DIM_D => {
            // arco mais próximo do clique
            let Some((vid, c, on)) = ghost::arc_near(st, m) else {
                app.toast(tr("Nenhum arco ou círculo perto do clique"), true);
                return;
            };
            let p = st.models.proj(&st.d, vid);
            let Some(ax) = p.axes else { return };
            let id = st.d.alloc();
            st.d.dims.push(Dim { id, view: vid, kind: if tool == c::DIM_R { DimKind::Radius } else { DimKind::Diameter }, anchors: vec![ax.unproject(c), ax.unproject(on)], offset: 6., text: String::new(), tol: String::new(), ..Default::default() });
            done(st, id);
        }
        c::CENTER => match centros_ui::clicar(st, m) {
            Ok(_) => {}
            Err(e) => app.toast(crate::i18n::tr_msg(&e).to_string(), true),
        },
        c::NOTE => {
            let id = st.d.alloc();
            let (kind, text) = ghost::symbol_note(st, tool);
            // dentro de uma vista: pertence a ela (anda junto)
            let view = view_at(st, m);
            st.d.notes.push(Note { id, sheet, kind, pos: m, leader: None, text, size: th, weld: None, view, ..Default::default() });
            done(st, id);
        }
        c::BALLOON | c::ROUGH | c::WELD | c::GDT | c::DATUM => {
            // 1º clique: ponta da chamada (snap nas arestas; presa à vista); 2º: posição do símbolo
            if st.clicks.is_empty() {
                match snap(st, m, None) {
                    Some((vid, s, _)) => {
                        st.tool_view = Some(vid);
                        st.clicks.push(s);
                    }
                    None => {
                        st.tool_view = view_at(st, m);
                        st.loose = true;
                        st.clicks.push(m);
                    }
                }
                return;
            }
            st.clicks.push(m);
            let (kind, mut text) = ghost::symbol_note(st, tool);
            // B619: sobre uma peça lê o item na lista e fica ligado a ela; fora, pede o número
            let mut balao = None;
            let mut fora = false;
            if kind == NoteKind::Balloon {
                match st.tool_view.and_then(|v| balao_manual::peca_em(st, v, st.clicks[0])) {
                    Some((item, peca)) => {
                        text = item;
                        balao = Some(fenkra_desenho::baloes::DwgBalao { peca, ..Default::default() });
                    }
                    None => fora = true,
                }
            }
            let (view, anchor3) = match st.tool_view.and_then(|vid| st.d.view(vid).cloned()) {
                Some(v) => {
                    let p = st.models.proj(&st.d, v.id);
                    (Some(v.id), p.axes.map(|ax| ax.unproject(layout::from_sheet(&v, &p, st.clicks[0]))))
                }
                None => (None, None),
            };
            let gdt = (kind == NoteKind::Gdt).then(DwgGdt::default);
            let id = st.d.alloc();
            st.d.notes.push(Note { id, sheet, kind, pos: st.clicks[1], leader: Some(st.clicks[0]), text, size: th, weld: None, gdt, view, anchor3, snapped: !st.loose && anchor3.is_some(), balao, ..Default::default() });
            done(st, id);
            if fora {
                app.toast(tr("Fora de uma peça da lista: digite o número do item no painel"), false);
            }
        }
        c::T_BOM | c::T_HOLES | c::T_BENDS | c::T_CUT | c::T_FAI => {
            let kind = match tool {
                c::T_BOM => TableKind::Bom,
                c::T_HOLES => TableKind::Holes,
                c::T_BENDS => TableKind::Bends,
                c::T_FAI => TableKind::Caracteristicas,
                _ => TableKind::CutList,
            };
            let id = st.d.alloc();
            let source = if tool == c::T_FAI { inspecao_ui::origem_vazia() } else { st.source.clone().unwrap() };
            st.d.tables.push(Table { id, sheet, kind, source, pos: m, level: Default::default(), cfg: Default::default() });
            done(st, id);
        }
        _ => st.tool = None,
    }
}

// ---------- árvore e painel

/// Cor própria (ou padrão) e espessura (mm) de um elemento 2D, para menus e painéis.
fn color_width(ui: &mut egui::Ui, color: &mut Option<[u8; 3]>, width: &mut f64) {
    ui.horizontal(|ui| {
        let mut own = color.is_some();
        if crate::editor::check(ui, &mut own, "Cor").changed() {
            *color = own.then_some([200, 30, 30]);
        }
        if let Some(c) = color {
            ui.color_edit_button_srgb(c);
        }
        ui.label(tr("Espessura"));
        let r = ui.add(crate::ui_ext::dv(width).range(0.0..=3.).speed(0.01).custom_formatter(|v, _| if v <= 0. { tr("padrão").to_string() } else { format!("{v:.2} mm") }));
        crate::ui_ext::wheel(ui, &r, width);
    });
}

/// O mesmo, para o estilo de anotação (espessura em f32).
fn style_color_width(ui: &mut egui::Ui, st: &mut fenkra_core::pmi::PmiStyle) {
    let mut w = st.line_width as f64;
    color_width(ui, &mut st.color, &mut w);
    st.line_width = w as f32;
}

/// Lista das classes de ajuste comuns e, com uma classe escrita, como mostrá-la.
fn opcoes_do_ajuste(ui: &mut egui::Ui, dm: &mut Dim) {
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("classe_ajuste").selected_text(tr("Classe")).show_ui(ui, |ui| {
            for t in ["H6", "H7", "H8", "H9", "H11", "F7", "G7", "JS7", "K7", "N7", "P7", "f7", "g6", "h6", "h7", "h9", "js6", "k6", "m6", "n6", "p6"] {
                if ui.selectable_label(dm.tol == t, t).clicked() {
                    dm.tol = t.into();
                }
            }
        });
        if fenkra_tolerancias::ajustes::ClasseTol::parse(dm.tol.trim()).is_some() {
            for (k, nome) in [(0, "classe"), (1, "desvios"), (2, "os dois")] {
                ui.radio_value(&mut dm.opcoes.ajuste, k, tr(nome));
            }
        }
    });
}

/// Propriedades da nuvem de revisão: a letra, a descrição na tabela e as nuvens antigas.
fn nuvem_ui(ui: &mut egui::Ui, st: &mut DwgState, id: Id) {
    ui.heading(tr("Nuvem de revisão"));
    let Some(letra) = st.d.nuvens.iter().find(|n| n.id == id).map(|n| n.rev.clone()) else { return };
    ui.label(format!("{} {letra}", tr("Revisão")));
    if let Some(r) = st.d.revisoes.iter_mut().find(|r| r.rev == letra) {
        ui.label(tr("Descrição"));
        ui.text_edit_singleline(&mut r.descricao);
    }
    if ui.button(tr("Abrir revisão nova")).on_hover_text(tr("Cria a próxima letra na tabela e passa esta nuvem para ela")).clicked() {
        let nova = fenkra_desenho::nuvem::nova_revisao(&mut st.d, "");
        if let Some(n) = st.d.nuvens.iter_mut().find(|n| n.id == id) {
            n.rev = nova;
        }
    }
    crate::editor::check(ui, &mut st.d.nuvens_so_correntes, "Só as nuvens da revisão corrente");
    ui.add_space(6.);
    if ui.button(tr("Apagar")).clicked() {
        st.d.delete(id);
        st.sel = None;
    }
}

/// Menu do botão direito de um item (na folha e na árvore); `None` = a folha.
fn ctx_menu(ui: &mut egui::Ui, st: &mut DwgState, id: Option<Id>) {
    let Some(id) = id else {
        if ui.button(tr("Ajustar à janela")).clicked() {
            st.origin = None;
            ui.close();
        }
        if ui.button(tr("Propriedades do desenho")).clicked() {
            st.props_open = true;
            st.sel = None;
            ui.close();
        }
        return;
    };
    if ui.button(tr("✏ Editar")).clicked() {
        st.sel = Some(id);
        st.focus = Some(id);
        st.props_open = false;
        ui.close();
    }
    if ui.button(tr("Nuvem de revisão")).on_hover_text(tr("Nuvem em volta deste objeto, com a letra da revisão corrente na tabela")).clicked() {
        if let Some((_, lo, hi)) = st.boxes.iter().find(|b| b.0 == id).copied() {
            let folha = st.sheet;
            st.sel = Some(fenkra_desenho::nuvem::criar(&mut st.d, folha, (lo, hi)));
            st.props_open = false;
        }
        ui.close();
    }
    let mut tool = None;
    let mut copy = None;
    let paste = st.style_clip.clone();
    if let Some(v) = st.d.views.iter_mut().find(|v| v.id == id) {
        if ui.button(tr("Renomear   F2")).clicked() {
            st.renaming = Some(id);
            ui.close();
        }
        ui.separator();
        crate::editor::check(ui, &mut v.hidden_lines, "Linhas ocultas (tracejadas)");
        crate::editor::check(ui, &mut v.roscas, "Representar roscas");
        crate::editor::check(ui, &mut v.tangent_edges, "Arestas tangentes");
        crate::editor::check(ui, &mut v.label, "Mostrar rótulo e escala");
        ui.menu_button(tr("Estilo de renderização"), |ui| {
            for r in Render::ALL {
                if ui.selectable_label(v.render == r, tr(r.label())).clicked() {
                    v.render = r;
                    ui.close();
                }
            }
        });
        color_width(ui, &mut v.color, &mut v.line_width);
        ui.separator();
        for (t, cmd) in [("Vista projetada", c::PROJ), ("Vista em corte", c::SECTION), ("Vista de detalhe", c::DETAIL)] {
            if ui.button(tr(t)).clicked() {
                tool = Some(cmd);
                ui.close();
            }
        }
        if ui.button(tr("Copiar estilo das anotações")).clicked() {
            copy = Some(v.ann.clone());
            ui.close();
        }
        if let Some(s) = &paste {
            if ui.button(tr("Colar estilo nas anotações")).clicked() {
                v.ann = s.clone();
                ui.close();
            }
        }
    } else if let Some(d) = st.d.dims.iter_mut().find(|d| d.id == id) {
        ui.menu_button(tr("Setas"), |ui| {
            for (k, n) in DIM_ARROWS.iter().enumerate() {
                if ui.selectable_label(d.arrows == k as u8, tr(n)).clicked() {
                    d.arrows = k as u8;
                    ui.close();
                }
            }
        });
        ui.menu_button(tr("Ponta"), |ui| {
            use fenkra_core::pmi::PmiArrow;
            for (a, n) in [(PmiArrow::Padrao, "padrão"), (PmiArrow::Cheia, "▶ cheia"), (PmiArrow::Aberta, "▷ aberta"), (PmiArrow::Ponto, "● ponto"), (PmiArrow::Barra, "⁄ barra"), (PmiArrow::Nenhuma, "nenhuma")] {
                if ui.selectable_label(d.style.arrow == a, tr(n)).clicked() {
                    d.style.arrow = a;
                    ui.close();
                }
            }
        });
        if d.text_pos.is_some() && ui.button(tr("Texto no lugar automático")).clicked() {
            d.text_pos = None;
            ui.close();
        }
        style_color_width(ui, &mut d.style);
        if ui.button(tr("Copiar estilo")).clicked() {
            copy = Some(d.style.clone());
            ui.close();
        }
        if let Some(s) = &paste {
            if ui.button(tr("Colar estilo")).clicked() {
                d.style = s.clone();
                ui.close();
            }
        }
    } else if let Some(n) = st.d.notes.iter_mut().find(|n| n.id == id) {
        let mut lead = n.leader.is_some();
        if crate::editor::check(ui, &mut lead, "Chamada (seta)").changed() {
            n.leader = lead.then(|| [n.pos[0] - 15., n.pos[1] - 10.]);
            if !lead {
                n.anchor3 = None;
            }
        }
        if n.anchor3.is_some() && ui.button(tr("Soltar da vista (ponta livre)")).clicked() {
            n.anchor3 = None;
            ui.close();
        }
        style_color_width(ui, &mut n.style);
        if ui.button(tr("Copiar estilo")).clicked() {
            copy = Some(n.style.clone());
            ui.close();
        }
        if let Some(s) = &paste {
            if ui.button(tr("Colar estilo")).clicked() {
                n.style = s.clone();
                ui.close();
            }
        }
    }
    ui.separator();
    if ui.button(tr("🗑 Apagar   Del")).clicked() {
        st.d.delete(id);
        if st.sel == Some(id) {
            st.sel = None;
        }
        st.focus = None;
        ui.close();
    }
    if let Some(s) = copy {
        st.style_clip = Some(s);
    }
    if let Some(t) = tool {
        st.sel = Some(id);
        st.tool = Some(t);
        st.clicks.clear();
        st.tool_view = None;
    }
}

/// Linha da árvore: 1 clique realça, 2 cliques editam, botão direito = opções.
fn tree_row(ui: &mut egui::Ui, st: &mut DwgState, sid: Id, id: Id, text: String, depth: usize) {
    crate::tree_ui::marca_em(ui, depth as f32 * 14.);
    ui.horizontal(|ui| {
        ui.add_space(depth as f32 * 14.);
        if st.renaming == Some(id) {
            if let Some(v) = st.d.views.iter_mut().find(|v| v.id == id) {
                let r = ui.text_edit_singleline(&mut v.name);
                r.request_focus();
                if r.lost_focus() {
                    st.renaming = None;
                }
                return;
            }
            st.renaming = None;
        }
        let on = st.sel == Some(id) || st.focus == Some(id);
        let txt = if st.sel == Some(id) { RichText::new(text).strong() } else { RichText::new(text) };
        let r = ui.selectable_label(on, txt);
        if on {
            crate::tree_ui::achar(r.rect);
        }
        if r.double_clicked() {
            st.sel = Some(id);
            st.focus = Some(id);
            st.props_open = false;
            st.sheet = sid;
        } else if r.clicked() {
            st.focus = Some(id);
            if st.sel != Some(id) {
                st.sel = None;
            }
            st.sheet = sid;
        }
        r.context_menu(|ui| {
                crate::acabamento_ui::menu(ui);
                ctx_menu(ui, st, Some(id))
            });
    });
}

/// A que vista pertence cada nota da folha atual: a presa a ela ou a de caixa menor que contém a
/// nota (a caixa 2D da vista detecta o que está dentro dela).
fn note_owners(st: &DwgState, sheet: Id) -> std::collections::HashMap<Id, Id> {
    let mut out = std::collections::HashMap::new();
    let views: Vec<&(Id, V2, V2)> = st.boxes.iter().filter(|b| st.d.view(b.0).is_some_and(|v| v.sheet == sheet)).collect();
    for n in st.d.notes.iter().filter(|n| n.sheet == sheet) {
        if let Some(v) = n.view.filter(|v| st.d.view(*v).is_some()) {
            out.insert(n.id, v);
            continue;
        }
        if sheet != st.sheet {
            continue;
        }
        let Some(b) = st.boxes.iter().find(|b| b.0 == n.id) else { continue };
        let c = [(b.1[0] + b.2[0]) / 2., (b.1[1] + b.2[1]) / 2.];
        let inside = views
            .iter()
            .filter(|v| c[0] >= v.1[0] && c[0] <= v.2[0] && c[1] >= v.1[1] && c[1] <= v.2[1])
            .min_by(|a, b| ((a.2[0] - a.1[0]) * (a.2[1] - a.1[1])).total_cmp(&((b.2[0] - b.1[0]) * (b.2[1] - b.1[1]))));
        if let Some(v) = inside {
            out.insert(n.id, v.0);
        }
    }
    out
}

/// Texto da nota na árvore (GD&T: símbolo e tolerância).
fn note_title(n: &Note) -> String {
    match (&n.kind, &n.gdt) {
        (NoteKind::Gdt, Some(g)) => format!("{} {} {}", g.ch.symbol(), g.tol, g.datums),
        _ => n.text.lines().next().unwrap_or("").to_string(),
    }
}

fn note_icon(k: &NoteKind) -> &'static str {
    match k {
        NoteKind::Text => "✎",
        NoteKind::Balloon => "①",
        NoteKind::Roughness => "√",
        NoteKind::Weld => "⌒",
        NoteKind::CenterMark => "✛",
        NoteKind::Gdt => "⌖",
        NoteKind::Datum => "Ⓐ",
    }
}

pub fn tree(app: &mut App, ui: &mut egui::Ui) {
    ensure(app);
    let st = app.dwg.as_mut().unwrap();
    ui.horizontal(|ui| {
        // clicar no nome abre as propriedades do desenho (folha, origem, legenda)
        if ui.selectable_label(st.props_open, RichText::new(format!("📐 {}{}", st.d.name, if st.modified { " •" } else { "" })).strong()).on_hover_text(tr("propriedades do desenho: folha, origem das vistas e legenda")).clicked() {
            st.props_open = true;
            st.sel = None;
        }
    });
    // só o nome do arquivo: o caminho inteiro (por vezes 150 caracteres) quebrava em três linhas e
    // empurrava a árvore; ele continua na dica (B429)
    if let Some(p) = &st.path {
        ui.label(RichText::new(crate::arvore_nomes::nome_do_arquivo(p)).weak().small()).on_hover_text(p.display().to_string());
    }
    ui.add_space(4.);
    let sheets: Vec<(Id, String, &'static str)> = st.d.sheets.iter().map(|s| (s.id, s.name.clone(), s.format.label())).collect();
    let mut kill = None;
    for (sid, name, fmt) in sheets {
        let open = sid == st.sheet;
        let r = crate::tree_ui::grupo(ui, ("folha", sid.0), Some("des_folha"), RichText::new(format!("{name} ({fmt})")).strong(), open).corpo(ui, |ui| {
            // vistas em árvore (filhas abaixo da mãe), cada uma com as cotas e anotações dela
            fn kids(d: &Drawing, sheet: Id, parent: Option<Id>) -> Vec<Id> {
                d.views
                    .iter()
                    .filter(|v| v.sheet == sheet)
                    .filter(|v| {
                        let p = match &v.kind {
                            ViewKind::Projected { parent, .. } | ViewKind::Section { parent, .. } | ViewKind::Detail { parent, .. } => Some(*parent),
                            _ => None,
                        };
                        p == parent || (parent.is_none() && p.is_some_and(|p| d.view(p).is_none_or(|pv| pv.sheet != sheet)))
                    })
                    .map(|v| v.id)
                    .collect()
            }
            let owners = note_owners(st, sid);
            let mut stack: Vec<(Id, usize)> = kids(&st.d, sid, None).into_iter().rev().map(|i| (i, 0)).collect();
            while let Some((id, depth)) = stack.pop() {
                let Some(v) = st.d.view(id) else { continue };
                let icon = match v.kind {
                    ViewKind::Section { .. } => "✂",
                    ViewKind::Detail { .. } => "🔍",
                    ViewKind::Flat => "▭",
                    ViewKind::Schematic(_) => "⚙",
                    ViewKind::Camera { .. } => "🎥",
                    _ => "▣",
                };
                let text = format!("{icon} {}  ({})", v.name, scale_text(v.scale));
                tree_row(ui, st, sid, id, text, depth);
                let mut items: Vec<(Id, String)> = st.d.dims.iter().filter(|d| d.view == id).map(|d| (d.id, format!("↔ {}{}", tr(d.kind.label()), if d.text.is_empty() { String::new() } else { format!(" — {}", d.text) }))).collect();
                items.extend(st.d.notes.iter().filter(|n| owners.get(&n.id) == Some(&id)).map(|n| (n.id, format!("{} {}", note_icon(&n.kind), note_title(n)))));
                items.extend(st.d.centers.iter().filter(|c| c.view == id).map(|c| (c.id, format!("✛ {} — {}", tr("Marca de centro"), tr(c.modo.label())))));
                items.extend(st.d.esbocos.iter().filter(|e| e.dono == esboco::DonoEsboco::Vista(id)).map(|e| (e.id, format!("✎ {}", e.nome))));
                for (cid, t) in items {
                    tree_row(ui, st, sid, cid, t, depth + 1);
                }
                for k in kids(&st.d, sid, Some(id)).into_iter().rev() {
                    stack.push((k, depth + 1));
                }
            }
            // anotações soltas na folha e tabelas
            let notes: Vec<(Id, String)> = st.d.notes.iter().filter(|n| n.sheet == sid && !owners.contains_key(&n.id)).map(|n| (n.id, format!("{} {}", note_icon(&n.kind), note_title(n)))).collect();
            for (id, t) in notes {
                tree_row(ui, st, sid, id, t, 0);
            }
            let mut tables: Vec<(Id, String)> = st.d.tables.iter().filter(|t| t.sheet == sid).map(|t| (t.id, format!("▦ {}", tr(t.kind.label())))).collect();
            tables.extend(st.d.esbocos.iter().filter(|e| e.dono == esboco::DonoEsboco::Folha(sid)).map(|e| (e.id, format!("✎ {}", e.nome))));
            for (id, t) in tables {
                tree_row(ui, st, sid, id, t, 0);
            }
        });
        if r.clicked() {
            st.sheet = sid;
            st.origin = None;
            st.invalidate();
            st.props_open = true;
            st.sel = None;
        }
        r.context_menu(|ui| {
            if st.d.sheets.len() > 1 && ui.button(tr("Apagar folha")).clicked() {
                kill = Some(sid);
                ui.close();
            }
        });
    }
    if let Some(s) = kill {
        st.d.delete(s);
    }
}

pub fn panel(app: &mut App, ui: &mut egui::Ui) {
    ensure(app);
    let cur = current_source(app);
    let cam_now = app.viewport.as_ref().map(|v| {
        let c = v.camera;
        let t = (c.eye() - c.target).normalize_or_zero();
        let (r, _) = c.basis();
        ([t.x as f64, t.y as f64, t.z as f64], [r.x as f64, r.y as f64, r.z as f64])
    });
    let st = app.dwg.as_mut().unwrap();
    let mut changed_src = false;
    let mut refresh_now = false;
    if bloco_ui::painel(ui, st) {
        return;
    }
    if carimbo_ui::painel(ui, st) {
        return;
    }
    if esboco_ui::painel(ui, st) {
        return;
    }
    if let Some(id) = st.sel {
        if centros_ui::painel(ui, st, id) {
            return;
        }
        camadas_ui::camada_do_objeto(ui, &mut st.d, id);
        if st.d.nuvens.iter().any(|n| n.id == id) {
            nuvem_ui(ui, st, id);
            return;
        }
        if st.d.views.iter().any(|v| v.id == id) {
            importar_ui::secao(ui, st, id);
            camadas_ui::destaque(ui, st, id);
            selecao_ui::linha(ui, st, id);
        }
        let sugestao = st.d.view(id).map(|v| v.scale).and_then(|s| fenkra_desenho::vistas::sugerir(&st.models.proj(&st.d, id), s));
        let tamanho_vista = {
            let p = st.models.proj(&st.d, id);
            (p.hi[0] - p.lo[0]).max(p.hi[1] - p.lo[1])
        };
        if let Some(v) = st.d.views.iter_mut().find(|v| v.id == id) {
            ui.heading(tr("Vista"));
            let state = st.states.get(&id).copied().unwrap_or(ViewState::Atualizada);
            ui.horizontal(|ui| {
                ui.colored_label(state_color(ui, state), format!("{} {}", state_icon(state), tr(state.label())));
                if state == ViewState::Desatualizada && ui.small_button(tr("Atualizar agora")).on_hover_text(tr("recarrega a peça ou montagem de origem")).clicked() {
                    refresh_now = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label(tr("Nome"));
                ui.text_edit_singleline(&mut v.name);
            });
            scale_combo(ui, &mut v.scale, ("escala_vista", id.0));
            crate::editor::check(ui, &mut v.hidden_lines, "Linhas ocultas (tracejadas)");
            crate::editor::check(ui, &mut v.roscas, "Representar roscas");
            crate::editor::check(ui, &mut v.tangent_edges, "Arestas tangentes");
            crate::editor::check(ui, &mut v.label, "Mostrar rótulo e escala");
            centros_ui::visibilidade_da_vista(ui, &mut st.d.centros_ocultos, &st.d.centers, id);
            ui.horizontal(|ui| {
                ui.label(tr("Renderização"));
                egui::ComboBox::from_id_salt(("render_vista", id.0)).selected_text(tr(v.render.label())).show_ui(ui, |ui| {
                    for r in Render::ALL {
                        ui.selectable_value(&mut v.render, r, tr(r.label()));
                    }
                });
            });
            ui.label(RichText::new(tr("Arestas visíveis")).weak().small());
            color_width(ui, &mut v.color, &mut v.line_width);
            if matches!(v.kind, ViewKind::Section { .. }) {
                hatch_ui(ui, &mut v.hatch, id);
            }
            vistas_ui::painel(ui, v, sugestao);
            let nomes_pecas: Vec<String> = { let src = v.source.clone(); st.models.load(&src).piece_names.clone() };
            match &mut v.kind {
                ViewKind::Camera { toward, x } => {
                    ui.label(RichText::new(format!("{} {}", tr("Direção"), crate::app::p3(&*toward, 2))).weak().small());
                    if ui.add_enabled(cam_now.is_some(), egui::Button::new(tr("🎥 Usar a câmera atual do 3D"))).clicked() {
                        if let Some((t, xx)) = cam_now {
                            *toward = t;
                            *x = xx;
                        }
                    }
                }
                ViewKind::Standard(d) | ViewKind::Schematic(d) => {
                    egui::ComboBox::from_label(tr("Direção")).selected_text(tr(d.label())).show_ui(ui, |ui| {
                        for x in Dir::ALL {
                            ui.selectable_value(d, x, tr(x.label()));
                        }
                    });
                }
                ViewKind::Section { label, a, b, .. } => {
                    ui.horizontal(|ui| {
                        ui.label(tr("Letra do corte"));
                        ui.add(egui::TextEdit::singleline(label).desired_width(40.));
                    });
                    if ui.button(tr("⇄ Inverter o lado visto")).on_hover_text(tr("troca o sentido da linha de corte: a vista passa a olhar para o lado oposto")).clicked() {
                        let mut p = fenkra_desenho::corte::caminho(*a, *b, &v.corte.pontos);
                        p.reverse();
                        *a = p[0];
                        *b = p[1];
                        v.corte.pontos = p[2..].to_vec();
                    }
                    corte_ui::painel(ui, &mut v.corte, id, &nomes_pecas);
                }
                ViewKind::Detail { label, radius, .. } => {
                    ui.horizontal(|ui| {
                        ui.label(tr("Letra do detalhe"));
                        ui.add(egui::TextEdit::singleline(label).desired_width(40.));
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr("Raio (mm do modelo)"));
                        ui.add(crate::ui_ext::dv(radius).range(0.5..=1e4).speed(0.2));
                    });
                }
                _ => {}
            }
            ui.separator();
            ui.label(RichText::new(tr("Origem")).strong());
            ui.label(RichText::new(&v.source.path).small());
            if v.source.path.to_lowercase().ends_with(".fka") {
                changed_src |= explosao_ui::painel(ui, v, &mut st.models, tamanho_vista);
                // com explosão própria, o campo guarda a explosão, não um nome
                if v.source.explosao().is_none() {
                    ui.horizontal(|ui| {
                        ui.label(tr("Estado de exibição"));
                        changed_src |= ui.text_edit_singleline(&mut v.source.display_state).changed();
                    });
                    ui.label(RichText::new(tr("Nome de um estado de exibição salvo (vazio = como está; ex.: vista explodida).")).weak().small());
                }
                // componentes visíveis só nesta vista
                let src = v.source.clone();
                let comps: Vec<(u64, String)> = match &st.models.load(&src).model {
                    fenkra_desenho::source::Model::Asm(a) => a.nodes.iter().filter(|n| !matches!(n.kind, fenkra_montagem::NodeKind::Group)).map(|n| (n.id.0, n.name.clone())).collect(),
                    _ => vec![],
                };
                egui::CollapsingHeader::new(format!("{} ({}/{})", tr("Componentes visíveis nesta vista"), comps.len() - v.source.hidden.len().min(comps.len()), comps.len())).id_salt(("comps_vista", id.0)).show(ui, |ui| {
                    for (nid, name) in comps {
                        let mut on = !v.source.hidden.contains(&nid);
                        if ui.checkbox(&mut on, name).changed() {
                            if on {
                                v.source.hidden.retain(|x| *x != nid);
                            } else {
                                v.source.hidden.push(nid);
                            }
                            changed_src = true;
                        }
                    }
                    if !v.source.hidden.is_empty() && ui.small_button(tr("Mostrar todos")).clicked() {
                        v.source.hidden.clear();
                        changed_src = true;
                    }
                });
            }
            egui::CollapsingHeader::new(tr("Estilo das anotações desta vista")).id_salt(("ann_vista", id.0)).show(ui, |ui| {
                ui.label(RichText::new(tr("Cotas e notas da vista herdam daqui o que estiver em \"padrão\".")).weak().small());
                crate::pmi_draw::style_ui(ui, &mut v.ann, false);
            });
            let p = st.models.proj(&st.d, id);
            if let Some(e) = &p.error {
                ui.colored_label(Color32::from_rgb(230, 90, 70), crate::i18n::tr_msg(&e).to_string());
            }
            ui.label(RichText::new(format!("{} {}", p.lines.len(), tr("arestas projetadas"))).weak().small());
            ui.add_space(6.);
            ui.horizontal(|ui| {
                let chave = egui::Id::new("passo_das_cotas");
                let mut passo: f64 = ui.data(|x| x.get_temp(chave)).unwrap_or(8.);
                if ui.button(tr("Empilhar cotas")).on_hover_text(tr("Linhas de cota a passo fixo, a menor mais perto da peça")).clicked() {
                    fenkra_desenho::arrumar::empilhar(&mut st.d, &mut st.models, id, passo);
                }
                ui.add(crate::ui_ext::dv(&mut passo).range(3.0..=40.0).suffix(" mm"));
                ui.data_mut(|x| x.insert_temp(chave, passo));
            });
            if ui.button(tr("🗑 Apagar vista (com as filhas e cotas)")).clicked() {
                st.d.delete(id);
                st.sel = None;
            }
            return;
        }
        let reta = st.d.dims.iter().any(|d| d.id == id && matches!(d.kind, fenkra_desenho::DimKind::Horizontal | fenkra_desenho::DimKind::Vertical));
        if reta && ui.button(tr("Alinhar as outras com esta")).on_hover_text(tr("Leva as cotas do mesmo tipo desta vista para a mesma linha")).clicked() {
            fenkra_desenho::arrumar::alinhar(&mut st.d, &mut st.models, id);
        }
        if let Some(dm) = st.d.dims.iter_mut().find(|d| d.id == id) {
            ui.heading(format!("{} — {}", tr("Cota"), tr(dm.kind.label())));
            ui.horizontal(|ui| {
                ui.label(tr("Texto"));
                ui.text_edit_singleline(&mut dm.text);
            });
            ui.label(RichText::new(tr("Vazio = valor medido. Use <> para incluir o valor (ex.: 4x <> passante).")).weak().small());
            ui.horizontal(|ui| {
                ui.label(tr("Tolerância"));
                ui.text_edit_singleline(&mut dm.tol);
            });
            opcoes_do_ajuste(ui, dm);
            ui.horizontal(|ui| {
                for t in ["±0,1", "+0,1/0", "H7", "h6", "g6"] {
                    if ui.small_button(t).clicked() {
                        dm.tol = t.into();
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label(tr("Afastamento (mm)"));
                { let __r = ui.add(crate::ui_ext::dv(&mut dm.offset).speed(0.2)); crate::ui_ext::wheel(ui, &__r, &mut dm.offset); __r };
            });
            ui.horizontal(|ui| {
                ui.label(tr("Setas"));
                egui::ComboBox::from_id_salt(("setas_cota", id.0)).selected_text(tr(DIM_ARROWS[dm.arrows.min(5) as usize])).show_ui(ui, |ui| {
                    for (k, n) in DIM_ARROWS.iter().enumerate() {
                        ui.selectable_value(&mut dm.arrows, k as u8, tr(n));
                    }
                });
            });
            if dm.text_pos.is_some() && ui.button(tr("Texto no lugar automático")).clicked() {
                dm.text_pos = None;
            }
            ui.label(RichText::new(tr("Arraste a cota para afastá-la; arraste a alça do texto para soltá-lo da linha de cota.")).weak().small());
            egui::CollapsingHeader::new(tr("Estilo")).id_salt(("estilo_cota", id.0)).show(ui, |ui| {
                style_color_width(ui, &mut dm.style);
                crate::pmi_draw::style_ui(ui, &mut dm.style, true);
            });
            if ui.button(tr("🗑 Apagar cota")).clicked() {
                st.d.delete(id);
                st.sel = None;
            }
            return;
        }
        if let Some(n) = st.d.notes.iter_mut().find(|n| n.id == id) {
            ui.heading(tr("Nota / símbolo"));
            egui::ComboBox::from_label(tr("Tipo"))
                .selected_text(note_label(&n.kind))
                .show_ui(ui, |ui| {
                    for k in [NoteKind::Text, NoteKind::Balloon, NoteKind::Roughness, NoteKind::Weld, NoteKind::CenterMark, NoteKind::Gdt, NoteKind::Datum] {
                        let l = note_label(&k);
                        ui.selectable_value(&mut n.kind, k, l);
                    }
                });
            // rugosidade e solda têm o construtor (sem campo de texto): a legenda só vale para os demais
            if !matches!(n.kind, NoteKind::Roughness | NoteKind::Weld) {
                ui.label(tr(match n.kind {
                NoteKind::Text => "Texto (várias linhas)",
                NoteKind::Balloon => "Número do item",
                NoteKind::CenterMark => "Raio da marca (mm)",
                NoteKind::Gdt => "Quadro de controle geométrico",
                NoteKind::Datum => "Letra da referência",
                NoteKind::Roughness | NoteKind::Weld => "",
                }));
            }
            if n.kind == NoteKind::Gdt {
                let g = n.gdt.get_or_insert_with(Default::default);
                crate::pmi_ui::gdt_ui(ui, "dwg_gdt", &mut g.ch, &mut g.tol, &mut g.datums, &mut g.extra);
            } else if n.kind == NoteKind::Roughness {
                simbolos::previa(ui, n, st.d.text_height);
                simbolos::rugosidade(ui, n);
            } else if n.kind == NoteKind::Weld {
                simbolos::previa(ui, n, st.d.text_height);
                simbolos::solda(ui, n);
                cordao::do_modelo(ui, &mut st.models, &st.d.views, n);
            } else {
                ui.text_edit_multiline(&mut n.text);
            }
            ui.horizontal(|ui| {
                ui.label(tr("Altura do texto"));
                { let __r = ui.add(crate::ui_ext::dv(&mut n.size).range(1.0..=20.).speed(0.1)); crate::ui_ext::wheel(ui, &__r, &mut n.size); __r };
            });
            if n.kind == NoteKind::Balloon {
                baloes_ui::propriedades(ui, n);
            }
            let mut lead = n.leader.is_some();
            if crate::editor::check(ui, &mut lead, "Chamada (seta)").changed() {
                n.leader = lead.then(|| [n.pos[0] - 15., n.pos[1] - 10.]);
                if !lead {
                    n.leaders_extra.clear();
                    n.style.leader_side.clear();
                    n.style.leader_arrow.clear();
                }
            }
            setas_ui::secao(ui, n);
            if let Some(v) = n.view {
                let vname = st.d.views.iter().find(|x| x.id == v).map(|x| x.name.clone()).unwrap_or_default();
                ui.label(RichText::new(format!("{} {vname}{}", tr("Pertence à vista"), if n.anchor3.is_some() { tr(" — ponta presa ao modelo (acompanha a peça)") } else { "" })).weak().small());
            }
            egui::CollapsingHeader::new(tr("Estilo")).id_salt(("estilo_nota", id.0)).default_open(true).show(ui, |ui| {
                style_color_width(ui, &mut n.style);
                crate::pmi_draw::style_ui(ui, &mut n.style, true);
            });
            if ui.button(tr("🗑 Apagar")).clicked() {
                st.d.delete(id);
                st.sel = None;
            }
            return;
        }
        tabelas_ui::garantir_folhas(st, id);
        let tabela_pre = st.d.tables.iter().find(|t| t.id == id).cloned().map(|t| tabela::dados(&mut st.models, &t, &st.d).todas);
        let vistas_folha: Vec<(Id, String)> = st.d.views.iter().filter(|v| v.sheet == st.sheet).map(|v| (v.id, v.name.clone())).collect();
        // B415: tabela sobre a legenda ou fora da moldura avisa e oferece o canto livre
        let aviso_pos = fenkra_desenho::ocupacao::avisos_de_tabelas(&mut st.models, &st.d).into_iter().find(|a| a.tabela == id).map(|a| (a, fenkra_desenho::ocupacao::posicao_livre(&mut st.models, &st.d, id)));
        if let Some(t) = st.d.tables.iter_mut().find(|t| t.id == id) {
            ui.heading(tr(t.kind.label()));
            ui.label(RichText::new(&t.source.path).small());
            if matches!(t.kind, TableKind::Bom) && t.source.path.to_lowercase().ends_with(".fka") {
                ui.horizontal(|ui| {
                    ui.label(tr("Nível"));
                    egui::ComboBox::from_id_salt(("bom_nivel", id.0)).selected_text(tr(t.level.label())).show_ui(ui, |ui| {
                        for l in fenkra_montagem::bom::BomLevel::ALL {
                            ui.selectable_value(&mut t.level, l, tr(l.label()));
                        }
                    });
                });
                ui.label(RichText::new(tr("Os números de item vêm da montagem e ficam fixos entre revisões (salve a montagem para gravar os novos).")).weak().small());
            }
            let src = st.source.clone();
            if let Some(s) = src.filter(|s| *s != t.source) {
                if ui.button(tr("Usar a origem atual do desenho")).clicked() {
                    t.source = s;
                }
            }
            let mut arrumar = false;
            if aviso_pos.is_some() {
                arrumar = ui.button(tr("Acomodar sem tocar no carimbo")).on_hover_text(tr("Troca a tabela de lado ou a divide em blocos")).clicked();
            }
            tabelas_ui::aviso_de_posicao(ui, t, aviso_pos);
            let todas = tabela_pre.unwrap_or_default();
            tabelas_ui::controles(ui, t, &todas, &vistas_folha);
            tabelas_prontas_ui::juntar_e_guardar(ui, t, &todas);
            ui.separator();
            let mut csv = None;
            if ui.button(tr("Exportar CSV…")).clicked() {
                let t = t.clone();
                let data = tabela::dados(&mut st.models, &t, &st.d).data;
                csv = Some(data);
            }
            if let Some(data) = csv {
                if let Some(p) = crate::dialogo_dono::novo().add_filter("CSV", &["csv"]).save_file() {
                    let mut s = data.headers.join(";") + "\n";
                    for r in &data.rows {
                        s += &(r.join(";") + "\n");
                    }
                    let _ = std::fs::write(p, s);
                }
            }
            if ui.button(tr("🗑 Apagar tabela")).clicked() {
                st.d.delete(id);
                st.sel = None;
            }
            if arrumar && !tabelas_prontas_ui::acomodar(st, id) {
                st.carimbo.aviso = Some((tr("A tabela não cabe na folha: divida em blocos ou use uma folha maior.").to_string(), true));
            }
            return;
        }
    }
    // ---------- sem seleção: desenho, folha, origem e legenda
    crate::theme::titulo_de_painel(ui, tr("Desenho"), egui::TextStyle::Heading);
    ui.horizontal(|ui| {
        ui.label(tr("Nome"));
        ui.text_edit_singleline(&mut st.d.name);
    });
    if let Some(sh) = st.d.sheets.iter_mut().find(|s| s.id == st.sheet) {
        ui.horizontal(|ui| {
            ui.label(tr("Folha"));
            ui.text_edit_singleline(&mut sh.name);
        });
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("formato").selected_text(sh.format.label()).show_ui(ui, |ui| {
                for f in Format::ALL {
                    ui.selectable_value(&mut sh.format, f, f.label());
                }
            });
            crate::editor::check(ui, &mut sh.portrait, "Retrato");
            crate::editor::check(ui, &mut sh.zones, "Zoneamento");
        });
        camadas_ui::formato_proprio(ui, &mut sh.format);
    }
    // modelos prontos (formato + orientação + legenda) e os modelos de folha do usuário (B512)
    let mut tpl = None;
    let mut usuario: Option<fenkra_desenho::modelo_folha::ModeloFolha> = None;
    egui::ComboBox::from_id_salt("modelo_folha").selected_text(tr("📄 Modelo de folha…")).show_ui(ui, |ui| {
        for (i, (n, ..)) in TEMPLATES.iter().enumerate() {
            if ui.selectable_label(false, tr(n)).clicked() {
                tpl = Some(i);
            }
        }
        let do_desenho: Vec<_> = st.d.modelos.clone();
        let biblioteca: Vec<_> = fenkra_desenho::modelo_folha::pasta_biblioteca().map(|p| fenkra_desenho::modelo_folha::listar(&p).into_iter().map(|x| x.1).filter(|m| !do_desenho.iter().any(|d| d.uid == m.uid)).collect()).unwrap_or_default();
        if !do_desenho.is_empty() || !biblioteca.is_empty() {
            ui.separator();
        }
        for m in do_desenho.into_iter().chain(biblioteca) {
            if ui.selectable_label(false, format!("★ {}", m.nome)).on_hover_text(tr("Modelo de folha com bloco de título montado no editor")).clicked() {
                usuario = Some(m);
            }
        }
    });
    if let Some(i) = tpl {
        let (_, f, portrait, style) = TEMPLATES[i];
        let s = st.sheet;
        st.d.tirar_modelo(s);
        if let Some(sh) = st.d.sheets.iter_mut().find(|s| s.id == st.sheet) {
            sh.format = f;
            sh.portrait = portrait;
        }
        st.d.title.style = style;
        st.origin = None;
    }
    if let Some(m) = usuario {
        let s = st.sheet;
        st.d.aplicar_modelo(s, m);
        st.origin = None;
    }
    if ui.button(tr("✎ Editar bloco de título")).on_hover_text(tr("Monta o bloco de título com caixas, textos, campos ligados à peça, tabela de revisões e logotipo, e guarda como modelo de folha")).clicked() {
        // a folha com carimbo importado reabre a conferência dele
        if !carimbo_ui::abrir(st) {
            bloco_ui::abrir(st);
        }
        return;
    }
    carimbo_ui::botao_importar(ui, st);
    carimbo_ui::formato_sugerido(ui, st);
    ui.horizontal(|ui| {
        ui.label(tr("Texto das cotas (mm)"));
        { let __r = ui.add(crate::ui_ext::dv(&mut st.d.text_height).range(1.5..=10.).speed(0.1)); crate::ui_ext::wheel(ui, &__r, &mut st.d.text_height); __r };
    });
    ui.horizontal(|ui| {
        ui.label(tr("Casas decimais"));
        { let __r = ui.add(crate::ui_ext::dv(&mut st.d.decimals).range(0..=4)); crate::ui_ext::wheel(ui, &__r, &mut st.d.decimals); __r };
    });
    ui.horizontal(|ui| {
        ui.label(tr("Espessura das linhas")).on_hover_text(tr("Vale para as linhas sem espessura própria, na tela e na exportação."));
        egui::ComboBox::from_id_salt("dwg_conjunto_linhas").selected_text(tr(st.d.conjunto_linhas.rotulo())).show_ui(ui, |ui| {
            for c in fenkra_desenho::conjunto_linhas::ConjuntoLinhas::TODOS {
                ui.selectable_value(&mut st.d.conjunto_linhas, c, tr(c.rotulo()));
            }
        });
    });
    crate::editor::check(ui, &mut st.d.marca_dagua, "Marca d'água enquanto não liberado").on_hover_text(tr("Lê o estado do desenho no projeto; some quando ele é liberado"));
    tabelas_prontas_ui::prontas(ui, st);
    saidas_ui::secao(ui, st);
    camadas_ui::gerenciador(ui, st);
    selecao_ui::lote(ui, st);
    inspecao_ui::props(ui, st);
    ui.separator();
    ui.label(RichText::new(tr("Origem das novas vistas e tabelas")).strong());
    match &st.source {
        Some(s) => ui.label(RichText::new(&s.path).small()),
        None => ui.colored_label(Color32::from_rgb(230, 150, 60), tr("nenhuma — salve a peça/montagem e use o botão abaixo")),
    };
    ui.horizontal(|ui| {
        if ui.add_enabled(cur.is_some(), egui::Button::new(tr("Peça/montagem aberta"))).on_hover_text(tr("usa o arquivo salvo da peça (ou da montagem) aberta")).clicked() {
            st.source = cur.clone().map(|s| Source { path: st.rel(std::path::Path::new(&s.path)), ..s });
        }
        if ui.button(tr("Escolher arquivo…")).clicked() {
            if let Some(p) = crate::dialogo_dono::novo().add_filter(tr("Peça ou montagem"), &["fkp", "fka"]).pick_file() {
                st.source = Some(Source { path: st.rel(&p), display_state: String::new(), hidden: vec![] });
            }
        }
    });
    ui.horizontal(|ui| {
        egui::ComboBox::from_label(tr("Vista única")).selected_text(tr(st.new_dir.label())).show_ui(ui, |ui| {
            for x in Dir::ALL {
                ui.selectable_value(&mut st.new_dir, x, tr(x.label()));
            }
        });
    });
    crate::editor::check(ui, &mut st.scale_auto, "Escala automática");
    scale_combo(ui, &mut st.new_scale, ("escala_nova", 0));
    ui.separator();
    // a legenda se preenche uma vez: fica recolhida para o painel caber
    egui::CollapsingHeader::new(tr("Legenda")).id_salt("dwg_legenda").show(ui, |ui| legenda_ui(ui, st));
    ui.separator();
    crate::editor::check(ui, &mut st.auto_update, "Atualizar sozinho quando a origem mudar");
    ui.label(RichText::new(tr("Vistas associativas: quando a peça ou a montagem é salva, o desenho se atualiza sozinho (F5 força). As cotas ficam presas às posições projetadas: se a geometria mudar muito, confira as cotas.")).weak().small());
    if changed_src || refresh_now {
        if refresh_now {
            st.models.refresh();
        }
        st.invalidate();
    }
}

/// Campos da legenda (bloco de título) do desenho.
fn legenda_ui(ui: &mut egui::Ui, st: &mut DwgState) {
    let t = &mut st.d.title;
    egui::ComboBox::from_label(tr("Modelo da legenda")).selected_text(t.style.label()).show_ui(ui, |ui| {
        for s in TitleStyle::ALL {
            ui.selectable_value(&mut t.style, s, s.label());
        }
    });
    egui::Grid::new("legenda").num_columns(2).show(ui, |ui| {
        for (l, v) in [
            ("Empresa", &mut t.company),
            ("Título", &mut t.title),
            ("Código", &mut t.pn),
            ("Material", &mut t.material),
            ("Desenhado por", &mut t.drawn_by),
            ("Verificado", &mut t.checked_by),
            ("Aprovado", &mut t.approved_by),
            ("Data", &mut t.date),
            ("Revisão", &mut t.revision),
            ("Observações", &mut t.notes),
        ] {
            ui.add(egui::Label::new(tr(l)).extend());
            let largura = (crate::ui_ext::sobra(ui) - 4.).max(80.);
            ui.add(egui::TextEdit::singleline(v).desired_width(largura));
            ui.end_row();
        }
        ui.label(tr("Massa específica"));
        { let __r = ui.add(crate::ui_ext::dv(&mut t.density).range(0.1..=25.).speed(0.01).suffix(" g/cm³")); crate::ui_ext::wheel(ui, &__r, &mut t.density); __r };
        ui.end_row();
    });
    egui::CollapsingHeader::new(tr("Campos automáticos")).default_open(false).show(ui, |ui| {
        ui.label(RichText::new(tr("Use nos campos da legenda e nas notas; o valor vem da peça/montagem da primeira vista da folha e se atualiza sozinho.")).weak().small());
        for (k, d) in FIELDS {
            ui.horizontal(|ui| {
                ui.monospace(k);
                ui.label(RichText::new(tr(d)).weak().small());
            });
        }
    });
    if ui.button(tr("Usar campos automáticos")).on_hover_text(tr("título, código, material, autor e data passam a vir da origem")).clicked() {
        let keep = (t.company.clone(), t.revision.clone(), t.notes.clone(), t.style, t.density);
        *t = TitleBlock::default();
        (t.company, t.revision, t.notes, t.style, t.density) = keep;
    }
}

/// Linha de um valor editável: mostra o valor padrão do estilo em cinza enquanto não foi alterado e,
/// depois de alterado, um botão que devolve só esse valor ao padrão.
fn default_row(ui: &mut egui::Ui, label: &str, own: &mut bool, default_text: String, edit: impl FnOnce(&mut egui::Ui) -> bool) {
    ui.horizontal(|ui| {
        ui.label(tr(label));
        if edit(ui) {
            *own = true;
        }
        if *own {
            if ui.small_button("↺").on_hover_text(tr("Voltar ao padrão do estilo")).clicked() {
                *own = false;
            }
        } else {
            ui.label(RichText::new(format!("{}: {default_text}", tr("padrão"))).weak().small());
        }
    });
}

/// Hachura da vista em corte: padrão, ângulo e passo, com o padrão do estilo em cinza.
fn hatch_ui(ui: &mut egui::Ui, h: &mut HatchStyle, id: Id) {
    ui.label(RichText::new(tr("Hachura")).strong());
    let mut own = h.pattern.is_some();
    let mut pat = h.pattern();
    default_row(ui, "Padrão", &mut own, tr(HATCH_PATTERN.label()).to_string(), |ui| {
        let mut ch = false;
        egui::ComboBox::from_id_salt(("hachura_padrao", id.0)).selected_text(tr(pat.label())).show_ui(ui, |ui| {
            for x in HatchPattern::ALL {
                ch |= ui.selectable_value(&mut pat, x, tr(x.label())).changed();
            }
        });
        ch
    });
    h.pattern = own.then_some(pat);
    let mut own = h.angle.is_some();
    let mut ang = h.angle();
    default_row(ui, "Ângulo (°)", &mut own, dec_txt(HATCH_ANGLE), |ui| ui.add(crate::ui_ext::dv(&mut ang).range(-180.0..=180.).speed(1.)).changed());
    h.angle = own.then_some(ang);
    let mut own = h.step.is_some();
    let mut step = h.step();
    default_row(ui, "Passo (mm)", &mut own, dec_txt(HATCH_STEP), |ui| ui.add(crate::ui_ext::dv(&mut step).range(0.3..=20.).speed(0.1)).changed());
    h.step = own.then_some(step);
    crate::editor::check(ui, &mut h.alternate, "Alternar o ângulo entre peças vizinhas");
    if h.custom() && ui.button(tr("Voltar ao padrão do estilo")).clicked() {
        h.reset();
    }
}

/// Número com o separador decimal do idioma.
fn dec_txt(v: f64) -> String {
    let s = format!("{v}");
    if crate::i18n::english() {
        s
    } else {
        s.replace('.', ",")
    }
}

fn note_label(k: &NoteKind) -> String {
    tr(match k {
        NoteKind::Text => "Nota",
        NoteKind::Balloon => "Balão",
        NoteKind::Roughness => "Rugosidade",
        NoteKind::Weld => "Solda",
        NoteKind::CenterMark => "Marca de centro",
        NoteKind::Gdt => "Tolerância geométrica",
        NoteKind::Datum => "Referência (datum)",
    })
    .to_string()
}

fn scale_combo(ui: &mut egui::Ui, s: &mut f64, salt: (&str, u64)) {
    ui.horizontal(|ui| {
        ui.label(tr("Escala"));
        egui::ComboBox::from_id_salt(salt).selected_text(scale_text(*s)).show_ui(ui, |ui| {
            for v in [10., 5., 2., 1., 0.5, 0.2, 0.1, 0.05, 0.02, 0.01] {
                ui.selectable_value(s, v, scale_text(v));
            }
        });
        ui.add(crate::ui_ext::dv(s).range(0.001..=100.).speed(0.01));
    });
}

#[allow(dead_code)]
fn today() -> String {
    // dias desde 1970 → data civil (sem dependência de calendário)
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let z = secs / 86400 + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{d:02}/{m:02}/{y}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn estado_com_vista() -> (DwgState, Id) {
        let mut d = Drawing::new("T", Format::A3);
        let s = d.sheets[0].id;
        let src = Source { path: "x.fkp".into(), display_state: String::new(), hidden: vec![] };
        let v = d.add_view(s, src, ViewKind::Standard(Dir::Frente), [100., 100.], 1.);
        (DwgState::new(d, None), v)
    }

    #[test]
    fn arraste_de_alca_e_um_unico_passo_de_desfazer() {
        let (mut st, v) = estado_com_vista();
        let antes = st.d.clone();
        alcas::begin_drag(&mut st);
        for k in 1..=30 {
            move_item(&mut st, v, [1., 0.]);
            // o quadro a quadro do canvas não empilha enquanto arrasta
            assert!(st.undo.is_empty(), "quadro {k}");
        }
        alcas::end_drag(&mut st);
        assert_eq!(st.undo.len(), 1, "o arraste inteiro é um passo");
        assert_eq!(st.undo[0], antes);
        assert!((st.d.view(v).unwrap().pos[0] - 130.).abs() < 1e-9);
        assert!(!st.dragging && st.drag_snap.is_none());
        // arrastar sem mudar nada não suja a pilha
        alcas::begin_drag(&mut st);
        alcas::end_drag(&mut st);
        assert_eq!(st.undo.len(), 1);
    }

    #[test]
    fn clique_nas_setas_do_corte_e_no_raio_desfazem_em_um_passo() {
        let (mut st, m) = estado_com_vista();
        let s = st.sheet;
        let src = st.d.view(m).unwrap().source.clone();
        let c = st.d.add_view(s, src.clone(), ViewKind::Section { parent: m, a: [0., 5.], b: [40., 5.], label: "A".into() }, [200., 100.], 1.);
        let det = st.d.add_view(s, src, ViewKind::Detail { parent: m, center: [1., 2.], radius: 10., label: "B".into() }, [200., 40.], 2.);
        st.last = st.d.clone();
        // inverter o lado: uma operação, um passo (o canvas empilha o estado anterior)
        let antes = st.d.clone();
        assert!(fenkra_desenho::alcas::inverter_corte(&mut st.d, c));
        st.undo.push(std::mem::replace(&mut st.last, st.d.clone()));
        assert_ne!(st.d, antes);
        let prev = st.undo.pop().unwrap();
        st.d = prev;
        assert_eq!(st.d, antes);
        // raio: arrasto com várias amostras, um único passo
        alcas::begin_drag(&mut st);
        for r in [11., 12., 13.5, 16.] {
            fenkra_desenho::alcas::definir_raio_detalhe(&mut st.d, det, r);
        }
        alcas::end_drag(&mut st);
        assert_eq!(st.undo.len(), 1);
        assert!(matches!(&st.undo[0].view(det).unwrap().kind, ViewKind::Detail { radius, .. } if (*radius - 10.).abs() < 1e-12));
        assert!(matches!(&st.d.view(det).unwrap().kind, ViewKind::Detail { radius, .. } if (*radius - 16.).abs() < 1e-12));
    }

    #[test]
    fn ferramenta_diz_o_que_falta_antes_do_clique() {
        let (mut st, v) = estado_com_vista();
        st.source = None;
        // vista projetada sem vista mãe selecionada
        st.tool = Some(c::PROJ);
        assert_eq!(block_reason(&st), Some("Selecione uma vista mãe: clique nela na folha"));
        st.sel = Some(v);
        assert_eq!(block_reason(&st), None);
        // vista nova sem origem
        st.tool = Some(c::VIEW);
        assert_eq!(block_reason(&st), Some("Falta a origem: escolha uma peça ou montagem salva"));
        st.source = Some(Source { path: "x.fkp".into(), display_state: String::new(), hidden: vec![] });
        assert_eq!(block_reason(&st), None);
        // cota numa folha sem vistas
        st.d.delete(v);
        st.tool = Some(c::DIM_H);
        assert_eq!(block_reason(&st), Some("A folha não tem vistas para cotar"));
        // sem ferramenta, nada bloqueia
        st.tool = None;
        assert_eq!(block_reason(&st), None);
    }

    /// Estado com a placa de exemplo gravada numa pasta própria do teste.
    fn estado_com_placa(nome: &str) -> (DwgState, std::path::PathBuf, Id) {
        // uma pasta por processo: outra cópia da suíte rodando ao mesmo tempo não pisa nesta (B453)
        let dir = std::env::temp_dir().join(format!("{nome}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let arq = dir.join("placa.fkp");
        std::fs::write(&arq, fenkra_solidos::example_document().to_json()).unwrap();
        let mut d = Drawing::new("T", Format::A3);
        let s = d.sheets[0].id;
        let src = Source { path: "placa.fkp".into(), display_state: String::new(), hidden: vec![] };
        let v = d.add_view(s, src.clone(), ViewKind::Standard(Dir::Frente), [150., 150.], 1.);
        let mut st = DwgState::new(d, Some(dir.join("t.fkd")));
        st.source = Some(src);
        (st, arq, v)
    }

    #[test]
    fn cota_com_ancora_quebrada_e_listada_e_a_reatribuicao_limpa() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (mut st, arq, v) = estado_com_placa("fenkra_dwg_ui_ancora");
        let front = st.models.proj(&st.d, v);
        let ax = front.axes.unwrap();
        let id = st.d.alloc();
        st.d.dims.push(Dim { id, view: v, kind: DimKind::Horizontal, anchors: vec![ax.unproject([front.lo[0] + 1., front.lo[1]]), ax.unproject([front.hi[0] - 1., front.lo[1]])], ..Default::default() });
        st.refresh_broken();
        assert!(st.broken.is_empty(), "cota recém-criada não tem âncora quebrada");
        // a peça cresce no disco
        let mut doc = fenkra_solidos::example_document();
        doc.params.iter_mut().find(|p| p.name == "L").unwrap().expr = "150".into();
        std::fs::write(&arq, doc.to_json()).unwrap();
        let lido = std::fs::metadata(&arq).and_then(|x| x.modified()).unwrap();
        std::fs::OpenOptions::new().write(true).open(&arq).unwrap().set_modified(lido + std::time::Duration::from_secs(5)).unwrap();
        assert!(st.models.refresh());
        st.invalidate();
        st.refresh_broken();
        assert_eq!(st.broken.get(&id), Some(&vec![0, 1]), "as duas pontas quebraram");
        // clique no candidato certo, ponta a ponta (o que a alça Reatribuir faz)
        let p = st.models.proj(&st.d, v);
        let cands = layout::nearest_candidates(&p, [p.lo[0] + 1., p.lo[1]], 40);
        let alvo = |q: V2| *cands.iter().find(|c| (c[0] - q[0]).abs() < 1e-6 && (c[1] - q[1]).abs() < 1e-6).expect("candidato aceso");
        assert!(layout::reassign_dim_anchor(&mut st.d, id, 0, alvo([p.lo[0] + 1., p.lo[1]]), &p));
        st.refresh_broken();
        assert_eq!(st.broken.get(&id), Some(&vec![1]), "falta a segunda ponta");
        assert!(layout::reassign_dim_anchor(&mut st.d, id, 1, alvo([p.hi[0] - 1., p.lo[1]]), &p));
        st.refresh_broken();
        assert!(st.broken.is_empty());
        let dm = st.d.dims.iter().find(|d| d.id == id).unwrap();
        let (valor, _) = layout::dim_value(dm, st.d.view(v).unwrap(), &p).unwrap();
        assert!((valor - 148.).abs() < 1e-6, "valor devolvido: {valor}");
        // cota clicada fora das arestas nunca é dada como quebrada
        let solta = st.d.alloc();
        st.d.dims.push(Dim { id: solta, view: v, kind: DimKind::Horizontal, anchors: vec![ax.unproject([3.3, 4.4]), ax.unproject([50.5, 4.4])], loose: true, ..Default::default() });
        st.refresh_broken();
        assert!(!st.broken.contains_key(&solta));
    }

    /// Largura e altura das linhas do fantasma (mm na folha).
    fn caixa(g: &ghost::Ghost) -> (f64, f64) {
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for it in &g.items {
            if let Prim::Line { pts, .. } = &it.prim {
                for p in pts {
                    for k in 0..2 {
                        lo[k] = lo[k].min(p[k]);
                        hi[k] = hi[k].max(p[k]);
                    }
                }
            }
        }
        (hi[0] - lo[0], hi[1] - lo[1])
    }

    #[test]
    fn fantasma_de_cada_ferramenta_nao_cria_nada_antes_da_confirmacao() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (mut st, _arq, v) = estado_com_placa("fenkra_dwg_ui_fantasma");
        let snap = |_: &mut DwgState, _: V2, _: Option<Id>| None;
        let sempre_v = move |_: &DwgState, _: V2| Some(v);
        let antes = st.d.clone();
        let m = [250., 120.];
        // (ferramenta, cliques já dados, vista de origem selecionada, tem linhas)
        let casos: Vec<(u8, Vec<V2>, bool, bool)> = vec![
            (c::SET, vec![], false, true),
            (c::VIEW, vec![], false, true),
            (c::ISO, vec![], false, true),
            (c::PROJ, vec![], true, true),
            (c::DETAIL, vec![[150., 150.]], true, true),
            (c::SECTION, vec![[100., 150.], [200., 150.]], true, true),
            (c::NOTE, vec![], false, false),
            (c::BALLOON, vec![], false, false),
            (c::BALLOON, vec![[150., 150.]], false, false),
            (c::T_BOM, vec![], false, false),
            (c::T_HOLES, vec![], false, false),
        ];
        for (tool, clicks, sel, linhas) in casos {
            st.tool = Some(tool);
            st.clicks = clicks;
            st.sel = sel.then_some(v);
            let g = ghost::compute(&mut st, m, &snap, &sempre_v).unwrap_or_else(|| panic!("ferramenta {tool} sem fantasma"));
            assert!(!g.items.is_empty(), "ferramenta {tool}: fantasma vazio");
            if linhas {
                let (w, h) = caixa(&g);
                assert!(w > 1. && h > 1., "ferramenta {tool}: sem contorno ({w} x {h})");
            }
            assert_eq!(st.d, antes, "ferramenta {tool}: o fantasma alterou o desenho");
        }
        // cota viva: depois do primeiro clique mostra o valor medido, sem criar a cota
        let p = st.models.proj(&st.d, v);
        let (a, b) = (layout::to_sheet(st.d.view(v).unwrap(), &p, [p.lo[0] + 1., p.lo[1]]), layout::to_sheet(st.d.view(v).unwrap(), &p, [p.hi[0] - 1., p.lo[1]]));
        st.tool = Some(c::DIM_H);
        st.tool_view = Some(v);
        st.clicks = vec![a];
        st.sel = None;
        let vivo = move |_: &mut DwgState, _: V2, _: Option<Id>| Some((v, b, [0., 0.]));
        let g = ghost::compute(&mut st, b, &vivo, &sempre_v).expect("cota viva");
        let textos: Vec<&str> = g.items.iter().filter_map(|i| if let Prim::Text { text, .. } = &i.prim { Some(text.as_str()) } else { None }).collect();
        assert!(textos.contains(&"118"), "valor medido ao vivo: {textos:?}");
        assert_eq!(st.d, antes, "a cota viva não pode entrar no desenho");
        // balão: o número vem da lista quando a ponta cai numa peça (B619); sem a ponta, ainda não há item
        st.tool = Some(c::BALLOON);
        st.clicks = vec![];
        let g = ghost::compute(&mut st, m, &snap, &sempre_v).unwrap();
        assert!(g.items.iter().any(|i| matches!(&i.prim, Prim::Text { text, .. } if text == balao_manual::SEM_ITEM)));
    }

    #[test]
    fn fantasma_na_escala_real_e_alinhado_com_a_vista_mae() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (mut st, _arq, v) = estado_com_placa("fenkra_dwg_ui_fantasma_escala");
        let snap = |_: &mut DwgState, _: V2, _: Option<Id>| None;
        let va = |_: &DwgState, _: V2| None;
        st.tool = Some(c::VIEW);
        st.scale_auto = false;
        st.new_scale = 1.;
        let g1 = ghost::compute(&mut st, [300., 80.], &snap, &va).unwrap();
        st.new_scale = 0.5;
        let g2 = ghost::compute(&mut st, [300., 80.], &snap, &va).unwrap();
        let (w1, w2) = (caixa(&g1).0, caixa(&g2).0);
        assert!((w2 / w1 - 0.5).abs() < 0.02, "1:2 tem metade da largura de 1:1 ({w1} -> {w2})");
        // criar em 1:2 sem abrir painel nenhum: a barra de opções basta
        let (t, ids) = ghost::new_views(&mut st, c::VIEW, [300., 80.]).unwrap();
        let novas = ghost::commit_views(&mut st, &t, &ids);
        assert!(!st.props_open && st.sel.is_none());
        assert_eq!(st.d.view(novas[0]).unwrap().scale, 0.5);
        // alinhamento com o centro da vista existente (v em x=150): imã de 8 px
        st.boxes = vec![(v, [90., 140.], [210., 160.])];
        let (p, guias) = ghost::align(&st, [150.8, 60.]);
        assert_eq!(p[0], 150.);
        assert_eq!(guias.len(), 1);
        let (p, guias) = ghost::align(&st, [190., 60.]);
        assert_eq!((p, guias.len()), ([190., 60.], 0), "longe de tudo não gruda");
    }

    #[test]
    fn escala_auto_cabe_na_folha_e_a_manual_vale() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (mut st, _arq, v) = estado_com_placa("fenkra_dwg_ui_auto");
        st.d.delete(v);
        // placa 120 x 72 x 10 numa A3: a frente (120 x 10) cabe em 2:1; as três vistas, em 1:1
        st.scale_auto = true;
        assert_eq!(options::scale_for(&mut st, c::VIEW), 2.);
        assert_eq!(options::scale_for(&mut st, c::SET), 1.);
        // com vista na folha, o Auto mantém a escala dela (desenho todo na mesma escala)
        let src = st.source.clone().unwrap();
        let s = st.sheet;
        st.d.add_view(s, src, ViewKind::Standard(Dir::Frente), [100., 100.], 0.5);
        assert_eq!(options::scale_for(&mut st, c::ISO), 0.5);
        st.scale_auto = false;
        st.new_scale = 5.;
        assert_eq!(options::scale_for(&mut st, c::ISO), 5.);
    }

    #[test]
    fn os_textos_do_bloqueio_tem_traducao() {
        for t in ["Anotações do 3D", "Importar selecionadas", "Bloco de notas: não cabe na folha", "A folha já tem legenda", "Já importada nesta vista", "Cota", "Balão", "Rugosidade", "Referência", "Nenhuma anotação 3D nesta origem.", "A tabela está sobre a legenda da folha.", "A tabela sai da moldura da folha.", "Mover para a área livre", "Remover seta", "Adicionar seta", "Seta", "Setas", "Ancoragem na nota"] {
            assert!(crate::i18n::tem_traducao(t), "{t}");
        }
        for t in ["Selecione uma vista mãe: clique nela na folha", "Falta a origem: escolha uma peça ou montagem salva", "A folha não tem vistas para cotar", "Atualizada", "Desatualizada", "Erro"] {
            assert!(crate::i18n::tem_traducao(t), "{t}");
        }
    }
}
