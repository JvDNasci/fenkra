// SPDX-License-Identifier: LGPL-2.1-or-later
//! Bancada de Montagem: árvore de componentes, painéis, restrições escolhidas na viewport,
//! movimentação com manipulador e verificação de interferências.
//!
//! A viewport e a seleção da peça são reaproveitadas: a montagem vira um documento "sombra" com
//! um coletor por componente e um resultado com as malhas já posicionadas (`fenkra_montagem::view`).

use crate::app::{fmt, App, Cmd};
use crate::i18n::tr;
use crate::picking::Pick;
use eframe::egui::{self, Color32, RichText};
use fenkra_core::{Document, Id};
use fenkra_montagem::load::{full_path, geom_at, PartCache};
use fenkra_montagem::kin::{self, CouplingKind, JointKind};
use fenkra_montagem::links::{self, AcaoLink, Gatilho, Politica};
use fenkra_montagem::solve::SolveReport;
use fenkra_montagem::*;
use fenkra_solidos::RecomputeResult;
use std::path::PathBuf;

/// Tipo de restrição pedido na barra (espera duas seleções).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MateCmd {
    /// dois cliques e pronto: o tipo sai da geometria e a restrição entra sem confirmar (B497)
    Rapida,
    Auto,
    Coincident,
    Contact,
    Distance,
    Angle,
    Parallel,
    Perpendicular,
    /// alinhamento instantâneo: posiciona e não guarda a restrição
    AlignOnce,
    /// cilindro encostado num plano ou noutro cilindro (B615)
    Tangent,
    /// peça no meio de duas faces de outra (B615)
    Width,
    Gear,
    Pulley,
    RackPinion,
}

impl MateCmd {
    pub fn label(self) -> &'static str {
        match self {
            MateCmd::Rapida => "Restrição rápida",
            MateCmd::Auto => "Automática",
            MateCmd::Coincident => "Coincidência",
            MateCmd::Contact => "Contato",
            MateCmd::Distance => "Distância",
            MateCmd::Angle => "Ângulo",
            MateCmd::Parallel => "Paralelismo",
            MateCmd::Perpendicular => "Perpendicularidade",
            MateCmd::AlignOnce => "Alinhar",
            MateCmd::Tangent => "Tangente",
            MateCmd::Width => "Largura",
            MateCmd::Gear => "Engrenagem",
            MateCmd::Pulley => "Polia (correia)",
            MateCmd::RackPinion => "Pinhão e cremalheira",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            MateCmd::Rapida => "⚡",
            MateCmd::Auto => "✨",
            MateCmd::Coincident => "◎",
            MateCmd::Contact => "⫴",
            MateCmd::Distance => "↔",
            MateCmd::Angle => "∠",
            MateCmd::Parallel => "∥",
            MateCmd::Perpendicular => "⟂",
            MateCmd::AlignOnce => "⇥",
            MateCmd::Tangent => "⌒",
            MateCmd::Width => "⇹",
            MateCmd::Gear => "⚙",
            MateCmd::Pulley => "◎",
            MateCmd::RackPinion => "⛭",
        }
    }
    pub(crate) fn kind(self) -> Option<MateKind> {
        Some(match self {
            MateCmd::Gear => MateKind::Gear { ratio: "-1".into(), belt: false, refs: [[0.; 3]; 4] },
            MateCmd::Pulley => MateKind::Gear { ratio: "1".into(), belt: true, refs: [[0.; 3]; 4] },
            MateCmd::RackPinion => MateKind::RackPinion { mm_per_rev: "31.4159".into(), refs: [[0.; 3]; 4] },
            MateCmd::Tangent => MateKind::Tangent { raios: [0.; 2] },
            MateCmd::Width => MateKind::largura(),
            MateCmd::Coincident => MateKind::Coincident { flip: false },
            MateCmd::Contact => MateKind::Contact,
            MateCmd::Distance => MateKind::Distance("0".into()),
            MateCmd::Angle => MateKind::Angle("90".into()),
            MateCmd::Parallel => MateKind::Parallel,
            MateCmd::Perpendicular => MateKind::Perpendicular,
            MateCmd::Auto | MateCmd::Rapida | MateCmd::AlignOnce => return None,
        })
    }
}

/// Ação escolhida no menu do botão direito da viewport.
#[derive(Clone, Copy, Debug)]
pub enum AsmCtx {
    Mate(MateCmd),
    Fix(Id),
    Hide(Id),
    Isolate(Id),
    Edit(Id),
    Select(Id),
    Delete(Id),
    SubFromSel,
    /// lista do que está sob o ponto clicado
    Outro,
    Inverter,
    PorTamanho,
    /// restrição que tira um grau livre do componente (B498)
    Grau(Id, u8),
}

/// Restrições que fazem sentido entre as duas geometrias.
fn quick_options(a: &Geom, b: &Geom) -> Vec<MateCmd> {
    use MateCmd::*;
    match (a, b) {
        (Geom::Plane { .. }, Geom::Plane { .. }) => vec![Contact, Coincident, Distance, Angle, Parallel, Perpendicular, AlignOnce],
        (Geom::Axis { .. }, Geom::Axis { .. }) => vec![Coincident, Tangent, Distance, Angle, Parallel, Perpendicular, Gear, Pulley, RackPinion, AlignOnce],
        (Geom::Axis { .. }, Geom::Plane { .. }) | (Geom::Plane { .. }, Geom::Axis { .. }) => vec![Coincident, Tangent, Distance, Parallel, Perpendicular, Angle],
        _ => vec![Coincident, Distance],
    }
}

/// Opções da janela "Preencher furos com fixadores" e os avisos da última aplicação.
#[derive(Clone, Default)]
pub struct FastenersUi {
    pub op: OpcoesFixadores,
    /// só nos componentes escolhidos (árvore ou viewport)
    pub only_selected: bool,
    pub warnings: Vec<String>,
    /// estado de cada furo na última prévia, desenhado sobre os furos na viewport (B85)
    pub marcas: Vec<MarcaFuro>,
    /// opções da prévia que gerou `marcas`; mudou, a prévia é refeita
    pub previa_de: Option<OpcoesFixadores>,
    /// alça de comprimento cuja lista de valores está aberta (dois cliques na alça)
    pub lista_alca: Option<usize>,
    /// pilhas candidatas da última prévia: o que será inserido, o que já tem e o que não entra (B248)
    pub candidatos: Vec<fenkra_montagem::fixadores::Candidato>,
}

/// Janela "Engrenagens": parâmetros do par (o `tipo` é o do par), dentes da coroa e a última mensagem.
#[derive(Clone)]
pub struct GearsUi {
    pub p: fenkra_solidos::ParamEngrenagem,
    pub dentes_coroa: u32,
    pub msg: Vec<String>,
    /// eixo escalonado e chaveta (seção "Eixo e chaveta")
    pub eixo: fenkra_solidos::ParamEixo,
    /// malhas da prévia 3D do par (B280), refeitas quando os parâmetros mudam
    pub malhas: Option<std::sync::Arc<crate::engrenagens_ui::MalhasPar>>,
    /// modo Dimensionar: distância entre centros e razão pedidas
    pub dimensionar: bool,
    pub dim_a: f64,
    pub dim_i: f64,
    /// recursos de seção do eixo gráfico (B281) e o trecho selecionado no desenho
    pub recursos: Vec<fenkra_solidos::eixos_recursos::RecursoEixo>,
    pub trecho_sel: Option<usize>,
    pub eixo_grafico: bool,
    pub malha_eixo: Option<std::sync::Arc<crate::eixo_ui::MalhaEixo>>,
    /// abas Projeto e Verificar e as entradas da verificação de resistência (B52)
    pub verificar: crate::engrenagens_verificar_ui::EstadoVerificar,
}

impl Default for GearsUi {
    fn default() -> Self {
        GearsUi { p: fenkra_solidos::ParamEngrenagem { furo: 8., ..Default::default() }, dentes_coroa: 40, msg: vec![], eixo: Default::default(), malhas: None, dimensionar: false, dim_a: 90., dim_i: 2., recursos: vec![], trecho_sel: Some(0), eixo_grafico: false, malha_eixo: None, verificar: Default::default() }
    }
}

/// Até onde subir ao sair do contexto.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Volta {
    /// um nível: da peça para o conjunto dela, do subconjunto para a montagem mãe
    Pai,
    Topo,
    /// até o produto deste nível da estrutura: 0 é o topo (B439, duplo clique na linha do produto)
    Nivel(usize),
}

impl Volta {
    /// Nível em que a volta para; `atual` é o nível ativo agora.
    pub fn alvo(self, atual: usize) -> usize {
        match self {
            Volta::Pai => atual.saturating_sub(1),
            Volta::Topo => 0,
            Volta::Nivel(n) => n.min(atual),
        }
    }
}

/// Que peça a janela de peça nova cria.
#[derive(Clone, PartialEq)]
enum TipoPecaNova {
    Comum,
    /// produto novo: subconjunto vazio que abre como a montagem ativa (B439)
    Produto,
    Esqueleto,
    /// a partir do esqueleto: publicações oferecidas e as marcadas
    DoEsqueleto(Vec<(String, bool)>),
}

/// Janela da peça nova no contexto.
pub struct NovaPecaUi {
    nome: String,
    pasta: String,
    msg: Option<String>,
    tipo: TipoPecaNova,
}

/// Janela de substituir componente.
struct SubstituirUi {
    comp: Id,
    kind: NodeKind,
    escopo: substituicao::Escopo,
    plano: substituicao::Plano,
}

/// Componente virtual da geometria da montagem: ela se edita como uma peça ativa.
const GEOMETRIA: Id = Id(0);

pub struct AsmState {
    pub asm: Assembly,
    pub file: Option<PathBuf>,
    pub cache: PartCache,
    pub view_doc: Document,
    pub view: Option<RecomputeResult>,
    /// recompor a vista (peças ou posições mudaram)
    pub dirty: bool,
    /// composição fora da thread da interface (B125); nasce no primeiro quadro da janela
    fundo: Option<crate::asm_fundo::ComporFundo>,
    /// número do pedido mais novo: resposta de outro número já foi superada
    geracao: u64,
    /// há pedido na thread de composição
    pub compondo: bool,
    /// a vista mudou, mas o pedido ainda não saiu
    pub(crate) envio_pendente: bool,
    ultimo_envio: Option<std::time::Instant>,
    /// cópias da vista: a malha compartilhada e a posição de cada uma
    pub instancias: Vec<fenkra_montagem::lod::Instancia>,
    /// caixa de cada corpo da vista
    pub caixas: Vec<fenkra_montagem::lod::Caixa>,
    /// comandos de cada peça para a árvore
    contornos: std::collections::HashMap<String, PartOutline>,
    pub sel: Option<Id>,
    /// restrição ou junta em criação: nada entra na montagem antes de aceitar
    pub cmd: Option<crate::asm_cmd::Pendente>,
    /// a prévia mudou: a cena precisa do fantasma novo (sem recompor as peças)
    pub fantasma_novo: bool,
    /// símbolos de restrição e junta no modelo
    pub simbolos: crate::asm_simbolos::Exibicao,
    /// peças escolhidas juntas (Ctrl, Shift ou caixa): ocultar e apagar valem para todas
    pub multi: Vec<Id>,
    /// item da origem escolhido na árvore: entra como primeiro elemento do próximo comando
    pub origem_sel: Option<crate::asm_selecao::ItemOrigem>,
    /// último elemento clicado no 3D e quantos havia: a seleção só reage quando isso muda
    ultimo_pick: (Option<Pick>, usize),
    /// propriedades do componente escolhido (ou da montagem, sem escolha) abertas no painel
    pub props: bool,
    pub report: SolveReport,
    pub errors: Vec<(Id, String)>,
    pub undo: Vec<Assembly>,
    pub redo: Vec<Assembly>,
    pub modified: bool,
    /// painel de interferências aberto, com a última análise (B264)
    pub interf: Option<crate::asm_interf::Estado>,
    /// peças à mostra sozinhas, travadas até sair do isolamento
    pub isolar: crate::asm_isolar::Isolamento,
    /// painel Folga e envelope aberto (B122)
    pub varrido: Option<crate::asm_varrido::Estado>,
    /// painel Mecanismo de barras aberto (B674)
    pub barras4: Option<crate::asm_barras4::Estado>,
    /// mover respeitando as restrições (resolve ao soltar)
    pub respect: bool,
    /// parar o movimento no primeiro contato entre sólidos
    pub stop_collision: bool,
    /// peça aberta na Modelagem Sólida a partir da montagem (componente, arquivo)
    pub editing_part: Option<(Id, PathBuf)>,
    /// montagens de cima, do topo até a mãe desta (subconjunto ativado no lugar)
    pub pais: Vec<AsmState>,
    /// este produto acabou de nascer vazio no contexto, com este componente na mãe: se a volta o
    /// achar ainda vazio, ele some com o arquivo, como a peça nova que não recebeu nada (B439)
    produto_novo: Option<Id>,
    /// o conjunto em volta do que está ativo, no sistema dele
    pub vista_contexto: Option<RecomputeResult>,
    /// a composição ainda corre: o contexto da peça ativa fica pronto quando ela chegar
    contexto_aguardando: bool,
    /// o documento que estava aberto antes da peça ativa: volta quando ela fecha
    doc_de_fora: Option<crate::app::DocGuardado>,
    /// a peça ativa como entrou: a saída compara com ela para saber o que mudou
    doc_ao_entrar: Option<Document>,
    /// volta pedida de dentro da viewport, onde o documento aberto está trocado pela vista
    pub(crate) volta_adiada: Option<Volta>,
    /// o contexto desta montagem enquanto uma peça dela está ativa (volta quando a peça fecha)
    vista_contexto_acima: Option<RecomputeResult>,
    /// elemento do contexto escolhido para virar referência (no sistema do ativo)
    contexto_pick: Option<Pick>,
    /// pedido de volta esperando a escolha entre salvar, descartar e cancelar
    pub(crate) volta: Option<Volta>,
    /// janela da peça nova no contexto
    nova_peca: Option<NovaPecaUi>,
    /// substituição planejada, esperando a pessoa ver a tabela
    substituir: Option<SubstituirUi>,
    /// componentes cuja peça mudou no contexto desde o último Salvar
    pub pecas_alteradas: std::collections::HashSet<Id>,
    pub renaming: Option<Id>,
    /// B485: o campo do nome aberto pelo próprio comando Grupo; o nome dado nele entra no passo da criação
    pub nome_na_criacao: Option<Id>,
    /// item em edição e o estado de antes (Cancelar volta para ele; item novo some)
    pub edit_snap: Option<(Id, Assembly)>,
    /// posição antes do arrasto do manipulador
    pub(crate) drag_start: Option<Placement>,
    pub(crate) snapshot: Option<Assembly>,
    /// aviso de uma ação do painel, para mostrar no quadro seguinte
    pub(crate) aviso: Option<(String, bool)>,
    // ---- simulação
    pub sim_open: bool,
    /// posições nomeadas: área 3D e exportação em andamento (B123)
    pub posicoes_ui: crate::asm_posicoes::Estado,
    /// estudo de movimento: ponto acompanhado e análise guardada (B121)
    pub estudo: crate::asm_estudo::Estudo,
    pub sim_frames: Vec<kin::Frame>,
    pub sim_t: f64,
    pub sim_t1: f64,
    pub sim_steps: usize,
    /// velocidade da reprodução: 1 é o tempo real
    pub sim_vel: f64,
    pub sim_play: bool,
    /// componente cuja velocidade/aceleração é mostrada
    pub sim_track: Option<Id>,
    /// posições antes de tocar a simulação (voltam ao fechar)
    pub(crate) sim_rest: Option<Vec<(Id, Placement)>>,
    // ---- exibição (estados de exibição)
    /// estado de exibição em uso (visibilidade, cores, explosão)
    pub live: fenkra_montagem::display::DisplayState,
    pub explode_factor: f64,
    /// o manipulador mexe na explosão (não na posição real)
    pub explode_mode: bool,
    /// painel de exibição: aba, explosão e passo escolhidos
    pub exibicao: crate::asm_exibicao::Exibicao,
    /// marca de limite em arrasto: o desfazer é um só por arrasto
    pub limite_em_arrasto: bool,
    pub display_open: bool,
    /// janela da lista de peças (nível escolhido)
    pub bom_open: Option<fenkra_montagem::bom::BomLevel>,
    /// janela de preenchimento de furos com fixadores (opções e avisos da última aplicação)
    pub fasteners_open: Option<FastenersUi>,
    /// painel Biblioteca (catálogo de normas) aberto, com a inserção em andamento
    pub catalogo: Option<crate::biblioteca_ui::Estado>,
    /// assistente de prendedores aberto (B98)
    pub fixadores: Option<crate::asm_fixadores::Estado>,
    /// caixa do conjunto de fixadores aberta
    pub conjunto: Option<crate::asm_conjunto::Estado>,
    /// painel da fileira de prendedores aberto (B621)
    pub fileira: Option<crate::asm_fileira::Estado>,
    /// cadastro das regras por cor aberto
    pub regras_abertas: bool,
    /// comando Chaveta aberto (B292)
    pub chaveta: Option<crate::asm_chaveta::Estado>,
    /// calculadoras de projeto abertas (B110)
    pub calculo: Option<crate::calculo_ui::Estado>,
    /// componentes que abriram sem bater uid e caminho: esperam a janela Resolver (B66)
    pub referencias: Vec<crate::asm_resolver::Pendencia>,
    /// como estava cada ponto no último recálculo das pilhas
    pub pilhas_diag: fenkra_montagem::pilhas::Recalculo,
    /// comando Repetição aberto (B263)
    pub repeticao: Option<crate::asm_repeticao::Estado>,
    /// comando Espelhar componente aberto (B615)
    pub espelho: Option<crate::asm_espelho::Estado>,
    /// comando Reusar padrão aberto (B497)
    pub reuso: Option<crate::asm_reuso::Estado>,
    /// restrições que esperam o Atualizar, com a atualização sob pedido ligada
    pub pendentes: Vec<Id>,
    /// comando Inserir aberto, com a peça na mão (B262)
    pub inserir: Option<crate::asm_inserir::Estado>,
    /// janela do gerador de engrenagens (B28)
    pub gears_open: Option<GearsUi>,
    /// comando Gerar elemento de transmissão (B340)
    pub trans_open: Option<crate::transmissao_ui::TransUi>,
    pub anim_sel: usize,
    pub anim_t: f64,
    pub anim_play: bool,
    /// modo visualização: só escolhe e mostra (sem manipulador nem restrição rápida)
    pub view_only: bool,
    /// graus de liberdade de cada componente (depois da última resolução)
    pub comp_dof: std::collections::HashMap<Id, usize>,
    /// anel de rotação em arraste (eixo, ângulo) e o centro do giro
    pub(crate) rot_drag: Option<(usize, f64)>,
    pub(crate) drag_center: Option<[f64; 3]>,
    /// opções e estado do manipulador
    pub manip: crate::asm_manip::Manip,
    /// o arraste parou num contato
    pub contact: bool,
    /// restrições possíveis para as duas seleções atuais
    quick: Option<(Vec<Pick>, Vec<MateCmd>)>,
    /// ação do menu do botão direito da viewport (aplicada no próximo quadro)
    pub ctx_act: Option<AsmCtx>,
    /// subconjuntos lidos para a árvore (caminho → linhas)
    sub_rows: std::collections::HashMap<PathBuf, Vec<LinhaSub>>,
    /// juntas comandáveis de cada subconjunto, lidas uma vez por arquivo
    sub_juntas: std::collections::HashMap<PathBuf, Vec<fenkra_montagem::flexivel::JuntaFlex>>,
    /// recursos e posições na última sincronização dos furos com as peças
    furos_chave: String,
    /// última sincronização e verificação da série em edição
    furos_rel: furos::RelatorioFuros,
    furos_verif: Option<(Id, Vec<furos::Verificacao>)>,
    /// pontos publicados pela âncora da série em edição (publicar exige recalcular a peça)
    furos_publicos: Option<(Id, Vec<String>)>,
}

impl AsmState {
    pub fn new(asm: Assembly, file: Option<PathBuf>) -> Self {
        let report_dof = fenkra_montagem::solve::dof(&asm);
        AsmState {
            props: false,
            asm,
            file,
            cache: PartCache::default(),
            view_doc: Document::new("montagem"),
            view: None,
            dirty: true,
            fundo: None,
            geracao: 0,
            compondo: false,
            envio_pendente: false,
            ultimo_envio: None,
            instancias: vec![],
            caixas: vec![],
            contornos: Default::default(),
            sel: None,
            cmd: None,
            fantasma_novo: false,
            simbolos: Default::default(),
            multi: vec![],
            origem_sel: None,
            ultimo_pick: (None, 0),
            report: SolveReport { converged: true, dof: report_dof, ..Default::default() },
            errors: vec![],
            undo: vec![],
            redo: vec![],
            modified: false,
            interf: None,
            isolar: Default::default(),
            varrido: None,
            barras4: None,
            respect: true,
            stop_collision: false,
            editing_part: None,
            pais: vec![],
            produto_novo: None,
            vista_contexto: None,
            contexto_aguardando: false,
            doc_de_fora: None,
            doc_ao_entrar: None,
            volta_adiada: None,
            vista_contexto_acima: None,
            contexto_pick: None,
            volta: None,
            nova_peca: None,
            substituir: None,
            pecas_alteradas: Default::default(),
            renaming: None,
            nome_na_criacao: None,
            edit_snap: None,
            drag_start: None,
            snapshot: None,
            sim_open: false,
            posicoes_ui: Default::default(),
            estudo: Default::default(),
            sim_frames: vec![],
            sim_t: 0.,
            sim_t1: 5.,
            sim_steps: 150,
            sim_vel: 1.,
            sim_play: false,
            sim_track: None,
            sim_rest: None,
            live: Default::default(),
            explode_factor: 0.,
            explode_mode: false,
            exibicao: Default::default(),
            limite_em_arrasto: false,
            display_open: false,
            bom_open: None,
            fasteners_open: None,
            catalogo: None,
            inserir: None,
            repeticao: None,
            espelho: None,
            reuso: None,
            pendentes: vec![],
            fixadores: None,
            conjunto: None,
            fileira: None,
            regras_abertas: false,
            chaveta: None,
            calculo: None,
            referencias: vec![],
            pilhas_diag: Default::default(),
            gears_open: None,
            trans_open: None,
            anim_sel: 0,
            anim_t: 0.,
            anim_play: false,
            view_only: false,
            furos_chave: String::new(),
            furos_rel: Default::default(),
            furos_verif: None,
            furos_publicos: None,
            comp_dof: Default::default(),
            rot_drag: None,
            manip: Default::default(),
            drag_center: None,
            contact: false,
            quick: None,
            aviso: None,
            ctx_act: None,
            sub_rows: Default::default(),
            sub_juntas: Default::default(),
        }
    }

    pub fn dir(&self) -> Option<PathBuf> {
        self.file.as_ref().and_then(|f| f.parent().map(|p| p.to_path_buf()))
    }

    /// Guarda o estado para desfazer (antes de uma mudança).
    pub fn push_undo(&mut self) {
        self.undo.push(self.asm.clone());
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.modified = true;
    }

    /// Acerta as peças com as séries de furos. Roda por comparação de estado: desfazer, refazer,
    /// mover, editar e apagar passam todos por aqui, sem cada um lembrar de chamar.
    fn sincronizar_furos(&mut self) {
        // durante o arraste as posições são provisórias: gravar a cada quadro regravaria as peças
        if self.drag_start.is_some() {
            return;
        }
        let tem = self.asm.features.iter().any(|f| matches!(f.kind, AsmFeatKind::Serie(_)));
        if !tem && self.furos_chave.is_empty() {
            return;
        }
        let chave = |a: &Assembly| format!("{:?}{:?}{:?}{:?}", a.features, a.nodes.iter().map(|n| (n.id, n.placement)).collect::<Vec<_>>(), a.geometria, a.fileiras.iter().map(|f| (f.id, &f.assinatura, f.em_edicao)).collect::<Vec<_>>());
        if chave(&self.asm) == self.furos_chave {
            return;
        }
        let dir = self.dir();
        let aberta = self.editing_part.as_ref().map(|(_, f)| f.clone());
        let antes = self.asm.features.clone();
        let rel = furos::sincronizar(&mut self.asm, dir.as_deref(), self.file.as_deref(), &mut self.cache, aberta.as_deref());
        self.furos_chave = if tem { chave(&self.asm) } else { String::new() };
        self.furos_verif = None;
        if self.asm.features != antes {
            self.modified = true;
        }
        if !rel.pecas.is_empty() {
            fenkra_montagem::load::refresh_refs(&mut self.asm, &mut self.cache, dir.as_deref());
            self.resolver();
        }
        let problemas: Vec<&String> = rel.erros.iter().chain(&rel.faltas).collect();
        if let Some(p) = problemas.first() {
            self.aviso = Some(((*p).clone(), true));
        } else if let Some(a) = rel.avisos.first() {
            self.aviso = Some((a.clone(), false));
        }
        self.furos_rel = rel;
    }

    /// Deixa escolhidas só estas peças, fora do que está clicado no 3D (que fica vazio).
    pub(crate) fn escolher_pecas(&mut self, ids: Vec<Id>) {
        self.sel = ids.last().copied();
        self.multi = if ids.len() > 1 { ids } else { vec![] };
        self.ultimo_pick = (None, 0);
        self.fantasma_novo = true;
    }

    /// Montagem como ela aparece agora: estado de exibição e isolamento aplicados.
    fn montagem_mostrada(&self) -> Assembly {
        let mut shown = self.asm.with_state(&self.live);
        self.isolar.na_montagem(&mut shown);
        shown
    }

    fn aplicar(&mut self, c: fenkra_montagem::view::Composta) {
        use crate::medir_quadros::fase;
        let antigo_doc = std::mem::replace(&mut self.view_doc, c.doc);
        let antiga = std::mem::replace(&mut self.view, Some(c.result));
        self.instancias = c.instancias;
        self.caixas = c.caixas;
        self.isolar.na_vista(&self.asm, &mut self.view_doc);
        self.contornos.clear();
        fase("fundo_soltar", || drop((antigo_doc, antiga)));
        fase("fundo_acompanhar", || crate::asm_exibicao::acompanhar(self));
    }

    /// Recompõe a vista agora, nesta thread, se preciso. Serve a quem precisa da vista em dia para
    /// seguir; o laço da interface usa `refresh_fundo`.
    pub fn refresh(&mut self) -> bool {
        if !self.dirty && !self.envio_pendente && !self.compondo {
            return false;
        }
        self.sincronizar_furos();
        let dir = self.dir();
        self.errors.clear();
        let shown = self.montagem_mostrada();
        // o que estava na fila ficou superado
        self.geracao += 1;
        (self.compondo, self.envio_pendente) = (false, false);
        let c = crate::medir_quadros::fase("compose", || fenkra_montagem::view::compor(&shown, dir.as_deref(), &mut self.cache, &mut self.errors, None));
        if let Some(c) = c {
            self.aplicar(c);
        }
        self.dirty = false;
        true
    }

    /// Acompanha o estado da montagem sem esperar: a posição das cópias muda neste quadro, e a malha
    /// posicionada dos corpos vem da thread de composição. Devolve `true` se a cena precisa de refazer.
    pub fn refresh_fundo(&mut self, ctx: &egui::Context) -> bool {
        const INTERVALO: std::time::Duration = std::time::Duration::from_millis(100);
        let mut mudou = false;
        if self.dirty {
            self.dirty = false;
            self.envio_pendente = true;
            crate::medir_quadros::fase("fundo_furos", || self.sincronizar_furos());
            mudou |= crate::medir_quadros::fase("fundo_posicoes", || self.posicoes_ao_vivo());
        }
        // arrastar pede composição a cada quadro: cancelar a anterior toda vez não deixaria nenhuma
        // terminar, então um pedido novo só substitui o que está rodando depois do intervalo
        if self.envio_pendente {
            if !self.compondo || self.ultimo_envio.is_none_or(|t| t.elapsed() >= INTERVALO) {
                crate::medir_quadros::fase("fundo_enviar", || self.enviar_pedido(ctx));
            } else {
                ctx.request_repaint_after(INTERVALO);
            }
        }
        while let Some(r) = crate::medir_quadros::fase("fundo_receber", || self.fundo.as_ref().and_then(|f| f.receber())) {
            if r.geracao == self.geracao {
                self.errors = r.erros;
                crate::medir_quadros::fase("fundo_semear", || {
                    for (f, d) in r.documentos {
                        self.cache.semear_documento(f, d);
                    }
                });
                self.aplicar(r.composta);
                self.compondo = false;
                mudou = true;
            }
        }
        if self.compondo {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        mudou
    }

    /// Monta o contexto da peça ativa, se a vista já está em dia. Devolve `true` se montou.
    fn contexto_da_ativa(&mut self) -> bool {
        let Some((id, _)) = self.editing_part.clone().filter(|_| self.contexto_aguardando) else { return false };
        if self.dirty || self.envio_pendente || self.compondo || self.view.is_none() {
            return false;
        }
        let pl = self.asm.node(id).map(|n| n.placement).unwrap_or_default();
        self.vista_contexto = Some(fenkra_montagem::contexto::vista_no_sistema(self.view.as_ref(), self.vista_contexto_acima.as_ref(), id, &pl));
        self.contexto_aguardando = false;
        true
    }

    fn enviar_pedido(&mut self, ctx: &egui::Context) {
        let c = ctx.clone();
        self.fundo.get_or_insert_with(|| crate::asm_fundo::ComporFundo::nova(move || c.request_repaint()));
        self.geracao += 1;
        let pedido = crate::asm_fundo::Pedido { geracao: self.geracao, asm: self.montagem_mostrada(), dir: self.dir(), qualidade: self.cache.qualidade(), pendentes: self.cache.pendentes(), esquecer: self.cache.tirar_esquecidas() };
        if let Some(f) = &self.fundo {
            f.enviar(pedido);
        }
        self.compondo = true;
        self.envio_pendente = false;
        self.ultimo_envio = Some(std::time::Instant::now());
    }

    /// A vista mostra a montagem de agora: nada para recompor nem a caminho.
    pub fn vista_em_dia(&self) -> bool {
        !self.dirty && !self.envio_pendente && !self.compondo
    }

    /// Progresso da composição em andamento: componentes prontos e total.
    pub fn progresso_composicao(&self) -> Option<(u32, u32)> {
        self.fundo.as_ref().filter(|_| self.compondo).and_then(|f| f.progresso())
    }

    /// Leva as cópias à posição atual dos componentes, sem esperar a composição.
    fn posicoes_ao_vivo(&mut self) -> bool {
        let Some(v) = &self.view else { return false };
        let shown = self.asm.with_state(&self.live);
        let mut mudou = false;
        for i in &mut self.instancias {
            let Some(n) = v.bodies.get(i.corpo).and_then(|b| shown.node(b.collector)) else { continue };
            if i.posicao != n.placement {
                i.posicao = n.placement;
                mudou = true;
            }
        }
        mudou
    }

    /// Leva as peças ao lugar que as restrições pedem. Sob pedido (B497), só confere: nada anda e o
    /// que falta cumprir vai para `pendentes`.
    pub(crate) fn resolver(&mut self) {
        if self.asm.sob_pedido {
            (self.report, self.pendentes) = fenkra_montagem::solve::conferir(&mut self.asm);
        } else {
            self.report = fenkra_montagem::solve::solve(&mut self.asm);
            self.pendentes.clear();
        }
    }

    /// O botão Atualizar: resolve agora, mesmo com a atualização sob pedido ligada.
    pub fn atualizar_agora(&mut self) -> links::RelatorioLinks {
        let sob_pedido = std::mem::take(&mut self.asm.sob_pedido);
        self.solve();
        // também traz o que mudou no mestre, em qualquer nível
        let rel = self.atualizar_links(Gatilho::Manual);
        self.asm.sob_pedido = sob_pedido;
        rel
    }

    /// Mover uma peça leva junto o que está preso a ela? Sob pedido, não: ela vai sozinha.
    pub(crate) fn respeita(&self) -> bool {
        self.respect && !self.asm.sob_pedido
    }

    /// Resolve as restrições e marca a vista para recompor.
    pub fn solve(&mut self) {
        let dir = self.dir();
        fenkra_montagem::load::refresh_refs(&mut self.asm, &mut self.cache, dir.as_deref());
        self.resolver();
        self.atualizar_links(Gatilho::Posicao);
        self.comp_dof = fenkra_montagem::solve::dof_per_comp(&self.asm);
        self.sub_rows.clear();
        self.sub_juntas.clear();
        self.manip.esquecer();
        self.dirty = true;
    }

    /// Atualiza os links das peças. Se uma peça mudou de forma, as restrições que dependem das faces
    /// dela precisam ser reencontradas e resolvidas de novo.
    pub fn atualizar_links(&mut self, gatilho: Gatilho) -> links::RelatorioLinks {
        let dir = self.dir();
        let mut rel = links::atualizar(&self.asm, dir.as_deref(), &mut self.cache, gatilho);
        self.apos_links(&rel);
        // mover um componente não muda o mestre: isto fica para abrir e para o botão Atualizar
        if gatilho != Gatilho::Posicao {
            let p = fenkra_montagem::parametros::atualizar(&mut self.asm, dir.as_deref(), &mut self.cache);
            rel.pendurados += p.pendurados.len();
            if !p.mudaram.is_empty() {
                self.resolver_de_novo();
            }
        }
        rel
    }

    fn apos_links(&mut self, rel: &links::RelatorioLinks) {
        if !rel.pecas.is_empty() {
            self.resolver_de_novo();
        }
    }

    fn resolver_de_novo(&mut self) {
        let dir = self.dir();
        fenkra_montagem::load::refresh_refs(&mut self.asm, &mut self.cache, dir.as_deref());
        self.resolver();
        self.sub_rows.clear();
        self.dirty = true;
    }

    /// Caminho guardado para uma peça: relativo à pasta da montagem quando possível.
    pub(crate) fn rel_path(&self, p: &std::path::Path) -> String {
        // relativo à pasta da montagem, subindo com `..` quando o componente está fora dela (B66);
        // absoluto só entre drives diferentes
        match self.dir() {
            Some(d) => fenkra_project::referencias::caminho_relativo(&d, p),
            None => p.to_string_lossy().to_string(),
        }
    }

    pub(crate) fn comp_de(&self, body: usize) -> Option<Id> {
        self.comp_of_body(body)
    }

    pub(crate) fn comp_of_body(&self, body: usize) -> Option<Id> {
        self.view.as_ref()?.bodies.get(body).map(|b| b.collector)
    }

    /// Elemento da restrição a partir de uma seleção da viewport.
    pub(crate) fn mate_ref(&mut self, p: Pick) -> Result<MateRef, String> {
        // origem e geometria da montagem: referência no sistema da montagem
        if let Pick::Plane(fenkra_core::PlaneRef::Origin(o)) = p {
            let f = fenkra_solidos::origin_frame(o);
            return Ok(MateRef { comp: ORIGEM, geom: Geom::Plane { p: f.origin, n: f.normal }, pick: None, viva: None });
        }
        let geometria = match p {
            Pick::Plane(fenkra_core::PlaneRef::Datum(id)) | Pick::Geo(id) => Some((id, None)),
            Pick::SkPoint { sketch, pos, .. } => Some((sketch, Some(Geom::Point(pos.map(|v| v as f64))))),
            Pick::SkCurve { sketch, at, .. } => Some((sketch, Some(Geom::Axis { p: at.map(|v| v as f64), d: [0.; 3] }))),
            _ => None,
        };
        if let Some((id, antes)) = geometria {
            let geom = self.view.as_ref().and_then(|r| fenkra_montagem::releitura::ler_geometria(r, id, antes.as_ref())).ok_or("esta geometria da montagem não serve de referência")?;
            return Ok(MateRef { comp: ORIGEM, geom, pick: None, viva: Some(fenkra_montagem::releitura::Viva::Geometria { id }) });
        }
        let (body, world) = match p {
            Pick::Face { body, point, .. } => (body, point.map(|v| v as f64)),
            Pick::Vertex { body, pos } => (body, pos.map(|v| v as f64)),
            Pick::Edge { body, mid, .. } => (body, mid.map(|v| v as f64)),
            _ => return Err("escolha faces, arestas ou vértices das peças".into()),
        };
        let comp = self.comp_of_body(body).ok_or("componente não encontrado")?;
        let node = self.asm.node(comp).ok_or("componente não encontrado")?;
        if !matches!(node.kind, NodeKind::Part { .. }) {
            return Err("restrições em peças de subconjunto: abra o subconjunto".into());
        }
        let pl = node.placement;
        let local = pl.to_local(world);
        let geom = match p {
            Pick::Vertex { .. } => Geom::Point(local),
            Pick::Edge { edge, .. } => {
                let r = self.view.as_ref().ok_or("sem vista")?;
                let pts: Vec<[f64; 3]> = crate::picking::edge_polyline(r, body, edge).into_iter().map(|q| pl.to_local(q)).collect();
                if pts.len() < 2 {
                    return Err("aresta sem pontos".into());
                }
                let c = fenkra_solidos::geo3d::Curve3::poly(pts.clone(), false)?;
                if c.is_straight() {
                    Geom::Axis { p: pts[0], d: unit(sub(pts[pts.len() - 1], pts[0])) }
                } else {
                    // aresta circular: eixo pelo centro, normal ao círculo
                    let (ctr, n, _) = fenkra_solidos::geo3d::fit_circle(&c)?;
                    Geom::Axis { p: ctr, d: unit(n) }
                }
            }
            _ => {
                let NodeKind::Part { path } = &node.kind else { unreachable!() };
                let full = full_path(self.dir().as_deref(), path);
                let lp = self.cache.get(&full, true)?;
                let sh = lp.shape.as_ref().ok_or("peça em modo visualização: passe para editável para restringir")?;
                geom_at(sh, local)?
            }
        };
        // como reencontrar o elemento quando a peça mudar: pelo nome da face ou da aresta na peça,
        // que sobrevive a um filete ou a uma face que andou
        use fenkra_montagem::releitura::{self, Viva};
        let mut pick = matches!(p, Pick::Face { .. }).then_some(local);
        let viva = match p {
            Pick::Edge { .. } | Pick::Face { .. } => {
                let NodeKind::Part { path } = &node.kind else { unreachable!() };
                let full = full_path(self.dir().as_deref(), path);
                let lp = self.cache.get(&full, true).ok();
                match (p, lp) {
                    (Pick::Edge { .. }, Some(lp)) => Some(releitura::viva_da_aresta(lp, local)),
                    (Pick::Edge { .. }, None) => Some(Viva::Aresta { ponto: local, perdida: false }),
                    (_, lp) => lp.and_then(|lp| {
                        // o clique cai na malha da vista: leva o ponto até a superfície exata
                        pick = lp.shape.as_ref().and_then(|s| s.surface_near(local).ok()).map(|(q, _)| q).or(pick);
                        releitura::viva_da_face(lp, pick.unwrap_or(local))
                    }),
                }
            }
            Pick::Vertex { .. } => Some(Viva::Vertice),
            _ => None,
        };
        Ok(MateRef { comp, geom, pick, viva })
    }
}

pub(crate) const DICA_PERDIDA: &str = "A peça mudou e a face ou aresta desta restrição não foi reencontrada. A restrição segue com a última posição boa: escolha o elemento de novo e use Reancorar.";
pub(crate) const DICA_ALINHAMENTO: &str ="Troca o sentido das normais: a peça vira, e a cota continua do mesmo lado.";
pub(crate) const DICA_LADO: &str = "Passa a cota para o outro lado da referência: a peça muda de lado sem virar.";

// ============================================================== comandos

/// Abre um `.fka`: confere as referências movidas e atualiza os links, inclusive os dos subconjuntos
/// (B382). O menu, os recentes, a tela inicial e a linha de comando passam todos por aqui: antes, só o
/// menu atualizava, e o kart aberto pelos recentes não recebia o entre-eixos novo do mestre.
pub fn abrir_arquivo(app: &mut App, p: std::path::PathBuf) {
    match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| Assembly::from_json(&s)) {
        Ok(a) => {
            app.settings.add_recent_file(&p);
            let mut st = AsmState::new(a, Some(p));
            let mut movidos = 0;
            if let Some(dir) = st.dir() {
                let (pendencias, m) = crate::asm_resolver::conferir(&mut st.asm, &dir, std::slice::from_ref(&dir));
                st.referencias = pendencias;
                movidos = m;
            }
            let rel = st.atualizar_links(Gatilho::Abrir);
            app.asm = Some(st);
            app.fit_now();
            if movidos > 0 {
                app.toast(format!("{movidos} {}", tr("componente(s) achado(s) em outro lugar pela identidade")), false);
            }
            if rel.pendurados > 0 {
                app.toast(format!("{} {}", rel.pendurados, tr("link(s) pendurado(s): a origem ou a publicação sumiu")), true);
            }
            if let Some((msg, erro)) = resumo_links(&rel) {
                // o resumo também no erro padrão (B382): a notícia some em segundos
                eprintln!("links ao abrir: {msg}");
                app.toast(msg, erro);
            }
        }
        Err(e) => app.toast(format!("Não foi possível abrir: {e}"), true),
    }
}

/// Trata os comandos da bancada de montagem. Devolve `true` se o comando era dela.
pub fn command(app: &mut App, c: Cmd) -> bool {
    match c {
        Cmd::AsmNew => {
            app.asm = Some(AsmState::new(Assembly::new("Montagem"), None));
            app.toast(tr("Montagem nova: insira peças (🧩) e posicione com restrições"), false);
        }
        Cmd::AsmOpen => {
            let Some(p) = crate::dialogo_dono::novo().add_filter("Montagem Fenkra", &["fka"]).pick_file() else { return true };
            abrir_arquivo(app, p);
        }
        Cmd::AsmSave => save(app),
        _ => {
            let is_asm = matches!(
                c,
                Cmd::AsmInsert | Cmd::AsmNewPart | Cmd::AsmGroup | Cmd::AsmReplace | Cmd::AsmMate(_) | Cmd::AsmFix | Cmd::AsmRigid | Cmd::AsmSolve | Cmd::AsmNumber | Cmd::AsmInterf | Cmd::AsmVarrido | Cmd::AsmBarras | Cmd::AsmSubAsm | Cmd::AsmPattern | Cmd::AsmMirror | Cmd::AsmReuse | Cmd::AsmDeferred
                    | Cmd::AsmJoint(_) | Cmd::AsmAutoJoints | Cmd::AsmSimulate | Cmd::AsmDisplay | Cmd::AsmBom | Cmd::AsmSubFromSel | Cmd::AsmFeat(_) | Cmd::AsmLink | Cmd::AsmFasteners | Cmd::AsmConjunto | Cmd::AsmFileira | Cmd::AsmRegrasCor | Cmd::AsmCatalogo | Cmd::AsmGears | Cmd::AsmChaveta | Cmd::AsmCalculo
            );
            let Some(st) = app.asm.as_mut() else {
                // só os comandos de montagem avisam; os da peça seguem normalmente
                if is_asm {
                    app.toast(tr("Crie ou abra uma montagem primeiro"), true);
                }
                return is_asm;
            };
            match c {
                Cmd::AsmInsert | Cmd::AsmSubAsm => crate::asm_inserir::abrir(st, c == Cmd::AsmSubAsm),
                Cmd::AsmNewPart => {
                    // peça nova no contexto: pede nome e pasta; o arquivo só nasce no Salvar
                    let pasta = st.dir().map(|d| d.to_string_lossy().to_string()).unwrap_or_default();
                    st.nova_peca = Some(NovaPecaUi { nome: String::new(), pasta, msg: None, tipo: TipoPecaNova::Comum });
                }
                Cmd::AsmGroup => {
                    st.push_undo();
                    let parent = st.sel.filter(|s| st.asm.node(*s).is_some_and(|n| matches!(n.kind, NodeKind::Group)));
                    let id = st.asm.add_group("Grupo", parent);
                    st.sel = Some(id);
                    st.renaming = Some(id);
                    st.nome_na_criacao = Some(id);
                }
                Cmd::AsmReplace => {
                    let Some(id) = st.sel.filter(|s| st.asm.node(*s).is_some_and(|n| !matches!(n.kind, NodeKind::Group))) else {
                        app.toast(tr("Selecione o componente a substituir"), true);
                        return true;
                    };
                    let Some(f) = crate::dialogo_dono::novo().add_filter("Peça ou montagem", &["fkp", "fka"]).pick_file() else { return true };
                    if st.file.as_ref().is_some_and(|a| links::depende_de(&f, a, None)) {
                        app.toast(tr("Referência circular: o subconjunto já contém esta montagem"), true);
                        return true;
                    }
                    let path = st.rel_path(&f);
                    let kind = if f.extension().is_some_and(|e| e == "fka") { NodeKind::SubAssembly { path } } else { NodeKind::Part { path } };
                    let dir = st.dir();
                    match substituicao::planejar(&st.asm, id, substituicao::Escopo::Esta, kind.clone(), dir.as_deref(), &mut st.cache) {
                        Ok(plano) => st.substituir = Some(SubstituirUi { comp: id, kind, escopo: substituicao::Escopo::Esta, plano }),
                        Err(e) => app.toast(e, true),
                    }
                }
                Cmd::AsmMate(MateCmd::Rapida) => crate::asm_cmd::abrir_rapida(app),
                Cmd::AsmMate(m) => crate::asm_cmd::abrir(app, crate::asm_cmd::tipo_da_restricao(m)),
                Cmd::AsmFix => {
                    let Some(id) = st.sel else {
                        app.toast(tr("Selecione o componente"), true);
                        return true;
                    };
                    st.push_undo();
                    if let Some(n) = st.asm.node_mut(id) {
                        n.fixed = !n.fixed;
                    }
                    st.solve();
                }
                Cmd::AsmRigid => {
                    let comps: Vec<Id> = app.picks.iter().filter_map(|p| match p {
                        Pick::Face { body, .. } | Pick::Edge { body, .. } | Pick::Vertex { body, .. } => st.comp_of_body(*body),
                        _ => None,
                    }).collect::<std::collections::BTreeSet<Id>>().into_iter().collect();
                    if comps.len() < 2 {
                        app.toast(tr("Selecione na viewport peças de pelo menos dois componentes (Ctrl+clique)"), true);
                        return true;
                    }
                    st.push_undo();
                    st.asm.add_rigid(comps);
                    app.picks.clear();
                    st.solve();
                }
                Cmd::AsmDeferred => {
                    st.push_undo();
                    st.asm.sob_pedido = !st.asm.sob_pedido;
                    // desligar resolve o que ficou esperando
                    st.solve();
                    let t = if st.asm.sob_pedido { "Atualização sob pedido ligada: as peças só andam no Atualizar" } else { "Atualização sob pedido desligada: as restrições valem na hora" };
                    st.aviso = Some((tr(t).to_string(), false));
                }
                Cmd::AsmReuse => crate::asm_reuso::abrir(st),
                Cmd::AsmSolve => {
                    st.push_undo();
                    let rel = st.atualizar_agora();
                    if let Some(aviso) = resumo_links(&rel) {
                        st.aviso = Some(aviso);
                    }
                }
                Cmd::AsmNumber => {
                    st.push_undo();
                    st.asm.renumber();
                    st.dirty = true;
                }
                Cmd::AsmPattern => crate::asm_repeticao::abrir(st),
                Cmd::AsmMirror => crate::asm_espelho::abrir(st),
                Cmd::AsmJoint(k) => crate::asm_cmd::abrir(app, crate::asm_cmd::tipo_da_junta(k)),
                Cmd::AsmAutoJoints => {
                    st.push_undo();
                    let made = st.asm.joints_from_mates();
                    st.solve();
                    app.toast(format!("{} junta(s) criadas a partir das restrições", made.len()), made.is_empty());
                }
                Cmd::AsmSimulate => {
                    st.sim_open = true;
                }
                Cmd::AsmDisplay => {
                    st.display_open = true;
                }
                Cmd::AsmBom => {
                    st.bom_open = Some(st.bom_open.unwrap_or_default());
                }
                Cmd::AsmFasteners => {
                    if st.fasteners_open.is_none() {
                        st.fasteners_open = Some(FastenersUi::default());
                    }
                }
                Cmd::AsmConjunto => {
                    if st.conjunto.is_none() {
                        if let Err(m) = crate::asm_conjunto::abrir(st, None) {
                            app.toast(crate::i18n::tr_msg(&m).to_string(), true);
                            return true;
                        }
                    }
                }
                Cmd::AsmFileira => {
                    if st.fileira.is_none() {
                        if let Err(m) = crate::asm_fileira::abrir(st, None) {
                            app.toast(crate::i18n::tr_msg(&m).to_string(), true);
                            return true;
                        }
                    }
                }
                Cmd::AsmRegrasCor => st.regras_abertas = !st.regras_abertas,
                Cmd::AsmCatalogo => {
                    // liga e desliga: o painel Biblioteca abre só enquanto a pessoa o usa
                    st.catalogo = if st.catalogo.is_some() { None } else { Some(crate::biblioteca_ui::Estado::default()) };
                }
                Cmd::AsmCalculo => crate::calculo_ui::abrir(st),
                Cmd::AsmChaveta => {
                    if st.chaveta.is_some() {
                        st.chaveta = None;
                    } else {
                        crate::asm_chaveta::abrir(st, &app.picks);
                    }
                }
                Cmd::AsmGears => {
                    if st.trans_open.is_none() {
                        st.trans_open = Some(crate::transmissao_ui::TransUi::default());
                    }
                }
                Cmd::AsmSubFromSel => {
                    // subconjunto novo com os componentes escolhidos (na viewport ou na árvore)
                    let mut comps = st.comps_of(&app.picks);
                    if let Some(s) = st.sel.filter(|s| st.asm.node(*s).is_some_and(|n| !matches!(n.kind, NodeKind::Group))) {
                        if !comps.contains(&s) {
                            comps.push(s);
                        }
                    }
                    if comps.is_empty() {
                        app.toast(tr("Selecione os componentes (Ctrl+clique nas peças na viewport ou escolha na árvore)"), true);
                        return true;
                    }
                    let mut dlg = crate::dialogo_dono::novo().add_filter("Montagem", &["fka"]).set_file_name("Subconjunto.fka");
                    if let Some(d) = st.dir() {
                        dlg = dlg.set_directory(d);
                    }
                    let Some(f) = dlg.save_file() else { return true };
                    let name = f.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Subconjunto".into());
                    st.push_undo();
                    let old_dir = st.dir();
                    let path = st.rel_path(&f);
                    let (mut sub, id, rel) = st.asm.extract_subassembly(&comps, &name, &path);
                    // caminhos das peças passam a ser relativos ao arquivo novo
                    let new_dir = f.parent().map(|p| p.to_path_buf());
                    sub.trocar_caminhos(|p| caminho_relativo(old_dir.as_deref(), new_dir.as_deref(), p));
                    if let Err(e) = std::fs::write(&f, sub.to_json()) {
                        if let Some(antes) = st.undo.pop() {
                            st.asm = antes;
                        }
                        app.toast(format!("{}: {e}", tr("Erro ao gravar o subconjunto")), true);
                        return true;
                    }
                    // os furos das peças que foram passam a responder ao subconjunto: a montagem
                    // de cima já não enxerga esses arquivos para cuidar deles
                    if sub.features.iter().any(|x| matches!(x.kind, AsmFeatKind::Serie(_))) {
                        furos::adotar(&sub, &st.asm.name, new_dir.as_deref(), &f, &mut st.cache);
                        furos::sincronizar(&mut sub, new_dir.as_deref(), Some(&f), &mut st.cache, None);
                        let _ = std::fs::write(&f, sub.to_json());
                    }
                    st.sel = Some(id);
                    app.picks.clear();
                    st.solve();
                    app.toast(resumo_extracao(&name, &rel), !rel.perdidas.is_empty());
                }
                Cmd::AsmFeat(k) => {
                    let comps = st.comps_of(&app.picks);
                    let fid = if k == 0 {
                        let Some(tool) = st.sel.filter(|s| matches!(st.asm.node(*s).map(|n| &n.kind), Some(NodeKind::Part { .. }))) else {
                            app.toast(tr("Recorte pela peça: escolha na árvore a peça que corta (pino, aba…) e clique nas peças a recortar"), true);
                            return true;
                        };
                        let targets: Vec<Id> = comps.into_iter().filter(|c| *c != tool).collect();
                        if targets.is_empty() {
                            app.toast(tr("Clique na viewport nas peças a recortar (Ctrl+clique para várias)"), true);
                            return true;
                        }
                        st.push_undo();
                        st.asm.add_feature(AsmFeatKind::Cut { tool, clearance: String::new() }, targets)
                    } else {
                        let Some(suporte) = app.picks.first().copied() else {
                            app.toast(tr("Furo entre peças: clique na face onde o furo começa, ou no eixo de um furo existente"), true);
                            return true;
                        };
                        let dir = st.dir();
                        let eixo = match eixo_do_suporte(st, suporte) {
                            Ok(e) => e,
                            Err(e) => {
                                app.toast(crate::i18n::tr_msg(&e).to_string(), true);
                                return true;
                            }
                        };
                        let antes = st.asm.clone();
                        match st.asm.add_serie_furos(SerieFuros::nova(eixo, "6"), comps, dir.as_deref(), &mut st.cache) {
                            Ok(id) => {
                                st.undo.push(antes);
                                id
                            }
                            Err(e) => {
                                app.toast(crate::i18n::tr_msg(&e).to_string(), true);
                                return true;
                            }
                        }
                    };
                    app.picks.clear();
                    st.sel = Some(fid);
                    st.dirty = true;
                }
                Cmd::AsmLink => {
                    let Some(target) = st.sel.filter(|s| matches!(st.asm.node(*s).map(|n| &n.kind), Some(NodeKind::Part { .. }))) else {
                        app.toast(tr("Copiar geometria: escolha na árvore a peça que recebe e clique numa face plana de outra peça"), true);
                        return true;
                    };
                    let face = app.picks.iter().find_map(|p| match p {
                        Pick::Face { body, .. } => st.comp_of_body(*body).filter(|c| *c != target).map(|c| (c, *p)),
                        _ => None,
                    });
                    let Some((src, pick)) = face else {
                        app.toast(tr("Clique numa face plana de outra peça (a origem do link)"), true);
                        return true;
                    };
                    match link_in_context(st, src, target, pick) {
                        Ok(msg) => {
                            app.picks.clear();
                            app.toast(msg, false);
                        }
                        Err(e) => app.toast(e, true),
                    }
                }
                Cmd::AsmInterf => crate::asm_interf::abrir(st),
                Cmd::AsmVarrido => crate::asm_varrido::abrir(st),
                Cmd::AsmBarras => crate::asm_barras4::abrir(st),
                _ => return false,
            }
        }
    }
    true
}

/// Depois da viewport: com um comando aberto, cada clique vai para a caixa ativa; sem comando, um
/// clique numa peça a seleciona na árvore.
pub fn after_viewport(app: &mut App, ctx: &egui::Context) {
    after_view_quick(app);
    if !crate::asm_inserir::apos_viewport(app) && !crate::biblioteca_ui::apos_viewport(app) && !crate::asm_fixadores::apos_viewport(app) && !crate::asm_conjunto::apos_viewport(app) && !crate::asm_fileira::apos_viewport(app) && !crate::asm_chaveta::apos_viewport(app) && !crate::asm_repeticao::apos_viewport(app) && !crate::asm_espelho::apos_viewport(app) && !crate::asm_reuso::apos_viewport(app) && !crate::transmissao_ui::apos_viewport(app) && !crate::asm_cmd::apos_viewport(app) && !crate::asm_manip::apos_viewport(app) {
        selecao_do_clique(app, ctx.input(|i| i.modifiers.alt));
    }
    // duplo clique numa peça: abre para editar
    if let Some(id) = app.take_open_pending() {
        if app.asm.as_ref().is_some_and(|s| s.asm.node(id).is_some()) {
            edit_part(app, id);
        }
    }
}

/// O clique no 3D escolhe o componente. Só reage quando a seleção muda: escolher outra linha da
/// árvore não pode voltar para a peça clicada antes. Alt+clique fica no nível da peça e sobe para o
/// grupo dela; com várias escolhidas (Ctrl ou caixa), a seleção de peças acompanha.
fn selecao_do_clique(app: &mut App, alt: bool) {
    let Some(st) = app.asm.as_mut() else { return };
    let ultimo = app.picks.last().copied();
    if (ultimo, app.picks.len()) == st.ultimo_pick {
        return;
    }
    st.ultimo_pick = (ultimo, app.picks.len());
    let Some(p) = ultimo else {
        if !st.multi.is_empty() {
            st.multi.clear();
            st.fantasma_novo = true;
        }
        return;
    };
    let (Pick::Face { body, .. } | Pick::Edge { body, .. } | Pick::Vertex { body, .. }) = p else { return };
    let Some(c) = st.comp_of_body(body) else { return };
    // B474: restrição de referência perdida aberta: o clique só escolhe o elemento novo
    if crate::asm_reancorar::manter_restricao(&st.asm, st.sel) {
        return;
    }
    if alt {
        st.sel = Some(crate::asm_selecao::subir_nivel(&st.asm, st.sel, c));
        st.multi.clear();
        app.picks.clear();
        st.ultimo_pick = (None, 0);
    } else {
        st.sel = Some(c);
        st.multi = if app.picks.len() > 1 { st.comps_of(&app.picks) } else { vec![] };
    }
    st.fantasma_novo = true;
}

/// Eixo da série a partir do que foi clicado. Face plana: começa no ponto clicado, para dentro da
/// peça. Eixo de furo ou aresta: começa antes da peça, para a série atravessar o que vier nele.
fn eixo_do_suporte(st: &mut AsmState, p: Pick) -> Result<EixoFuro, String> {
    let r = st.mate_ref(p)?;
    let pl = st.asm.node(r.comp).ok_or("componente não encontrado")?.placement;
    match r.geom {
        Geom::Plane { n, .. } => {
            let Pick::Face { point, .. } = p else { return Err("clique na face onde o furo começa".into()) };
            Ok(EixoFuro::Componente { comp: r.comp, p: pl.to_local(point.map(|v| v as f64)), d: n.map(|x| -x) })
        }
        Geom::Axis { p: o, d } => {
            let dir = st.dir();
            let back = fenkra_montagem::view::placed_shape(&st.asm, r.comp, dir.as_deref(), &mut st.cache).and_then(|sh| furos::alcance(&sh, pl.point(o), pl.dir(d).map(|x| -x))).unwrap_or(0.);
            Ok(EixoFuro::Componente { comp: r.comp, p: [0, 1, 2].map(|i| o[i] - d[i] * back), d })
        }
        Geom::Point(_) => Err("clique numa face ou no eixo de um furo".into()),
    }
}

/// Ativa o componente sem sair da montagem: a peça abre para modelar com o conjunto em volta, e o
/// subconjunto passa a ser a montagem ativa, com a de cima guardada.
pub fn edit_part(app: &mut App, id: Id) {
    let Some(st) = app.asm.as_mut() else { return };
    // com uma peça ativa, a outra só abre depois da volta: abrir por cima perderia o que ela tem
    if let Some((atual, _)) = st.editing_part {
        if atual == id {
            st.volta = None;
            app.settings.bench = bancada_da_peca(&app.open.doc);
        } else {
            pedir_volta(app, Volta::Pai);
        }
        return;
    }
    match st.asm.node(id).map(|n| n.kind.clone()) {
        Some(NodeKind::Part { .. }) => app.ativar_com_confirmacao(id),
        Some(NodeKind::SubAssembly { path }) => ativar_subconjunto(app, id, &path),
        _ => app.toast(tr("Grupos não abrem para edição"), true),
    }
}

/// Bancada em que a peça abre.
fn bancada_da_peca(d: &Document) -> crate::settings::Bench {
    if d.sheet.is_some() {
        crate::settings::Bench::Chapa
    } else {
        crate::settings::Bench::Solidos
    }
}

/// Abre o componente como peça ativa. Lê só o documento: quem calcula é o cálculo de fundo da peça
/// aberta. Calcular aqui parava a janela pelo tempo de reconstruir a peça inteira (B362).
pub(crate) fn ativar_peca(app: &mut App, id: Id) {
    let Some(st) = app.asm.as_mut() else { return };
    if id == GEOMETRIA {
        let doc = st.asm.geometria_mut().clone();
        let f = st.file.clone().unwrap_or_else(|| PathBuf::from(&st.asm.name)).with_extension("geometria");
        st.cache.definir_pendente(&f, doc.clone());
        return entrar_na_peca(app, GEOMETRIA, f, doc);
    }
    let Some(NodeKind::Part { path }) = st.asm.node(id).map(|n| n.kind.clone()) else { return };
    let full = full_path(st.dir().as_deref(), &path);
    // B471: a peça que já está aberta noutra aba é editada ali; uma segunda cópia na montagem deixaria
    // a aba velha mostrando o dado de antes
    if let Some(aba) = app.aba_de_fundo_com(&full) {
        if app.trocar_documento(aba) {
            app.toast(tr("A peça já estava aberta em outra aba: a edição segue nela"), false);
        }
        return;
    }
    let Some(st) = app.asm.as_mut() else { return };
    // a árvore semeia o documento na memória: sem o arquivo, ele abriria como se nada tivesse sumido
    let achou = full.exists() || st.cache.e_pendente(&full);
    let doc = if achou { st.cache.documento(&full).cloned() } else { Err(full.display().to_string()) };
    match doc {
        Ok(d) => {
            let n = fenkra_montagem::contexto::instancias(&st.asm, id);
            entrar_na_peca(app, id, full, d);
            if n > 1 {
                app.toast(format!("{} {n} {}", tr("Esta peça tem"), tr("instâncias: a mudança vale para todas")), false);
            }
        }
        Err(e) => {
            // arquivo sumido: a janela Resolver dá o caminho de saída
            if !full.exists() && !st.referencias.iter().any(|p| p.comp == id) {
                let nome = st.asm.name_of(id);
                st.referencias.push(crate::asm_resolver::Pendencia { comp: id, nome, caminho: path, resolucao: fenkra_project::referencias::Resolucao::NaoEncontrado });
            }
            app.toast(format!("{}: {e}", tr("Não foi possível abrir a peça")), true);
        }
    }
}

/// Põe a peça no lugar do documento aberto, que fica guardado para a volta.
fn entrar_na_peca(app: &mut App, id: Id, f: PathBuf, d: Document) {
    let guardado = app.guardar_aberto();
    let Some(st) = app.asm.as_mut() else { return };
    largar_comandos_armados(st);
    st.doc_de_fora = Some(guardado);
    st.doc_ao_entrar = Some(d.clone());
    st.editing_part = Some((id, f.clone()));
    st.vista_contexto_acima = st.vista_contexto.take();
    st.contexto_aguardando = true;
    st.contexto_da_ativa();
    let bancada = bancada_da_peca(&d);
    // formato mais novo que este programa: abre travado para não regravar por cima (B64)
    let futuro = d.formato_futuro().then(|| format!("de formato v{}", d.format_version));
    if futuro.is_some() {
        app.toast(tr("Arquivo de formato mais novo: abre somente para leitura. Atualize o Fenkra para editar."), true);
    }
    app.load_doc_pub(d, Some(f));
    app.open.frozen = futuro;
    // o que está na tela é da peça que saiu: melhor a vista vazia até o cálculo desta chegar
    app.result = None;
    app.settings.bench = bancada;
}

/// Comandos que põem algo na vista a cada clique (Inserir peça, item da biblioteca) não atravessam a
/// ida para a peça ativa nem para o subconjunto: o estado deles ficava guardado com a montagem e
/// voltava armado, sem perguntar (B450). Quem volta encontra a montagem sem nada na mão.
pub(crate) fn largar_comandos_armados(st: &mut AsmState) {
    crate::asm_inserir::encerrar_ao_sair(st);
    if let Some(c) = st.catalogo.as_mut() {
        crate::biblioteca_ui::desarmar(c);
    }
}

/// Abre a geometria da montagem como o que está ativo: sketches, pontos, eixos e planos se fazem
/// com os comandos de sempre, com o conjunto em volta.
pub fn editar_geometria(app: &mut App) {
    app.ativar_com_confirmacao(GEOMETRIA);
}

/// O subconjunto vira a montagem ativa. A mãe fica guardada inteira, com os desfazer dela.
fn ativar_subconjunto(app: &mut App, id: Id, path: &str) {
    let Some(st) = app.asm.as_mut() else { return };
    let full = full_path(st.dir().as_deref(), path);
    let sub = match std::fs::read_to_string(&full).map_err(|e| e.to_string()).and_then(|t| Assembly::from_json(&t)) {
        Ok(s) => s,
        Err(e) => return app.toast(format!("{}: {e}", tr("Não foi possível abrir o subconjunto")), true),
    };
    st.refresh();
    let pl = st.asm.node(id).map(|n| n.placement).unwrap_or_default();
    let ctx = fenkra_montagem::contexto::vista_no_sistema(st.view.as_ref(), st.vista_contexto.as_ref(), id, &pl);
    let mut filho = AsmState::new(sub, Some(full));
    filho.vista_contexto = Some(ctx);
    let mut mae = app.asm.take().unwrap();
    largar_comandos_armados(&mut mae);
    filho.pais = std::mem::take(&mut mae.pais);
    filho.pais.push(mae);
    filho.solve();
    app.asm = Some(filho);
    app.picks.clear();
    app.fit_now();
}

/// Profundidade do que está ativo: 0 é o topo.
pub fn nivel_ativo(st: &AsmState) -> usize {
    st.pais.len() + st.editing_part.is_some() as usize
}

/// Pede a saída do contexto. Com algo por salvar, pergunta: não se volta sem salvar ou descartar.
pub fn pedir_volta(app: &mut App, destino: Volta) {
    // comando ou sketch aberto também é trabalho em andamento: ele fala de um documento que vai sair
    let parte_suja = app.open.modified || app.session.is_some() || app.sketch.is_some();
    let Some(st) = app.asm.as_mut() else { return };
    // já está no produto pedido (ou acima dele): nada a fechar
    if destino.alvo(nivel_ativo(st)) >= nivel_ativo(st) {
        return;
    }
    // a peça salva no contexto marca o subproduto, mas o arquivo dele pode estar igual: perguntar
    // nesse caso era uma pergunta sem o que salvar no caminho de volta ao raiz (B439)
    let sujo = if st.editing_part.is_some() { parte_suja } else { st.modified && !igual_ao_disco(st) };
    if sujo {
        st.volta = Some(destino);
    } else {
        concluir_volta(app, destino, false);
    }
}

/// A montagem ativa é a mesma que está gravada? Na dúvida (sem arquivo, ilegível), não é.
fn igual_ao_disco(st: &AsmState) -> bool {
    let Some(f) = &st.file else { return false };
    std::fs::read_to_string(f).ok().and_then(|t| Assembly::from_json(&t).ok()).is_some_and(|a| a.to_json() == st.asm.to_json())
}

/// Sai um nível (ou todos). `salvar`: grava antes; se a gravação falhar, fica onde está.
pub(crate) fn concluir_volta(app: &mut App, destino: Volta, salvar: bool) {
    let Some(st) = app.asm.as_mut() else { return };
    // o alvo se mede antes do primeiro passo: depois dele o nível já é outro
    let alvo = destino.alvo(nivel_ativo(st));
    st.volta = None;
    st.contexto_pick = None;
    if st.editing_part.is_some() {
        if !sair_da_peca(app, salvar) {
            return;
        }
    } else if !st.pais.is_empty() {
        if salvar {
            save(app);
            if app.asm.as_ref().is_some_and(|s| s.modified) {
                return;
            }
        }
        sair_do_subconjunto(app);
    }
    // cada nível que ainda falta passa pela mesma pergunta, com o seu próprio documento
    if app.asm.as_ref().is_some_and(|s| nivel_ativo(s) > alvo) {
        pedir_volta(app, Volta::Nivel(alvo));
    }
}

/// Fecha a peça ativa e volta ao conjunto. Devolve `false` se a gravação falhou.
fn sair_da_peca(app: &mut App, salvar: bool) -> bool {
    if app.asm.as_ref().is_none_or(|s| s.editing_part.is_none()) {
        return true;
    }
    if salvar {
        app.finish_sketch();
        app.conclude_session();
        // concluir ainda não marcou o documento: isso só acontece no fim do quadro
        app.open.modified = true;
        app.save_pub();
        if app.open.modified {
            return false;
        }
    }
    let st = app.asm.as_mut().unwrap();
    fechar_contexto(st);
    // o documento aberto não fica para trás: salvá-lo depois gravaria por cima do arquivo da peça
    match st.doc_de_fora.take() {
        Some(g) => app.devolver_aberto(g),
        None => app.load_doc_pub(Document::new("Peça"), None),
    }
    app.result = None;
    app.settings.bench = crate::settings::Bench::Montagem;
    app.fit_now();
    true
}

/// Desfaz o contexto da peça ativa e traz para a montagem o que ela mudou.
fn fechar_contexto(st: &mut AsmState) {
    let Some((id, f)) = st.editing_part.clone() else { return };
    // o que mudou se mede no que ficou guardado, pois um Ctrl+S antes de voltar também conta
    let antes = st.doc_ao_entrar.take();
    st.cache.forget(&f);
    let depois = st.cache.documento(&f).ok().cloned();
    if id == GEOMETRIA {
        // a geometria mora dentro da montagem: o documento volta para lá, e nada fica no cache
        st.cache.descartar_pendente(&f);
        if antes != depois {
            st.asm.geometria = depois;
            st.modified = true;
        }
    } else if st.cache.e_pendente(&f) && depois.as_ref().is_some_and(|d| d.features.is_empty()) {
        // a peça que nasceu e não recebeu nada some sem deixar arquivo
        st.cache.descartar_pendente(&f);
        st.asm.delete(id);
        st.sel = None;
    } else if depois.is_some() && antes != depois {
        st.pecas_alteradas.insert(id);
        st.modified = true;
    }
    st.editing_part = None;
    st.contexto_aguardando = false;
    st.vista_contexto = st.vista_contexto_acima.take();
    st.solve();
    // a peça pode ter mudado um furo: os prendedores dele acompanham
    if let Some(m) = crate::asm_fixadores::apos_mudar_peca(st) {
        st.aviso = Some((m, false));
    }
}

/// Outro documento tomou o lugar da peça ativa (abrir, novo, salvar como): quem está aberto fica, e
/// a montagem deixa de tratá-lo como a peça dela.
fn soltar_peca(app: &mut App) {
    let Some(st) = app.asm.as_mut() else { return };
    st.volta = None;
    st.doc_de_fora = None;
    fechar_contexto(st);
    app.toast(tr("Outro documento foi aberto: a peça saiu do contexto da montagem"), false);
}

/// A mãe volta a ser a montagem ativa e recarrega o que o subconjunto mudou.
fn sair_do_subconjunto(app: &mut App) {
    let Some(mut filho) = app.asm.take() else { return };
    let Some(mut mae) = filho.pais.pop() else {
        app.asm = Some(filho);
        return;
    };
    mae.pais = std::mem::take(&mut filho.pais);
    // o produto que nasceu e não recebeu nada some sem deixar arquivo
    if let (Some(id), true) = (filho.produto_novo, filho.asm.nodes.is_empty()) {
        if let Some(f) = &filho.file {
            let _ = std::fs::remove_file(f);
        }
        mae.asm.delete(id);
        mae.sel = None;
    }
    mae.cache = PartCache::default();
    mae.solve();
    app.asm = Some(mae);
    app.picks.clear();
    app.fit_now();
}

/// Ctrl+S numa peça que ainda não tem arquivo: guarda na memória, e o arquivo nasce com o Salvar da
/// montagem. Devolve `true` se tratou a gravação.
pub fn salvar_peca_pendente(app: &mut App) -> bool {
    let doc = app.open.doc.clone();
    let Some(st) = app.asm.as_mut() else { return false };
    let Some((_, f)) = st.editing_part.clone().filter(|(_, f)| st.cache.e_pendente(f)) else { return false };
    st.cache.definir_pendente(&f, doc);
    app.open.modified = false;
    app.toast(tr("Peça guardada: o arquivo nasce ao salvar a montagem"), false);
    true
}

/// Volta da edição de uma peça pelo botão da barra.
pub fn back_to_assembly(app: &mut App) {
    pedir_volta(app, Volta::Pai);
}

/// O contexto na cena: as outras peças sombreadas e esmaecidas, em volta da ativa.
pub fn contexto_na_cena(st: Option<&AsmState>, cena: &mut crate::render::Scene) {
    let Some(v) = st.and_then(|s| s.vista_contexto.as_ref()) else { return };
    for b in &v.bodies {
        let [r, g, bl] = b.color.map(|c| c as f32 / 255.);
        let cinza = (r + g + bl) / 3.;
        let col = [(r + cinza) / 2., (g + cinza) / 2., (bl + cinza) / 2., 1.];
        let m = &b.mesh;
        for &i in &m.indices {
            let k = i as usize * 3;
            cena.fill.push(crate::render::MeshVertex { pos: [m.positions[k], m.positions[k + 1], m.positions[k + 2]], nrm: [m.normals[k], m.normals[k + 1], m.normals[k + 2]], col, mat: [1., 0., 0.3, 0.] });
        }
    }
}

pub fn save(app: &mut App) {
    crate::ergonomia_ui::repor(app);
    let Some(st) = app.asm.as_mut() else { return };
    crate::asm_varrido::antes_de_salvar(st);
    let path = match &st.file {
        Some(f) => Some(f.clone()),
        None => crate::dialogo_dono::novo().add_filter("Montagem Fenkra", &["fka"]).set_file_name(format!("{}.fka", st.asm.name)).save_file(),
    };
    let Some(path) = path else { return };
    // caminhos absolutos dentro da pasta nova viram relativos
    let dir = path.parent().map(|p| p.to_path_buf());
    for n in &mut st.asm.nodes {
        if let NodeKind::Part { path: p } | NodeKind::SubAssembly { path: p } = &mut n.kind {
            if let (Some(d), true) = (&dir, std::path::Path::new(p.as_str()).is_absolute()) {
                if let Ok(r) = std::path::Path::new(p.as_str()).strip_prefix(d) {
                    *p = r.to_string_lossy().replace('\\', "/");
                }
            }
        }
    }
    // números de item fixos para os componentes novos
    st.asm.assign_items(dir.as_deref());
    if let Err(e) = st.cache.gravar_pendentes(&st.asm, dir.as_deref()) {
        app.toast(format!("{}: {e}", tr("Erro ao salvar")), true);
        return;
    }
    match fenkra_project::seguro::gravar_atomico(&path, st.asm.to_json().as_bytes()) {
        Ok(()) => {
            st.file = Some(path.clone());
            st.modified = false;
            st.pecas_alteradas.clear();
            app.settings.add_recent_file(&path);
            app.toast(tr("Montagem salva"), false);
        }
        Err(e) => app.toast(format!("Erro ao salvar: {e}"), true),
    }
}

// ============================================================== árvore

/// O que a árvore mostra além dos nós: graus de liberdade, recursos de cada peça, conteúdo dos
/// subconjuntos e quantas instâncias de cada arquivo.
/// Resumo da árvore de uma peça (como aparece no Sólidos): corpos com a linha do tempo,
/// geometria e parâmetros.
#[derive(Clone, Default)]
pub(crate) struct PartOutline {
    /// (coletor, nome, cor, comandos: (id, ícone, nome, suprimido))
    bodies: Vec<(Id, String, [u8; 3], Vec<(Id, &'static str, String, bool)>)>,
    /// geometria (ícone, nome)
    geo: Vec<(&'static str, String)>,
    params: Vec<String>,
    /// nome da peça (o código mais o que ela é), para a linha da montagem (B429)
    nome: String,
}

impl PartOutline {
    fn of(doc: &fenkra_core::Document) -> Self {
        let bodies = doc
            .collectors
            .iter()
            .map(|c| {
                let feats = doc.features.iter().filter(|f| f.target == c.id && !doc.is_free(f)).map(|f| (f.id, f.kind.icon(), f.name.clone(), f.suppressed)).collect();
                (c.id, c.name.clone(), c.color, feats)
            })
            .collect();
        let mut geo: Vec<(&'static str, String)> = doc.references.iter().filter(|r| !matches!(r.kind, fenkra_core::RefKind::Linked { .. })).map(|r| ("◇", r.name.clone())).collect();
        geo.extend(doc.features.iter().filter(|f| doc.is_free(f)).map(|f| (f.kind.icon(), f.name.clone())));
        let params = doc.params.iter().map(|p| format!("{} = {}", p.name, p.expr)).collect();
        PartOutline { bodies, geo, params, nome: doc.name.clone() }
    }
    fn is_empty(&self) -> bool {
        self.bodies.iter().all(|b| b.3.is_empty()) && self.geo.is_empty()
    }
}

/// Contagem de cópias do mesmo arquivo na linha da árvore (B406). Só a primeira instância leva
/// "×N": repetir em todas fazia três cópias parecerem nove peças.
fn rotulo_copias(nodes: &[Node], inst: &std::collections::HashMap<String, usize>, n: &Node) -> String {
    let (NodeKind::Part { path } | NodeKind::SubAssembly { path }) = &n.kind else { return String::new() };
    let copias = inst.get(path).copied().unwrap_or(1);
    let primeira = nodes.iter().find(|x| matches!(&x.kind, NodeKind::Part { path: p } | NodeKind::SubAssembly { path: p } if p == path)).is_some_and(|x| x.id == n.id);
    if copias > 1 && primeira {
        format!("  ×{copias}")
    } else {
        String::new()
    }
}

struct TreeInfo {
    feats: std::collections::HashMap<Id, PartOutline>,
    subs: std::collections::HashMap<Id, Vec<LinhaSub>>,
    inst: std::collections::HashMap<String, usize>,
}

/// Componentes de dentro do subconjunto, em profundidade: nível, nome, se é subconjunto e o caminho
/// de ids do subconjunto até ele (é por ele que os 2 cliques ativam o componente, B439).
fn sub_listing(full: &std::path::Path, depth: usize) -> Vec<LinhaSub> {
    let mut out = vec![];
    if depth > 6 {
        return out;
    }
    let Some(a) = std::fs::read_to_string(full).ok().and_then(|t| Assembly::from_json(&t).ok()) else { return out };
    let dir = full.parent().map(|p| p.to_path_buf());
    for n in a.nodes.iter().filter(|n| !matches!(n.kind, NodeKind::Group)) {
        let sub = matches!(n.kind, NodeKind::SubAssembly { .. });
        out.push((depth, n.name.clone(), sub, vec![n.id]));
        if let NodeKind::SubAssembly { path } = &n.kind {
            out.extend(sub_listing(&full_path(dir.as_deref(), path), depth + 1).into_iter().map(|(d, nome, s, mut c)| {
                c.insert(0, n.id);
                (d, nome, s, c)
            }));
        }
    }
    out
}

/// Linha de um componente de dentro do subconjunto na árvore.
type LinhaSub = (usize, String, bool, Vec<Id>);

pub fn tree(app: &mut App, ui: &mut egui::Ui) {
    let Some(st) = app.asm.as_mut() else {
        ui.add_space(8.);
        ui.label(RichText::new(tr("Nenhuma montagem aberta.")).strong());
        ui.label(RichText::new(tr("Uma montagem posiciona peças e subconjuntos com restrições. As peças continuam nos arquivos delas.")).weak());
        ui.add_space(6.);
        let mut c = None;
        if ui.button(tr("➕ Nova montagem")).clicked() {
            c = Some(Cmd::AsmNew);
        }
        if ui.button(tr("📂 Abrir montagem…")).clicked() {
            c = Some(Cmd::AsmOpen);
        }
        if let Some(c) = c {
            command(app, c);
        }
        return;
    };
    let mut act: Option<(Id, u8)> = None;
    let mut new_sel = None;
    let mut hover = None;
    let title = format!("{}{}", st.asm.name, if st.modified { " •" } else { "" });
    // B439: com um subproduto ativo, os produtos de cima ficam acima dele e voltam com 2 cliques
    crate::asm_estrutura::acima_do_subproduto(st, ui);
    let tr_resp = ui
        .horizontal(|ui| {
            ui.add(egui::Image::new(crate::icons::get("asm_nova")).fit_to_exact_size(egui::vec2(18., 18.)));
            ui.selectable_label(st.props && st.sel.is_none(), RichText::new(title).strong())
        })
        .inner
        .on_hover_text(tr("clique: propriedades e parâmetros da montagem"));
    // desenvolvimento: FENKRA_DEMO_FLEX=1 abre o painel do primeiro subconjunto; `<nome>,<valor>` abre o
    // subconjunto cujo nome contém `<nome>` e põe a primeira junta dele no valor (B422)
    if st.sel.is_none() && !st.props {
        if let Ok(v) = std::env::var("FENKRA_DEMO_FLEX") {
            let (nome, valor) = v.split_once(',').map_or((v.as_str(), None), |(n, x)| (n, x.trim().parse::<f64>().ok()));
            let sub = |n: &fenkra_montagem::Node| matches!(n.kind, NodeKind::SubAssembly { .. });
            st.sel = st.asm.nodes.iter().find(|n| sub(n) && (nome == "1" || n.name.contains(nome))).map(|n| n.id);
            st.props = st.sel.is_some();
            if let (Some(comp), Some(valor)) = (st.sel, valor) {
                let dir = st.dir();
                let caminho = st.asm.node(comp).and_then(|n| if let NodeKind::SubAssembly { path } = &n.kind { Some(fenkra_montagem::load::full_path(dir.as_deref(), path)) } else { None });
                let juntas = caminho.and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| Assembly::from_json(&t).ok()).map_or_else(Vec::new, |s| fenkra_montagem::flexivel::juntas(&s));
                if let Some(j) = juntas.first() {
                    st.asm.definir_flex(comp, j.id, j.grau, Some(valor));
                    st.dirty = true;
                }
            }
        }
    }
    // desenvolvimento: FENKRA_DEMO_PARAM=1 abre os parâmetros da montagem com o primeiro valor
    // publicado por uma peça já ligado (B409)
    if !st.props && std::env::var_os("FENKRA_DEMO_PARAM").is_some() {
        if st.asm.params_ligados.is_empty() {
            let dir = st.dir();
            if let Some((a, p, v)) = fenkra_montagem::parametros::disponiveis(&st.asm, dir.as_deref(), &mut st.cache).into_iter().next() {
                st.asm.importar_parametro(&a, &p, v);
            }
        }
        st.sel = None;
        st.props = true;
    }
    if tr_resp.clicked() {
        st.sel = None;
        st.props = true;
    }
    if let Some(f) = &st.file {
        ui.label(RichText::new(f.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default()).weak().small());
    }
    // modo edição × visualização
    ui.horizontal_wrapped(|ui| {
        if ui.selectable_label(!st.view_only, tr("✏ Edição")).on_hover_text(tr("mover, restringir e editar")).clicked() {
            st.view_only = false;
        }
        if ui.selectable_label(st.view_only, tr("👁 Visualização")).on_hover_text(tr("só olhar e escolher: sem manipulador nem restrição rápida")).clicked() {
            st.view_only = true;
        }
        if st.asm.relational {
            ui.label(RichText::new(tr("relacional")).weak().small()).on_hover_text(tr("projeto relacional: peças novas fixas na origem, forma por links entre peças"));
        }
    });
    // resumo: fixados × restringidos × soltos
    if st.comp_dof.is_empty() && !st.asm.nodes.is_empty() {
        st.comp_dof = fenkra_montagem::solve::dof_per_comp(&st.asm);
    }
    {
        let s = fenkra_montagem::solve::situacao(&st.asm, &st.comp_dof);
        ui.label(RichText::new(format!("📌 {} {}  ■ {} {}  ◐ {} {}  ○ {} {}", s.fixados, tr("fixados"), s.restringidos, tr("restringidos"), s.parciais, tr("parciais"), s.soltos, tr("soltos"))).small().weak())
            .on_hover_text(tr("Fixado: a posição foi gravada e não prova nada sobre a montagem. Restringido: a posição vem das restrições com as peças vizinhas."));
        let inuteis = fenkra_montagem::solve::itens_sem_efeito(&st.asm);
        if !inuteis.is_empty() {
            let nomes: Vec<&str> = st.asm.mates.iter().filter(|m| inuteis.contains(&m.id)).map(|m| m.name.as_str()).chain(st.asm.joints.iter().filter(|j| inuteis.contains(&j.id)).map(|j| j.name.as_str())).collect();
            let cor = ui.visuals().warn_fg_color;
            ui.label(RichText::new(format!("⚠ {} {}", inuteis.len(), tr("sem efeito: os dois lados estão presos"))).small().color(cor)).on_hover_text(format!("{}\n{}", nomes.join(", "), tr("Solte um dos lados para a restrição valer.")));
        }
    }
    // recursos das peças, subconjuntos e instâncias (para a árvore)
    let info = {
        let dir = st.dir();
        let mut feats = std::collections::HashMap::new();
        let mut subs = std::collections::HashMap::new();
        let mut inst: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for n in st.asm.nodes.clone() {
            match &n.kind {
                NodeKind::Part { path } => {
                    *inst.entry(path.clone()).or_insert(0) += 1;
                    // a árvore redesenha todo quadro: nada de disco nem de cálculo aqui. O documento vem
                    // da composição, e até ela chegar a linha fica sem os comandos da peça
                    if !st.contornos.contains_key(path) {
                        if let Some(d) = st.cache.documento_pronto(&full_path(dir.as_deref(), path)) {
                            let c = PartOutline::of(d);
                            st.contornos.insert(path.clone(), c);
                        }
                    }
                    if let Some(c) = st.contornos.get(path) {
                        feats.insert(n.id, c.clone());
                    }
                }
                NodeKind::SubAssembly { path } => {
                    *inst.entry(path.clone()).or_insert(0) += 1;
                    let full = full_path(dir.as_deref(), path);
                    let rows = st.sub_rows.entry(full.clone()).or_insert_with(|| sub_listing(&full, 0)).clone();
                    subs.insert(n.id, rows);
                }
                NodeKind::Group => {}
            }
        }
        TreeInfo { feats, subs, inst }
    };
    ui.separator();
    crate::asm_selecao::arvore(st, ui);
    // nós, com grupos aninhados (a ordem da árvore só muda a visualização)
    #[allow(clippy::too_many_arguments)]
    fn rows(ui: &mut egui::Ui, st: &AsmState, info: &TreeInfo, parent: Option<Id>, depth: usize, new_sel: &mut Option<Id>, act: &mut Option<(Id, u8)>, hover: &mut Option<Id>) {
        let kids: Vec<&Node> = st.asm.nodes.iter().filter(|n| n.parent == parent || (depth == 0 && n.parent.is_some_and(|p| st.asm.node(p).is_none()))).collect();
        for n in kids {
            let err = st.errors.iter().find(|(i, _)| *i == n.id).map(|(_, e)| e.clone());
            let icon = match n.kind {
                NodeKind::Group => "asm_grupo",
                NodeKind::Part { .. } => "nova_peca",
                NodeKind::SubAssembly { .. } => "asm_subconjunto",
            };
            let num = if n.number > 0 { format!("{} · ", n.number) } else { String::new() };
            let mode = if n.mode == LoadMode::Visualizacao { " 👓" } else { "" };
            // instâncias do mesmo arquivo
            let inst = rotulo_copias(&st.asm.nodes, &info.inst, n);
            let alterada = if st.pecas_alteradas.contains(&n.id) { " •" } else { "" };
            // o código sozinho não diz o que a peça é: o nome vem ao lado dele (B429)
            let rotulo = match info.feats.get(&n.id) {
                Some(o) => crate::arvore_nomes::rotulo_componente(&n.name, &o.nome),
                None => n.name.clone(),
            };
            let txt = format!("{num}{rotulo}{alterada}{}{mode}{}{inst}", if n.fixed { " 📌" } else { "" }, if err.is_some() { " ✖" } else { "" });
            let open_key = egui::Id::unique(("asm_expandir", n.id.0));
            let has_kids = info.feats.get(&n.id).is_some_and(|v| !v.is_empty()) || info.subs.get(&n.id).is_some_and(|v| !v.is_empty()) || matches!(n.kind, NodeKind::Group);
            // o grupo de uma fileira começa fechado: são dezenas ou centenas de prendedores iguais (B621)
            let mut open = ui.ctx().data(|m| m.get_temp::<bool>(open_key)).unwrap_or_else(|| st.asm.fileiras.iter().any(|f| f.grupo == Some(n.id)));
            crate::tree_ui::marca_em(ui, depth as f32 * 14.);
            let r = ui
                .horizontal(|ui| {
                    ui.add_space(depth as f32 * 14.);
                    // subárvore da peça / do subconjunto
                    // grupos começam abertos (o valor guardado é "fechado"); peças começam fechadas
                    let shown = if matches!(n.kind, NodeKind::Group) { !open } else { open };
                    if has_kids {
                        if crate::tree_ui::caixa(ui, shown).on_hover_text(tr("recursos da peça / componentes do subconjunto")).clicked() {
                            open = !open;
                            ui.ctx().data_mut(|m| m.insert_temp(open_key, open));
                        }
                    } else {
                        ui.add_space(12.);
                    }
                    if crate::app::eye_button(ui, !n.visible) {
                        *act = Some((n.id, 1));
                    }
                    let img = egui::Image::new(crate::icons::get(icon)).fit_to_exact_size(egui::vec2(16., 16.));
                    ui.add(if n.visible { img } else { img.tint(Color32::from_white_alpha(110)) });
                    // totalmente definido × parcial × solto
                    if !matches!(n.kind, NodeKind::Group) && !n.fixed {
                        let (t, c, tip) = match st.comp_dof.get(&n.id).copied() {
                            Some(0) => ("■".to_string(), crate::theme::st_ok(), tr("totalmente definido").to_string()),
                            Some(6) => ("○".to_string(), Color32::from_gray(150), tr("solto: 6 graus de liberdade").to_string()),
                            Some(k) => (format!("◐{k}"), crate::theme::st_warn(), format!("{k} {}", tr("grau(s) de liberdade"))),
                            None => ("·".to_string(), Color32::from_gray(150), String::new()),
                        };
                        ui.label(RichText::new(t).color(c).small()).on_hover_text(tip);
                    }
                    if st.renaming == Some(n.id) {
                        let key = crate::asm_grupo::chave_do_nome(n.id);
                        let mut buf: String = ui.ctx().data(|m| m.get_temp(key)).unwrap_or_else(|| n.name.clone());
                        let r = ui.add(egui::TextEdit::singleline(&mut buf).desired_width(140.));
                        if !r.has_focus() && !r.lost_focus() {
                            r.request_focus();
                        }
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) || r.lost_focus() {
                            ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique("asm_ren_ok"), (n.id, buf.clone())));
                            ui.ctx().data_mut(|m| m.remove::<String>(key));
                        } else {
                            ui.ctx().data_mut(|m| m.insert_temp(key, buf));
                        }
                        r
                    } else {
                        let t = if err.is_some() { RichText::new(txt).color(crate::theme::st_err()) } else if n.visible { RichText::new(txt) } else { RichText::new(txt).weak() };
                        let r = ui.selectable_label(st.sel == Some(n.id) || st.multi.contains(&n.id), t);
                        if st.sel == Some(n.id) {
                            crate::tree_ui::achar(r.rect);
                        }
                        r
                    }
                })
                .inner;
            if r.hovered() {
                *hover = Some(n.id);
            }
            if r.clicked() {
                *new_sel = Some(n.id);
            }
            if r.double_clicked() {
                *act = Some((n.id, if matches!(n.kind, NodeKind::Group) { 9 } else { 2 }));
            }
            let r = match &err {
                Some(e) => r.on_hover_text(crate::i18n::tr_msg(&e).to_string()),
                None => r,
            };
            r.context_menu(|ui| {
                ui.label(RichText::new(&n.name).strong());
                if matches!(n.kind, NodeKind::Part { .. }) && ui.button(tr("✏ Editar a peça (Modelagem Sólida)")).clicked() {
                    *act = Some((n.id, 2));
                    ui.close();
                }
                if ui.button(tr("⚙ Propriedades do componente")).clicked() {
                    *act = Some((n.id, 12));
                    ui.close();
                }
                if ui.button(tr("✎ Renomear   F2")).clicked() {
                    *act = Some((n.id, 9));
                    ui.close();
                }
                if !matches!(n.kind, NodeKind::Group) {
                    ui.menu_button(tr("👁 Modo e exibição"), |ui| {
                        if ui.radio(n.mode == LoadMode::Editavel, tr("Editável (geometria completa)")).clicked() {
                            *act = Some((n.id, 3));
                            ui.close();
                        }
                        if ui.radio(n.mode == LoadMode::Visualizacao, tr("Só visualização (leve, carrega só se visível)")).clicked() {
                            *act = Some((n.id, 4));
                            ui.close();
                        }
                        ui.separator();
                        if ui.button(if n.visible { tr("Ocultar   H") } else { tr("Mostrar   H") }).clicked() {
                            *act = Some((n.id, 1));
                            ui.close();
                        }
                        if ui.button(if st.isolar.ativo(&st.asm) { tr("Sair do isolamento") } else { tr("🔍 Isolar (mostrar só este)") }).clicked() {
                            *act = Some((n.id, 10));
                            ui.close();
                        }
                    });
                    if ui.button(tr("Propriedades…")).on_hover_text(tr("Abre o painel do componente: aparência, posição, links e, no subconjunto, o mecanismo.")).clicked() {
                        *act = Some((n.id, 42));
                        ui.close();
                    }
                    if ui.button(if n.fixed { tr("📌 Liberar") } else { tr("📌 Fixar (sem graus de liberdade)") }).clicked() {
                        *act = Some((n.id, 5));
                        ui.close();
                    }
                    if let Some(k) = crate::asm_graus::menu(ui, &st.asm, n.id) {
                        *act = Some((n.id, k));
                        ui.close();
                    }
                    if ui.button(tr("⇄ Substituir…")).clicked() {
                        *act = Some((n.id, 6));
                        ui.close();
                    }
                    if matches!(n.kind, NodeKind::SubAssembly { .. }) && ui.button(tr("Inserir de volta")).on_hover_text(tr("Desfaz o subconjunto: as peças voltam para esta montagem, e o que foi religado volta às peças de origem.")).clicked() {
                        *act = Some((n.id, 16));
                        ui.close();
                    }
                }
                ui.menu_button(tr("📁 Organizar"), |ui| {
                    if ui.button(tr("▲ Subir")).clicked() {
                        *act = Some((n.id, 7));
                    }
                    if ui.button(tr("▼ Descer")).clicked() {
                        *act = Some((n.id, 8));
                    }
                    ui.separator();
                    ui.label(RichText::new(tr("Mover para o grupo")).weak().small());
                    if ui.button(tr("(raiz)")).clicked() {
                        ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique("asm_mover"), (n.id, Id(0))));
                        ui.close();
                    }
                    for g in st.asm.nodes.iter().filter(|g| matches!(g.kind, NodeKind::Group) && g.id != n.id) {
                        if ui.button(format!("📁 {}", g.name)).clicked() {
                            ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique("asm_mover"), (n.id, g.id)));
                            ui.close();
                        }
                    }
                });
                if fenkra_montagem::conjuntos::da_peca(&st.asm, n.id).is_some() {
                    if ui.button(tr("Editar conjunto")).clicked() {
                        *act = Some((n.id, 41));
                        ui.close();
                    }
                } else if st.asm.fileira_da_peca(n.id).is_some() {
                    if ui.button(tr("Editar prendedor")).on_hover_text(tr("Abre o assistente na linha deste ponto.")).clicked() {
                        *act = Some((n.id, 40));
                        ui.close();
                    }
                    if ui.button(tr("Editar fileira")).clicked() {
                        *act = Some((n.id, crate::asm_fileira::ACAO_EDITAR));
                        ui.close();
                    }
                } else if fenkra_montagem::pilhas::da_peca(&st.asm, n.id).is_some() && ui.button(tr("Editar prendedor")).on_hover_text(tr("Abre o assistente na linha deste ponto.")).clicked() {
                    *act = Some((n.id, 40));
                    ui.close();
                }
                ui.separator();
                if ui.button(tr("🗑 Apagar   Del")).clicked() {
                    *act = Some((n.id, 0));
                    ui.close();
                }
            });
            let group_open = matches!(n.kind, NodeKind::Group) && !open;
            if open && !matches!(n.kind, NodeKind::Group) {
                // a peça por dentro, como no Sólidos: corpos (cada um com a linha do tempo), geometria
                // e parâmetros; 2 cliques num comando abre a peça (objeto de trabalho) nele
                if let Some(o) = info.feats.get(&n.id) {
                    let ind = (depth + 1) as f32 * 14. + 6.;
                    let line = |ui: &mut egui::Ui, extra: f32| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(ind + extra, 18.), egui::Sense::hover());
                        let x = r.left() + (depth as f32) * 14. + 12.;
                        ui.painter().line_segment([egui::pos2(x, r.top()), egui::pos2(x, r.bottom())], egui::Stroke::new(1., ui.visuals().weak_text_color().gamma_multiply(0.35)));
                    };
                    for (cid, cname, color, feats) in &o.bodies {
                        let key = egui::Id::unique(("asm_corpo", n.id.0, cid.0));
                        let mut copen = ui.ctx().data(|m| m.get_temp::<bool>(key)).unwrap_or(true);
                        ui.horizontal(|ui| {
                            line(ui, 0.);
                            if crate::tree_ui::caixa(ui, copen).clicked() {
                                copen = !copen;
                                ui.ctx().data_mut(|m| m.insert_temp(key, copen));
                            }
                            let (r, _) = ui.allocate_exact_size(egui::vec2(10., 10.), egui::Sense::hover());
                            ui.painter().rect_filled(r, 2., Color32::from_rgb(color[0], color[1], color[2]));
                            ui.label(RichText::new(cname).strong());
                        });
                        if !copen {
                            continue;
                        }
                        if feats.is_empty() {
                            ui.horizontal(|ui| {
                                line(ui, 26.);
                                ui.label(RichText::new(tr("sem comandos")).weak().italics().small());
                            });
                        }
                        for (fid, ficon, fname, sup) in feats {
                            ui.horizontal_wrapped(|ui| {
                                line(ui, 26.);
                                let mut t = RichText::new(format!("{ficon} {fname}"));
                                if *sup {
                                    t = t.strikethrough().weak();
                                }
                                let r = ui.selectable_label(false, t).on_hover_text(tr("2 cliques: abre a peça (objeto de trabalho) neste recurso"));
                                if r.double_clicked() {
                                    ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique("asm_recurso_editar"), (n.id, *fid)));
                                }
                            });
                        }
                    }
                    for (title, items, k) in [(tr("📁 Geometria").to_string(), o.geo.iter().map(|(i, s)| format!("{i} {s}")).collect::<Vec<_>>(), "g"), (format!("ƒ {}", tr("Parâmetros")), o.params.clone(), "p")] {
                        if items.is_empty() {
                            continue;
                        }
                        let key = egui::Id::unique(("asm_sec", n.id.0, k));
                        let mut sopen = ui.ctx().data(|m| m.get_temp::<bool>(key)).unwrap_or(false);
                        ui.horizontal(|ui| {
                            line(ui, 0.);
                            if crate::tree_ui::caixa(ui, sopen).clicked() {
                                sopen = !sopen;
                                ui.ctx().data_mut(|m| m.insert_temp(key, sopen));
                            }
                            ui.label(format!("{title} ({})", items.len()));
                        });
                        if sopen {
                            for s in items {
                                ui.horizontal(|ui| {
                                    line(ui, 26.);
                                    ui.label(RichText::new(s).small());
                                });
                            }
                        }
                    }
                }
                for (d, name, sub, caminho) in info.subs.get(&n.id).map(|v| v.as_slice()).unwrap_or(&[]) {
                    let r = ui
                        .horizontal(|ui| {
                            ui.add_space((depth + 2 + d) as f32 * 14.);
                            ui.add(egui::Image::new(crate::icons::get(if *sub { "asm_subconjunto" } else { "nova_peca" })).fit_to_exact_size(egui::vec2(14., 14.)));
                            ui.selectable_label(false, RichText::new(name).small())
                        })
                        .inner
                        .on_hover_text(tr("2 cliques: ativa o componente dentro do subconjunto"));
                    // B439: a mesma regra das peças de fora; o caminho começa pelo próprio subconjunto
                    if r.double_clicked() {
                        let c: Vec<Id> = std::iter::once(n.id).chain(caminho.iter().copied()).collect();
                        ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique("asm_sub_ativar"), c));
                    }
                }
            }
            if group_open {
                rows(ui, st, info, Some(n.id), depth + 1, new_sel, act, hover);
            }
        }
    }
    // o conjunto vem antes das peças: é por ele que se controlam os prendedores que estão lá embaixo
    for c in &st.asm.conjuntos {
        crate::asm_conjunto::linha_na_arvore(ui, st, c, &mut act, &mut new_sel);
    }
    for f in &st.asm.fileiras {
        crate::asm_fileira::linha_na_arvore(ui, st, f, &mut act, &mut new_sel);
    }
    crate::tree_ui::filhos(ui, |ui| rows(ui, st, &info, None, 0, &mut new_sel, &mut act, &mut hover));
    // 2 cliques num componente de dentro de um subconjunto: ativa o caminho até ele (B439)
    if let Some(c) = ui.ctx().data(|m| m.get_temp::<Vec<Id>>(egui::Id::unique("asm_sub_ativar"))) {
        ui.ctx().data_mut(|m| m.remove::<Vec<Id>>(egui::Id::unique("asm_sub_ativar")));
        crate::asm_estrutura::ativar_caminho(app, &c);
        return;
    }
    // 2 cliques num recurso da peça: abre a peça e o recurso
    if let Some((comp, fid)) = ui.ctx().data(|m| m.get_temp::<(Id, Id)>(egui::Id::unique("asm_recurso_editar"))) {
        ui.ctx().data_mut(|m| m.remove::<(Id, Id)>(egui::Id::unique("asm_recurso_editar")));
        edit_part(app, comp);
        // a pergunta de gravação pode ter adiado a abertura: o recurso só existe na peça ativa
        let ativa = app.asm.as_ref().is_some_and(|s| s.editing_part.as_ref().is_some_and(|(i, _)| *i == comp));
        if ativa && app.open.doc.feature(fid).is_some() {
            app.start_session(fid, false, None);
        }
        return;
    }
    let st = app.asm.as_mut().unwrap();
    if st.asm.nodes.is_empty() {
        ui.label(RichText::new(tr("vazia — 🧩 Inserir peça ou ✚ Peça nova no contexto")).weak().italics().small());
    }
    let (n_pmi, n_cap) = crate::pmi_ui::contagem(app);
    if n_pmi > 0 {
        crate::pmi_ui::tree_section(app, ui, true, false);
    }
    if n_cap > 0 {
        crate::pmi_ui::tree_section(app, ui, false, true);
    }
    if n_pmi == 0 || n_cap == 0 {
        let titulo = RichText::new(format!("{} ({})", tr("Grupos vazios"), (n_pmi == 0) as u8 + (n_cap == 0) as u8)).weak();
        let _ = crate::tree_ui::grupo(ui, "arvore_vazios", None, titulo, false).corpo(ui, |ui| {
            if n_pmi == 0 {
                crate::pmi_ui::tree_section(app, ui, true, false);
            }
            if n_cap == 0 {
                crate::pmi_ui::tree_section(app, ui, false, true);
            }
        });
    }
    let st = app.asm.as_mut().unwrap();
    ui.add_space(6.);
    crate::asm_instrucoes::na_arvore(ui, st);
    // restrições
    ui.add_space(6.);
    let _ = crate::tree_ui::grupo(ui, "arvore_restricoes", Some("rest_contato"), format!("{} ({})", tr("Restrições e juntas"), st.asm.mates.len() + st.asm.rigid.len() + st.asm.joints.len() + st.asm.couplings.len() + st.asm.patterns.len() + st.asm.espelhados.len()), true).corpo(ui, |ui| {
        if st.asm.sob_pedido {
            crate::asm_reuso::aviso_sob_pedido(ui, st.pendentes.len(), &mut act);
        }
        for m in &st.asm.mates {
            let failed = st.report.failed.contains(&m.id) || st.em_conflito(m.id);
            let perdida = m.perdida();
            let txt = format!("{} {}  ({} ↔ {}){}{}", m.kind.icon(), m.name, st.asm.name_of(m.a.comp), st.asm.name_of(m.b.comp), if perdida { " ⚠" } else { "" }, marca_de_estado(st, m.id, failed));
            let mut t = RichText::new(txt).small();
            if failed {
                t = t.color(crate::theme::st_err());
            } else if perdida {
                t = t.color(crate::theme::st_warn());
            }
            if m.suppressed {
                t = t.strikethrough().weak();
            }
            crate::tree_ui::marca(ui);
            let r = ui.selectable_label(st.sel == Some(m.id) || st.simbolos.hover == Some(m.id), t);
            let r = if perdida { r.on_hover_text(tr(DICA_PERDIDA)) } else { r };
            if st.sel == Some(m.id) {
                crate::tree_ui::achar(r.rect);
            }
            if r.clicked() {
                new_sel = Some(m.id);
            }
            if r.hovered() {
                hover = Some(m.a.comp);
            }
            r.context_menu(|ui| {
                if m.aceita_alinhamento() && ui.button(tr("Inverter alinhamento")).on_hover_text(tr(DICA_ALINHAMENTO)).clicked() {
                    act = Some((m.id, 14));
                    ui.close();
                }
                if m.aceita_lado() && ui.button(tr("Inverter lado")).on_hover_text(tr(DICA_LADO)).clicked() {
                    act = Some((m.id, 15));
                    ui.close();
                }
                if ui.button(if m.suppressed { tr("Reativar") } else { tr("Suprimir") }).clicked() {
                    act = Some((m.id, 11));
                    ui.close();
                }
                if ui.button(tr("🗑 Apagar   Del")).clicked() {
                    act = Some((m.id, 0));
                    ui.close();
                }
            });
        }
        for j in &st.asm.joints {
            let failed = st.report.failed.contains(&j.id) || st.em_conflito(j.id);
            let drive = match (&j.drive_angle, &j.drive_len) {
                (Some(e), _) => format!("  ⟳ {e}°"),
                (_, Some(e)) => format!("  ↕ {e} mm"),
                _ => String::new(),
            };
            let limite = crate::asm_limites::tem_limite(j);
            let no_limite = st.report.no_limite.contains(&j.id);
            let mut t = RichText::new(format!("⚙ {}  ({} ↔ {}){drive}{}{}", j.name, st.asm.name_of(j.a.comp), st.asm.name_of(j.b.comp), if limite { "  ⊢⊣" } else { "" }, marca_de_estado(st, j.id, failed))).small();
            if failed {
                t = t.color(crate::theme::st_err());
            } else if no_limite {
                t = t.color(crate::theme::st_warn());
            }
            if j.suppressed {
                t = t.strikethrough().weak();
            }
            crate::tree_ui::marca(ui);
            let r = ui.selectable_label(st.sel == Some(j.id) || st.simbolos.hover == Some(j.id), t);
            let r = if limite { r.on_hover_text(format!("{}{}", crate::asm_limites::resumo(j), if no_limite { format!("\n{}", tr("Parada no limite")) } else { String::new() })) } else { r };
            if st.sel == Some(j.id) {
                crate::tree_ui::achar(r.rect);
            }
            if r.clicked() {
                new_sel = Some(j.id);
            }
            if r.hovered() {
                hover = Some(j.b.comp);
            }
            r.context_menu(|ui| {
                if ui.button(tr("🗑 Apagar   Del")).clicked() {
                    act = Some((j.id, 0));
                    ui.close();
                }
            });
        }
        for c in &st.asm.couplings {
            crate::tree_ui::marca(ui);
            let r = ui.selectable_label(st.sel == Some(c.id), RichText::new(format!("⚭ {}  ({} → {}, {})", c.name, st.asm.name_of(c.a), st.asm.name_of(c.b), c.ratio)).small());
            if st.sel == Some(c.id) {
                crate::tree_ui::achar(r.rect);
            }
            if r.clicked() {
                new_sel = Some(c.id);
            }
            r.context_menu(|ui| {
                if ui.button(tr("🗑 Apagar   Del")).clicked() {
                    act = Some((c.id, 0));
                    ui.close();
                }
            });
        }
        for p in &st.asm.patterns {
            crate::tree_ui::marca(ui);
            let r = ui.selectable_label(st.sel == Some(p.id), RichText::new(format!("⁂ {}  ({} × {})", p.name, st.asm.name_of(p.source), p.instances.len() + 1)).small());
            if st.sel == Some(p.id) {
                crate::tree_ui::achar(r.rect);
            }
            if r.clicked() {
                new_sel = Some(p.id);
            }
            if r.hovered() {
                hover = Some(p.source);
            }
            r.context_menu(|ui| {
                if ui.button(tr("🗑 Apagar   Del")).clicked() {
                    act = Some((p.id, 0));
                    ui.close();
                }
            });
        }
        for e in &st.asm.espelhados {
            if crate::asm_espelho::linha_na_arvore(ui, st, e, &mut act, &mut new_sel) {
                hover = Some(e.fonte);
            }
        }
        for f in &st.asm.features {
            let names: Vec<String> = f.targets.iter().map(|c| st.asm.name_of(*c)).collect();
            let mut t = RichText::new(format!("🛠 {}  ({})", f.name, names.join(", "))).small();
            if f.suppressed {
                t = t.strikethrough().weak();
            }
            crate::tree_ui::marca(ui);
            let r = ui.selectable_label(st.sel == Some(f.id), t);
            if st.sel == Some(f.id) {
                crate::tree_ui::achar(r.rect);
            }
            if r.clicked() {
                new_sel = Some(f.id);
            }
            if r.hovered() {
                hover = f.targets.first().copied();
            }
            r.context_menu(|ui| {
                if ui.button(if f.suppressed { tr("Reativar") } else { tr("Suprimir") }).clicked() {
                    act = Some((f.id, 11));
                    ui.close();
                }
                if ui.button(tr("🗑 Apagar   Del")).clicked() {
                    act = Some((f.id, 0));
                    ui.close();
                }
            });
        }
        for g in &st.asm.rigid {
            let names: Vec<String> = g.comps.iter().map(|c| st.asm.name_of(*c)).collect();
            crate::tree_ui::marca(ui);
            let r = ui.selectable_label(st.sel == Some(g.id), RichText::new(format!("🔒 {}  ({})", g.name, names.join(", "))).small());
            if st.sel == Some(g.id) {
                crate::tree_ui::achar(r.rect);
            }
            if r.clicked() {
                new_sel = Some(g.id);
            }
            r.context_menu(|ui| {
                if ui.button(tr("🗑 Apagar   Del")).clicked() {
                    act = Some((g.id, 0));
                    ui.close();
                }
            });
        }
    });
    // ---- aplica
    if let Some(s) = new_sel {
        if st.sel != Some(s) {
            st.props = false;
        }
        if st.asm.node(s).is_some() {
            // peças: a seleção segue as teclas da árvore das peças
            let (ctrl, shift) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
            let ordem: Vec<Id> = st.asm.nodes.iter().map(|n| n.id).collect();
            crate::asm_selecao::clique(&mut st.sel, &mut st.multi, &ordem, s, ctrl, shift);
            st.fantasma_novo = true;
        } else {
            st.sel = Some(s);
            st.multi.clear();
        }
    }
    // item escolhido: as peças envolvidas ficam realçadas (sem passar o mouse)
    let st_ro = app.asm.as_ref().unwrap();
    let hover = hover.or_else(|| {
        let s = st_ro.sel?;
        st_ro.asm.mates.iter().find(|m| m.id == s).map(|m| m.b.comp)
            .or_else(|| st_ro.asm.joints.iter().find(|j| j.id == s).map(|j| j.b.comp))
            .or_else(|| st_ro.asm.patterns.iter().find(|p| p.id == s).map(|p| p.source))
    });
    app.set_tree_hover(hover);
    let atalho_desfazer = app.settings.keys.binding(crate::keymap::KeyAction::Undo);
    let st = app.asm.as_mut().unwrap();
    // B485: Ctrl+Z com o campo do nome do grupo recém-criado aberto e nada digitado desfaz o grupo
    crate::asm_grupo::desfazer_no_nome(ui.ctx(), st, atalho_desfazer.as_ref());
    if let Some((id, k)) = ui.ctx().data(|m| m.get_temp::<(Id, Id)>(egui::Id::unique("asm_mover"))) {
        ui.ctx().data_mut(|m| m.remove::<(Id, Id)>(egui::Id::unique("asm_mover")));
        st.push_undo();
        if let Some(n) = st.asm.node_mut(id) {
            n.parent = (k != Id(0)).then_some(k);
        }
        st.dirty = true;
    }
    if let Some((id, name)) = ui.ctx().data(|m| m.get_temp::<(Id, String)>(egui::Id::unique("asm_ren_ok"))) {
        ui.ctx().data_mut(|m| m.remove::<(Id, String)>(egui::Id::unique("asm_ren_ok")));
        crate::asm_grupo::confirmar_nome(st, id, &name);
    }
    if let Some((id, k)) = act {
        node_action(app, id, k);
    }
}

/// Fim da linha da restrição ou junta na árvore: conflito, ou à espera do Atualizar (B497).
fn marca_de_estado(st: &AsmState, id: Id, falhou: bool) -> String {
    if falhou {
        " ✖".into()
    } else if st.pendentes.contains(&id) {
        format!("  · {}", tr("pendente"))
    } else {
        String::new()
    }
}

/// Ações da árvore: 0 apagar, 1 ocultar, 2 editar peça, 3 editável, 4 visualização, 5 fixar,
/// 6 substituir, 7 subir, 8 descer, 9 renomear, 10 isolar, 11 suprimir restrição.
pub fn node_action(app: &mut App, id: Id, k: u8) {
    let Some(st) = app.asm.as_mut() else { return };
    // na seleção de várias peças, ocultar e apagar valem para todas
    if matches!(k, 0 | 1) && st.multi.len() > 1 && st.multi.contains(&id) {
        return crate::asm_selecao::em_lote(app, k);
    }
    match k {
        2 => return edit_part(app, id),
        16 => {
            let msg = inserir_de_volta(st, id);
            app.toast(msg.0, msg.1);
            return;
        }
        12 => {
            st.sel = Some(id);
            st.props = true;
            return;
        }
        6 => {
            st.sel = Some(id);
            command(app, Cmd::AsmReplace);
            return;
        }
        9 => {
            st.renaming = Some(id);
            return;
        }
        42 => {
            st.sel = Some(id);
            st.props = true;
            return;
        }
        10 => {
            if st.isolar.ativo(&st.asm) {
                st.isolar.sair();
            } else {
                let selecao = crate::asm_selecao::alvos(st, &app.picks);
                st.isolar.isolar(id, &selecao);
                st.sel = Some(id);
            }
            st.dirty = true;
            return;
        }
        _ => {}
    }
    if k == 41 {
        // a caixa guarda o próprio passo de desfazer ao concluir
        let c = fenkra_montagem::conjuntos::da_peca(&st.asm, id).unwrap_or(id);
        let _ = crate::asm_conjunto::abrir(st, Some(c));
        return;
    }
    if k == crate::asm_fileira::ACAO_EDITAR {
        let onde = st.asm.fileira_da_peca(id);
        if st.fileira.is_none() && crate::asm_fileira::abrir(st, Some(onde.map_or(id, |x| x.0))).is_ok() {
            if let Some(e) = st.fileira.as_mut() {
                e.foco = onde.map(|x| (x.1, x.2));
            }
        }
        return;
    }
    if let Some(m) = crate::asm_graus::restricao_da_acao(k) {
        // o que estava escolhido no 3D não é desta peça: a restrição começa vazia
        app.picks.clear();
        crate::asm_cmd::abrir(app, crate::asm_cmd::tipo_da_restricao(m));
        return;
    }
    if k == crate::asm_reuso::ACAO_ATUALIZAR {
        command(app, Cmd::AsmSolve);
        return;
    }
    if k == crate::asm_espelho::ACAO_EDITAR {
        crate::asm_espelho::editar(st, id);
        return;
    }
    if k == 40 {
        // abrir não muda nada: o passo de desfazer é de quem edita
        let p = fenkra_montagem::pilhas::da_peca(&st.asm, id);
        let onde = st.asm.fileira_da_peca(id);
        crate::asm_fixadores::abrir(st, p.or(onde.map(|x| x.0)));
        if let (Some(e), Some((_, l, p))) = (st.fixadores.as_mut(), onde) {
            e.ponto = Some((l, p));
        }
        return;
    }
    st.push_undo();
    if k == 42 {
        fenkra_montagem::conjuntos::apagar(&mut st.asm, id);
        st.solve();
        return;
    }
    if k == crate::asm_fileira::ACAO_APAGAR || k == crate::asm_espelho::ACAO_APAGAR {
        st.asm.delete(id);
        st.solve();
        return;
    }
    match k {
        0 => {
            st.asm.delete(id);
            if st.sel == Some(id) {
                st.sel = None;
            }
        }
        1 => {
            if let Some(n) = st.asm.node_mut(id) {
                n.visible = !n.visible;
            }
        }
        3 | 4 => {
            if let Some(n) = st.asm.node_mut(id) {
                n.mode = if k == 3 { LoadMode::Editavel } else { LoadMode::Visualizacao };
            }
        }
        5 => {
            if let Some(n) = st.asm.node_mut(id) {
                n.fixed = !n.fixed;
            }
            st.solve();
        }
        7 | 8 => {
            let i = st.asm.nodes.iter().position(|n| n.id == id).unwrap_or(0);
            let parent = st.asm.node(id).and_then(|n| n.parent);
            let sibs: Vec<usize> = st.asm.nodes.iter().enumerate().filter(|(_, n)| n.parent == parent).map(|(j, _)| j).collect();
            let pos = sibs.iter().position(|j| *j == i).unwrap_or(0);
            let to = if k == 7 { pos.checked_sub(1) } else { (pos + 1 < sibs.len()).then_some(pos + 1) };
            if let Some(t) = to {
                st.asm.nodes.swap(i, sibs[t]);
            }
        }
        11 => {
            if let Some(m) = st.asm.mates.iter_mut().find(|m| m.id == id) {
                m.suppressed = !m.suppressed;
            }
            if let Some(f) = st.asm.features.iter_mut().find(|f| f.id == id) {
                f.suppressed = !f.suppressed;
            }
            st.solve();
        }
        14 | 15 => {
            st.push_undo();
            if k == 14 {
                st.asm.inverter_alinhamento(id);
            } else {
                st.asm.inverter_lado(id);
            }
            st.solve();
        }
        _ => {}
    }
    st.dirty = true;
}

/// Caminho `p` (relativo a `de`) visto da pasta `para`: relativo se estiver dentro dela.
fn caminho_relativo(de: Option<&std::path::Path>, para: Option<&std::path::Path>, p: &str) -> String {
    let full = full_path(de, p);
    match para.and_then(|d| full.strip_prefix(d).ok()) {
        Some(r) => r.to_string_lossy().replace('\\', "/"),
        None => full.to_string_lossy().to_string(),
    }
}

/// Uma linha com o que a extração fez; o que ficou de fora vem por nome.
fn resumo_extracao(nome: &str, r: &RelatorioExtracao) -> String {
    let mut s = format!("{} {nome}: {} {} · {} {} · {} {}", tr("Subconjunto"), r.componentes, tr("componente(s)"), r.restricoes + r.juntas, tr("ligação(ões) levada(s)"), r.religadas.len(), tr("religada(s) ao nó"));
    if !r.perdidas.is_empty() {
        s.push_str(&format!(" · {}: {}", tr("não atravessaram (voltam ao inserir de volta)"), r.perdidas.join("; ")));
    }
    s
}

/// Lê o `.fka` do subconjunto `id` e devolve as peças dele à montagem.
fn inserir_de_volta(st: &mut AsmState, id: Id) -> (String, bool) {
    let Some(NodeKind::SubAssembly { path }) = st.asm.node(id).map(|n| n.kind.clone()) else { return (tr("O componente não é um subconjunto").to_string(), true) };
    let dir = st.dir();
    let full = full_path(dir.as_deref(), &path);
    let lido = std::fs::read_to_string(&full).map_err(|e| format!("{}: {e}", full.display())).and_then(|t| Assembly::from_json(&t));
    let mut sub = match lido {
        Ok(s) => s,
        Err(e) => return (e, true),
    };
    let pasta = full.parent().map(|p| p.to_path_buf());
    sub.trocar_caminhos(|p| caminho_relativo(pasta.as_deref(), dir.as_deref(), p));
    st.push_undo();
    match st.asm.inserir_de_volta(id, &sub) {
        Ok(rel) => {
            st.sel = None;
            st.solve();
            let mut s = format!("{}: {} {}", tr("Subconjunto desfeito"), rel.componentes, tr("componente(s)"));
            if !rel.perdidas.is_empty() {
                s.push_str(&format!(" · {}", rel.perdidas.join("; ")));
            }
            (s, !rel.perdidas.is_empty())
        }
        Err(e) => {
            st.undo.pop();
            (e, true)
        }
    }
}

/// Valor de cada junta do subconjunto nesta montagem (B422). O `.fka` dele não muda.
fn flex_panel(st: &mut AsmState, ui: &mut egui::Ui, comp: Id) {
    use fenkra_montagem::kin::Grau;
    let Some(NodeKind::SubAssembly { path }) = st.asm.node(comp).map(|n| n.kind.clone()) else { return };
    let dir = st.dir();
    let full = fenkra_montagem::load::full_path(dir.as_deref(), &path);
    let juntas = st
        .sub_juntas
        .entry(full.clone())
        .or_insert_with(|| std::fs::read_to_string(&full).ok().and_then(|t| Assembly::from_json(&t).ok()).map_or_else(Vec::new, |s| fenkra_montagem::flexivel::juntas(&s)))
        .clone();
    if juntas.is_empty() {
        return;
    }
    crate::editor::section(ui, "Mecanismo nesta montagem");
    for j in juntas {
        let giro = j.grau == Grau::Giro;
        let atual = st.asm.valor_flex(comp, j.id, j.grau);
        let mut v = atual.unwrap_or(0.);
        ui.horizontal(|ui| {
            ui.label(&j.nome);
            let r = ui.add(crate::ui_ext::dv(&mut v).speed(if giro { 1. } else { 0.5 }).suffix(if giro { "°" } else { " mm" }).max_decimals(2));
            crate::ui_ext::wheel(ui, &r, &mut v);
            let r = r.on_hover_text(tr("Põe esta junta do subconjunto na posição pedida, só nesta montagem. O arquivo do subconjunto não muda."));
            if r.drag_started() || r.gained_focus() {
                st.push_undo();
            }
            if r.changed() {
                st.asm.definir_flex(comp, j.id, j.grau, Some(v));
                st.dirty = true;
                if !fenkra_montagem::flexivel::alcanca(&st.asm, comp, &full) {
                    st.aviso = Some((tr("O mecanismo não chega a esse valor: ele fica na última posição possível.").to_string(), true));
                }
            }
            if atual.is_some() && ui.small_button("↺").on_hover_text(tr("Volta à posição gravada no subconjunto.")).clicked() {
                st.push_undo();
                st.asm.definir_flex(comp, j.id, j.grau, None);
                st.dirty = true;
            }
        });
    }
}

/// Frase sobre uma atualização de links, com `true` se algo ficou para trás. Atualização sem efeito
/// não diz nada: o botão Atualizar é usado o tempo todo.
fn resumo_links(rel: &links::RelatorioLinks) -> Option<(String, bool)> {
    let nomes = |l: &[PathBuf]| l.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).collect::<Vec<_>>().join(", ");
    if !rel.ilegiveis.is_empty() {
        return Some((format!("{}: {}", tr("Subconjunto não lido, as peças dele não foram atualizadas"), nomes(&rel.ilegiveis)), true));
    }
    if !rel.sem_solucao.is_empty() {
        return Some((format!("{}: {}", tr("As restrições do subconjunto não fecharam com a forma nova"), nomes(&rel.sem_solucao)), true));
    }
    (!rel.pecas.is_empty()).then(|| (format!("{} {}", rel.pecas.len(), tr("peça(s) atualizada(s) pelos links")), false))
}

/// Lista de links da peça, com o estado de cada um e as ações. Devolve o aviso a mostrar.
fn links_panel(st: &mut AsmState, ui: &mut egui::Ui, comp: Id) -> Option<(String, bool)> {
    let dir = st.dir();
    let lista = links::links_da_peca(&st.asm, dir.as_deref(), &mut st.cache, comp);
    if lista.is_empty() {
        return None;
    }
    let Some(NodeKind::Part { path: alvo }) = st.asm.node(comp).map(|n| n.kind.clone()) else { return None };
    crate::editor::section(ui, "Links");
    let mut acao: Option<(Id, Option<AcaoLink>)> = None;
    let mut politica: Option<(Id, Politica)> = None;
    for l in &lista {
        use links::EstadoLink as E;
        let cor = match l.estado {
            E::EmContexto => crate::theme::st_ok(),
            E::Quebrado | E::Pendurado => crate::theme::st_err(),
            _ => ui.visuals().weak_text_color(),
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(l.estado.simbolo()).monospace().color(cor)).on_hover_text(tr(l.estado.label()));
            ui.label(RichText::new(format!("{}.{}", l.origem, tr(links::rotulo_publicacao(&l.publicacao)))).small()).on_hover_text(format!("{} · {}", l.nome, tr(l.estado.label())));
        });
        ui.horizontal_wrapped(|ui| {
            let vivo = !matches!(l.estado, E::Quebrado);
            if vivo {
                let travado = matches!(l.estado, E::Travado);
                let (txt, dica, a) = if travado { ("Destravar", "A cópia volta a seguir a origem.", AcaoLink::Destravar) } else { ("Travar", "A cópia para de atualizar, até destravar.", AcaoLink::Travar) };
                if ui.small_button(tr(txt)).on_hover_text(tr(dica)).clicked() {
                    acao = Some((l.ext, Some(a)));
                }
                if !travado && ui.small_button(tr("Atualizar")).on_hover_text(tr("Copia agora a forma e a posição da origem.")).clicked() {
                    acao = Some((l.ext, None));
                }
                if ui.small_button(tr("Quebrar")).on_hover_text(tr("Corta a ligação com a origem, sem volta. A cópia fica na lista.")).clicked() {
                    acao = Some((l.ext, Some(AcaoLink::Quebrar)));
                }
            }
            if ui.small_button(tr("Isolar")).on_hover_text(tr("A cópia vira geometria própria da peça e o link sai da lista.")).clicked() {
                acao = Some((l.ext, Some(AcaoLink::Isolar)));
            }
        });
        if !matches!(l.estado, E::Quebrado) {
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Atualizar:")).small());
                egui::ComboBox::from_id_salt(("link_politica", l.ext.0)).selected_text(tr(l.politica.label())).show_ui(ui, |ui| {
                    for p in Politica::TODAS {
                        if ui.selectable_label(p == l.politica, tr(p.label())).clicked() {
                            politica = Some((l.ext, p));
                        }
                    }
                });
            });
        }
    }
    if let Some((ext, p)) = politica {
        st.push_undo();
        st.asm.definir_politica_link(&alvo, ext, p);
    }
    let (ext, a) = acao?;
    let dir = st.dir();
    let msg = match a {
        Some(a) => {
            let r = links::aplicar(&st.asm, dir.as_deref(), &mut st.cache, comp, ext, a);
            st.dirty = true;
            st.furos_chave.clear();
            match (r, a) {
                (Err(e), _) => (e, true),
                (Ok(()), AcaoLink::Destravar) => {
                    let rel = links::atualizar_um(&st.asm, dir.as_deref(), &mut st.cache, comp, ext);
                    st.apos_links(&rel);
                    (tr("Link destravado").to_string(), false)
                }
                (Ok(()), _) => (tr("Link alterado").to_string(), false),
            }
        }
        None => {
            let rel = links::atualizar_um(&st.asm, dir.as_deref(), &mut st.cache, comp, ext);
            st.apos_links(&rel);
            if rel.pendurados > 0 {
                (tr("Link pendurado: a origem ou a publicação sumiu").to_string(), true)
            } else {
                (tr("Link atualizado").to_string(), false)
            }
        }
    };
    Some(msg)
}

// ============================================================== painel

/// Ícone, tipo, nome e selo do item escolhido (componente, restrição, junta, padrão…).
/// Ação do painel da série, aplicada depois que ele solta o empréstimo da montagem.
enum AcaoSerie {
    Verificar,
    Reescopar,
    SoltarParaCotas,
    Isolar(Id),
}

/// Nomes dos pontos que a âncora da série publica.
fn pontos_da_ancora(st: &mut AsmState, i: usize) -> Vec<String> {
    let f = &st.asm.features[i];
    let AsmFeatKind::Serie(s) = &f.kind else { return vec![] };
    let Some(comp) = s.eixo.ancora() else { return vec![] };
    if let Some((c, v)) = &st.furos_publicos {
        if *c == comp {
            return v.clone();
        }
    }
    let dir = st.dir();
    let v: Vec<String> = match st.asm.node(comp).map(|n| &n.kind) {
        Some(NodeKind::Part { path }) => st.cache.get(&full_path(dir.as_deref(), path), false).map(|p| fenkra_solidos::publications(&p.doc)).unwrap_or_default().into_iter().filter(|(_, g)| matches!(g, fenkra_core::LinkedGeo::Point(_))).map(|(n, _)| n).collect(),
        _ => vec![],
    };
    st.furos_publicos = Some((comp, v.clone()));
    v
}

fn aplicar_acao_serie(st: &mut AsmState, fid: Id, a: AcaoSerie) {
    let dir = st.dir();
    match a {
        AcaoSerie::Verificar => {
            st.furos_verif = Some((fid, furos::verificar(&st.asm, fid, dir.as_deref(), &mut st.cache)));
        }
        AcaoSerie::Reescopar => {
            let Some(i) = st.asm.features.iter().position(|f| f.id == fid) else { return };
            let AsmFeatKind::Serie(s) = st.asm.features[i].kind.clone() else { return };
            match furos::escopo_pelo_eixo(&st.asm, &s, dir.as_deref(), &mut st.cache) {
                Ok(novos) => {
                    let alvos = &mut st.asm.features[i].targets;
                    for c in novos {
                        if !alvos.contains(&c) {
                            alvos.push(c);
                        }
                    }
                }
                Err(e) => st.aviso = Some((e, true)),
            }
        }
        AcaoSerie::SoltarParaCotas => {
            let Some(i) = st.asm.features.iter().position(|f| f.id == fid) else { return };
            let AsmFeatKind::Serie(s) = &st.asm.features[i].kind else { return };
            let Some(pl) = s.eixo.ancora().and_then(|c| st.asm.node(c)).map(|n| n.placement) else { return };
            if let AsmFeatKind::Serie(s) = &mut st.asm.features[i].kind {
                s.eixo.congelar(&pl);
            }
        }
        AcaoSerie::Isolar(comp) => {
            let Some(AsmFeatKind::Serie(s)) = st.asm.features.iter().find(|f| f.id == fid).map(|f| f.kind.clone()) else { return };
            for g in s.gravados.iter().filter(|g| g.comp == comp) {
                if let Err(e) = links::aplicar(&st.asm, dir.as_deref(), &mut st.cache, comp, g.ext, AcaoLink::Isolar) {
                    st.aviso = Some((e, true));
                }
            }
            st.furos_chave.clear();
            st.dirty = true;
        }
    }
}

/// Painel da série na ordem suporte, modo, parâmetros, peças e avançado.
#[allow(clippy::too_many_arguments)]
fn serie_ui(ui: &mut egui::Ui, s: &mut SerieFuros, alvos: &mut Vec<Id>, names: &std::collections::HashMap<Id, String>, vars: &crate::editor::Vars, publicos: &[String], rel: &furos::RelatorioFuros, verif: Option<&Vec<furos::Verificacao>>) -> Option<AcaoSerie> {
    let mut acao = None;
    crate::editor::section(ui, "Suporte");
    let ancora = s.eixo.ancora();
    match &mut s.eixo {
        EixoFuro::Componente { comp, d, .. } => {
            ui.label(format!("{} {}", tr("Eixo preso a"), names.get(comp).cloned().unwrap_or_default())).on_hover_text(tr("O eixo acompanha este componente; as outras peças se ajustam a ele."));
            let (comp, d) = (*comp, *d);
            if !publicos.is_empty() {
                egui::ComboBox::from_id_salt("serie_publicado").selected_text(tr("Usar ponto publicado…")).show_ui(ui, |ui| {
                    for n in publicos {
                        if ui.selectable_label(false, n).clicked() {
                            s.eixo = EixoFuro::Publicado { comp, nome: n.clone(), d, p: [0.; 3] };
                        }
                    }
                });
            }
        }
        EixoFuro::Publicado { comp, nome, .. } => {
            ui.label(format!("{} {nome} · {}", tr("Ponto publicado"), names.get(comp).cloned().unwrap_or_default())).on_hover_text(tr("Se a publicação sumir, a série fica em erro e os furos não se movem."));
        }
        EixoFuro::Cotas { x, y, z, .. } => {
            crate::editor::expr(ui, "X", x, vars, "mm");
            crate::editor::expr(ui, "Y", y, vars, "mm");
            crate::editor::expr(ui, "Z", z, vars, "mm");
        }
        EixoFuro::Sketch { .. } => {
            ui.label(tr("Pontos de um sketch da montagem"));
        }
        EixoFuro::PontoDaMontagem { nome, .. } => {
            ui.label(format!("{} {nome}", tr("Ponto publicado")));
        }
        EixoFuro::Fileira { .. } => {
            ui.label(tr("Furos de uma fileira de prendedores: edite a fileira na árvore."));
        }
    }
    ui.horizontal(|ui| {
        if ui.button(tr("⇅ Inverter sentido")).on_hover_text(tr("O furo passa a seguir para o outro lado do ponto inicial.")).clicked() {
            match &mut s.eixo {
                EixoFuro::Componente { d, .. } | EixoFuro::Publicado { d, .. } | EixoFuro::Cotas { d, .. } | EixoFuro::PontoDaMontagem { d, .. } => *d = d.map(|x| -x),
                EixoFuro::Sketch { inverter, .. } => *inverter = !*inverter,
                // o sentido é o da cabeça, na própria fileira
                EixoFuro::Fileira { .. } => {}
            }
        }
        if ancora.is_some() && ui.button(tr("Soltar para cotas")).on_hover_text(tr("Troca a âncora por cotas da montagem, na posição de agora.")).clicked() {
            acao = Some(AcaoSerie::SoltarParaCotas);
        }
    });

    crate::editor::section(ui, "Modo");
    ui.radio_value(&mut s.gravar, true, tr("Gravar nas peças")).on_hover_text(tr("Cada peça recebe um furo real, com link. Só a montagem edita; Isolar deixa o furo comum."));
    ui.radio_value(&mut s.gravar, false, tr("Só na montagem")).on_hover_text(tr("As peças não mudam: o furo existe só neste conjunto, nas peças participantes."));

    crate::editor::section(ui, "Parâmetros");
    crate::editor::expr(ui, "Diâmetro", &mut s.dia, vars, "mm");
    crate::editor::expr(ui, "Profundidade", &mut s.depth, vars, "mm");
    ui.label(RichText::new(tr("profundidade vazia = passante")).weak().small());

    // B561: a caixa de seleção comum; tirar a peça tira o furo dela
    let nome = |t: &Id| names.get(t).cloned().unwrap_or_default();
    let sairam = crate::campo_unico::so_tirar(ui, "serie_escopo", "Peças do escopo", alvos, &nome);
    s.pecas.retain(|p| !sairam.contains(&p.comp));
    for t in alvos.iter() {
        ui.horizontal(|ui| {
            ui.label(format!("🧩 {}", nome(t)));
            if s.gravar && s.gravados.iter().any(|g| g.comp == *t) && ui.small_button(tr("Isolar")).on_hover_text(tr("Corta o link: o furo vira comum na peça e sai da série.")).clicked() {
                acao = Some(AcaoSerie::Isolar(*t));
            }
        });
        if s.gravar {
            let (mut dia, mut rosca, mut prof) = s.peca(*t).map(|p| (p.dia.clone(), p.rosca.clone(), p.prof.clone())).unwrap_or_default();
            let antes = (dia.clone(), rosca.clone(), prof.clone());
            ui.indent(("serie_peca", t.0), |ui| {
                crate::editor::expr(ui, "Ø nesta peça", &mut dia, vars, "mm");
                ui.horizontal(|ui| {
                    ui.label(tr("Rosca"));
                    ui.add(egui::TextEdit::singleline(&mut rosca).desired_width(80.).hint_text("M6")).on_hover_text(tr("Vazio: sem rosca. Informe o Ø da broca acima."));
                });
                crate::editor::expr(ui, "Cego até", &mut prof, vars, "mm");
            });
            if antes != (dia.clone(), rosca.clone(), prof.clone()) {
                let p = s.peca_mut(*t);
                (p.dia, p.rosca, p.prof) = (dia, rosca, prof);
            }
        }
    }
    if ui.button(tr("⟳ Escopo pelo eixo")).on_hover_text(tr("Acrescenta as peças que o eixo cruza agora.")).clicked() {
        acao = Some(AcaoSerie::Reescopar);
    }

    crate::editor::section(ui, "Avançado");
    let mut tipo = match &s.padrao {
        None => 0,
        Some(PatternKind::Linear { .. }) => 1,
        Some(PatternKind::Circular { .. }) => 2,
        Some(PatternKind::Furos { .. }) => 0,
    };
    let antes = tipo;
    ui.horizontal(|ui| {
        ui.label(tr("Padrão"));
        ui.selectable_value(&mut tipo, 0, tr("Nenhum"));
        ui.selectable_value(&mut tipo, 1, tr("Linear"));
        ui.selectable_value(&mut tipo, 2, tr("Circular"));
    });
    if tipo != antes {
        s.padrao = match tipo {
            1 => Some(PatternKind::Linear { dir: [1., 0., 0.], count: "2".into(), spacing: "20".into(), dir2: None, count2: "2".into(), spacing2: "20".into() }),
            2 => Some(PatternKind::Circular { origin: [0.; 3], axis: [0., 0., 1.], count: "4".into(), angle: "360".into() }),
            _ => None,
        };
    }
    match &mut s.padrao {
        Some(PatternKind::Linear { count, spacing, .. }) => {
            crate::editor::expr(ui, "Quantidade", count, vars, "");
            crate::editor::expr(ui, "Espaçamento", spacing, vars, "mm");
        }
        Some(PatternKind::Circular { count, angle, .. }) => {
            crate::editor::expr(ui, "Quantidade", count, vars, "");
            crate::editor::expr(ui, "Ângulo", angle, vars, "°");
        }
        _ => {}
    }

    crate::editor::section(ui, "Verificação");
    for m in rel.erros.iter().chain(&rel.faltas) {
        ui.label(RichText::new(format!("⚠ {}", crate::i18n::tr_msg(&m))).color(crate::theme::st_err()).small());
    }
    for m in &rel.avisos {
        ui.label(RichText::new(format!("⚠ {}", crate::i18n::tr_msg(&m))).color(crate::theme::st_warn()).small());
    }
    if s.gravar && ui.button(tr("✔ Verificar peças")).on_hover_text(tr("Confere na tabela de furos se toda peça do escopo recebeu o furo.")).clicked() {
        acao = Some(AcaoSerie::Verificar);
    }
    for v in verif.into_iter().flatten() {
        match &v.motivo {
            None => ui.label(RichText::new(format!("✔ {} ({})", v.nome, v.furos)).color(crate::theme::st_ok()).small()),
            Some(m) => ui.label(RichText::new(format!("⚠ {}: {}", v.nome, crate::i18n::tr_msg(&m))).color(crate::theme::st_err()).small()),
        };
    }
    acao
}

fn item_info(st: &AsmState, sel: Option<Id>) -> Option<(String, String, String, (&'static str, Color32))> {
    let s = sel?;
    let ok = ("OK", crate::theme::st_ok());
    let bad = ("ERRO", Color32::from_rgb(255, 110, 95));
    let off = ("SUPRIMIDA", Color32::from_gray(150));
    if let Some(n) = st.asm.node(s) {
        let (icon, kind) = match n.kind {
            NodeKind::Group => ("📁", tr("Grupo")),
            NodeKind::Part { .. } => ("🧩", tr("Peça")),
            NodeKind::SubAssembly { .. } => ("🗂", tr("Subconjunto")),
        };
        let chip = if st.errors.iter().any(|(i, _)| *i == s) { bad } else if n.fixed { ("FIXO", Color32::from_rgb(120, 170, 255)) } else { ok };
        return Some((icon.into(), kind.to_string(), n.name.clone(), chip));
    }
    if let Some(m) = st.asm.mates.iter().find(|m| m.id == s) {
        let perdida = fenkra_montagem::releitura::perdida(&m.a) || fenkra_montagem::releitura::perdida(&m.b);
        let chip = if m.suppressed {
            off
        } else if st.report.failed.contains(&s) {
            bad
        } else if perdida {
            ("PERDIDA", crate::theme::st_warn())
        } else {
            ok
        };
        return Some((m.kind.icon().to_string(), tr(m.kind.label()).to_string(), m.name.clone(), chip));
    }
    if let Some(j) = st.asm.joints.iter().find(|j| j.id == s) {
        let chip = if j.suppressed { off } else if st.report.failed.contains(&s) { bad } else { ok };
        return Some(("⚙".into(), tr(j.kind.label()).to_string(), j.name.clone(), chip));
    }
    if let Some(c) = st.asm.couplings.iter().find(|c| c.id == s) {
        return Some(("⚭".into(), tr("Acoplamento").to_string(), c.name.clone(), ok));
    }
    if let Some(p) = st.asm.patterns.iter().find(|p| p.id == s) {
        return Some(("⁂".into(), tr("Padrão de componentes").to_string(), p.name.clone(), ok));
    }
    if let Some(f) = st.asm.features.iter().find(|f| f.id == s) {
        return Some(("🛠".into(), tr(f.kind.label()).to_string(), f.name.clone(), if f.suppressed { off } else { ok }));
    }
    st.asm.rigid.iter().find(|g| g.id == s).map(|g| ("🔒".to_string(), tr("Fixação conjunta").to_string(), g.name.clone(), ok))
}

pub fn panel(app: &mut App, ui: &mut egui::Ui) {
    if let Some((msg, erro)) = app.asm.as_mut().and_then(|s| s.aviso.take()) {
        app.toast(msg, erro);
    }
    let Some(st) = app.asm.as_mut() else {
        crate::theme::titulo_de_painel(ui, tr("Montagem"), egui::TextStyle::Heading);
        ui.label(RichText::new(tr("Crie uma montagem nova ou abra uma existente pela árvore à esquerda.")).weak());
        return;
    };
    if st.cmd.is_some() {
        return crate::asm_cmd::painel(app, ui);
    }
    // B121: o estudo de movimento é um comando da coluna da esquerda
    if st.sim_open {
        return crate::asm_estudo::painel(app, ui);
    }
    let sel = st.sel;
    let mut editar_repeticao = None;
    if let Some(s) = sel {
        if st.asm.pmi.iter().any(|p| p.id == s) {
            crate::pmi_ui::panel(app, ui, s);
            return;
        }
    }
    let st = app.asm.as_mut().unwrap();
    // edição do item escolhido: guarda o estado de antes (item recém-criado: o de antes de criar)
    if st.edit_snap.as_ref().map(|s| s.0) != sel {
        st.edit_snap = sel.map(|s| {
            let prev = st.undo.last().filter(|u| !u.has_item(s)).cloned();
            (s, prev.unwrap_or_else(|| st.asm.clone()))
        });
    }
    let mut bar: Option<u8> = None;
    if let (Some(s), Some((icon, kind, name, chip))) = (sel, item_info(st, sel)) {
        // barra do comando, como nos outros módulos
        bar = crate::barra_comando::desenhar(ui, true, false, None).map(|a| match a {
            crate::barra_comando::Acao::Cancelar => 1,
            crate::barra_comando::Acao::Excluir => 2,
            _ => 0,
        });
        if !ui.ctx().text_edit_focused() {
            ui.input(|i| {
                if i.key_pressed(egui::Key::Enter) {
                    bar = Some(0);
                } else if i.key_pressed(egui::Key::Escape) {
                    bar = Some(1);
                }
            });
        }
        ui.add_space(4.);
        egui::Frame::NONE.fill(ui.visuals().faint_bg_color).corner_radius(12.).inner_margin(10.).show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(38., 38.), egui::Sense::hover());
                let acc = crate::theme::accent(ui.visuals());
                ui.painter().rect_filled(r, 9., acc.gamma_multiply(0.18));
                ui.painter().rect_stroke(r, 9., egui::Stroke::new(1., acc.gamma_multiply(0.5)), egui::StrokeKind::Inside);
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, &icon, egui::FontId::proportional(22.), acc);
                ui.vertical(|ui| {
                    ui.label(RichText::new(&kind).size(17.).strong());
                    ui.label(RichText::new(&name).weak());
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    let (t, c) = chip;
                    crate::editor::status_chip(ui, tr(t), c);
                });
            });
        });
        let _ = s;
        crate::editor::tabs_begin(ui, ("montagem", kind.clone()));
    } else {
        if st.props {
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(RichText::new(tr("✔ Concluir")).strong()).min_size(egui::vec2(100., 28.))).on_hover_text(tr("Enter")).clicked() {
                    bar = Some(0);
                }
            });
            ui.add_space(4.);
        }
        crate::editor::tabs_begin(ui, "montagem_raiz");
    }
    let before = st.asm.clone();
    let mut resolve = false;
    let mut reinit: Option<Id> = None;
    let mut aviso_links: Option<(String, bool)> = None;
    // tipo trocado no painel que precisa medir de novo (id, tipo anterior) e inversão pedida
    let mut remedir: Option<(Id, MateKind)> = None;
    let mut inverter: Option<(Id, bool)> = None;
    let vars_asm = st.asm.vars();
    let picked_comps = st.comps_of(&app.picks);
    let ultimo_pick = app.picks.last().copied();
    // elemento perdido a reancorar: (restrição, lado A)
    let mut reancorar: Option<(Id, bool)> = None;
    // o mesmo, para a segunda face de um lado da largura
    let mut reancorar_segunda: Option<(Id, bool)> = None;
    match sel.and_then(|s| st.asm.nodes.iter().position(|n| n.id == s)) {
        Some(i) => {
            let n = &mut st.asm.nodes[i];
            let kind_txt = match &n.kind {
                NodeKind::Group => tr("Grupo (organização)").to_string(),
                NodeKind::Part { path } => format!("🧩 {}", path),
                NodeKind::SubAssembly { path } => format!("🗂 {}", path),
            };
            crate::editor::section(ui, "Componente");
            ui.label(RichText::new(kind_txt).weak().small());
            ui.horizontal(|ui| {
                ui.label(tr("Nome"));
                ui.text_edit_singleline(&mut n.name);
            });
            if !matches!(n.kind, NodeKind::Group) {
                ui.horizontal(|ui| {
                    ui.label(tr("Número"));
                    { let __r = ui.add(crate::ui_ext::dv(&mut n.number).range(0..=9999)); crate::ui_ext::wheel(ui, &__r, &mut n.number); __r };
                });
                crate::editor::check(ui, &mut n.fixed, "📌 fixo (referência, sem graus de liberdade)");
                ui.horizontal_wrapped(|ui| {
                    ui.radio_value(&mut n.mode, LoadMode::Editavel, tr("editável"));
                    ui.radio_value(&mut n.mode, LoadMode::Visualizacao, tr("só visualização"));
                });
                ui.checkbox(&mut n.simplificada, tr("Versão simplificada")).on_hover_text(tr("Desenha o componente sempre com a malha mais grossa, de qualquer distância. Volume, massa e medidas continuam os da peça."));
                crate::editor::check(ui, &mut n.fora_da_lista, "Fora da lista de peças").on_hover_text(tr("Não entra na lista de materiais nem nas quantidades; continua no 3D e na massa"));
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr("Fornecimento"));
                    ui.radio_value(&mut n.comprado, None, tr("não marcado"));
                    ui.radio_value(&mut n.comprado, Some(false), tr("fabricado"));
                    ui.radio_value(&mut n.comprado, Some(true), tr("comprado"));
                });
                let mut own = n.color.is_some();
                ui.horizontal(|ui| {
                    if crate::editor::check(ui, &mut own, "cor própria").changed() {
                        n.color = own.then_some([210, 160, 90]);
                    }
                    if let Some(c) = &mut n.color {
                        ui.color_edit_button_srgb(c);
                    }
                });
                crate::editor::section(ui, "Posição");
                ui.horizontal(|ui| {
                    for (k, l) in ["X", "Y", "Z"].iter().enumerate() {
                        ui.label(*l);
                        { let __r = ui.add(crate::ui_ext::dv(&mut n.placement.origin[k]).speed(0.5).max_decimals(3)); crate::ui_ext::wheel(ui, &__r, &mut n.placement.origin[k]); __r };
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Girar 90°:"));
                    for (l, w) in [("X", [1., 0., 0.]), ("Y", [0., 1., 0.]), ("Z", [0., 0., 1.])] {
                        if ui.small_button(format!("⟳ {l}")).clicked() {
                            let o = n.placement.origin;
                            n.placement = n.placement.moved([0.; 3], w.map(|v: f64| v * std::f64::consts::FRAC_PI_2), o);
                        }
                    }
                });
                crate::editor::section(ui, "Movimento");
                crate::editor::check(ui, &mut st.respect, "mover respeitando as restrições");
                crate::editor::check(ui, &mut st.stop_collision, "parar ao encostar (colisão)");
                ui.label(RichText::new(tr("Arraste as setas e quadrados na viewport para mover o componente.")).weak().small());
                if matches!(st.asm.nodes[i].kind, NodeKind::Part { .. }) && ui.button(tr("✏ Editar a peça")).clicked() {
                    let id = st.asm.nodes[i].id;
                    edit_part(app, id);
                    return;
                }
                let id = st.asm.nodes[i].id;
                flex_panel(st, ui, id);
                if let Some(msg) = links_panel(st, ui, id) {
                    aviso_links = Some(msg);
                }
                if let Some(msg) = publicacoes_panel(st, ui, id) {
                    aviso_links = Some(msg);
                }
            }
        }
        None => {
            let mi = sel.and_then(|s| st.asm.mates.iter().position(|m| m.id == s));
            let pi = sel.and_then(|s| st.asm.patterns.iter().position(|p| p.id == s));
            let ji = sel.and_then(|s| st.asm.joints.iter().position(|j| j.id == s));
            let ci = sel.and_then(|s| st.asm.couplings.iter().position(|c| c.id == s));
            let fi = sel.and_then(|s| st.asm.features.iter().position(|f| f.id == s));
            if let Some(i) = fi {
                let names: std::collections::HashMap<Id, String> = st.asm.nodes.iter().map(|n| (n.id, n.name.clone())).collect();
                let vars = st.asm.vars().into_iter().collect();
                let publicos = pontos_da_ancora(st, i);
                let (rel, verif) = (st.furos_rel.clone(), st.furos_verif.clone());
                let mut acao_serie = None;
                let f = &mut st.asm.features[i];
                crate::editor::section(ui, "Recurso entre peças");
                ui.horizontal(|ui| {
                    ui.label(tr("Nome"));
                    ui.text_edit_singleline(&mut f.name);
                });
                match &mut f.kind {
                    AsmFeatKind::Cut { tool, .. } => {
                        ui.label(format!("{} {}", tr("Peça que corta:"), names.get(tool).cloned().unwrap_or_default()));
                        ui.label(RichText::new(tr("A forma dela é subtraída das peças afetadas, na posição atual (move a peça e o recorte acompanha).")).weak().small());
                    }
                    AsmFeatKind::Hole { p, dia, depth, .. } => {
                        crate::editor::expr(ui, "Diâmetro", dia, &Default::default(), "mm");
                        crate::editor::expr(ui, "Profundidade", depth, &Default::default(), "mm");
                        ui.label(RichText::new(format!("{} {} · {}", tr("início"), crate::app::p3(p, 1), tr("profundidade vazia = passante"))).weak().small());
                    }
                    AsmFeatKind::Serie(s) => acao_serie = serie_ui(ui, s, &mut f.targets, &names, &vars, &publicos, &rel, verif.as_ref().filter(|v| v.0 == f.id).map(|v| &v.1)),
                }
                let serie = matches!(f.kind, AsmFeatKind::Serie(_));
                let fid = f.id;
                if !serie {
                    crate::campo_unico::so_tirar(ui, "asm_afetadas", "Peças afetadas", &mut f.targets, &|t: &Id| names.get(t).cloned().unwrap_or_default());
                }
                let add: Vec<Id> = picked_comps.iter().copied().filter(|c| !f.targets.contains(c) && !matches!(f.kind, AsmFeatKind::Cut { tool, .. } if tool == *c)).collect();
                if ui.add_enabled(!add.is_empty(), egui::Button::new(format!("{} ({})", tr("+ peças clicadas na viewport"), add.len()))).clicked() {
                    f.targets.extend(add);
                }
                crate::editor::section(ui, "Estado");
                crate::editor::check(ui, &mut f.suppressed, "suprimido");
                if let Some(a) = acao_serie {
                    aplicar_acao_serie(st, fid, a);
                }
            } else if let Some(i) = ji {
                let others: Vec<(Id, String)> = st.asm.joints.iter().filter(|o| o.id != st.asm.joints[i].id).map(|o| (o.id, o.name.clone())).collect();
                let (na, nb) = (st.asm.name_of(st.asm.joints[i].a.comp), st.asm.name_of(st.asm.joints[i].b.comp));
                let pl: std::collections::HashMap<Id, Placement> = st.asm.nodes.iter().map(|n| (n.id, n.placement)).collect();
                let now = kin::measure(&st.asm.joints[i], &pl);
                let j = &mut st.asm.joints[i];
                crate::editor::section(ui, "Junta");
                ui.horizontal(|ui| {
                    ui.label(tr("Nome"));
                    ui.text_edit_singleline(&mut j.name);
                });
                ui.label(RichText::new(format!("{} · {na} ↔ {nb}", tr(j.kind.label()))).weak());
                if let Some((ang, len)) = now {
                    ui.label(RichText::new(format!("agora: {}° · {} mm", fmt(ang), fmt(len))).small());
                }
                if let JointKind::Screw { pitch } = &mut j.kind {
                    crate::editor::expr(ui, "Passo (mm/volta)", pitch, &Default::default(), "mm");
                }
                if let JointKind::Cam { profile, radius } = &mut j.kind {
                    crate::editor::expr(ui, "Raio do rolete", radius, &Default::default(), "mm");
                    ui.label(RichText::new(format!("{} {}", profile.len(), tr("pontos no perfil do came"))).weak().small());
                }
                let (can_a, can_l) = j.kind.drives();
                crate::editor::section(ui, "Comando");
                if can_a {
                    let mut on = j.drive_angle.is_some();
                    if crate::editor::check(ui, &mut on, "comando de ângulo (graus; aceita lei em t)").changed() {
                        j.drive_angle = on.then(|| "0".to_string());
                    }
                    if let Some(e) = &mut j.drive_angle {
                        ui.text_edit_singleline(e);
                        let mut v: f64 = e.trim().replace(',', ".").parse().unwrap_or(0.);
                        if ui.add(crate::ui_ext::slider(&mut v, -180.0..=180.0).text("°")).changed() {
                            *e = fmt(v);
                        }
                    }
                }
                if can_l {
                    let mut on = j.drive_len.is_some();
                    if crate::editor::check(ui, &mut on, "comando de curso (mm; aceita lei em t)").changed() {
                        j.drive_len = on.then(|| "0".to_string());
                    }
                    if let Some(e) = &mut j.drive_len {
                        ui.text_edit_singleline(e);
                        let mut v: f64 = e.trim().replace(',', ".").parse().unwrap_or(0.);
                        if ui.add(crate::ui_ext::slider(&mut v, -200.0..=200.0).text("mm")).changed() {
                            *e = fmt(v);
                        }
                    }
                }
                crate::editor::section(ui, "Limites");
                let (copia, graus) = (j.clone(), j.kind.graus());
                let pedido = crate::asm_limites::painel(ui, "asm_junta_limites", graus, &mut j.limites, crate::asm_limites::medidor(&copia, &pl), |g| kin::aceita_levar(&copia, g));
                crate::editor::check(ui, &mut j.suppressed, "suprimida");
                let jid = j.id;
                if let Some((g, v)) = pedido.levar {
                    st.report = kin::levar_a(&mut st.asm, jid, g, v);
                    st.dirty = true;
                }
                if !others.is_empty() {
                    crate::editor::section(ui, "Acoplar a outra junta");
                    for (oid, on) in &others {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(on).small());
                            for (k, l) in [(CouplingKind::Gear, "engrenagem"), (CouplingKind::RackPinion, "pinhão-cremalheira"), (CouplingKind::Cable, "cabo")] {
                                if ui.small_button(tr(l)).clicked() {
                                    ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique("asm_acoplar"), (jid, *oid, k as u8)));
                                }
                            }
                        });
                    }
                }
            } else if let Some(i) = ci {
                let c = &mut st.asm.couplings[i];
                crate::editor::section(ui, "Acoplamento");
                ui.horizontal(|ui| {
                    ui.label(tr("Nome"));
                    ui.text_edit_singleline(&mut c.name);
                });
                let hint = match c.kind {
                    CouplingKind::Gear => "razão = ângulo da 2ª ÷ ângulo da 1ª (externas: −z1/z2)",
                    CouplingKind::RackPinion => "razão = mm de curso por volta do pinhão (π × diâmetro primitivo)",
                    CouplingKind::Cable => "razão = curso da 2ª ÷ curso da 1ª",
                };
                crate::editor::expr(ui, "Razão", &mut c.ratio, &Default::default(), "");
                ui.label(RichText::new(tr(hint)).weak().small());
            } else if let Some(i) = pi {
                let src = st.asm.name_of(st.asm.patterns[i].source);
                let p = &mut st.asm.patterns[i];
                crate::editor::section(ui, "Padrão");
                ui.horizontal(|ui| {
                    ui.label(tr("Nome"));
                    ui.text_edit_singleline(&mut p.name);
                });
                ui.label(RichText::new(format!("{} {src}", tr("Original:"))).weak());
                if ui.button(tr("Editar repetição")).on_hover_text(tr("Abre o comando com fantasmas e marcas na vista.")).clicked() {
                    editar_repeticao = Some(p.id);
                }
                ui.label(RichText::new(tr("A quantidade inclui o original; as cópias se refazem quando ela muda.")).weak().small());
            } else {
            match mi {
                Some(i) => {
                    let failed = st.report.failed.contains(&st.asm.mates[i].id);
                    let (na, nb) = (st.asm.name_of(st.asm.mates[i].a.comp), st.asm.name_of(st.asm.mates[i].b.comp));
                    let m = &mut st.asm.mates[i];
                    crate::editor::section(ui, "Restrição");
                    ui.horizontal(|ui| {
                        ui.label(tr("Nome"));
                        ui.text_edit_singleline(&mut m.name);
                    });
                    ui.label(RichText::new(format!("{na}  ↔  {nb}")).weak());
                    if failed {
                        ui.label(RichText::new(tr("✖ não satisfeita: conflita com outras restrições ou é impossível")).color(crate::theme::st_err()));
                    }
                    let mut lados = vec![(true, false, m.a, na.clone()), (false, false, m.b, nb.clone())];
                    if let MateKind::Width { a2, b2 } = &m.kind {
                        lados.push((true, true, a2.em(m.a.comp), na.clone()));
                        lados.extend(b2.map(|s| (false, true, s.em(m.b.comp), nb.clone())));
                    }
                    for (lado_a, segunda, r, nome) in lados {
                        if !fenkra_montagem::releitura::perdida(&r) {
                            continue;
                        }
                        ui.label(RichText::new(format!("⚠ {}: {nome}", tr("Referência perdida"))).color(crate::theme::st_warn())).on_hover_text(tr(DICA_PERDIDA));
                        let pode = ultimo_pick.is_some();
                        let b = ui.add_enabled(pode, egui::Button::new(format!("⊙ {} {nome}", tr("Reancorar na seleção atual:"))));
                        let b = b.on_hover_text(tr("Clique no 3D a face ou aresta certa da mesma peça e use este botão: a restrição passa a usar ela."));
                        if b.clicked() {
                            *(if segunda { &mut reancorar_segunda } else { &mut reancorar }) = Some((m.id, lado_a));
                        }
                    }
                    // converter o tipo sem apagar o vínculo
                    let cur = m.kind.label();
                    egui::ComboBox::from_id_salt("tipo_rest").selected_text(tr(cur)).show_ui(ui, |ui| {
                        for k in [
                            MateKind::Coincident { flip: false },
                            MateKind::Contact,
                            MateKind::Distance("0".into()),
                            MateKind::Angle("90".into()),
                            MateKind::Parallel,
                            MateKind::Perpendicular,
                            MateKind::Gear { ratio: "-1".into(), belt: false, refs: [[0.; 3]; 4] },
                            MateKind::Gear { ratio: "1".into(), belt: true, refs: [[0.; 3]; 4] },
                            MateKind::RackPinion { mm_per_rev: "31.4159".into(), refs: [[0.; 3]; 4] },
                        ] {
                            if ui.selectable_label(k.label() == cur, tr(k.label())).clicked() && k.label() != cur {
                                if k.is_motion() {
                                    reinit = Some(m.id);
                                }
                                remedir = Some((m.id, m.kind.clone()));
                                m.kind = k;
                            }
                        }
                    });
                    match &mut m.kind {
                        MateKind::Distance(e) => {
                            crate::editor::expr(ui, "Valor", e, &vars_asm, "mm");
                            ui.label(RichText::new(tr("Aceita fórmulas com os parâmetros da montagem; distância negativa troca o lado.")).weak().small());
                        }
                        MateKind::Angle(e) => {
                            crate::editor::expr(ui, "Valor", e, &vars_asm, "°");
                            ui.label(RichText::new(tr("Aceita fórmulas com os parâmetros da montagem.")).weak().small());
                        }
                        MateKind::Gear { ratio, belt, .. } => {
                            crate::editor::expr(ui, "Razão", ratio, &Default::default(), "");
                            let hint = if *belt { "giro da 2ª ÷ giro da 1ª = d1/d2 (mesmo sentido)" } else { "giro da 2ª ÷ giro da 1ª = −z1/z2 (engrenagens externas)" };
                            ui.label(RichText::new(tr(hint)).weak().small());
                        }
                        MateKind::RackPinion { mm_per_rev, .. } => {
                            crate::editor::expr(ui, "mm por volta", mm_per_rev, &Default::default(), "mm");
                            ui.label(RichText::new(tr("π × diâmetro primitivo do pinhão")).weak().small());
                        }
                        MateKind::Tangent { raios } => {
                            let r: Vec<String> = raios.iter().filter(|r| **r > 0.).map(|r| format!("{} mm", fmt(*r))).collect();
                            ui.label(RichText::new(format!("{} {}", tr("Raio lido da peça:"), r.join(" · "))).weak().small()).on_hover_text(tr("Muda sozinho quando o cilindro muda na peça."));
                        }
                        MateKind::Width { .. } => {
                            ui.label(RichText::new(tr("Fica no centro das duas faces, mesmo quando a largura muda.")).weak().small());
                        }
                        _ => {}
                    }
                    if m.aceita_alinhamento() || m.aceita_lado() {
                        ui.horizontal(|ui| {
                            if m.aceita_alinhamento() && ui.button(tr("Inverter alinhamento")).on_hover_text(tr(DICA_ALINHAMENTO)).clicked() {
                                inverter = Some((m.id, true));
                            }
                            if m.aceita_lado() && ui.button(tr("Inverter lado")).on_hover_text(tr(DICA_LADO)).clicked() {
                                inverter = Some((m.id, false));
                            }
                        });
                    }
                    if m.kind.is_motion() && ui.button(tr("⟲ Posição atual = giro zero")).clicked() {
                        reinit = Some(m.id);
                    }
                    crate::editor::section(ui, "Estado");
                    crate::editor::check(ui, &mut m.suppressed, "suprimida");
                }
                None => {
                    crate::editor::section(ui, "Montagem");
                    ui.horizontal(|ui| {
                        ui.label(tr("Nome"));
                        ui.text_edit_singleline(&mut st.asm.name);
                    });
                    let parts = st.asm.nodes.iter().filter(|n| !matches!(n.kind, NodeKind::Group)).count();
                    ui.label(format!("{parts} {} · {} {} · {} {}", tr("componente(s)"), st.asm.mates.len(), tr("restrição(ões)"), st.report.dof, tr("GDL livres")));
                    crate::editor::check(ui, &mut st.asm.relational, "projeto relacional (peças novas fixas na origem; forma por links entre peças)");
                    crate::editor::check(ui, &mut st.view_only, "modo visualização (sem mover nem restringir)");
                    crate::editor::section(ui, "Parâmetros da montagem");
                    let mut del = None;
                    let mut soltar = None;
                    let ligados = st.asm.params_ligados.clone();
                    for (k, p) in st.asm.params.iter_mut().enumerate() {
                        let ligado = ligados.iter().find(|l| l.nome == p.name);
                        ui.horizontal(|ui| {
                            // o vínculo é pelo nome, e o valor vem da peça
                            ui.add_enabled(ligado.is_none(), egui::TextEdit::singleline(&mut p.name).desired_width(80.));
                            ui.label("=");
                            ui.add_enabled(ligado.is_none(), egui::TextEdit::singleline(&mut p.expr).desired_width(100.));
                            if ui.small_button("✖").clicked() {
                                del = Some(k);
                            }
                        });
                        if let Some(l) = ligado {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(format!("← {} · {}", l.arquivo, l.publicacao)).small()).on_hover_text(tr("O valor vem desta peça. Muda ao abrir a montagem e no botão Atualizar."));
                                if ui.small_button(tr("Soltar")).on_hover_text(tr("O parâmetro guarda o valor de agora e deixa de seguir a peça.")).clicked() {
                                    soltar = Some(l.nome.clone());
                                }
                            });
                        }
                    }
                    if let Some(k) = del {
                        let nome = st.asm.params.remove(k).name;
                        st.asm.soltar_parametro(&nome);
                    }
                    if let Some(nome) = soltar {
                        st.asm.soltar_parametro(&nome);
                    }
                    ui.horizontal(|ui| {
                        if ui.button(tr("+ parâmetro")).clicked() {
                            let n = st.asm.params.len() + 1;
                            st.asm.params.push(AsmParam { name: format!("P{n}"), expr: "10".into() });
                        }
                        ui.menu_button(tr("+ parâmetro de peça"), |ui| {
                            let dir = st.dir();
                            let lista = fenkra_montagem::parametros::disponiveis(&st.asm, dir.as_deref(), &mut st.cache);
                            if lista.is_empty() {
                                ui.label(tr("Nenhuma peça da montagem publica um valor."));
                            }
                            for (arquivo, publicacao, valor) in lista {
                                if ui.button(format!("{arquivo} · {publicacao} = {valor}")).clicked() {
                                    st.push_undo();
                                    st.asm.importar_parametro(&arquivo, &publicacao, valor);
                                    ui.close();
                                }
                            }
                        })
                        .response
                        .on_hover_text(tr("Cria um parâmetro que copia o valor publicado por uma peça, como o mestre. Use o nome dele nas cotas das restrições."));
                    });
                }
            }
        }
    }
    }
    let pedido = reancorar.map(|(id, l)| (id, l, false)).or(reancorar_segunda.map(|(id, l)| (id, l, true)));
    if let (Some((id, lado_a, segunda)), Some(p)) = (pedido, ultimo_pick) {
        // o passo de desfazer sai da comparação com `before`, no fim do painel
        let feito = if segunda { crate::asm_reancorar::aplicar_segunda(st, id, lado_a, p) } else { crate::asm_reancorar::aplicar(st, id, lado_a, p) };
        match feito {
            Ok(()) => {
                aviso_links = Some((tr("Restrição reancorada").to_string(), false));
            }
            Err(e) => aviso_links = Some((format!("{}: {}", tr("Não deu para reancorar"), crate::i18n::tr_msg(&e).to_string()), true)),
        }
    }
    if let Some(id) = reinit {
        st.asm.init_motion(id);
    }
    if let Some((id, antes)) = remedir {
        // tipo que o par não aceita: volta ao anterior em vez de nascer sem efeito
        let valido = st.asm.mates.iter().find(|m| m.id == id).is_some_and(|m| fenkra_montagem::par_valido(&m.kind, &m.a.geom, &m.b.geom));
        if !valido || !st.asm.iniciar_medida(id) {
            if let Some(m) = st.asm.mates.iter_mut().find(|m| m.id == id) {
                m.kind = antes;
            }
        }
    }
    if let Some((id, alinhamento)) = inverter {
        if alinhamento {
            st.asm.inverter_alinhamento(id);
        } else {
            st.asm.inverter_lado(id);
        }
        st.solve();
    }
    let acao_refs = if sel.is_none() && st.props { referencias_panel(st, ui) } else { None };
    crate::editor::tabs_end(ui);
    match acao_refs {
        Some(AcaoRefs::Geometria) => return editar_geometria(app),
        Some(AcaoRefs::Peca(tipo)) => {
            let pasta = st.dir().map(|d| d.to_string_lossy().to_string()).unwrap_or_default();
            st.nova_peca = Some(NovaPecaUi { nome: String::new(), pasta, msg: None, tipo });
        }
        None => {}
    }
    if aviso_links.is_some() {
        st.aviso = aviso_links;
        ui.ctx().request_repaint();
    }
    // barra: concluir (fica), cancelar (volta ao de antes), excluir
    match (bar, sel) {
        (Some(0), _) => {
            st.sel = None;
            st.props = false;
            st.edit_snap = None;
        }
        (Some(1), _) => {
            if let Some((_, snap)) = st.edit_snap.take() {
                if st.asm != snap {
                    st.undo.push(st.asm.clone());
                    st.asm = snap;
                    st.solve();
                    st.dirty = true;
                }
            }
            st.sel = None;
            st.props = false;
            return;
        }
        (Some(2), Some(id)) => {
            st.edit_snap = None;
            node_action(app, id, 0);
            return;
        }
        _ => {}
    }
    if let Some((ja, jb, k)) = ui.ctx().data(|m| m.get_temp::<(Id, Id, u8)>(egui::Id::unique("asm_acoplar"))) {
        ui.ctx().data_mut(|m| m.remove::<(Id, Id, u8)>(egui::Id::unique("asm_acoplar")));
        let kind = match k {
            0 => CouplingKind::Gear,
            1 => CouplingKind::RackPinion,
            _ => CouplingKind::Cable,
        };
        let ratio = match kind {
            CouplingKind::Gear => "-1",
            CouplingKind::RackPinion => "31.4159",
            CouplingKind::Cable => "1",
        };
        let id = st.asm.add_coupling(kind, ja, jb, ratio);
        st.sel = Some(id);
    }
    if let Some(id) = editar_repeticao {
        crate::asm_repeticao::editar(st, id);
        return;
    }
    if st.asm != before {
        if st.asm.patterns != before.patterns {
            st.asm.update_patterns();
        }
        let positions_only = st.asm.mates == before.mates && st.asm.joints == before.joints && st.asm.couplings == before.couplings && st.asm.rigid == before.rigid && st.asm.features == before.features;
        st.undo.push(before);
        st.modified = true;
        if !positions_only || st.asm.params != st.undo.last().unwrap().params {
            resolve = true;
        }
        st.dirty = true;
    }
    if resolve {
        st.solve();
    }
}

// ============================================================== manipulador

impl AsmState {
    /// Há algo em edição (o painel de edição toma o lugar da árvore, como nos outros módulos)?
    /// Escolher um componente só o seleciona; restrições, juntas e recursos abrem a edição.
    pub fn editing(&self) -> bool {
        self.cmd.is_some() || self.sim_open || self.props || self.sel.is_some_and(|s| !self.asm.nodes.iter().any(|n| n.id == s) && !(crate::pmi_minibar::open() && self.asm.pmi.iter().any(|p| p.id == s)))
    }

    /// Componentes das seleções da viewport (sem repetir, na ordem do clique).
    /// A restrição está no conflito da prévia aberta? Fica em vermelho na árvore antes de aceitar.
    pub(crate) fn em_conflito(&self, id: Id) -> bool {
        self.cmd.as_ref().and_then(|c| c.previa()).is_some_and(|p| p.falhou() && p.conflito.envolvidas.contains(&id))
    }

    pub(crate) fn comps_of(&self, picks: &[Pick]) -> Vec<Id> {
        let mut out = vec![];
        for p in picks {
            if let Pick::Face { body, .. } | Pick::Edge { body, .. } | Pick::Vertex { body, .. } = p {
                if let Some(c) = self.comp_of_body(*body) {
                    if !out.contains(&c) {
                        out.push(c);
                    }
                }
            }
        }
        out
    }
}

/// A peça `src` depende (por links, direta ou indiretamente) do arquivo `target`?
/// Copia por link a face plana `pick` da peça `src` para a peça `target` (no contexto da
/// montagem): a face vira publicação na origem (automática) e a cópia entra na outra peça já no
/// sistema dela. Recusa referência circular.
fn link_in_context(st: &mut AsmState, src: Id, target: Id, pick: Pick) -> Result<String, String> {
    let r = st.mate_ref(pick)?;
    let Geom::Plane { p, n } = r.geom else { return Err(tr("escolha uma face plana (o link copia o plano)").to_string()) };
    // o comando Copiar geometria é o pedido explícito de publicar a face clicada
    let o = publicar_plano(st, src, target, p, n, true)?;
    let dir = st.dir();
    let Some(NodeKind::Part { path: pt }) = st.asm.node(target).map(|n| n.kind.clone()) else { return Err(tr("o link liga duas peças").to_string()) };
    let ft = full_path(dir.as_deref(), &pt);
    let txt = std::fs::read_to_string(&ft).map_err(|e| format!("{}: {e}", ft.display()))?;
    let mut dt = Document::from_json(&txt).map_err(|e| e.to_string())?;
    let tid = dt.add_link_xf(&o.origem, &o.arquivo, &o.publicacao, o.geo, o.xf);
    std::fs::write(&ft, dt.to_json()).map_err(|e| e.to_string())?;
    st.cache.forget(&ft);
    st.dirty = true;
    Ok(format!("{} ← {}.{} ({})", dt.name_of(tid), o.origem, o.publicacao, tr("publicação criada automaticamente na origem")))
}

/// Plano publicado na peça de origem, pronto para virar link em outra peça.
struct PlanoPublicado {
    origem: String,
    arquivo: String,
    publicacao: String,
    geo: fenkra_core::LinkedGeo,
    xf: fenkra_core::LinkXf,
}

/// Publica o plano (`p`, `n`, no sistema da origem) e calcula a passagem para o sistema do alvo.
fn publicar_plano(st: &mut AsmState, src: Id, target: Id, p: [f64; 3], n: [f64; 3], publicar: bool) -> Result<PlanoPublicado, String> {
    let dir = st.dir();
    let (Some(ns), Some(nt)) = (st.asm.node(src).cloned(), st.asm.node(target).cloned()) else { return Err("componente não encontrado".into()) };
    let (NodeKind::Part { path: ps }, NodeKind::Part { path: pt }) = (&ns.kind, &nt.kind) else { return Err(tr("o link liga duas peças").to_string()) };
    let (fs, ft) = (full_path(dir.as_deref(), ps), full_path(dir.as_deref(), pt));
    if fs == ft {
        return Err(tr("as duas são instâncias do mesmo arquivo").to_string());
    }
    if links::depende_de(&fs, &ft, dir.as_deref()) {
        return Err(tr("referência circular: a peça de origem já usa geometria desta").to_string());
    }
    let mut ds = st.cache.get(&fs, false)?.doc.clone();
    let x = any_perp(n);
    // publicação automática na origem (reaproveita o mesmo plano, se já publicado)
    let existing = ds
        .references
        .iter()
        .find(|e| e.published && matches!(&e.kind, fenkra_core::RefKind::FacePlane { origin, normal, .. } if norm(sub(*origin, p)) < 1e-6 && norm(sub(*normal, n)) < 1e-6))
        .map(|e| e.name.clone());
    let pub_name = match existing {
        Some(nm) => nm,
        None if !publicar => return Err(tr("Esta face não está publicada: use Publicar e copiar, ou publique na peça de origem").to_string()),
        None => {
            let id = ds.add_face_plane(p, x, n, None);
            let nm = (1..).map(|i| format!("Publicação{i}")).find(|c| !ds.name_taken(c)).unwrap();
            if let Some(e) = ds.references.iter_mut().find(|e| e.id == id) {
                e.name = nm.clone();
                e.published = true;
            }
            std::fs::write(&fs, ds.to_json()).map_err(|e| e.to_string())?;
            st.cache.forget(&fs);
            nm
        }
    };
    let geo = fenkra_core::LinkedGeo::Plane { origin: p, x, normal: n };
    // sistema da origem → mundo → sistema da peça que recebe
    let rel = nt.placement.inverse().then(&ns.placement);
    let xf: fenkra_core::LinkXf = [rel.origin, rel.rot[0], rel.rot[1], rel.rot[2]];
    Ok(PlanoPublicado { origem: ns.name.clone(), arquivo: fs.to_string_lossy().to_string(), publicacao: pub_name, geo, xf })
}

/// Face do contexto escolhida vira referência na peça ativa: o link entra no documento aberto, e
/// a publicação na peça de origem.
fn referencia_do_contexto(app: &mut App, publicar: bool) -> Result<String, String> {
    let st = app.asm.as_mut().ok_or("sem montagem")?;
    let (ativo, _) = st.editing_part.clone().ok_or("nenhuma peça ativa")?;
    let Some(Pick::Face { body, point, .. }) = st.contexto_pick else { return Err(tr("escolha uma face plana (o link copia o plano)").to_string()) };
    let comp = st.vista_contexto.as_ref().and_then(|v| v.bodies.get(body)).map(|b| b.collector).ok_or("elemento perdido")?;
    let no = st.asm.node(comp).cloned().ok_or_else(|| tr("Só as peças deste conjunto viram referência").to_string())?;
    let NodeKind::Part { path } = &no.kind else { return Err(tr("Só as peças deste conjunto viram referência").to_string()) };
    let pl = st.asm.node(ativo).ok_or("componente não encontrado")?.placement;
    let local = no.placement.to_local(pl.point(point.map(|v| v as f64)));
    let full = full_path(st.dir().as_deref(), path);
    let lp = st.cache.get(&full, true)?;
    let sh = lp.shape.as_ref().ok_or("peça em modo visualização: passe para editável para restringir")?;
    let Geom::Plane { p, n } = geom_at(sh, local)? else { return Err(tr("escolha uma face plana (o link copia o plano)").to_string()) };
    let livre = st.asm.contexto_livre;
    let o = publicar_plano(st, comp, ativo, p, n, publicar || livre)?;
    st.contexto_pick = None;
    let antes = app.open.doc.clone();
    let tid = app.open.doc.add_link_xf(&o.origem, &o.arquivo, &o.publicacao, o.geo, o.xf);
    app.push_undo_pub(antes);
    Ok(format!("{} ← {}.{}", app.open.doc.name_of(tid), o.origem, o.publicacao))
}

/// Menu do botão direito na viewport da montagem: restrições possíveis entre os dois elementos
/// escolhidos e as ações do componente sob o mouse.
pub fn viewport_menu(app: &App, ui: &mut egui::Ui, target: Option<Pick>) -> Option<AsmCtx> {
    let st = app.asm.as_ref()?;
    let mut out = None;
    if let Some((_, opts)) = st.quick.as_ref().filter(|q| app.picks.len() == 2 && q.0 == app.picks && !q.1.is_empty()) {
        ui.label(RichText::new(tr("Restrição entre os dois elementos")).strong());
        for o in opts {
            if ui.button(format!("{} {}", o.icon(), tr(o.label()))).clicked() {
                out = Some(AsmCtx::Mate(*o));
                ui.close();
            }
        }
        ui.separator();
    }
    // durante a viewport a vista da montagem está em `app.result`
    let comp = target.and_then(|p| match p {
        Pick::Face { body, .. } | Pick::Edge { body, .. } | Pick::Vertex { body, .. } => app.result.as_ref().and_then(|r| r.bodies.get(body)).map(|b| b.collector),
        _ => None,
    });
    if let Some(c) = comp {
        let Some(n) = st.asm.node(c) else { return out };
        ui.label(RichText::new(&n.name).strong());
        if matches!(n.kind, NodeKind::Part { .. }) && ui.button(tr("✏ Editar a peça (objeto de trabalho)")).clicked() {
            out = Some(AsmCtx::Edit(c));
            ui.close();
        }
        if ui.button(tr("Selecionar outro…")).clicked() {
            out = Some(AsmCtx::Outro);
            ui.close();
        }
        if ui.button(tr("☑ Selecionar na árvore")).clicked() {
            out = Some(AsmCtx::Select(c));
            ui.close();
        }
        if ui.button(if n.fixed { tr("📌 Liberar") } else { tr("📌 Fixar") }).clicked() {
            out = Some(AsmCtx::Fix(c));
            ui.close();
        }
        if let Some(k) = crate::asm_graus::menu(ui, &st.asm, c) {
            out = Some(AsmCtx::Grau(c, k));
            ui.close();
        }
        if ui.button(tr("Ocultar   H")).clicked() {
            out = Some(AsmCtx::Hide(c));
            ui.close();
        }
        if ui.button(if st.isolar.ativo(&st.asm) { tr("Sair do isolamento") } else { tr("🔍 Isolar") }).clicked() {
            out = Some(AsmCtx::Isolate(c));
            ui.close();
        }
        ui.separator();
        if ui.button(tr("🗑 Apagar   Del")).clicked() {
            out = Some(AsmCtx::Delete(c));
            ui.close();
        }
    }
    if app.picks.len() >= 2 && ui.button(tr("🗂 Subconjunto dos selecionados")).clicked() {
        out = Some(AsmCtx::SubFromSel);
        ui.close();
    }
    if comp.is_none() && app.picks.len() < 2 {
        ui.label(RichText::new(tr("Clique numa peça (ou escolha dois elementos para restringir)")).weak());
        if ui.button(tr("Selecionar por tamanho…")).clicked() {
            out = Some(AsmCtx::PorTamanho);
            ui.close();
        }
        if st.sel.is_some() && ui.button(tr("Inverter a seleção")).clicked() {
            out = Some(AsmCtx::Inverter);
            ui.close();
        }
    }
    out
}

fn apply_ctx(app: &mut App, act: AsmCtx) {
    match act {
        AsmCtx::Mate(m) => {
            if app.picks.len() >= 2 {
                crate::asm_cmd::abrir(app, crate::asm_cmd::tipo_da_restricao(m));
            }
        }
        AsmCtx::Fix(id) => node_action(app, id, 5),
        AsmCtx::Hide(id) => node_action(app, id, 1),
        AsmCtx::Grau(id, k) => node_action(app, id, k),
        AsmCtx::Outro => app.outro.pedir(),
        AsmCtx::Inverter => app.inverter_selecao(),
        AsmCtx::PorTamanho => app.abrir_sel_tamanho(),
        AsmCtx::Isolate(id) => node_action(app, id, 10),
        AsmCtx::Edit(id) => edit_part(app, id),
        AsmCtx::Delete(id) => node_action(app, id, 0),
        AsmCtx::Select(id) => {
            if let Some(st) = app.asm.as_mut() {
                st.sel = Some(id);
            }
        }
        AsmCtx::SubFromSel => {
            command(app, Cmd::AsmSubFromSel);
        }
    }
}

/// Peça aberta no contexto da montagem: as outras peças aparecem em linhas claras (o conjunto
/// "pai" em volta do objeto de trabalho), no sistema da peça.
pub fn context_overlay(app: &mut App, ui: &mut egui::Ui, rect: egui::Rect, cam: &crate::render::Camera) {
    let Some(st) = app.asm.as_ref() else { return };
    let nivel = nivel_ativo(st);
    if nivel == 0 {
        return;
    }
    let mut trilha: Vec<String> = st.pais.iter().map(|p| p.asm.name.clone()).collect();
    trilha.push(st.asm.name.clone());
    if let Some((id, _)) = &st.editing_part {
        trilha.push(st.asm.name_of(*id));
    }
    let mut volta = None;
    let barra = egui::Area::new(egui::Id::unique("asm_contexto_barra")).order(egui::Order::Foreground).pivot(egui::Align2::CENTER_TOP).fixed_pos(rect.center_top() + egui::vec2(0., 34.)).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(trilha.join(" › ")).strong()).on_hover_text(tr("Componente ativo: o resto do conjunto fica esmaecido e serve de referência."));
                if ui.button(format!("↩ {}", tr("Voltar"))).on_hover_text(tr("Fecha o ativo; com algo por salvar, pergunta antes")).clicked() {
                    volta = Some(Volta::Pai);
                }
                if nivel > 1 {
                    if ui.button(tr("Voltar ao pai")).on_hover_text(tr("Sobe um nível na estrutura do produto")).clicked() {
                        volta = Some(Volta::Pai);
                    }
                    if ui.button(tr("Voltar ao topo")).on_hover_text(tr("Sobe até a montagem de cima, nível a nível")).clicked() {
                        volta = Some(Volta::Topo);
                    }
                }
            });
        });
    });
    if let Some(v) = volta {
        // aqui é dentro da viewport: na montagem o documento aberto está trocado pela vista, e sair
        // agora faria a troca de volta cair no documento errado
        if let Some(st) = app.asm.as_mut() {
            st.volta_adiada = Some(v);
        }
        ui.ctx().request_repaint();
        return;
    }
    // clique no que está em volta: escolhe a referência. A peça ativa tem a vez, pois está na frente
    let hover_ativo = app.hover_pick.is_some();
    let filtro = crate::picking::Filter { faces: true, edges: false, vertices: false, planes: false, hidden_env: false, exclude_sketch: None, fantasma: None, planos_origem: true, planos_ref: true };
    let Some(st) = app.asm.as_mut() else { return };
    if st.editing_part.is_none() {
        return;
    }
    let pos = ui.input(|i| i.pointer.latest_pos());
    if let Some(pos) = pos.filter(|p| rect.contains(*p) && !barra.response.rect.contains(*p) && ui.input(|i| i.pointer.primary_clicked()) && !hover_ativo) {
        if let Some(v) = &st.vista_contexto {
            st.contexto_pick = crate::picking::pick(v, &st.view_doc, cam, rect, pos, &filtro);
        }
    }
    let (Some(p), Some(v)) = (st.contexto_pick, st.vista_contexto.as_ref()) else { return };
    crate::picking::draw(&ui.painter_at(rect), v, cam, rect, &p, true);
    let nome = match p {
        Pick::Face { body, .. } | Pick::Edge { body, .. } | Pick::Vertex { body, .. } => v.bodies.get(body).map(|b| st.asm.name_of(b.collector)),
        _ => None,
    }
    .unwrap_or_default();
    let mut usar = None;
    let mut limpar = false;
    egui::Area::new(egui::Id::unique("asm_contexto_ref")).order(egui::Order::Foreground).fixed_pos(rect.left_bottom() + egui::vec2(12., -56.)).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(nome);
                if ui.button(tr("Copiar como referência")).on_hover_text(tr("Cria nesta peça um link com o que a peça de origem já publica")).clicked() {
                    usar = Some(false);
                }
                if ui.button(tr("Publicar e copiar")).on_hover_text(tr("Publica a face na peça de origem e cria o link")).clicked() {
                    usar = Some(true);
                }
                if ui.small_button("✖").clicked() {
                    limpar = true;
                }
            });
        });
    });
    if limpar {
        st.contexto_pick = None;
    }
    if let Some(publicar) = usar {
        match referencia_do_contexto(app, publicar) {
            Ok(m) => app.toast(m, false),
            Err(e) => app.toast(e, true),
        }
    }
}

/// Tabela da substituição: o que casou, como casou e o que fica de fora. Nada muda antes de
/// Aplicar, e aplicar é um passo só no desfazer.
fn substituir_window(app: &mut App, ctx: &egui::Context) {
    use substituicao::{Casamento, Escopo};
    let Some(st) = app.asm.as_mut() else { return };
    let Some(mut s) = st.substituir.take() else { return };
    let (mut aplicar, mut fechar) = (false, false);
    let escopo_antes = s.escopo;
    egui::Window::new(tr("Substituir componente")).collapsible(false).anchor(egui::Align2::CENTER_CENTER, [0., 0.]).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.radio_value(&mut s.escopo, Escopo::Esta, tr("Esta instância"));
            ui.radio_value(&mut s.escopo, Escopo::Todas, tr("Todas as instâncias"));
        });
        ui.label(RichText::new(format!("{} {}", s.plano.comps.len(), tr("componente(s)"))).weak().small());
        egui::Grid::new("substituir_tabela").striped(true).show(ui, |ui| {
            ui.strong(tr("Restrição"));
            ui.strong(tr("Como casou"));
            ui.strong(tr("Usar"));
            ui.end_row();
            for l in &mut s.plano.linhas {
                ui.label(&l.mate_nome);
                match &l.casamento {
                    Casamento::Nome(n) => ui.label(format!("{} {n}", tr("nome publicado"))),
                    Casamento::Assinatura => ui.label(tr("mesma geometria")),
                    Casamento::Proximidade(d) => ui.label(RichText::new(format!("{} {} mm", tr("mais perto, a"), fmt(*d))).color(crate::theme::st_warn())),
                    Casamento::NaoCasou => ui.label(RichText::new(tr("não casou")).color(crate::theme::st_err())),
                };
                ui.add_enabled_ui(l.geom.is_some(), |ui| ui.checkbox(&mut l.aceita, ""));
                ui.end_row();
            }
        });
        let fora = s.plano.sem_par().len();
        if fora > 0 {
            ui.label(RichText::new(format!("{fora} {}", tr("elemento(s) sem par: a restrição fica suprimida"))).color(crate::theme::st_warn()));
        }
        ui.horizontal(|ui| {
            aplicar = ui.button(RichText::new(tr("Aplicar")).strong()).clicked();
            fechar = ui.button(tr("Cancelar")).clicked();
        });
    });
    if fechar {
        return;
    }
    if s.escopo != escopo_antes {
        let dir = st.dir();
        match substituicao::planejar(&st.asm, s.comp, s.escopo, s.kind.clone(), dir.as_deref(), &mut st.cache) {
            Ok(p) => s.plano = p,
            Err(e) => st.aviso = Some((e, true)),
        }
    }
    if !aplicar {
        st.substituir = Some(s);
        return;
    }
    st.push_undo();
    let fora = substituicao::aplicar(&mut st.asm, &s.plano);
    st.modified = true;
    st.solve();
    let m = if fora.is_empty() { tr("Componente substituído").to_string() } else { format!("{} {} {}", tr("Componente substituído;"), fora.len(), tr("restrição(ões) suprimida(s)")) };
    app.toast(m, false);
}

/// O que a seção de referências da montagem pediu.
enum AcaoRefs {
    Geometria,
    Peca(TipoPecaNova),
}

/// Referências da montagem, nas propriedades dela.
fn referencias_panel(st: &mut AsmState, ui: &mut egui::Ui) -> Option<AcaoRefs> {
    let mut acao = None;
    crate::editor::section(ui, "Referências da montagem");
    if ui.button(tr("Geometria da montagem…")).on_hover_text(tr("Sketch, ponto, eixo e plano no sistema da montagem, com o conjunto em volta")).clicked() {
        acao = Some(AcaoRefs::Geometria);
    }
    if let Some(g) = &st.asm.geometria {
        let n = g.references.iter().filter(|r| r.published).count();
        ui.label(RichText::new(format!("{} {} · {} {n}", g.references.len(), tr("elemento(s)"), tr("publicados:"))).weak().small());
    }
    let esq = st.asm.esqueleto.and_then(|e| st.asm.node(e)).cloned();
    match esq {
        None => {
            if ui.button(tr("Criar peça esqueleto")).on_hover_text(tr("Peça fixa na origem, fora da lista de materiais, que reúne o traçado do produto")).clicked() {
                acao = Some(AcaoRefs::Peca(TipoPecaNova::Esqueleto));
            }
        }
        Some(n) => {
            ui.label(format!("{} {}", tr("Esqueleto:"), n.name));
            if ui.button(tr("Fazer peça a partir dele")).on_hover_text(tr("Peça nova na mesma origem, ligada às publicações que você marcar")).clicked() {
                let dir = st.dir();
                let pubs = match &n.kind {
                    NodeKind::Part { path } => st.cache.get(&full_path(dir.as_deref(), path), false).map(|p| fenkra_solidos::publications(&p.doc)).unwrap_or_default(),
                    _ => vec![],
                };
                acao = Some(AcaoRefs::Peca(TipoPecaNova::DoEsqueleto(pubs.into_iter().map(|(n, _)| (n, true)).collect())));
            }
        }
    }
    crate::editor::check(ui, &mut st.asm.contexto_livre, "aceitar geometria não publicada no contexto");
    acao
}

/// Publicações da peça do componente: renomear guarda o nome velho, remover mostra quem usa.
fn publicacoes_panel(st: &mut AsmState, ui: &mut egui::Ui, comp: Id) -> Option<(String, bool)> {
    let dir = st.dir();
    let Some(NodeKind::Part { path }) = st.asm.node(comp).map(|n| n.kind.clone()) else { return None };
    let full = full_path(dir.as_deref(), &path);
    let doc = st.cache.get(&full, false).ok()?.doc.clone();
    let nomes: Vec<String> = doc.references.iter().filter(|r| r.published).map(|r| r.name.clone()).collect();
    if nomes.is_empty() {
        return None;
    }
    crate::editor::section(ui, "Publicações");
    let mut renomear: Option<(String, String)> = None;
    let mut remover: Option<String> = None;
    for n in &nomes {
        let dep = publicacoes::dependentes(&st.asm, dir.as_deref(), &mut st.cache, &full, n);
        let chave = egui::Id::unique(("pub_nome", comp.0, n.as_str()));
        let mut buf: String = ui.ctx().data(|m| m.get_temp(chave)).unwrap_or_else(|| n.clone());
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut buf).desired_width(120.)).on_hover_text(tr("O nome velho fica como apelido: quem o usa continua ligado"));
            if r.lost_focus() && buf.trim() != n {
                renomear = Some((n.clone(), buf.clone()));
            }
            ui.label(RichText::new(format!("{} {}", dep.len(), tr("uso(s)"))).weak().small());
            let quem: Vec<String> = dep.iter().map(|d| format!("{} · {}", d.peca, d.link)).collect();
            let dica = if quem.is_empty() { tr("Ninguém usa esta publicação").to_string() } else { format!("{}\n{}", tr("Vão ficar pendurados:"), quem.join("\n")) };
            if ui.small_button("✖").on_hover_text(dica).clicked() {
                remover = Some(n.clone());
            }
        });
        ui.ctx().data_mut(|m| m.insert_temp(chave, buf));
    }
    let mut d = doc;
    let r = match (&renomear, &remover) {
        (Some((a, b)), _) => publicacoes::renomear(&mut d, a, b),
        (_, Some(n)) => publicacoes::remover(&mut d, n),
        _ => return None,
    };
    if let Err(e) = r {
        return Some((crate::i18n::tr_msg(&e).to_string(), true));
    }
    match links::gravar_peca(&full, &d, &mut st.cache) {
        Ok(()) => {
            st.dirty = true;
            Some((tr("Publicação alterada").to_string(), false))
        }
        Err(e) => Some((e, true)),
    }
}

/// Janelas do contexto: a escolha ao voltar e a peça nova.
pub fn contexto_window(app: &mut App, ctx: &egui::Context) {
    crate::asm_abrir::demo_quadro(app);
    crate::asm_interf::demo_quadro(app);
    let Some(st) = app.asm.as_mut() else { return };
    if let Some(v) = st.volta_adiada.take() {
        pedir_volta(app, v);
    }
    let Some(st) = app.asm.as_mut() else { return };
    // o documento aberto deixou de ser a peça ativa
    if st.editing_part.as_ref().is_some_and(|(_, f)| app.open.file.as_ref() != Some(f)) {
        soltar_peca(app);
    }
    let montagem = crate::ergonomia_ui::na_montagem(app.settings.bench);
    let Some(st) = app.asm.as_mut() else { return };
    // a aba Montagem com uma peça ativa é um pedido de volta. A bancada fica na peça até a decisão:
    // a montagem não pode aparecer com a peça ainda aberta por trás
    if montagem && st.editing_part.is_some() {
        app.settings.bench = bancada_da_peca(&app.open.doc);
        if st.volta.is_none() {
            pedir_volta(app, Volta::Pai);
        }
    }
    let Some(st) = app.asm.as_mut() else { return };
    // fora da bancada Montagem ninguém recebe a composição: o contexto da peça ativa vem daqui
    if st.contexto_aguardando {
        st.refresh_fundo(ctx);
        if st.contexto_da_ativa() {
            app.scene_dirty = true;
        }
    }
    if let Some(destino) = st.volta {
        let peca = st.editing_part.is_some();
        let mut escolha = None;
        egui::Window::new(tr("Voltar")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0., 0.]).show(ctx, |ui| {
            ui.label(if peca { tr("A peça tem alterações que não foram salvas.") } else { tr("O subconjunto tem alterações que não foram salvas.") });
            ui.horizontal(|ui| {
                if ui.button(RichText::new(tr("Salvar e voltar")).strong()).clicked() {
                    escolha = Some(1);
                }
                if ui.button(tr("Descartar")).clicked() {
                    escolha = Some(2);
                }
                if ui.button(tr("Cancelar")).clicked() {
                    escolha = Some(0);
                }
            });
        });
        match escolha {
            Some(0) => st.volta = None,
            Some(1) => concluir_volta(app, destino, true),
            Some(_) => concluir_volta(app, destino, false),
            None => {}
        }
    }
    substituir_window(app, ctx);
    let Some(st) = app.asm.as_mut() else { return };
    let Some(mut nova) = st.nova_peca.take() else { return };
    let (mut criar, mut fechar) = (false, false);
    let produto = nova.tipo == TipoPecaNova::Produto;
    let titulo = if produto { tr("Produto novo no contexto") } else { tr("Peça nova no contexto") };
    egui::Window::new(titulo).id(egui::Id::unique("asm_nova_peca")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0., 0.]).show(ctx, |ui| {
        // B439: a mesma janela cria a peça ou o produto (subconjunto) novo
        if matches!(nova.tipo, TipoPecaNova::Comum | TipoPecaNova::Produto) {
            ui.horizontal(|ui| {
                ui.radio_value(&mut nova.tipo, TipoPecaNova::Comum, tr("Peça")).on_hover_text(tr("Arquivo de peça (.fkp) que abre na Modelagem Sólida"));
                ui.radio_value(&mut nova.tipo, TipoPecaNova::Produto, tr("Produto")).on_hover_text(tr("Subconjunto vazio (.fka) que vira a montagem ativa para receber peças"));
            });
        }
        ui.horizontal(|ui| {
            ui.label(tr("Nome"));
            ui.text_edit_singleline(&mut nova.nome).on_hover_text(tr("Vira o nome do arquivo e do componente"));
        });
        ui.horizontal(|ui| {
            ui.label(tr("Pasta"));
            ui.text_edit_singleline(&mut nova.pasta).on_hover_text(tr("Onde o arquivo nasce ao salvar a montagem"));
            if ui.button("…").clicked() {
                if let Some(d) = crate::dialogo_dono::novo().set_directory(&nova.pasta).pasta_de_leitura() {
                    nova.pasta = d.to_string_lossy().to_string();
                }
            }
        });
        if let TipoPecaNova::DoEsqueleto(pubs) = &mut nova.tipo {
            ui.label(tr("Publicações do esqueleto que a peça usa"));
            for (n, marcada) in pubs.iter_mut() {
                ui.checkbox(marcada, n.as_str());
            }
        }
        let nota = if produto { tr("O produto nasce vazio e abre como a montagem ativa; se voltar sem nada dentro, ele some com o arquivo.") } else { tr("O arquivo só é gravado no Salvar da montagem: cancelar não deixa nada para trás.") };
        ui.label(RichText::new(nota).weak().small());
        if let Some(m) = &nova.msg {
            ui.label(RichText::new(crate::i18n::tr_msg(&m).to_string()).color(crate::theme::st_err()));
        }
        ui.horizontal(|ui| {
            criar = ui.button(RichText::new(tr("Criar")).strong()).clicked();
            fechar = ui.button(tr("Cancelar")).clicked();
        });
    });
    if fechar {
        return;
    }
    if !criar {
        st.nova_peca = Some(nova);
        return;
    }
    criar_componente_novo(app, nova);
}

/// Produto novo no contexto, como o Criar da janela com Produto marcado (B439).
pub(crate) fn criar_produto_novo(app: &mut App, nome: &str, pasta: &std::path::Path) {
    criar_componente_novo(app, NovaPecaUi { nome: nome.into(), pasta: pasta.to_string_lossy().to_string(), msg: None, tipo: TipoPecaNova::Produto });
}

/// Cria o que a janela pediu e o ativa; se não deu, a janela volta com o motivo.
fn criar_componente_novo(app: &mut App, mut nova: NovaPecaUi) {
    let Some(st) = app.asm.as_mut() else { return };
    let pasta = std::path::Path::new(nova.pasta.trim());
    let arquivo = if nova.tipo == TipoPecaNova::Produto { fenkra_montagem::contexto::produto_novo(pasta, &nova.nome) } else { fenkra_montagem::contexto::arquivo_novo(pasta, &nova.nome) };
    match arquivo {
        Ok(f) => {
            let nome = nova.nome.trim().to_string();
            st.push_undo();
            let path = st.rel_path(&f);
            let dir = st.dir();
            let feito = match &nova.tipo {
                TipoPecaNova::Comum => {
                    st.cache.definir_pendente(&f, Document::new(&nome));
                    let id = st.asm.add_component(&nome, NodeKind::Part { path }, Placement::default(), None);
                    if st.asm.relational {
                        st.asm.node_mut(id).unwrap().fixed = true;
                    }
                    Ok(id)
                }
                TipoPecaNova::Produto => {
                    // o subconjunto se lê do disco ao ativar e ao compor: o arquivo vazio nasce já
                    fenkra_project::seguro::gravar_atomico(&f, Assembly::new(&nome).to_json().as_bytes()).map_err(|e| e.to_string()).map(|()| st.asm.add_component(&nome, NodeKind::SubAssembly { path }, Placement::default(), None))
                }
                TipoPecaNova::Esqueleto => geometria::criar_esqueleto(&mut st.asm, &nome, &f, &path, &mut st.cache),
                TipoPecaNova::DoEsqueleto(pubs) => {
                    let marcadas: Vec<String> = pubs.iter().filter(|p| p.1).map(|p| p.0.clone()).collect();
                    geometria::fazer_peca(&mut st.asm, &nome, &f, &path, &marcadas, dir.as_deref(), &mut st.cache)
                }
            };
            let id = match feito {
                Ok(id) => id,
                Err(e) => {
                    st.undo.pop();
                    nova.msg = Some(e);
                    st.nova_peca = Some(nova);
                    return;
                }
            };
            st.sel = Some(id);
            st.dirty = true;
            st.modified = true;
            let produto = nova.tipo == TipoPecaNova::Produto;
            edit_part(app, id);
            if produto {
                if let Some(filho) = app.asm.as_mut().filter(|s| !s.pais.is_empty()) {
                    filho.produto_novo = Some(id);
                }
            }
        }
        Err(e) => {
            nova.msg = Some(e);
            st.nova_peca = Some(nova);
        }
    }
}

/// Prévia da série em edição: cada eixo como uma reta saindo da boca, e o que falhou fica na
/// lista do painel.
fn eixos_da_serie(st: &mut AsmState, ui: &egui::Ui, rect: egui::Rect, cam: &crate::render::Camera) {
    let Some(s) = st.sel.and_then(|id| st.asm.features.iter().find(|f| f.id == id)).and_then(|f| match &f.kind {
        AsmFeatKind::Serie(s) => Some(s.clone()),
        _ => None,
    }) else {
        return;
    };
    let dir = st.dir();
    let Ok(eixos) = furos::eixos(&st.asm, &s, dir.as_deref(), &mut st.cache) else { return };
    let tamanho = st.view.as_ref().and_then(|v| v.bodies.iter().flat_map(|b| b.mesh.positions.chunks_exact(3)).map(|p| p[0].abs().max(p[1].abs()).max(p[2].abs())).reduce(f32::max)).unwrap_or(100.);
    let painter = ui.painter_at(rect);
    let cor = crate::theme::accent(ui.visuals());
    let v3 = |p: [f64; 3]| glam::Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32);
    for (p, d) in eixos {
        let fim = [0, 1, 2].map(|i| p[i] + d[i] * tamanho as f64 * 2.);
        if let (Some(a), Some(b)) = (cam.project(rect, v3(p)), cam.project(rect, v3(fim))) {
            painter.line_segment([a, b], egui::Stroke::new(1.5, cor));
            painter.circle_stroke(a, 6., egui::Stroke::new(1.5, cor));
        }
    }
}

/// Marca cada furo analisado pela janela de fixadores (B85): verde entra, cinza já tem fixador e
/// âmbar sem tamanho, com o motivo escrito ao lado do furo.
pub fn fasteners_overlay(app: &App, ui: &mut egui::Ui, rect: egui::Rect, cam: &crate::render::Camera) {
    let Some(f) = app.asm.as_ref().and_then(|st| st.fasteners_open.as_ref()) else { return };
    if app.settings.bench != crate::settings::Bench::Montagem {
        return;
    }
    let painter = ui.painter_at(rect);
    let v3 = |p: [f64; 3]| glam::Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32);
    for m in &f.marcas {
        let Some(c) = cam.project(rect, v3(m.pos)) else { continue };
        // raio na tela: o do furo, com um mínimo para furos pequenos ficarem visíveis
        let lado = any_perp(m.dir);
        let borda = [0, 1, 2].map(|i| m.pos[i] + lado[i] * m.diametro / 2.);
        let r = cam.project(rect, v3(borda)).map(|b| b.distance(c)).unwrap_or(6.).max(6.);
        let (cor, texto) = match &m.estado {
            EstadoFuro::Entra { tamanho, comprimento, .. } => (crate::theme::st_ok(), format!("{tamanho}x{}", fmt(*comprimento))),
            EstadoFuro::JaTem => (Color32::GRAY, tr("já tem fixador").to_string()),
            EstadoFuro::SemTamanho(motivo) => (crate::theme::st_warn(), motivo.split_once(": ").map(|(_, r)| r).unwrap_or(motivo).to_string()),
            EstadoFuro::Excluido => (Color32::GRAY, tr("fora da lista").to_string()),
        };
        painter.circle_stroke(c, r + 2., egui::Stroke::new(2.5, cor));
        painter.circle_filled(c, r + 2., cor.gamma_multiply(0.18));
        let font = egui::FontId::proportional(crate::acessibilidade::fonte_3d(11.));
        let galeria = painter.layout_no_wrap(texto, font, cor);
        let canto = c + egui::vec2(r + 6., -galeria.size().y / 2.);
        let caixa = crate::chapa_manip_ui::reserva_rotulo_em(ui.ctx(), egui::Rect::from_min_size(canto, galeria.size()).expand(2.), rect);
        let canto = caixa.min + egui::vec2(2., 2.);
        painter.rect_filled(caixa, 3., Color32::from_black_alpha(150));
        painter.galley(canto, galeria, cor);
    }
}

/// Alça de comprimento na ponta de cada parafuso da prévia (B58). Arrastar ao longo do eixo muda o
/// comprimento pedido e ele só para em valores da série do tamanho; dois cliques abrem a lista.
pub fn fasteners_handles(app: &mut App, ui: &mut egui::Ui, rect: egui::Rect, cam: &crate::render::Camera) {
    if app.settings.bench != crate::settings::Bench::Montagem {
        return;
    }
    let Some(f) = app.asm.as_mut().and_then(|st| st.fasteners_open.as_mut()) else { return };
    let v3 = |p: [f64; 3]| glam::Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32);
    // uma alça por parafuso: ponta, eixo, comprimento atual e série
    let mut alcas: Vec<([f64; 3], [f64; 3], f64, Vec<f64>)> = vec![];
    for m in &f.marcas {
        if let EstadoFuro::Entra { ponta, eixo, comprimento, serie, .. } = &m.estado {
            if !alcas.iter().any(|a| norm(sub(a.0, *ponta)) < 1e-6) {
                alcas.push((*ponta, *eixo, *comprimento, serie.clone()));
            }
        }
    }
    let ctx = ui.ctx().clone();
    let mut novo: Option<f64> = None;
    for (i, (ponta, eixo, atual, serie)) in alcas.iter().enumerate() {
        let Some(c) = cam.project(rect, v3(*ponta)) else { continue };
        let mais = [0, 1, 2].map(|k| ponta[k] + eixo[k] * 10.);
        let Some(c2) = cam.project(rect, v3(mais)) else { continue };
        let na_tela = c2 - c;
        let px_por_mm = na_tela.length() / 10.;
        let id = egui::Id::unique(("alca_fixador", i));
        let resp = ui.interact(egui::Rect::from_center_size(c, egui::vec2(18., 18.)), id, egui::Sense::click_and_drag());
        let cor = if resp.hovered() || resp.dragged() { crate::theme::st_warn() } else { crate::theme::st_ok() };
        let p = ui.painter_at(rect);
        p.circle_filled(c, 6.5, cor);
        p.circle_stroke(c, 6.5, egui::Stroke::new(1.5, Color32::from_black_alpha(160)));
        // cota ao lado do parafuso, sempre visível, com um traço em cada valor da série (B282)
        let cabeca = [0, 1, 2].map(|k| ponta[k] - eixo[k] * *atual);
        if let Some(h) = cam.project(rect, v3(cabeca)) {
            let v = ui.visuals();
            crate::alca_cota::desenhar(&p, h, c, *atual, serie, crate::theme::accent(v), v.window_fill().gamma_multiply(0.85), format!("L {}", fmt(*atual)));
        }
        if resp.drag_started() {
            ctx.data_mut(|d| d.insert_temp(id, *atual));
        }
        if resp.dragged() && px_por_mm > 1e-3 {
            let alvo = crate::alca_cota::alvo_do_arrasto(ctx.data(|d| d.get_temp::<f64>(id)).unwrap_or(*atual), resp.drag_delta(), na_tela, px_por_mm);
            ctx.data_mut(|d| d.insert_temp(id, alvo));
            if let Some(v) = crate::alca_cota::parar_na_serie(serie, alvo) {
                if (v - *atual).abs() > 1e-9 {
                    novo = Some(v);
                }
            }
        }
        if resp.double_clicked() {
            f.lista_alca = Some(i);
        }
    }
    if let Some(i) = f.lista_alca {
        match alcas.get(i).and_then(|a| cam.project(rect, v3(a.0)).map(|c| (c, a))) {
            Some((c, (_, _, atual, serie))) => {
                let area = egui::Area::new(egui::Id::unique("lista_alca_fixador")).order(egui::Order::Foreground).fixed_pos(c + egui::vec2(14., -10.)).show(&ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.label(RichText::new(tr("Comprimento")).small().weak());
                        for l in serie {
                            if ui.selectable_label((*l - *atual).abs() < 1e-9, fmt(*l)).clicked() {
                                novo = Some(*l);
                            }
                        }
                    });
                });
                let fora = ctx.input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer();
                if novo.is_some() || fora || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    f.lista_alca = None;
                }
            }
            None => f.lista_alca = None,
        }
    }
    if let Some(v) = novo {
        f.op.comprimento = Some(v);
    }
}

/// Manipulador do componente selecionado: setas e quadrados (mover), anéis (girar). Com
/// "respeitar restrições" o componente segue o mouse só no que as restrições deixam; com a parada
/// por colisão ele não entra em outra peça. Também mostra a restrição rápida para duas seleções.
/// Depois da viewport (a vista da montagem já voltou para o estado): ações do menu e opções da
/// restrição rápida para as duas seleções.
fn after_view_quick(app: &mut App) {
    if let Some(act) = app.asm.as_mut().and_then(|s| s.ctx_act.take()) {
        apply_ctx(app, act);
    }
    let Some(st) = app.asm.as_mut() else { return };
    if app.picks.len() == 2 && st.quick.as_ref().map(|q| &q.0) != Some(&app.picks) {
        let picks = app.picks.clone();
        let opts = match (st.mate_ref(picks[0]), st.mate_ref(picks[1])) {
            (Ok(x), Ok(y)) if x.comp != y.comp => quick_options(&x.geom, &y.geom),
            _ => vec![],
        };
        st.quick = Some((picks, opts));
    }
}

pub fn gizmo(app: &mut App, ui: &mut egui::Ui, rect: egui::Rect, cam: &crate::render::Camera) {
    let Some(st) = app.asm.as_mut() else { return };
    // com a peça na mão o clique é da colocação; com o item da biblioteca armado também (B462)
    if st.inserir.is_some() || st.repeticao.is_some() || st.espelho.is_some() || st.reuso.is_some() || st.catalogo.as_ref().is_some_and(|c| c.inserindo.is_some()) {
        return;
    }
    eixos_da_serie(st, ui, rect, cam);
    st.posicoes_ui.area_3d = Some(rect);
    crate::asm_estudo::no_3d(st, ui, rect, cam);
    // restrição rápida: dois elementos de peças diferentes escolhidos (opções calculadas depois
    // da viewport; o clique vira ação aplicada lá)
    if !st.view_only && st.cmd.is_none() && app.picks.len() == 2 && st.quick.as_ref().is_some_and(|q| q.0 == app.picks) {
        let picks = app.picks.clone();
        let opts = st.quick.as_ref().map(|q| q.1.clone()).unwrap_or_default();
        if !opts.is_empty() {
            let mut chosen = None;
            egui::Area::new(egui::Id::unique("asm_restricao_rapida")).order(egui::Order::Foreground).fixed_pos(rect.center_top() + egui::vec2(-300., 40.)).show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(tr("Restrição rápida:")).strong());
                        for o in &opts {
                            if ui.button(format!("{} {}", o.icon(), tr(o.label()))).on_hover_text(tr("cria entre os dois elementos escolhidos")).clicked() {
                                chosen = Some(*o);
                            }
                        }
                    });
                });
            });
            if let Some(m) = chosen {
                let _ = picks;
                st.ctx_act = Some(AsmCtx::Mate(m));
                return;
            }
        }
    }
    crate::asm_manip::desenhar(app, ui, rect, cam);
}

// ============================================================== simulação

/// Estudo de movimento a cada quadro (B121): o painel fica na coluna da esquerda
/// ([`crate::asm_estudo::painel`]); aqui só a reprodução e a exportação andam.
pub fn sim_window(app: &mut App, ctx: &egui::Context) {
    crate::asm_estudo::reproducao(app, ctx);
}

// ============================================================== exibição

/// Centro de cada componente sem explosão (para a explosão automática).
pub(crate) fn centers(st: &AsmState) -> std::collections::HashMap<Id, [f64; 3]> {
    let corpos = st.view.iter().flat_map(|r| r.bodies.iter()).map(|b| (b.collector, &b.mesh.positions[..]));
    fenkra_montagem::display::centros_dos_corpos(corpos, |id| st.live.offset(id))
}

/// Lista de peças da montagem no nível escolhido, com os números de item fixos.
pub fn bom_window(app: &mut App, ctx: &egui::Context) {
    use fenkra_montagem::bom::{bom, BomLevel};
    let Some(st) = app.asm.as_mut() else { return };
    let Some(mut level) = st.bom_open else { return };
    let dir = st.dir();
    let rows = bom(&st.asm, dir.as_deref(), level);
    let mut open = true;
    let (mut fix, mut export) = (false, false);
    let mut pela_arvore = st.asm.itens_pela_arvore;
    let mut custo = None;
    crate::paineis::encaixado_com(ctx, "lista_pecas", tr("▦ Lista de peças"), &mut open, 460., crate::paineis::Opcoes { coluna: true, ..Default::default() }, |ui| {
        if crate::app::done_bar(ui) {
            st.bom_open = None;
        }
        ui.horizontal_wrapped(|ui| {
            for l in BomLevel::ALL {
                ui.selectable_value(&mut level, l, tr(l.label()));
            }
        });
        // B118: custo por linha, com as quantidades do modelo 3D
        custo = crate::custos_ui::na_lista(ui, &st.asm, dir.as_deref(), &rows);
        egui::ScrollArea::vertical().max_height(360.).show(ui, |ui| {
            egui::Grid::new("asm_bom").striped(true).num_columns(if custo.is_some() { 6 } else { 4 }).show(ui, |ui| {
                let de_custo: &[&str] = if custo.is_some() { &["Custo unit.", "Custo"] } else { &[] };
                for h in ["Item", "Componente", "PN", "Qtd."].iter().chain(de_custo) {
                    ui.label(RichText::new(tr(h)).strong());
                }
                ui.end_row();
                for (i, r) in rows.iter().enumerate() {
                    let fixed = pela_arvore || st.asm.item_of(&r.key).is_some() || r.depth > 0;
                    let item = RichText::new(&r.item);
                    ui.label(if fixed { item } else { item.italics().weak() }).on_hover_text(if pela_arvore { tr("número pela posição na árvore") } else if fixed { tr("número fixo") } else { tr("número provisório: fica fixo ao salvar a montagem") });
                    // B102: a configuração do componente aparece no nome; o PN é o da linha dela
                    let cfg = if r.config.is_empty() { String::new() } else { format!(" [{}]", r.config) };
                    ui.label(format!("{}{}{}{}", "    ".repeat(r.depth), if r.sub { "▣ " } else { "" }, r.name, cfg));
                    match &r.erro {
                        Some(e) => {
                            ui.label(RichText::new(tr("configuração inexistente")).color(crate::theme::st_err())).on_hover_text(crate::i18n::tr_msg(&e).to_string());
                        }
                        None => {
                            ui.label(&r.pn);
                        }
                    }
                    ui.label(r.qty.to_string());
                    if let Some(c) = &custo {
                        c.celulas(ui, i);
                    }
                    ui.end_row();
                }
            });
        });
        if let Some(c) = &custo {
            c.total(ui);
        }
        ui.horizontal(|ui| {
            fix = ui.add_enabled(!pela_arvore, egui::Button::new(tr("📌 Fixar números"))).on_hover_text(tr("Grava os números dos itens novos na montagem (também acontece ao salvar).")).clicked();
            export = ui.button(tr("💾 Exportar CSV…")).clicked();
        });
        ui.checkbox(&mut pela_arvore, tr("Numerar pela ordem da árvore")).on_hover_text(tr("Subir ou descer um componente na árvore muda o número dele aqui e nos balões do desenho. Desligado, voltam os números fixos."));
        let regra = if pela_arvore { tr("O primeiro componente da árvore é o item 1. No desenho, use Atualizar números nos balões depois de reordenar.") } else { tr("Um item mantém o número entre revisões, mesmo que saia e volte; os novos recebem o próximo número livre.") };
        ui.label(RichText::new(regra).weak().small());
    });
    if let Some(l) = st.bom_open.as_mut() {
        *l = level;
    }
    if !open {
        st.bom_open = None;
    }
    if pela_arvore != st.asm.itens_pela_arvore {
        st.push_undo();
        st.asm.itens_pela_arvore = pela_arvore;
        st.modified = true;
    }
    if fix {
        st.asm.assign_items(dir.as_deref());
        st.modified = true;
    }
    if export {
        if let Some(p) = crate::dialogo_dono::novo().add_filter("CSV", &["csv"]).set_file_name("lista_de_pecas.csv").save_file() {
            use fenkra_custos::campo_csv;
            let mut t = String::from("item;componente;configuração;pn;quantidade");
            t += &custo.as_ref().map(|_| format!(";{};{}", tr("custo unitário"), tr("custo"))).unwrap_or_default();
            t.push('\n');
            for (i, r) in rows.iter().enumerate() {
                t += &format!("{};{};{};{};{}", r.item, campo_csv(&r.name), campo_csv(&r.config), campo_csv(&r.pn), r.qty);
                if let Some(c) = &custo {
                    let (unit, linha) = c.csv(i);
                    t += &format!(";{unit};{linha}");
                }
                t.push('\n');
            }
            t += &custo.as_ref().map(|c| c.csv_total()).unwrap_or_default();
            if let Err(e) = std::fs::write(&p, t) {
                app.toast(format!("Erro: {e}"), true);
            }
        }
    }
}

/// Resumo do preenchimento para o aviso na tela: "12 fixadores: 8× M6x35, 4× M8x40".
fn fasteners_summary(r: &RelatorioFixadores) -> String {
    let lista = r.por_tamanho.iter().map(|(t, n)| format!("{n}× {t}")).collect::<Vec<_>>().join(", ");
    let mut s = format!("{} {}: {lista}", r.fixadores, tr(if r.fixadores == 1 { "fixador" } else { "fixadores" }));
    if r.pulados > 0 {
        s += &format!(" · {} {}", r.pulados, tr("furo(s) já preenchido(s)"));
    }
    if !r.avisos.is_empty() {
        s += &format!(" · {} {}", r.avisos.len(), tr("aviso(s) na janela"));
    }
    s
}

/// Preenche os furos da montagem com parafuso, arruela e porca da biblioteca (B29).
pub fn fasteners_window(app: &mut App, ctx: &egui::Context) {
    use fenkra_solidos::biblioteca::{self, TipoFixador};
    let Some(st) = app.asm.as_mut() else { return };
    let Some(mut f) = st.fasteners_open.clone() else { return };
    let mut open = true;
    let (mut apply, mut close) = (false, false);
    let mut abrir_assistente = false;
    let familias = |pred: fn(TipoFixador) -> bool| biblioteca::familias().iter().filter(|x| pred(x.tipo)).map(|x| (x.id.clone(), x.norma.clone())).collect::<Vec<_>>();
    let combo = |ui: &mut egui::Ui, id: &str, atual: &mut String, itens: &[(String, String)]| {
        let rotulo = itens.iter().find(|(i, _)| i == atual).map(|(_, n)| n.clone()).unwrap_or_else(|| atual.clone());
        egui::ComboBox::from_id_salt(id).selected_text(rotulo).show_ui(ui, |ui| {
            for (i, n) in itens {
                ui.selectable_value(atual, i.clone(), n);
            }
        });
    };
    crate::paineis::encaixado(ctx, "fixadores_furos", tr("🔩 Preencher furos com fixadores"), &mut open, 400., |ui| {
        if crate::app::done_bar(ui) {
            close = true;
        }
        if ui.button(tr("Assistente de prendedores…")).on_hover_text(tr("Tabela com cada ponto: troque família, tamanho, comprimento e pilha.")).clicked() {
            abrir_assistente = true;
        }
        ui.label(RichText::new(tr("Os furos passantes com a folga de um tamanho métrico (e os roscados) recebem parafuso, arruela e porca da biblioteca. Furos de peças diferentes no mesmo eixo formam uma pilha só, e o comprimento sai da espessura atravessada.")).weak().small());
        crate::editor::section(ui, "Parafuso");
        ui.horizontal(|ui| {
            ui.label(tr("Família"));
            combo(ui, "fix_parafuso", &mut f.op.familia_parafuso, &familias(TipoFixador::e_parafuso));
        });
        ui.horizontal(|ui| {
            ui.label(tr("Folga do furo"));
            for (i, n) in ["Fina", "Normal", "Folgada"].into_iter().enumerate() {
                ui.selectable_value(&mut f.op.folga, i as u8, tr(n));
            }
        });
        ui.label(RichText::new(tr("M6: fina 6,4 · normal 6,6 · folgada 7,0 mm. Furos roscados não dependem da folga.")).weak().small());
        // comprimento: automático (pela pilha) ou um valor da série do tamanho da prévia
        let serie: Vec<f64> = f.marcas.iter().find_map(|m| if let EstadoFuro::Entra { serie, .. } = &m.estado { Some(serie.clone()) } else { None }).unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label(tr("Comprimento"));
            let atual = f.op.comprimento.map(fmt).unwrap_or_else(|| tr("Automático").to_string());
            egui::ComboBox::from_id_salt("fix_comprimento").selected_text(atual).show_ui(ui, |ui| {
                ui.selectable_value(&mut f.op.comprimento, None, tr("Automático"));
                for l in &serie {
                    ui.selectable_value(&mut f.op.comprimento, Some(*l), fmt(*l));
                }
            });
        });
        if !serie.is_empty() {
            ui.label(RichText::new(tr("Na viewport, arraste a alça na ponta do parafuso (ou dê dois cliques nela) para escolher o comprimento: só aparecem valores que existem na família.")).weak().small());
        }
        crate::editor::section(ui, "Regras do comprimento");
        ui.add(crate::ui_ext::dv(&mut f.op.engajamento).speed(0.05).range(0.1..=5.).suffix(" × d").rotulo(tr("Engajamento mínimo de rosca")).dica(tr("Em furo roscado, quanto do parafuso precisa entrar na rosca, em múltiplos do diâmetro.")));
        ui.add(crate::ui_ext::dv(&mut f.op.rosca_alem_porca).speed(0.1).range(0.0..=10.).suffix(" × passo").rotulo(tr("Rosca além da porca")).dica(tr("Quantos passos de rosca devem sobrar depois da porca. O comprimento sai do próximo valor da série que cobre pega, arruelas, porca e essa sobra.")));
        crate::editor::section(ui, "Arruela e porca");
        crate::editor::check(ui, &mut f.op.arruela, "arruela sob a cabeça (e sob a porca)");
        if f.op.arruela {
            ui.horizontal(|ui| {
                ui.label(tr("Família da arruela"));
                combo(ui, "fix_arruela", &mut f.op.familia_arruela, &familias(|t| t == TipoFixador::Arruela));
            });
        }
        crate::editor::check(ui, &mut f.op.porca, "porca na saída (furos roscados não levam porca)");
        if f.op.porca {
            ui.horizontal(|ui| {
                ui.label(tr("Família da porca"));
                combo(ui, "fix_porca", &mut f.op.familia_porca, &familias(|t| t == TipoFixador::Porca));
            });
        }
        crate::editor::section(ui, "Giro");
        crate::editor::check(ui, &mut f.op.travar_giro, "travar o giro em torno do eixo (fixador sem graus de liberdade)");
        crate::editor::section(ui, "Onde");
        crate::editor::check(ui, &mut f.only_selected, "só nos componentes selecionados (árvore ou viewport)");
        if !f.marcas.is_empty() {
            let conta = |pred: fn(&EstadoFuro) -> bool| f.marcas.iter().filter(|m| pred(&m.estado)).count();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("● {} {}", conta(|e| matches!(e, EstadoFuro::Entra { .. })), tr("entram"))).small().color(crate::theme::st_ok()));
                ui.label(RichText::new(format!("● {} {}", conta(|e| matches!(e, EstadoFuro::JaTem)), tr("já têm"))).small().weak());
                ui.label(RichText::new(format!("● {} {}", conta(|e| matches!(e, EstadoFuro::SemTamanho(_))), tr("sem tamanho"))).small().color(crate::theme::st_warn()));
            });
            ui.label(RichText::new(tr("Os furos estão marcados na viewport; o motivo de cada furo sem tamanho aparece em âmbar ao lado dele.")).weak().small());
        }
        if !f.candidatos.is_empty() {
            crate::editor::section(ui, "Candidatos");
            let entram = f.candidatos.iter().filter(|c| matches!(c.estado, EstadoFuro::Entra { .. }) && !c.excluido).count();
            ui.label(RichText::new(format!("{entram} {}", tr(if entram == 1 { "fixador será inserido" } else { "fixadores serão inseridos" }))).strong());
            // diâmetro de folga e comprimento do exemplo: mudam ao vivo com a folga e a alça
            if let Some(c) = f.candidatos.iter().find(|c| c.folga.is_some() && !c.excluido) {
                let nome_folga = tr(["Fina", "Normal", "Folgada"][f.op.folga.min(2) as usize]);
                ui.label(RichText::new(format!("{} {}: Ø{} mm ({nome_folga}) · {} {}", tr("Exemplo"), c.rotulo.split('x').next().unwrap_or(""), fmt(c.folga.unwrap_or(0.)), tr("comprimento"), c.rotulo.split('x').nth(1).map(|l| format!("{l} mm")).unwrap_or_default())).small());
            }
            let mut alternar: Option<String> = None;
            egui::ScrollArea::vertical().id_salt("fix_candidatos").max_height(120.).show(ui, |ui| {
                for c in &f.candidatos {
                    let (texto, cor) = crate::biblioteca_ui::texto_candidato(c);
                    ui.horizontal(|ui| {
                        if matches!(c.estado, EstadoFuro::Entra { .. }) {
                            let (icone, dica) = if c.excluido { ("↺", "Devolve a pilha à lista.") } else { ("✖", "Tira a pilha da lista: ela não recebe fixador.") };
                            if ui.small_button(icone).on_hover_text(tr(dica)).clicked() {
                                alternar = Some(c.chave.clone());
                            }
                        }
                        ui.label(RichText::new(texto).small().color(cor));
                    });
                }
            });
            if let Some(chave) = alternar {
                match f.op.excluidas.iter().position(|k| *k == chave) {
                    Some(i) => {
                        f.op.excluidas.remove(i);
                    }
                    None => f.op.excluidas.push(chave),
                }
            }
            ui.label(RichText::new(tr("Nada é gravado em disco até você apertar Preencher furos. Clique num fantasma na viewport para tirar a pilha da lista.")).weak().small());
        }
        ui.add_space(4.);
        apply = ui.add(egui::Button::new(RichText::new(tr("Preencher furos")).strong()).min_size(egui::vec2(140., 28.))).on_hover_text(tr("Insere os fixadores já na posição, com restrições de eixo, de contato e trava de giro, e resolve a montagem. Rodar de novo não duplica.")).clicked();
        if !f.warnings.is_empty() {
            crate::editor::section(ui, "Avisos");
            egui::ScrollArea::vertical().max_height(140.).show(ui, |ui| {
                for w in &f.warnings {
                    ui.label(RichText::new(format!("⚠ {}", crate::i18n::tr_msg(&w))).small());
                }
            });
        }
    });
    if abrir_assistente {
        crate::asm_fixadores::abrir(st, None);
    }
    if !open || close {
        st.fasteners_open = None;
        return;
    }
    // prévia: refeita quando as opções mudam; não insere nem grava nada
    if !apply && st.dir().is_some() {
        let mut op = f.op.clone();
        op.so_previa = true;
        if f.only_selected {
            let mut comps = st.comps_of(&app.picks);
            if let Some(s) = st.sel.filter(|s| st.asm.node(*s).is_some_and(|n| matches!(n.kind, NodeKind::Part { .. }))) {
                if !comps.contains(&s) {
                    comps.push(s);
                }
            }
            op.componentes = comps;
        }
        if f.previa_de.as_ref() != Some(&op) {
            let dir = st.dir();
            match preencher_furos(&mut st.asm, dir.as_deref(), &mut st.cache, &op) {
                Ok(rel) => {
                    f.marcas = rel.marcas;
                    f.warnings = rel.avisos;
                    f.candidatos = rel.candidatos;
                }
                Err(_) => {
                    f.marcas.clear();
                    f.candidatos.clear();
                }
            }
            f.previa_de = Some(op);
        }
    }
    // aviso na tela, dado só depois do último uso de `st` (o aviso empresta o app inteiro)
    let mut aviso: Option<(String, bool)> = None;
    if apply {
        let dir = st.dir();
        let mut op = f.op.clone();
        if dir.is_none() {
            aviso = Some((tr("Salve a montagem antes: as peças dos fixadores são gravadas na pasta dela").to_string(), true));
        } else if f.only_selected {
            let mut comps = st.comps_of(&app.picks);
            if let Some(s) = st.sel.filter(|s| st.asm.node(*s).is_some_and(|n| matches!(n.kind, NodeKind::Part { .. }))) {
                if !comps.contains(&s) {
                    comps.push(s);
                }
            }
            if comps.is_empty() {
                aviso = Some((tr("Escolha os componentes na árvore ou na viewport (ou desmarque “só nos componentes selecionados”)").to_string(), true));
            }
            op.componentes = comps;
        }
        if aviso.is_none() {
            let modificada = st.modified;
            st.push_undo();
            match preencher_furos(&mut st.asm, dir.as_deref(), &mut st.cache, &op) {
                Ok(rel) => {
                    if rel.fixadores > 0 {
                        st.solve();
                        aviso = Some((fasteners_summary(&rel), false));
                    } else {
                        // nada mudou: o passo de desfazer não vale
                        st.undo.pop();
                        st.modified = modificada;
                        let msg = if rel.pulados > 0 { tr("Os furos já têm fixador") } else { tr("Nenhum furo compatível com um tamanho métrico encontrado") };
                        aviso = Some((msg.to_string(), true));
                    }
                    f.warnings = rel.avisos;
                    f.previa_de = None;
                    f.op.excluidas.clear();
                }
                Err(e) => {
                    if let Some(antes) = st.undo.pop() {
                        st.asm = antes;
                    }
                    st.modified = modificada;
                    st.dirty = true;
                    f.warnings = vec![e.clone()];
                    aviso = Some((e, true));
                }
            }
        }
    }
    st.fasteners_open = Some(f);
    if let Some((msg, erro)) = aviso {
        app.toast(msg, erro);
    }
}

/// Grava o `.fkp` de uma engrenagem escolhendo o destino (pasta da montagem como sugestão).
fn save_gear(app: &mut App, p: &fenkra_solidos::ParamEngrenagem, dir: Option<PathBuf>) {
    match fenkra_solidos::engrenagem_documento(p) {
        Ok(d) => save_doc(app, &d, &p.chave(), dir),
        Err(e) => app.toast(e, true),
    }
}

/// Pergunta onde gravar a peça (`.fkp`) e grava o documento.
fn save_doc(app: &mut App, doc: &Document, nome: &str, dir: Option<PathBuf>) {
    let mut dlg = crate::dialogo_dono::novo().add_filter("Peça", &["fkp"]).set_file_name(format!("{nome}.fkp"));
    if let Some(d) = dir {
        dlg = dlg.set_directory(d);
    }
    let Some(path) = dlg.save_file() else { return };
    match fenkra_project::seguro::gravar_atomico(&path, doc.to_json().as_bytes()) {
        Ok(()) => app.toast(format!("{}: {}", tr("Peça salva"), path.display()), false),
        Err(e) => app.toast(format!("Erro: {e}"), true),
    }
}

/// Gerador de engrenagens (B28): cálculo ao vivo, par engrenado na montagem e peça avulsa.
pub fn gears_window(app: &mut App, ctx: &egui::Context) {
    use fenkra_solidos::TipoEngrenagem;
    let Some(st) = app.asm.as_mut() else { return };
    let Some(mut g) = st.gears_open.clone() else { return };
    let mut open = true;
    let (mut inserir, mut close) = (false, false);
    let mut salvar: Option<bool> = None;
    let (mut salvar_eixo, mut salvar_chaveta): (bool, Option<(f64, f64)>) = (false, None);
    let tipo = g.p.tipo;
    let par = calculo_par(&g.p, g.dentes_coroa);
    // B52: cada rótulo de campo tem dica com esquema (desenhado com os valores atuais)
    let p_dica = g.p.clone();
    let campo = |ui: &mut egui::Ui, rotulo: &str, v: &mut f64, r: std::ops::RangeInclusive<f64>, suf: &str, vel: f64| {
        ui.horizontal(|ui| {
            crate::engrenagens_abas_ui::rotulo(ui, rotulo, &p_dica);
            let resp = ui.add(crate::ui_ext::dv(v).range(r).speed(vel).max_decimals(3).suffix(suf));
            crate::ui_ext::wheel(ui, &resp, v);
        });
    };
    // B281: com o eixo gráfico ligado o conteúdo passa da altura da tela; sem rolagem, o perfil lateral
    // e os recursos de seção ficavam cortados abaixo da borda
    crate::paineis::encaixado(ctx, "engrenagens", tr("⚙ Engrenagens"), &mut open, 430., |ui| {
        if crate::app::done_bar(ui) {
            close = true;
        }
        ui.label(RichText::new(tr("Gera engrenagens com perfil em evolvente e insere o par já engrenado: distância entre centros, dentes encaixados e restrição de engrenagem. O pinhão é a peça de z1 dentes.")).weak().small());
        // B52: a aba Verificar só confere o par; a geometria fica na aba Projeto
        crate::engrenagens_verificar_ui::abas(ui, &mut g.verificar);
        if g.verificar.aba == crate::engrenagens_verificar_ui::Aba::Verificar {
            let par_ref = par.as_ref().map(|c| (&c.pinhao, &c.coroa)).map_err(|e| e.as_str());
            crate::engrenagens_verificar_ui::aba_verificar(ui, &mut g.verificar, par_ref);
            return;
        }
        if g.verificar.aba == crate::engrenagens_verificar_ui::Aba::Eixo {
            (salvar_eixo, salvar_chaveta) = crate::engrenagens_abas_ui::aba_eixo(ui, &mut g);
            return;
        }
        crate::editor::section(ui, "Tipo");
        ui.horizontal_wrapped(|ui| {
            for t in TipoEngrenagem::ALL {
                ui.selectable_value(&mut g.p.tipo, t, tr(t.rotulo()));
            }
        });
        crate::editor::section(ui, "Modo");
        crate::engrenagens_ui::painel_dimensionar(ui, &mut g);
        crate::editor::section(ui, "Medidas");
        campo(ui, "Módulo", &mut g.p.modulo, 0.1..=50., " mm", 0.05);
        if tipo != TipoEngrenagem::Cremalheira {
            ui.horizontal(|ui| {
                crate::engrenagens_abas_ui::rotulo(ui, "Dentes do pinhão (z1)", &p_dica);
                let resp = ui.add(crate::ui_ext::dv(&mut g.p.dentes).range(6..=400));
                crate::ui_ext::wheel(ui, &resp, &mut g.p.dentes);
            });
            ui.horizontal(|ui| {
                crate::engrenagens_abas_ui::rotulo(ui, if tipo == TipoEngrenagem::Interna { "Dentes da coroa interna (z2)" } else { "Dentes da coroa (z2)" }, &p_dica);
                let resp = ui.add(crate::ui_ext::dv(&mut g.dentes_coroa).range(6..=400));
                crate::ui_ext::wheel(ui, &resp, &mut g.dentes_coroa);
            });
        } else {
            campo(ui, "Comprimento da cremalheira", &mut g.p.comprimento_cremalheira, 1.0..=10000., " mm", 1.);
            ui.horizontal(|ui| {
                crate::engrenagens_abas_ui::rotulo(ui, "Dentes do pinhão (z1)", &p_dica);
                let resp = ui.add(crate::ui_ext::dv(&mut g.p.dentes).range(6..=400));
                crate::ui_ext::wheel(ui, &resp, &mut g.p.dentes);
            });
        }
        campo(ui, "Ângulo de pressão", &mut g.p.angulo_pressao, 14.5..=30., "°", 0.1);
        if tipo == TipoEngrenagem::Helicoidal {
            campo(ui, "Ângulo de hélice (sinal = sentido)", &mut g.p.angulo_helice, -45.0..=45., "°", 0.1);
        }
        campo(ui, "Largura", &mut g.p.largura, 0.1..=1000., " mm", 0.5);
        campo(ui, "Folga entre dentes (par)", &mut g.p.folga_dentes, 0.0..=10., " mm", 0.01);
        if matches!(tipo, TipoEngrenagem::Reta | TipoEngrenagem::Helicoidal) {
            campo(ui, "Furo central", &mut g.p.furo, 0.0..=1000., " mm", 0.5);
            if g.p.furo > 0. {
                ui.checkbox(&mut g.p.rasgo_cubo, tr("Rasgo de chaveta no cubo (DIN 6885)")).on_hover_text(tr("Corta no furo o rasgo da chaveta forma A: largura b e profundidade t2 da tabela, pelo diâmetro do furo."));
                if g.p.rasgo_cubo {
                    match fenkra_solidos::biblioteca::chaveta_para_eixo(g.p.furo) {
                        Some(c) => ui.label(RichText::new(format!("{}×{} · t2 {} mm", fmt(c.b), fmt(c.h), fmt(c.t2))).small()),
                        None => ui.label(RichText::new(tr("furo fora da tabela DIN 6885 (Ø6 a Ø85)")).small()),
                    };
                }
            }
            campo(ui, "Correção do perfil (x)", &mut g.p.coef_correcao, -1.0..=1., "", 0.01);
            crate::engrenagens_verificar_ui::linha_correcao_minima(ui, &mut g.p);
        }

        crate::editor::section(ui, "Cálculo");
        match &par {
            Err(e) => {
                ui.label(RichText::new(format!("⚠ {e}")).color(Color32::from_rgb(220, 90, 60)));
            }
            Ok(c) => {
                let v = |x: f64| if x == 0. { "—".to_string() } else { fmt(x) };
                let rack = tipo == TipoEngrenagem::Cremalheira;
                if matches!(tipo, TipoEngrenagem::Reta | TipoEngrenagem::Helicoidal) {
                    crate::engrenagens_ui::esquema(ui, &c.pinhao, &c.calc_pinhao);
                }
                egui::Grid::new("grade_engrenagens").num_columns(3).spacing([14., 3.]).show(ui, |ui| {
                    ui.label("");
                    ui.label(RichText::new(tr("Pinhão")).strong());
                    ui.label(RichText::new(tr(if rack { "Cremalheira" } else { "Coroa" })).strong());
                    ui.end_row();
                    for (rotulo, a, b) in [
                        ("Diâmetro primitivo d", c.calc_pinhao.diametro_primitivo, c.calc_coroa.diametro_primitivo),
                        ("Diâmetro base db", c.calc_pinhao.diametro_base, c.calc_coroa.diametro_base),
                        ("Diâmetro de topo da", c.calc_pinhao.diametro_externo, c.calc_coroa.diametro_externo),
                        ("Diâmetro de raiz df", c.calc_pinhao.diametro_raiz, c.calc_coroa.diametro_raiz),
                        ("Passo circular", c.calc_pinhao.passo, c.calc_coroa.passo),
                        ("Espessura do dente", c.calc_pinhao.espessura_dente, c.calc_coroa.espessura_dente),
                        ("Altura do dente", c.calc_pinhao.altura_dente, c.calc_coroa.altura_dente),
                    ] {
                        if ui.label(tr(rotulo)).hovered() {
                            crate::engrenagens_ui::marcar(ui.ctx(), rotulo);
                        }
                        ui.label(v(a));
                        ui.label(v(b));
                        ui.end_row();
                    }
                    if rack {
                        ui.label(tr("Dentes da cremalheira"));
                        ui.label("");
                        ui.label(c.calc_coroa.dentes_cremalheira.to_string());
                        ui.end_row();
                    }
                });
                ui.add_space(4.);
                if rack {
                    ui.label(format!("{}: {} mm", tr("Centro do pinhão sobre a linha primitiva"), fmt(c.distancia_centros)));
                    ui.label(format!("{}: {} mm", tr("Avanço por volta do pinhão"), fmt(c.mm_por_volta)));
                } else {
                    ui.label(format!("{}: {} mm", tr("Distância entre centros a"), fmt(c.distancia_centros)));
                    ui.label(format!("{}: {} ({})", tr("Razão (giro da coroa por giro do pinhão)"), fmt(c.razao), crate::i18n::tr(if c.razao < 0. { "sentido contrário" } else { "mesmo sentido" })));
                }
                for a in &c.avisos {
                    ui.label(RichText::new(format!("⚠ {}", crate::i18n::tr_msg(&a))).small());
                }
            }
        }
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui| {
            let ok = par.is_ok();
            let b = ui.add_enabled(ok, egui::Button::new(RichText::new(tr("Inserir par na montagem")).strong()).min_size(egui::vec2(160., 28.)));
            inserir = b.on_hover_text(tr("Grava as duas peças em “engrenagens/” ao lado da montagem, insere engrenadas (centros, dentes encaixados) e cria a restrição de movimento. Rodar de novo insere outro par.")).clicked();
            let rotulo_b = if tipo == TipoEngrenagem::Cremalheira { "Salvar cremalheira..." } else { "Salvar coroa..." };
            if ui.add_enabled(ok, egui::Button::new(tr("Salvar pinhão..."))).on_hover_text(tr("Salva só a peça do pinhão (.fkp), para usar em qualquer montagem.")).clicked() {
                salvar = Some(false);
            }
            if ui.add_enabled(ok, egui::Button::new(tr(rotulo_b))).on_hover_text(tr("Salva só a outra peça do par (.fkp). A folga entre dentes é dividida entre as duas peças.")).clicked() {
                salvar = Some(true);
            }
        });
        if !g.msg.is_empty() {
            for m in &g.msg {
                ui.label(RichText::new(format!("⚠ {m}")).small());
            }
        }
    });
    if !open || close {
        st.gears_open = None;
        st.fantasma_novo = true;
        return;
    }
    if crate::engrenagens_ui::atualizar_malhas(&mut g, ctx) | crate::eixo_ui::atualizar_malha(&mut g, ctx) {
        st.fantasma_novo = true;
    }
    let mut aviso: Option<(String, bool)> = None;
    let mut gravar: Option<(fenkra_solidos::ParamEngrenagem, Option<PathBuf>)> = None;
    if let (Some(coroa), Ok(c)) = (salvar, &par) {
        gravar = Some((if coroa { c.coroa.clone() } else { c.pinhao.clone() }, st.dir()));
    }
    if inserir {
        let dir = st.dir();
        if dir.is_none() {
            aviso = Some((tr("Salve a montagem antes: as peças das engrenagens são gravadas na pasta dela").to_string(), true));
        } else {
            let modificada = st.modified;
            st.push_undo();
            match inserir_par_engrenagens(&mut st.asm, dir.as_deref(), &g.p, g.dentes_coroa) {
                Ok(rel) => {
                    st.solve();
                    aviso = Some((format!("{} · {} {} mm", tr("Par de engrenagens inserido"), tr("centros a"), fmt(rel.distancia_centros)), false));
                    g.msg = rel.avisos;
                }
                Err(e) => {
                    if let Some(antes) = st.undo.pop() {
                        st.asm = antes;
                    }
                    st.modified = modificada;
                    st.dirty = true;
                    g.msg = vec![e.clone()];
                    aviso = Some((e, true));
                }
            }
        }
    }
    let dir_peca = st.dir();
    let eixo_doc = salvar_eixo.then(|| fenkra_solidos::eixos_recursos::eixo_documento_com_recursos(&g.eixo, &g.recursos).map(|d| (d, if g.recursos.is_empty() { g.eixo.chave() } else { format!("{}-{}rec", g.eixo.chave(), g.recursos.len()) })));
    let chaveta_doc = salvar_chaveta.map(|(d, l)| fenkra_solidos::chaveta_documento(d, l).map(|doc| (doc, format!("chaveta-din6885a-d{d}-l{l}"))));
    st.gears_open = Some(g);
    if let Some((msg, erro)) = aviso {
        app.toast(msg, erro);
    }
    for r in [eixo_doc, chaveta_doc].into_iter().flatten() {
        match r {
            Ok((doc, nome)) => save_doc(app, &doc, &nome, dir_peca.clone()),
            Err(e) => app.toast(e, true),
        }
    }
    if let Some((p, dir)) = gravar {
        save_gear(app, &p, dir);
    }
}

#[cfg(test)]
mod testes_arvore {
    use super::*;

    #[test]
    fn copias_contadas_uma_vez_so() {
        let mut a = Assembly::new("A");
        let ids: Vec<Id> = (0..3).map(|_| a.add_component("CH-08", NodeKind::Part { path: "ch08.fkp".into() }, Placement::default(), None)).collect();
        let outra = a.add_component("Base", NodeKind::Part { path: "base.fkp".into() }, Placement::default(), None);
        let mut inst = std::collections::HashMap::new();
        inst.insert("ch08.fkp".to_string(), 3);
        inst.insert("base.fkp".to_string(), 1);
        let rot = |id: Id| rotulo_copias(&a.nodes, &inst, a.node(id).unwrap());
        assert_eq!(rot(ids[0]), "  ×3");
        assert_eq!(rot(ids[1]), "");
        assert_eq!(rot(ids[2]), "");
        assert_eq!(rot(outra), "");
    }
}
