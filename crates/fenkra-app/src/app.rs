// SPDX-License-Identifier: LGPL-2.1-or-later
//! Aplicativo: estado, layout e comandos.
//!
//! Layout (RF-UI-001): menu mínimo + abas de módulo + grupos de comandos (topo, lateral ou
//! flutuantes), árvore/projeto à esquerda com a sequência de comandos, painel do objeto selecionado
//! à direita, viewport no centro.

use crate::editor;
use crate::render::Viewport;
use crate::scene;
use crate::settings::{Dock, Settings, Theme, BACKGROUNDS};
use crate::toolbar::{self, Act};
use eframe::egui::{self, Color32, Rect, RichText};
use glam::Vec3;
use fenkra_core::*;
use fenkra_project::{DocState, Project};
use fenkra_solidos::{RecomputeResult, Status};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use crate::i18n::tr;

mod arvore;
mod coluna;
mod barras;
mod barras_soltas;
pub use barras::BANCADAS;
mod personaliza_abas;
mod personaliza_menu;
mod personaliza_janela;
mod personaliza_barra;
#[cfg(test)]
mod personaliza_app_testes;
pub use personaliza_menu::menu_do_comando;
mod diag;
mod gravar;
mod gerenciador;
mod roda_app;
mod demo_janelas;
mod demo_o1_solidos;
mod menu_principal;
mod painel_peca;
mod demo_pmi;
mod demo_estrutural;
mod demo_folha2d;
mod estado_doc;
mod corte3d_app;
mod exportar;
mod visualizacao;
mod controle_visual;
mod barra_vistas;
mod janelas;
mod docs_abertos;
pub(crate) use visualizacao::abrir_no_navegador;
mod importar;
mod features;
mod esc_sessao;
#[cfg(test)]
mod desselecionar_testes;
#[cfg(test)]
mod realce_fim_testes;
#[cfg(test)]
mod arvore_arraste_testes;
#[cfg(test)]
mod arvore_nivel_testes;
#[cfg(test)]
mod paineis_flutuam_testes;
#[cfg(test)]
mod abas_r3_testes;
#[cfg(test)]
mod vazios_r4_testes;
#[cfg(test)]
mod forma_espessada_testes;
mod lote;
mod plm;
pub(crate) use plm::medidas_do_resultado;
mod visualizador_plm;
pub(crate) use visualizador_plm::abrir_no_sistema;
mod arvore_produto_ui;
mod liberacao_ui;
mod polir;
mod projeto;
mod ramos_ui;
mod salvar;
use salvar::Acao;

/// Seleção na árvore / linha de tempo.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Sel {
    #[default]
    None,
    Part,
    Origin(OriginPlane),
    Ref(Id),
    Params,
    Collector(Id),
    Folder(Id),
    Feature(Id),
    /// anotação 3D (PMI) da peça
    Pmi(Id),
}

/// Documento que saiu de cena para uma peça da montagem ficar ativa, com os desfazer dele.
pub struct DocGuardado {
    open: OpenDoc,
    hist: crate::historico::Historico,
}

/// Documento aberto.
pub struct OpenDoc {
    pub doc: Document,
    /// id no projeto (se pertence a um)
    pub entry: Option<u64>,
    /// revisão congelada aberta somente para leitura
    pub frozen: Option<String>,
    pub file: Option<PathBuf>,
    pub modified: bool,
    /// ramo (B130) em que o documento está sendo editado; `None` = linha principal
    pub ramo: Option<String>,
}

pub struct DeleteDialog {
    pub target: Id,
    pub dependents: Vec<Id>,
    pub replacement: Option<Id>,
}

#[derive(PartialEq)]
enum LeftTab {
    Peca,
    Projeto,
}

/// Pedido de cálculo: (geração, documento, reconstruir do zero, qualidade da malha, malha de tela).
type PedidoCalculo = (u64, Document, bool, fenkra_core::QualidadeMalha, polir::Pedido);

struct Worker {
    fila: fenkra_core::trabalho::Fila<PedidoCalculo, (u64, RecomputeResult)>,
    /// controle do último pedido: é por ele que o Cancelar da barra de status para o cálculo
    ultimo: std::cell::RefCell<Option<fenkra_core::trabalho::Controle>>,
}

impl Worker {
    /// Recompute fora da thread da interface (RNF-001, B259). Um pedido novo cancela o que está em
    /// andamento (o kernel abandona a booleana ou a malha longa) e o resultado superado é descartado;
    /// o cache guarda só os comandos que terminaram, então o resultado final é o de um cálculo do zero.
    fn spawn(ctx: egui::Context) -> Self {
        let fila = fenkra_core::trabalho::Fila::nova(
            "recompute",
            // pedidos pulados passam adiante o "reconstruir do zero"
            |antes: PedidoCalculo, novo: PedidoCalculo| (novo.0, novo.1, novo.2 | antes.2, novo.3, novo.4),
            || {
                fenkra_kernel::reduzir_prioridade_da_thread();
                // cache entre cálculos: só refaz a partir do primeiro comando que mudou
                let mut cache = fenkra_solidos::Cache::default();
                Box::new(move |job: PedidoCalculo, ctl: &fenkra_core::trabalho::Controle| {
                    if job.2 {
                        cache = fenkra_solidos::Cache::default();
                    }
                    // outra qualidade só re-tessela: os comandos continuam no cache
                    cache.qualidade = job.3;
                    cache.polir.alvo = job.4.alvo;
                    cache.polir.agora = job.4.agora;
                    cache.leve = job.4.leve;
                    cache.cancelar = Some(ctl.bandeira());
                    // B566: segundo plano, sem resultado: deixa pronto o outro estado da chapa
                    if job.4.aquecer {
                        cache.leve = None;
                        fenkra_solidos::preaquecer_outro_estado(&job.1, &mut cache);
                        cache.cancelar = None;
                        return None;
                    }
                    cache.progresso = Some(ctl.clone());
                    let r = fenkra_solidos::recompute_cached(&job.1, &mut cache);
                    cache.cancelar = None;
                    cache.progresso = None;
                    Some((job.0, r))
                })
            },
            move || ctx.request_repaint(),
        );
        Worker { fila, ultimo: Default::default() }
    }

    fn enviar(&self, pedido: PedidoCalculo) {
        *self.ultimo.borrow_mut() = Some(self.fila.enviar(pedido));
    }

    /// Para o cálculo em andamento; o que já terminou fica no cache.
    fn cancelar(&self) {
        if let Some(c) = self.ultimo.borrow().as_ref() {
            c.cancelar();
        }
    }

    fn receber(&self) -> Option<(u64, RecomputeResult)> {
        self.fila.receber()
    }

    /// (comandos feitos, total) do cálculo em andamento.
    fn progresso(&self) -> Option<(u32, u32)> {
        self.fila.progresso()
    }
}

pub struct App {
    pub open: OpenDoc,
    pub project: Option<Project>,
    pub project_sel: Option<u64>,
    pub sel: Sel,
    pub result: Option<RecomputeResult>,
    pub delete_dialog: Option<DeleteDialog>,
    /// janela de publicações (o que outras peças podem importar)
    pub pub_open: bool,
    /// janela do estilo geral das anotações 3D
    pub pmi_style_open: bool,
    /// grupo da barra sendo arrastado para outra doca (fantasma animado até o encaixe)
    pub dock_drag: Option<DockDrag>,
    /// última posição do ponteiro (para começar o arraste de um grupo debaixo do cursor)
    pub ctx_pointer: Option<egui::Pos2>,
    /// repetição de pontos (e planos normais) ao longo de uma curva, em edição
    pub repeat: Option<Repeat>,
    /// janela de extração (simples/múltipla, propagação); `None` = fechada
    pub extract: Option<ExtractOpts>,
    /// últimas opções de extração usadas
    extract_last: ExtractOpts,
    /// texturas carregadas na GPU (arquivo, escala)
    tex_key: Vec<(String, f64)>,
    /// janela de automação (macros) e o registro da última execução
    macro_open: bool,
    macro_log: Vec<String>,
    /// janela "Personalizar comandos" e o grupo escolhido nela
    customize_open: bool,
    personaliza: personaliza_janela::EstadoPersonaliza,
    /// painel do gerenciador de salvamento e exportação (B378)
    gerenciador_aberto: bool,
    /// janela de importação de publicações e peça escolhida (nome, caminho, publicações)
    link_open: bool,
    link_src: Option<(String, String, Vec<(String, LinkedGeo)>)>,
    /// área de transferência da árvore de geometria: (item, recortado?)
    clip: Option<(Id, bool)>,
    /// reenquadrar a vista (suave) ao abrir um comando
    reframe_pending: bool,
    /// início da tela de carregamento
    splash_t0: Option<f64>,
    /// início da tela inicial (animações de entrada) e giro de cada cartão de exemplo
    start_t0: Option<f64>,
    card_spin: std::collections::HashMap<String, f32>,
    /// prévias 3D da tela inicial (exemplos e peças recentes)
    pub(crate) previews: crate::examples::PreviewCache,
    /// comando a abrir como ambiente (duplo clique na face)
    open_pending: Option<Id>,
    release_dialog: Option<(u64, String)>,
    worker: Worker,
    gen_sent: u64,
    gen_done: u64,
    pub viewport: Option<Viewport>,
    pub scene_dirty: bool,
    fit_pending: bool,
    enquadrar_abertura: crate::abertura::Enquadrar,
    hist: crate::historico::Historico,
    /// o documento foi trocado neste quadro: a diferença do fim do quadro não é edição (B362)
    doc_trocado: bool,
    /// diálogos de gravação (B65, B56)
    salvar: salvar::Estado,
    /// arquivo reimportado que mudou, esperando a escolha entre atualizar e derivar
    importacao_pendente: Option<importar::Pendente>,
    /// painel de importação, aberto só enquanto a pessoa decide
    importar_dialogo: Option<importar::Dialogo>,
    /// relatório da última importação, até a pessoa fechar
    importar_relatorio: Option<fenkra_conversor::Relatorio>,
    /// defeito do relatório realçado na viewport
    importar_defeito: Option<usize>,
    /// painel Features encontradas (B143), aberto só enquanto a pessoa analisa
    features: Option<features::Estado>,
    exportar_dialogo: Option<exportar::Dialogo>,
    visualizacao_dialogo: Option<visualizacao::Dialogo>,
    pub impressao: Option<crate::impressao_ui::Painel>,
    /// tela "Formatos suportados" aberta
    formatos_aberto: bool,
    lote_painel: Option<lote::Painel>,
    /// documento comparado, rótulo da revisão e o que mudou desde ela (B279)
    comparacao: Option<(u64, String, fenkra_project::estado_doc::Diferencas)>,
    /// diagnóstico e pais/filhos (B69)
    diag: diag::Estado,
    /// "Selecionar outro": ciclo de candidatos sob o ponteiro com Alt + roda (B95)
    selecao_ciclo: crate::selecao::Estado,
    /// laço, espelho do conjunto na cena e avanço pelo menu (B95)
    selecao_extra: crate::selecao::Extra,
    /// mouse 3D (B322): estado do aparelho; vazio e inerte sem aparelho
    mouse3d: crate::mouse3d::Mouse3d,
    last_edit: f64,
    toasts: Vec<(String, f64, bool)>,
    /// motivos pelos quais o modo leve é sugerido, até a pessoa responder (B236)
    sugestao_leve: Option<Vec<crate::perfil::Motivo>>,
    /// relatório de falha da sessão anterior esperando a decisão da pessoa (B309)
    relatorio_pendente: Option<String>,
    /// último teto de fios do malhador entregue ao kernel
    fios_malhador: Option<Option<usize>>,
    left: LeftTab,
    pub settings: Settings,
    settings_open: bool,
    /// tela Sobre (versão, licença e créditos)
    about_open: bool,
    /// curso, mapa de macroprocessos e pergunta "de onde você vem?" (B323, B324, B325)
    curso_ui: crate::curso_ui::CursoUi,
    /// busca de comandos (Ctrl+K, B60)
    busca_cmd: crate::ajuda_cmd::Busca,
    /// ambiente de ocultos: mostra só o que está oculto (para reexibir)
    pub hidden_env: bool,
    /// sketch cuja vista deve ser alinhada quando o resultado chegar
    align_pending: Option<Id>,
    /// sketch em edição interativa
    pub sketch: Option<crate::sketch_ui::SketchEdit>,
    begin_sketch_pending: Option<Id>,
    /// seleção na viewport (faces, arestas, vértices, planos)
    pub picks: Vec<crate::picking::Pick>,
    /// estado da bancada Forma livre
    pub forma: crate::forma_ui::Estado,
    /// B438: o cubo de vistas que se prende na peça
    pub compasso: crate::compasso::Compasso,
    /// B509: comando Medir aberto (paquímetro)
    pub medir: Option<crate::medir_ui::Medir>,
    /// B611: corte 3D da vista
    pub corte3d: crate::corte3d::Corte3d,
    /// B617: último comando, para o Enter repetir
    pub repetir: crate::repetir::Repetir,
    pub(crate) hover_pick: Option<crate::picking::Pick>,
    /// já passou da tela inicial
    pub(crate) started: bool,
    /// a tela inicial foi aberta pelo menu (há trabalho aberto para onde voltar)
    inicio_pelo_menu: bool,
    /// comando aberto em edição (ambiente com Concluir/Cancelar)
    pub session: Option<Session>,
    /// desenvolvimento: comando a abrir como novo quando a peça terminar de calcular
    demo_previa: Option<crate::previa::DemoPrevia>,
    /// desenvolvimento: gravação de roteiro de mídia de ajuda (B257)
    gravador: Option<gravar::Gravador>,
    gravar_caso: Option<FeatureKind>,
    /// roda de comandos (B256)
    roda: crate::roda::Roda,
    /// novo sketch esperando o clique no plano/face
    pub sketch_wait_plane: bool,
    /// B59: modo Scan ligado, com a posição da barra de fim de peça a que ele volta
    pub scan_volta: Option<usize>,
    /// árvore aberta ao lado do painel do comando
    /// área sob a barra superior, onde a viewport e os painéis ficam
    pub area_util: Rect,
    /// zoom, deslocamento e localizar da árvore
    pub arvore: crate::tree_ui::VistaArvore,
    /// a roda do mouse rola a árvore neste quadro, não o modelo
    pub arvore_com_roda: bool,
    /// início da seleção em caixa (Ctrl + arrastar) na viewport
    box_start: Option<egui::Pos2>,
    /// elemento sob o mouse no clique direito da viewport (menu de contexto do 3D)
    ctx_pick: Option<crate::picking::Pick>,
    /// ações escolhidas no menu de contexto do 3D (aplicadas depois da viewport)
    ctx_actions: Vec<TreeAction>,
    /// comandos desatualizados (calculado a cada quadro para a árvore)
    stale_set: std::cell::RefCell<(bool, std::collections::HashSet<Id>)>,
    /// seletor de vistas (tecla Espaço)
    view_menu: bool,
    new_view_name: String,
    /// direção escolhida no cubo, aplicada à câmera no fim do quadro
    view_choice: Option<Vec3>,
    /// item sob o mouse na árvore (realce dinâmico na viewport)
    hover_item: Option<Id>,
    /// B608: o que a última montagem da cena 3D acendeu (a prova de que nada fica aceso)
    ultimos_realces: Vec<Id>,
    /// B608: o recurso recém-concluído, marcado como atual só na árvore (o 3D não acende)
    recem: Option<Id>,
    /// B608: um comando acabou de fechar; a linha da árvore que reaparece sob o mouse não acende
    fim_de_comando: bool,
    arvore_parada: Option<egui::Pos2>,
    hover_now: std::cell::Cell<Option<Id>>,
    /// multisseleção na árvore (Ctrl soma/tira, Shift faixa) e a ordem das linhas desenhadas
    pub multi: std::cell::RefCell<Vec<Id>>,
    /// B490: linhas destacadas e multiedição do coletor de membros
    pub(crate) coletor: crate::st_coletor_ui::Estado,
    tree_order: std::cell::RefCell<Vec<Id>>,
    multi_anchor: std::cell::Cell<Option<Id>>,
    last_order: std::cell::RefCell<Vec<Id>>,
    /// item sendo renomeado na própria árvore (F2)
    renaming: Option<Id>,
    /// janela de propriedades gráficas aberta para este alvo
    pub props_target: Option<AppTarget>,
    /// página da janela de configurações
    settings_page: usize,
    /// documento do último pedido de cálculo e do último resultado (para marcar o que está desatualizado)
    sent_doc: Option<Document>,
    result_doc: Option<Document>,
    /// qualidade da malha enviada ao cálculo (a das configurações no último quadro)
    qualidade_malha: fenkra_core::QualidadeMalha,
    /// malha de tela: o que a vista já pediu (B346)
    polir: polir::Polidor,
    /// início da varredura visual da árvore após um cálculo (comando a comando)
    sweep_t0: f64,
    /// assistente de referências quebradas
    pub(crate) wizard_open: bool,
    /// B532: o assistente de reparo abre recolhido (só o aviso); um clique expande
    pub(crate) wizard_recolhido: bool,
    /// B528: janela de confirmação de apagar todos os itens com erro (os ids que serão apagados)
    pub(crate) apagar_erros: Option<Vec<Id>>,
    errors_prev: usize,
    /// B517: entradas que o filete entre superfícies ou a junção já esconderam, por comando
    entradas_ocultas: std::collections::HashMap<Id, Vec<Id>>,
    /// link sendo religado pelo assistente (a janela de importação vira "religar")
    relink_ext: Option<Id>,
    /// montagem aberta (bancada Montagem)
    pub asm: Option<crate::asm_ui::AsmState>,
    /// janela de parâmetros de chapa
    sheet_open: bool,
    /// B304: fração mostrada pela animação de dobrar (o documento continua no estado dele)
    pub(crate) chapa_anim: Option<f64>,
    /// anotação 3D esperando seleções
    pub pmi_pending: Option<u8>,
    /// anotação realçada (1 clique): ela e o que ela marca ficam em destaque, sem abrir a edição
    pub pmi_focus: Option<Id>,
    /// desenho 2D aberto (bancada Desenho)
    pub dwg: Option<crate::dwg_ui::DwgState>,
    /// janelas do estrutural: biblioteca de perfis e lista de corte
    pub st_lib_open: bool,
    pub st_cut_open: bool,
    /// B37: janela dos cantos da estrutura, canto escolhido (ponto) e cantos lidos no último quadro
    pub st_cantos_open: bool,
    /// B136: comando Escada e guarda-corpo aberto
    pub st_acesso_open: bool,
    /// B50: resumo de confirmação do Gerar montagem (aberto até Confirmar ou Cancelar)
    pub st_asm_resumo: Option<crate::st_montagem_ui::Resumo>,
    pub st_cantos_sel: Option<[f64; 3]>,
    pub st_cantos: Vec<fenkra_solidos::st_cantos::Canto>,
    pub st_lib_sel: usize,
    /// B79: linhas de membro que não geraram sólido (contorno vermelho e motivo no 3D)
    pub st_falhas: Vec<fenkra_solidos::MemberFailure>,
    /// B80: comandos da linha da lista de corte sob o mouse ou clicada (realçados no 3D)
    pub st_cut_hi: Vec<Id>,
    /// B363: documentos abertos em abas (os de fundo e a ordem da barra)
    documentos: docs_abertos::Documentos,
    /// B520: pincel de aparência (a amostra vale entre os documentos abertos)
    pub pincel: crate::pincel_aparencia::Pincel,
    /// B554: comando preso por duplo clique, a sessão dele e o pedido de reabrir no próximo quadro
    pub preso: crate::preso::Preso,
    pub preso_sessao: Option<Id>,
    pub reabrir_preso: Option<Cmd>,
    pub reabrindo: bool,
}

/// Edição de um comando como "ambiente": só termina com Concluir (mantém) ou Cancelar (desfaz).
pub struct Session {
    pub id: Id,
    pub snapshot: Document,
    pub is_new: bool,
    /// corpos como estavam ao abrir o comando: ficam por baixo da prévia que refaz o corpo inteiro
    pub corpos_antes: Vec<crate::previa::CorpoBase>,
    /// última prévia que o cálculo aceitou: fica na tela enquanto o valor atual falha (B246)
    pub ultima_valida: Vec<crate::render::MeshVertex>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let mut settings = Settings::load();
        // B211: a pasta do LibreDWG chega ao conversor e ao processo filho pela variável
        crate::config_externos::aplicar(&settings);
        crate::theme::reload_user();
        // desenvolvimento: FENKRA_DEMO_TEMA=<nome> usa esse tema (sem gravar)
        if let Some(t) = std::env::var("FENKRA_DEMO_TEMA").ok().or_else(gravar::tema).and_then(|n| crate::theme::find(&n)) {
            settings.theme_name = t.name.clone();
            settings.bg_top = t.bg_top;
            settings.bg_bottom = t.bg_bottom;
            settings.menu_theme = 4;
        }
        settings.apply(&cc.egui_ctx);
        let mut viewport = cc.wgpu_render_state.as_ref().map(Viewport::new);
        if let Some(v) = viewport.as_mut() {
            v.camera.ortho = settings.ortho;
        }
        let mut app = App {
            open: OpenDoc { doc: fenkra_solidos::example_document(), entry: None, frozen: None, file: None, modified: false, ramo: None },
            project: None,
            project_sel: None,
            sel: Sel::None,
            result: None,
            delete_dialog: None,
            pub_open: false,
            pmi_style_open: false,
            dock_drag: None,
            ctx_pointer: None,
            repeat: None,
            extract: None,
            extract_last: ExtractOpts::default(),
            open_pending: None,
            doc_trocado: false,
            splash_t0: None,
            start_t0: None,
            card_spin: Default::default(),
            previews: Default::default(),
            reframe_pending: false,
            clip: None,
            link_open: false,
            customize_open: false,
            gerenciador_aberto: false,
            macro_open: false,
            tex_key: vec![],
            macro_log: vec![],
            personaliza: Default::default(),
            link_src: None,
            release_dialog: None,
            worker: Worker::spawn(cc.egui_ctx.clone()),
            gen_sent: 0,
            gen_done: 0,
            qualidade_malha: settings.graficos.qualidade(),
            polir: Default::default(),
            viewport,
            scene_dirty: true,
            fit_pending: true,
            enquadrar_abertura: Default::default(),
            hist: crate::historico::Historico::new(settings.historico_mb),
            salvar: Default::default(),
            importacao_pendente: None,
            importar_dialogo: None,
            importar_relatorio: None,
            importar_defeito: None,
            features: None,
            exportar_dialogo: None,
            visualizacao_dialogo: None,
            impressao: None,
            formatos_aberto: false,
            lote_painel: None,
            comparacao: None,
            diag: Default::default(),
            selecao_ciclo: Default::default(),
            selecao_extra: Default::default(),
            mouse3d: Default::default(),
            last_edit: -10.,
            toasts: vec![],
            sugestao_leve: None,
            relatorio_pendente: if std::env::vars().any(|(k, _)| k.starts_with("FENKRA_DEMO")) { None } else { crate::relatorio::ler_pendente() },
            fios_malhador: None,
            left: LeftTab::Peca,
            settings,
            settings_open: false,
            about_open: false,
            curso_ui: crate::curso_ui::CursoUi::do_ambiente(),
            busca_cmd: Default::default(),
            hidden_env: false,
            align_pending: None,
            sketch: None,
            begin_sketch_pending: None,
            picks: vec![],
            forma: Default::default(),
            hover_pick: None,
            started: false,
            inicio_pelo_menu: false,
            session: None,
            demo_previa: None,
            gravador: gravar::Gravador::de_ambiente(),
            gravar_caso: None,
            roda: Default::default(),
            view_menu: false,
            new_view_name: String::new(),
            view_choice: None,
            compasso: crate::compasso::Compasso::novo(),
            medir: None,
            corte3d: Default::default(),
            repetir: Default::default(),
            hover_item: None,
            ultimos_realces: vec![],
            recem: None,
            fim_de_comando: false,
            arvore_parada: None,
            hover_now: std::cell::Cell::new(None),
            multi: Default::default(),
            coletor: Default::default(),
            tree_order: Default::default(),
            multi_anchor: std::cell::Cell::new(None),
            last_order: Default::default(),
            renaming: None,
            props_target: None,
            settings_page: 0,
            sent_doc: None,
            result_doc: None,
            sweep_t0: -10.,
            wizard_open: false,
            wizard_recolhido: false,
            apagar_erros: None,
            errors_prev: 0,
            entradas_ocultas: std::collections::HashMap::new(),
            relink_ext: None,
            asm: None,
            sheet_open: false,
            chapa_anim: None,
            pmi_pending: None,
            pmi_focus: None,
            sketch_wait_plane: false,
            scan_volta: None,
            area_util: Rect::NOTHING,
            arvore: crate::tree_ui::VistaArvore::default(),
            arvore_com_roda: false,
            box_start: None,
            ctx_pick: None,
            ctx_actions: vec![],
            stale_set: Default::default(),
            dwg: None,
            st_lib_open: false,
            st_cut_open: false,
            st_cantos_open: false,
            st_acesso_open: std::env::var("FENKRA_DEMO_ACESSO").is_ok(),
            st_asm_resumo: None,
            st_cantos_sel: None,
            st_cantos: vec![],
            st_falhas: vec![],
            st_cut_hi: vec![],
            st_lib_sel: 0,
            documentos: Default::default(),
            pincel: Default::default(),
            preso: Default::default(),
            preso_sessao: None,
            reabrir_preso: None,
            reabrindo: false,
        };
        app.started = !app.settings.show_start;
        // desenvolvimento: FENKRA_DEMO_EXEMPLO=<n> abre o exemplo n da tela inicial
        if let Some(e) = std::env::var("FENKRA_DEMO_EXEMPLO").ok().and_then(|n| n.parse::<usize>().ok()).and_then(|n| crate::examples::all().into_iter().nth(n)) {
            app.load_doc(e.doc, None, None);
            app.settings.bench = e.bench;
            app.started = true;
        }
        // desenvolvimento: FENKRA_DEMO_SIMULACAO=<caso> abre a bancada Simulação com o suporte de exemplo
        if std::env::var("FENKRA_DEMO_SIMULACAO").is_ok() {
            app.load_doc(crate::simulacao::suporte(), None, None);
            app.settings.bench = crate::settings::Bench::Simulacao;
            app.started = true;
        }
        // desenvolvimento: FENKRA_DEMO_ESCOAMENTO=<caso> abre o escoamento com o bocal de exemplo
        if std::env::var("FENKRA_DEMO_ESCOAMENTO").is_ok() {
            app.load_doc(crate::escoamento_ui::bocal(), None, None);
            app.settings.bench = crate::settings::Bench::Simulacao;
            app.started = true;
        }
        // desenvolvimento: FENKRA_DEMO_INICIO=1 mostra a tela inicial
        if std::env::var("FENKRA_DEMO_INICIO").is_ok() {
            app.started = false;
        }
        // desenvolvimento: FENKRA_ABRIR_SKETCH=<nome> abre esse sketch em edição ao iniciar
        if let Ok(name) = std::env::var("FENKRA_ABRIR_SKETCH") {
            app.begin_sketch_pending = app.open.doc.features.iter().find(|f| f.name == name).map(|f| f.id);
            app.started = true;
        }
        // desenvolvimento: FENKRA_TEXTURA=<imagem> aplica a imagem como textura na peça
        if let Ok(p) = std::env::var("FENKRA_TEXTURA") {
            app.open.doc.textures.push(TextureRef { name: "teste".into(), path: p, scale: 40. });
            app.open.doc.appearance = Some(Appearance { color: [255, 255, 255], finish: Finish::Acetinado, texture: Some(0) });
        }
        // desenvolvimento: FENKRA_EN=1 mostra a interface em inglês (sem gravar a configuração)
        if std::env::var("FENKRA_EN").is_ok() {
            app.settings.english = true;
        }
        // desenvolvimento: FENKRA_DEMO_LEVE=1 mostra a sugestão do modo leve; FENKRA_DEMO_RELATORIO=1, um relatório de exemplo
        if std::env::var("FENKRA_DEMO_LEVE").is_ok() {
            app.sugestao_leve = Some(vec![crate::perfil::Motivo::Software, crate::perfil::Motivo::Memoria]);
            app.started = true;
        }
        if std::env::var("FENKRA_DEMO_RELATORIO").is_ok() {
            app.relatorio_pendente = Some(crate::relatorio::montar("índice fora do limite", "crates/exemplo/src/x.rs:10", "main", "(pilha de exemplo)", crate::perfil::medido().as_ref(), "[1] inicio: Fenkra | args [\"arquivo-da-pessoa.fenkra\"] | WGPU_BACKEND None
[2] adaptador: exemplo"));
            app.started = true;
        }
        // desenvolvimento: FENKRA_DEMO_EXPORTAR=iges abre o painel de exportação nesse formato
        if let Ok(f) = std::env::var("FENKRA_DEMO_EXPORTAR") {
            let formato = fenkra_conversor::Formato::TODOS.into_iter().find(|q| q.extensoes().contains(&f.as_str()));
            app.abrir_painel_exportar(formato.unwrap_or(fenkra_conversor::Formato::Step));
            app.started = true;
        }
        // desenvolvimento: FENKRA_DEMO_VISUALIZACAO=1 abre o painel de exportar visualização (B365)
        if std::env::var("FENKRA_DEMO_VISUALIZACAO").is_ok() {
            app.exportar_visualizacao(false);
            app.started = true;
        }
        // desenvolvimento: FENKRA_DEMO_FORMATOS=1 abre a matriz; FENKRA_DEMO_LOTE=<pasta>, um lote já simulado
        if std::env::var("FENKRA_DEMO_FORMATOS").is_ok() {
            app.abrir_formatos();
        }
        if let Ok(pasta) = std::env::var("FENKRA_DEMO_LOTE") {
            app.demo_lote(pasta.into());
        }
        // desenvolvimento: FENKRA_DEMO_IMPORTAR=<arquivo> abre o painel de importação com esse arquivo
        if let Ok(arquivo) = std::env::var("FENKRA_DEMO_IMPORTAR") {
            app.abrir_painel_importar(arquivo.into());
            app.started = true;
        }
        // desenvolvimento: FENKRA_DEMO_FEATURES=1 (ou um número, ou converter) abre uma placa importada com o painel
        if let Ok(modo) = std::env::var("FENKRA_DEMO_FEATURES") {
            app.demo_features(&modo);
        }
        // desenvolvimento: FENKRA_DEMO_PROJETO=1 abre um projeto de exemplo; =comparar já mostra a comparação
        if let Ok(modo) = std::env::var("FENKRA_DEMO_PROJETO") {
            // B364: `arvore` abre o kart de exemplo com a árvore do produto
            if modo == "arvore" {
                app.demo_arvore_produto();
            } else if modo == "liberacao" {
                // B141: pedido aprovado com aviso emitido, outro aberto, e a janela Mudanças e liberação
                app.demo_liberacao();
            } else {
                app.demo_projeto(modo == "comparar");
            }
            // B214: `versoes` abre a janela Comparar versões (v1 ↔ v2), com o estado de cada versão
            if modo == "versoes" {
                if let Some(id) = app.project_sel {
                    app.abrir_comparacao(&cc.egui_ctx, id, 1, 2);
                }
            }
        }
        // desenvolvimento: FENKRA_DEMO_DESEMPENHO=1 abre as configurações na seção Desempenho, com o contador ligado
        if std::env::var("FENKRA_DEMO_DESEMPENHO").is_ok() {
            app.settings_open = true;
            app.settings_page = 4;
            app.settings.contador_fps = true;
            app.started = true;
        }
        // desenvolvimento: FENKRA_DEMO_EXTERNOS=1 abre as configurações em Programas externos (B211)
        if std::env::var("FENKRA_DEMO_EXTERNOS").is_ok() {
            app.settings_open = true;
            app.settings_page = 10;
            app.started = true;
        }
        // desenvolvimento: FENKRA_AJUSTES=1 abre as configurações ao iniciar
        if std::env::var("FENKRA_AJUSTES").is_ok() {
            app.settings_open = true;
            app.started = true;
        }
        // desenvolvimento: FENKRA_BANCADA=sup abre na bancada de Superfícies; FENKRA_EXIBIR=zebra|curvatura
        // muda o modo de exibição; FENKRA_DEMO_SUP=1 acrescenta superfícies de exemplo
        if std::env::var("FENKRA_BANCADA").is_ok_and(|v| v.starts_with("sup")) {
            app.settings.bench = crate::settings::Bench::Superficies;
            app.started = true;
        }
        match std::env::var("FENKRA_EXIBIR").as_deref() {
            Ok("sombreado") => app.settings.display = crate::render::DisplayMode::Sombreado,
            Ok("render") => app.settings.display = crate::render::DisplayMode::SemiRenderizado,
            Ok("zebra") => app.settings.display = crate::render::DisplayMode::Zebra,
            Ok("curvatura") => app.settings.display = crate::render::DisplayMode::Curvatura,
            Ok("inclinacao") => app.settings.display = crate::render::DisplayMode::Inclinacao,
            Ok("isofotas") => app.settings.display = crate::render::DisplayMode::Isofotas,
            Ok("dfm") => app.settings.display = crate::render::DisplayMode::Dfm,
            _ => {}
        }
        // B180: FENKRA_DEMO_ANALISE ajusta zebra, isofotas, curvatura e o plano de corte
        if let Ok(v) = std::env::var("FENKRA_DEMO_ANALISE") {
            crate::sup_qualidade::demo(&v, &mut app.settings);
        }
        // desenvolvimento: FENKRA_DEMO_POLIMENTO=<caso> abre uma peça de prova do polimento (B346)
        if let Some(q) = crate::demo_polimento::qualidade() {
            app.settings.graficos.preset = fenkra_core::PresetMalha::Personalizada;
            app.settings.graficos.livre = q;
            app.qualidade_malha = q;
        }
        if let Ok(caso) = std::env::var("FENKRA_DEMO_POLIMENTO") {
            app.load_doc(crate::demo_polimento::documento(&caso), None, None);
            app.started = true;
        }
        if std::env::var("FENKRA_DEMO_SUP").is_ok() {
            let d = &mut app.open.doc;
            let s = |x: &str| x.to_string();
            d.add_geometry(RefKind::SurfSphere { center: PointRef::Fixed([0., 0., 40.]), radius: s("15") });
            let la = d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed([40., 0., 0.]), b: PointRef::Fixed([40., 40., 0.]), start: s("0"), end: s("0") });
            let lb = d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed([70., 0., 20.]), b: PointRef::Fixed([70., 40., 20.]), start: s("0"), end: s("0") });
            let fa = d.add_geometry(RefKind::SurfExtrude { curve: CurveRef::Ref(la), dir: AxisRef::Origin(OriginAxis::X), length: s("-20"), length2: "0".into(), until: None, until2: None, mais: vec![] });
            let fb = d.add_geometry(RefKind::SurfExtrude { curve: CurveRef::Ref(lb), dir: AxisRef::Origin(OriginAxis::X), length: s("20"), length2: "0".into(), until: None, until2: None, mais: vec![] });
            d.add_geometry(RefKind::SurfBlend { a: CurveRef::Ref(la), sa: Some(SurfRef::Ref(fa)), b: CurveRef::Ref(lb), sb: Some(SurfRef::Ref(fb)), cont: Continuity::G2, tension: s("1"), tension2: None });
            d.add_geometry(RefKind::SurfCylinder { point: PointRef::Fixed([-40., 0., 0.]), dir: AxisRef::Origin(OriginAxis::Z), radius: s("12"), start: s("0"), end: s("50") });
            app.started = true;
        }
        // desenvolvimento: FENKRA_DEMO_ASM=1 monta duas placas de exemplo (contato face a face) e abre a Montagem
        if std::env::var("FENKRA_DEMO_ASM").is_ok() {
            let dir = std::env::temp_dir().join("fenkra_demo_montagem");
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(dir.join("placa.fkp"), fenkra_solidos::example_document().to_json());
            let mut a = fenkra_montagem::Assembly::new("Conjunto de exemplo");
            use fenkra_montagem::{NodeKind, Placement};
            let g = a.add_group("Placas", None);
            a.add_component("Placa base", NodeKind::Part { path: "placa.fkp".into() }, Placement::default(), Some(g));
            a.add_component("Placa de cima", NodeKind::Part { path: "placa.fkp".into() }, Placement { origin: [140., 20., 30.], ..Default::default() }, Some(g));
            if std::env::var("FENKRA_DEMO_ASM").is_ok_and(|v| v == "mec") {
                // mecanismo: a placa de cima gira em torno do furo (48, 24) da base
                use fenkra_montagem::kin::{JFrame, JRef, JointKind};
                let ids: Vec<fenkra_core::Id> = a.nodes.iter().filter(|n| !matches!(n.kind, NodeKind::Group)).map(|n| n.id).collect();
                a.node_mut(ids[1]).unwrap().placement.origin = [0., 0., 12.];
                let fr = JFrame::from_axis([48., 24., 0.], [0., 0., 1.]);
                let j = a.add_joint(JointKind::Revolute, JRef { comp: ids[0], frame: fr }, JRef { comp: ids[1], frame: fr });
                a.joints.iter_mut().find(|x| x.id == j).unwrap().drive_angle = Some("90*t".into());
            }
            let f = dir.join("conjunto.fka");
            let _ = std::fs::write(&f, a.to_json());
            let mut stt = crate::asm_ui::AsmState::new(a, Some(f));
            stt.sim_open = stt.asm.joints.len() > 0;
            crate::asm_cmd::demo(&mut stt, &std::env::var("FENKRA_DEMO_ASM").unwrap_or_default());
            app.asm = Some(stt);
            app.settings.bench = crate::settings::Bench::Montagem;
            // B445: aviso da peça de fora do projeto, com o projeto e a pasta externa montados
            if std::env::var("FENKRA_DEMO_ASM").is_ok_and(|v| v == "inserir_fora") {
                crate::asm_inserir_projeto::demo(&mut app);
            }
            app.started = true;
        }
        if let Ok(v) = std::env::var("FENKRA_DEMO_CORTE3D") {
            app.corte3d_demo(&v);
        }
        // desenvolvimento (B579): FENKRA_DEMO_DEFORMACAO=1 liga "Mostrar deformação" (a aba curva vem pintada)
        if std::env::var("FENKRA_DEMO_DEFORMACAO").is_ok() {
            app.settings.mostrar_deformacao = true;
        }
        // desenvolvimento: FENKRA_DEMO_CHAPA=1 abre uma peça de chapa de exemplo na bancada Chapa
        if std::env::var("FENKRA_DEMO_CHAPA").is_ok() {
            let s = |x: &str| x.to_string();
            let mut d = Document::new("Suporte de chapa");
            d.sheet = Some(SheetParams { thickness: s("2"), radius: s("2"), k: s("0.44"), flat: std::env::var("FENKRA_DEMO_CHAPA").is_ok_and(|v| v == "plana"), ..Default::default() });
            let mut data = SketchData::default();
            {
                let mut n = 9_000_000u64;
                let mut al = || {
                    n += 1;
                    Id(n)
                };
                data.add_rect(&mut al, [0., 0.], [100., 60.], false);
            }
            let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
            d.add_feature(FeatureKind::SmWall(SmWall { sketch: sk, reverse: false, offset: String::new(), mid: false, surface: None }));
            d.add_feature(FeatureKind::SmFlange(SmFlange { edge: [100., 30., 2.], length: s("25"), angle: s("90"), radius: None, off1: s("8"), off2: s("8"), flip: false, relief: Some(s("3")), relief_kind: 0, side: 0, miter: false, min_gap: true, edge_key: None }));
            d.add_feature(FeatureKind::SmHem(SmHem { edge: [0., 30., 2.], length: s("8"), gap: s("0"), flip: false, kind: 0, edge_key: None }));
            if std::env::var("FENKRA_DEMO_CHAPA").is_ok_and(|v| v == "linha") {
                d.add_feature(FeatureKind::SmLouver(SmLouver { a: [60., 15., 2.], b: [60., 45., 2.], width: s("12"), height: s("5"), flip: false, down: false }));
                d.add_feature(FeatureKind::SmBend(SmBend { a: [20., 0., 2.], b: [20., 60., 2.], angle: s("45"), radius: None, flip: false, down: false, sketch: None, position: 0, cega: None }));
            }
            // variantes de capa para as capturas dos comandos de chapa (B283, B284, B293, B35, B31)
            let variante = std::env::var("FENKRA_DEMO_CHAPA").unwrap_or_default();
            let mut abre_janela = false;
            match variante.as_str() {
                // janela de estilos com um estilo escolhido e um campo sobrescrito
                "estilos" => {
                    if let Some(sp) = d.sheet.as_mut() {
                        sp.radius = s("1.15*espessura");
                    }
                    d.salva_estilo_chapa("Aço leve 2 mm");
                    if let Some(sp) = d.sheet.as_mut() {
                        sp.k = s("0.40");
                        sp.overrides.push(s("k"));
                    }
                    abre_janela = true;
                }
                // aba por laço: quatro abas com mitra a partir de uma aresta
                "laco" => {
                    d.features.truncate(2);
                    let mut f = SmFlangeLoop { edges: vec![[100., 30., 2.]], edge_keys: vec![], loop_all: true, extent: ExtensaoAba::Inteira, invert: false, length: s("20"), angle: s("90"), radius: None, flip: false, side: 0, miter: true, relief: None, relief_kind: 0, seguir: false };
                    d.add_feature(FeatureKind::SmFlangeLoop(f));
                }
                // fechamento de canto entre duas abas (B293); o tipo vem de FENKRA_DEMO_CANTO
                "canto" => {
                    d.features.truncate(2);
                    for e in [[100., 30., 2.], [50., 60., 2.]] {
                        d.add_feature(FeatureKind::SmFlange(SmFlange { edge: e, length: s("22"), angle: s("90"), radius: None, off1: s("0"), off2: s("0"), flip: false, relief: None, relief_kind: 0, side: 0, miter: false, min_gap: true, edge_key: None }));
                    }
                    let tipo = std::env::var("FENKRA_DEMO_CANTO").ok().and_then(|v| v.parse().ok()).unwrap_or(1u8);
                    let id = d.add_feature(FeatureKind::SmCornerClose(SmCornerClose { at: [100., 60., 2.], kind: tipo, gap: s("0.6"), ratio: s("1"), narrow: false, propagate: false, invert: false, relief_kind: 0, relief_size: String::new() }));
                    d.feature_mut(id).map(|f| f.name = "FechaCanto".into());
                }
                // comando de aba unificado (B31): a aba de aresta com o painel em quatro seções
                "aba" | "abaerro" => {
                    d.features.truncate(2);
                    let erro = variante == "abaerro";
                    let id = d.add_feature(FeatureKind::SmFlange(SmFlange { edge: [100., 30., 2.], length: s(if erro { "-5" } else { "25" }), angle: s(if erro { "200" } else { "90" }), radius: Some(s("1.5*espessura")), off1: s("8"), off2: s("8"), flip: false, relief: Some(s("3")), relief_kind: 0, side: 0, miter: false, min_gap: true, edge_key: None }));
                    d.feature_mut(id).map(|f| f.name = "AbaUnificada".into());
                    // FENKRA_DEMO_MODO=2, 3 ou 4: a mesma aba trocada para curva, perfil ou superfície
                    if let Some(m) = std::env::var("FENKRA_DEMO_MODO").ok().and_then(|v| v.parse::<usize>().ok()).and_then(|i| fenkra_core::aba_unif::MODOS_ABA.get(i).copied()) {
                        if let Some(f) = d.feature_mut(id) {
                            if let Some(novo) = fenkra_core::aba_unif::converter_aba(&f.kind, m) {
                                f.kind = novo;
                            }
                        }
                    }
                }
                // desdobrar parcial (B35): uma das duas abas planificada
                "parcial" => {
                    d.features.truncate(2);
                    let a1 = d.add_feature(FeatureKind::SmFlange(SmFlange { edge: [100., 30., 2.], length: s("25"), angle: s("90"), radius: None, off1: s("0"), off2: s("0"), flip: false, relief: None, relief_kind: 0, side: 0, miter: false, min_gap: true, edge_key: None }));
                    let a2 = d.add_feature(FeatureKind::SmFlange(SmFlange { edge: [0., 30., 2.], length: s("25"), angle: s("90"), radius: None, off1: s("0"), off2: s("0"), flip: false, relief: None, relief_kind: 0, side: 0, miter: false, min_gap: true, edge_key: None }));
                    let _ = a1;
                    d.add_feature(FeatureKind::SmUnfoldPartial(SmUnfoldPartial { features: vec![a2], refold: false }));
                }
                // converter em chapa (B35): o corpo dobrado reconhecido
                "converter" => {
                    d.features.truncate(2);
                    d.add_feature(FeatureKind::SmFlange(SmFlange { edge: [100., 30., 2.], length: s("25"), angle: s("90"), radius: None, off1: s("0"), off2: s("0"), flip: false, relief: None, relief_kind: 0, side: 0, miter: false, min_gap: true, edge_key: None }));
                    let id = d.add_feature(FeatureKind::SmConvert(SmConvert { face: [50., 30., 2.], thickness: String::new(), open_faces: vec![], solido: false }));
                    d.feature_mut(id).map(|f| f.name = "ConverterEmChapa".into());
                }
                // converter em chapa sobre um canal de fora, sem comando de chapa (B35): o mapa de
                // dobras e, com FENKRA_DEMO_PLANA=1, o corpo desdobrado
                "canal" => d = crate::demo_chapa::canal_convertido(std::env::var("FENKRA_DEMO_PLANA").is_ok()),
                // B304: janela de chapa aberta com o controle de dobrar em FENKRA_DEMO_DOBRA_PCT
                // (50 se faltar) e a ordem de dobra editada: a bainha antes da aba, as duas no 1
                // com FENKRA_DEMO_ORDEM=repetida
                "animada" => {
                    let pct: f64 = std::env::var("FENKRA_DEMO_DOBRA_PCT").ok().and_then(|v| v.parse().ok()).unwrap_or(50.);
                    let (aba, bainha) = (d.features[2].id, d.features[3].id);
                    if let Some(sp) = d.sheet.as_mut() {
                        let repetida = std::env::var("FENKRA_DEMO_ORDEM").is_ok_and(|v| v == "repetida");
                        sp.define_ordem(bainha, 0, 1);
                        sp.define_ordem(aba, 0, if repetida { 1 } else { 2 });
                        sp.flat = pct >= 100.;
                    }
                    if pct > 0. && pct < 100. {
                        cc.egui_ctx.data_mut(|m| m.insert_temp(egui::Id::new("chapa_anim_pedido"), pct));
                    }
                    abre_janela = true;
                }
                // B35: aba entre perfis (funil); com FENKRA_DEMO_PLANA=1, planificada
                "funil" => d = crate::demo_chapa::funil(std::env::var("FENKRA_DEMO_PLANA").is_ok()),
                // B03: dobra por linha numa spline; com FENKRA_DEMO_PLANA=1, planificada
                "spline" => crate::demo_chapa::spline(&mut d, std::env::var("FENKRA_DEMO_PLANA").is_ok()),
                // B243 e B249: dobra por linha, joggle e veneziana com nome (FENKRA_EDITAR=DobraLinha,
                // Joggle ou Veneziana); `linha_nova` traz a dobra ainda sem linha
                "linhas" | "linha_nova" => crate::demo_chapa::linhas(&mut d, variante == "linha_nova"),
                // B86: chapa planificada com veneziana, a janela de chapa aberta e a verificação
                // da planificada já pedida (propriedades do blank, ausentes e sobreposições)
                "planificada" => {
                    crate::demo_chapa::planificada(&mut d);
                    cc.egui_ctx.data_mut(|m| m.insert_temp(egui::Id::new("planificada_pedido"), 1u8));
                    abre_janela = true;
                }
                _ => {}
            }
            d.hide_consumed(d.features[1].id);
            app.load_doc(d, None, None);
            if abre_janela {
                app.sheet_open = true;
            }
            app.settings.bench = crate::settings::Bench::Chapa;
            app.started = true;
        }
        // desenvolvimento: FENKRA_DEMO_FORMA=1 (ou gaiola, liso, laco, tangencia) abre uma cúpula em edição
        if let Ok(modo) = std::env::var("FENKRA_DEMO_FORMA") {
            app.load_doc(Document::new("Forma"), None, None);
            crate::forma_ui::demo(&mut app, &modo);
            app.started = true;
        }
        // desenvolvimento: FENKRA_DEMO_EST=1 abre um quadro de mesa estrutural de exemplo
        if std::env::var("FENKRA_DEMO_EST").is_ok() {
            let s = |x: &str| x.to_string();
            let mut d = Document::new("Quadro de mesa");
            let top = [[0., 0., 700.], [800., 0., 700.], [800., 500., 700.], [0., 500., 700.]];
            let mut paths = vec![];
            for i in 0..4 {
                let l = d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(top[i]), b: PointRef::Fixed(top[(i + 1) % 4]), start: s("0"), end: s("0") });
                paths.push(CurveRef::Ref(l));
            }
            let mut legs = vec![];
            for p in top {
                let l = d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed([p[0], p[1], 0.]), b: PointRef::Fixed([p[0], p[1], 680.]), start: s("0"), end: s("0") });
                legs.push(CurveRef::Ref(l));
            }
            let mk = |paths: Vec<CurveRef>, corner, anchor| StructMember {
                paths,
                family: s("Tubo quadrado"),
                designation: s("40x3"),
                kind: SectionKind::TuboQuadrado,
                dims: vec![s("40"), s("3")],
                anchor,
                angle: s("0"),
                off_x: s("0"),
                off_y: s("0"),
                ext1: s("0"),
                ext2: s("0"),
                corner,
                gap: s("0"),
                joints: vec![],
                material: String::new(),
                mirror: false,
                tube_bend: None, fit: Default::default(),
            };
            d.add_feature(FeatureKind::StructMember(mk(paths, CornerMode::MeiaEsquadria, 0)));
            d.add_feature(FeatureKind::StructMember(mk(legs, CornerMode::Nenhum, 0)));
            d.add_feature(FeatureKind::StructPlate(StructPlate::nova([0., 0., 0.], "8", "15")));
            for r in &mut d.references {
                r.visible = false;
            }
            app.load_doc(d, None, None);
            app.settings.bench = crate::settings::Bench::Estrutural;
            app.st_cut_open = true;
            app.st_cantos_open = std::env::var("FENKRA_DEMO_CANTOS").is_ok() || std::env::var("FENKRA_DEMO_LIMITE").is_ok();
            app.started = true;
        }
        // desenvolvimento: FENKRA_DEMO_PORTICO abre o pórtico de exemplo da análise (B114)
        crate::st_portico_ui::demo_se_pedido(&mut app);
        // desenvolvimento: FENKRA_DEMO_ENCAIXE=1 abre um tubo redondo oblíquo encaixado noutro (B155) com o
        // cartão do canto aberto; `folga` mostra também o rótulo da folga em edição
        if std::env::var("FENKRA_DEMO_ENCAIXE").is_ok() {
            let s = |x: &str| x.to_string();
            let mut d = Document::new("Encaixe de tubos");
            let l1 = d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed([0., 0., 0.]), b: PointRef::Fixed([0., 0., 600.]), start: s("0"), end: s("0") });
            let l2 = d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed([0., 0., 0.]), b: PointRef::Fixed([346.4, 0., 200.]), start: s("0"), end: s("0") });
            d.add_feature(FeatureKind::StructMember(StructMember {
                paths: vec![CurveRef::Ref(l1), CurveRef::Ref(l2)],
                family: s("Tubo redondo"),
                designation: s("60,3x3,6"),
                kind: SectionKind::TuboRedondo,
                dims: vec![s("60.3"), s("3.6")],
                anchor: 0,
                angle: s("0"),
                off_x: s("0"),
                off_y: s("0"),
                ext1: s("0"),
                ext2: s("0"),
                corner: CornerMode::Encaixe,
                gap: s("1"),
                joints: vec![],
                material: String::new(),
                mirror: false,
                tube_bend: None, fit: Default::default(),
            }));
            for r in &mut d.references {
                r.visible = false;
            }
            app.load_doc(d, None, None);
            app.settings.bench = crate::settings::Bench::Estrutural;
            app.st_cantos_open = true;
            app.st_cantos_sel = Some([0., 0., 0.]);
            app.started = true;
        }
        // desenvolvimento: FENKRA_DEMO_DOBRA=1 abre um tubo retangular dobrado em U (duas dobras de dobradeira, a primeira
        // com uma regra de exemplo); junto com FENKRA_EDITAR=Membro mostra o painel do nó
        // com `canto`, `v` ou `multiplo` no lugar do 1: tubo 30x30x1,2 com as duas dobras em V com raio, V comum ou V múltiplo
        if let Ok(modo_dobra) = std::env::var("FENKRA_DEMO_DOBRA") {
            let s = |x: &str| x.to_string();
            let modo_v = match modo_dobra.as_str() {
                "canto" => Some((BendMode::VComRaio, "40", "")),
                "v" => Some((BendMode::VComum, "10", "")),
                "multiplo" => Some((BendMode::VComum, "40", "3")),
                _ => None,
            };
            let mut d = Document::new("Tubo dobrado");
            let mut paths = vec![];
            for (a, b) in [([0., 0., 0.], [400., 0., 0.]), ([400., 0., 0.], [400., 300., 0.]), ([400., 300., 0.], [0., 300., 0.])] {
                let l = d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(a), b: PointRef::Fixed(b), start: s("0"), end: s("0") });
                paths.push(CurveRef::Ref(l));
            }
            d.tube_rules.push(TubeRule { name: s("Exemplo de bancada"), section: Some(SectionKind::TuboRetangular), tool: s("dobradeira"), min_radius: s("200"), springback: s("3"), max_strain: s("0.2"), source: s("valores de demonstração, não de norma"), ..Default::default() });
            let f = d.add_feature(FeatureKind::StructMember(StructMember {
                paths,
                family: s("Tubo retangular"),
                designation: if modo_v.is_some() { s("30x30x1.2") } else { s("60x30x3") },
                kind: SectionKind::TuboRetangular,
                dims: if modo_v.is_some() { vec![s("30"), s("30"), s("1.2")] } else { vec![s("60"), s("30"), s("3")] },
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
            if let Some(FeatureKind::StructMember(m)) = d.feature_mut(f).map(|x| &mut x.kind) {
                let mut b1 = TubeBend { mode: BendMode::Dobradeira, radius: s("150"), rule: s("Exemplo de bancada"), ..Default::default() };
                let mut b2 = TubeBend { mode: BendMode::Dobradeira, radius: s("100"), plane_dim: 0, ..Default::default() };
                if let Some((modo, raio, rasgos)) = modo_v {
                    for b in [&mut b1, &mut b2] {
                        *b = TubeBend { mode: modo, radius: s(raio), cuts: s(rasgos), ..Default::default() };
                        // B442: FENKRA_DEMO_FOLGA=<dobra>,<solda> preenche as folgas do corte
                        if let Ok(f) = std::env::var("FENKRA_DEMO_FOLGA") {
                            let mut p = f.split(',');
                            b.bend_gap = p.next().unwrap_or("").trim().to_string();
                            b.root_gap = p.next().unwrap_or("").trim().to_string();
                        }
                    }
                }
                m.joints.push(StructJoint { mine: 1, other: f, other_path: 0, mode: CornerMode::Dobra, first: false, gap: None, bend: Some(b1) , fit: None });
                m.joints.push(StructJoint { mine: 2, other: f, other_path: 1, mode: CornerMode::Dobra, first: false, gap: None, bend: Some(b2) , fit: None });
            }
            for r in &mut d.references {
                r.visible = false;
            }
            app.load_doc(d, None, None);
            app.settings.bench = crate::settings::Bench::Estrutural;
            app.st_cut_open = std::env::var("FENKRA_EDITAR").is_err();
            app.started = true;
        }
        // desenvolvimento: FENKRA_DEMO_GOMOS e FENKRA_DEMO_SOLDA (casos da bancada Estrutural)
        app.demo_estrutural();
        // desenvolvimento: FENKRA_DEMO_FOLHA2D=<arquivo|1> abre um DXF, DWG ou SVG como desenho (B211)
        app.demo_folha2d();
        // desenvolvimento: FENKRA_EDITAR=<nome> abre esse comando como ambiente ao iniciar (depois das peças de demonstração)
        if let Ok(name) = std::env::var("FENKRA_EDITAR") {
            if let Some(id) = app.open.doc.features.iter().find(|f| f.name == name).map(|f| f.id) {
                app.start_session(id, false, None);
                app.started = true;
            }
        }
        // desenvolvimento: FENKRA_DEMO_MALHA=<importar|reparar|decimar|booleana> abre um corpo de malha com o comando
        if let Ok(modo) = std::env::var("FENKRA_DEMO_MALHA") {
            if let Some(id) = crate::malha_ui::demo_preparar(&mut app.open.doc, &modo) {
                app.start_session(id, false, None);
                app.started = true;
            }
        }
        // desenvolvimento: FENKRA_DEMO_CAM=<preparo|operacoes|simular|erro|comparar|gcode|laser> abre a bancada CAM
        if let Ok(modo) = std::env::var("FENKRA_DEMO_CAM") {
            crate::cam_demo::abrir(&mut app, &modo);
        }
        // desenvolvimento: FENKRA_DEMO_IMPRESSAO=1 abre o preparo de impressão com a peça aberta
        if std::env::var("FENKRA_DEMO_IMPRESSAO").is_ok() {
            app.abrir_impressao();
        }
        // desenvolvimento: FENKRA_DEMO_PMI=1 anota a placa de exemplo (cota, nota, tolerância, rugosidade)
        if std::env::var("FENKRA_DEMO_PMI").is_ok() {
            use fenkra_core::pmi::*;
            let s = |x: &str| x.to_string();
            let d = &mut app.open.doc;
            let mk = |d: &mut Document, kind, a: Vec<[f64; 3]>, off, text: &str| {
                let id = d.alloc();
                d.pmi.push(Pmi { id, name: format!("PMI {}", id.0), kind, anchors: a, offset: off, text: text.into(), tol_plus: s(""), tol_minus: s(""), visible: true, plane: None, style: Default::default(), folder: String::new(), targets: vec![] });
            };
            mk(d, PmiKind::Linear, vec![[-60., -35., 8.], [60., -35., 8.]], [0., -25., 0.], "");
            mk(d, PmiKind::Note, vec![[0., 0., 8.]], [40., 30., 30.], "Rebarbar arestas vivas");
            if let Some(p) = d.pmi.last_mut() {
                // nota deitada no plano do topo (exemplo de texto fixo num plano)
                p.plane = Some(([0., 0., 1.], [1., 0., 0.]));
            }
            mk(d, PmiKind::Gdt { ch: GdtChar::Planeza, tol: s("0,05"), datums: s(""), extra: Default::default() }, vec![[-40., 20., 8.]], [-30., 30., 30.], "");
            mk(d, PmiKind::Roughness { ra: s("1,6"), process: s("fresado"), extra: Default::default() }, vec![[30., 20., 8.]], [20., 25., 25.], "");
            // molduras e propriedades de texto (exemplos)
            mk(d, PmiKind::Note, vec![[-60., 35., 8.]], [-30., 40., 35.], "Ver detalhe A
lado oposto");
            if let Some(p) = d.pmi.last_mut() {
                p.style = PmiStyle { frame: PmiFrame::BandeiraDir, frame_dash: 1, bold: true, justify: 1, leader_dash: 2, bg: PmiBg::Recorte, ..Default::default() };
            }
            mk(d, PmiKind::Note, vec![[0., -35., 8.]], [0., -40., 30.], "7");
            if let Some(p) = d.pmi.last_mut() {
                p.style = PmiStyle { frame: PmiFrame::CirculoRiscado, angle: 15., anchor: 1, frame_color: Some([200, 40, 40]), ..Default::default() };
            }
            let we = WeldExtra { other: None, other_side: false, length: s("4×30 (60)"), field: true, contour: WeldContour::Plano, process: s("135"), ..Default::default() };
            mk(d, PmiKind::Weld { kind: WeldKind::Filete, size: s("a5"), all_around: true, extra: we }, vec![[60., 35., 0.]], [30., 30., 25.], "");
            mk(d, PmiKind::Gdt { ch: GdtChar::Posicao, tol: s("0,1"), datums: s("A B C"), extra: GdtExtra { zone_dia: true, modifier: s("Ⓜ"), second: Some((s("0,05"), s("A"))), ..Default::default() } }, vec![[-50., -25., 8.]], [-40., -30., 25.], "");
            mk(d, PmiKind::TitleBlock { template: TITLE_TEMPLATE.into() }, vec![[60., 35., 8.]], [50., -60., 0.], "");
            // legenda deitada no topo e quadro composto na frente (exemplos de anotação fixa no plano)
            if let Some(p) = d.pmi.last_mut() {
                p.plane = Some(([0., 0., 1.], [1., 0., 0.]));
            }
            if let Some(p) = d.pmi.iter_mut().find(|p| matches!(&p.kind, PmiKind::Gdt { extra, .. } if extra.second.is_some())) {
                p.plane = Some(([0., -1., 0.], [1., 0., 0.]));
                p.offset = [-30., 0., 25.];
            }
            mk(d, PmiKind::Datum { letter: s("A") }, vec![[-20., -35., 4.]], [-10., -25., -10.], "");
            mk(d, PmiKind::Linear, vec![[-60., -35., 0.], [-60., -35., 8.]], [-15., 0., 0.], "");
            if let Some(p) = d.pmi.last_mut() {
                p.tol_plus = s("0,1");
                p.tol_minus = s("0,05");
            }
            // FENKRA_DEMO_PMI=alvos / acabamento: exemplos de alvos de referência (B189) e de rugosidade e solda por sistema (B190)
            let modo = std::env::var("FENKRA_DEMO_PMI").unwrap_or_default();
            if modo == "alvos" {
                use fenkra_core::pmi_alvos::*;
                d.pmi.clear();
                mk(d, PmiKind::Datum { letter: s("A") }, vec![[-62., 0., 4.]], [-10., -10., 0.], "");
                mk(d, PmiKind::Datum { letter: s("B") }, vec![[0., -37., 4.]], [0., -10., 8.], "");
                let lista = [
                    (FormaAlvo::Ponto, "A", 1, [-40., -25., 8.], [0.; 2], None, false),
                    (FormaAlvo::Linha, "A", 2, [40., -25., 8.], [20., 0.], None, false),
                    (FormaAlvo::Circulo, "A", 3, [0., 25., 8.], [12., 0.], None, true),
                    (FormaAlvo::Retangulo, "B", 1, [-60., 10., 4.], [16., 8.], None, false),
                    (FormaAlvo::Ponto, "B", 2, [-60., -15., 4.], [0.; 2], Some(AlvoMovel { direcao: [1., 0., 0.], curso: 8. }), false),
                ];
                for (f, l, n, a, dim, movel, restrita) in lista {
                    mk(d, PmiKind::DatumTarget { alvo: AlvoRef { forma: f, letra: s(l), numero: n, dim, movel, restrita, ..Default::default() } }, vec![a], [8., -10., 14.], "");
                }
            }
            if modo == "acabamento" {
                use fenkra_core::pmi_acabamento::*;
                d.pmi.clear();
                let r1 = RugExtra { remocao: Remocao::Obrigatoria, limite_inf: s("0,8"), amostragem: s("2,5"), lay: Lay::Perpendicular, sobremetal: s("0,3"), todo_contorno: true, ..Default::default() };
                mk(d, PmiKind::Roughness { ra: s("3,2"), process: s("fresado"), extra: r1 }, vec![[-40., 20., 8.]], [-30., 25., 28.], "");
                let r2 = RugExtra { remocao: Remocao::Proibida, param: s("Rz"), maximo: true, norma: NormaRug::Iso21920, ..Default::default() };
                mk(d, PmiKind::Roughness { ra: s("12,5"), process: s(""), extra: r2 }, vec![[20., 20., 8.]], [25., 25., 28.], "");
                let r3 = RugExtra { area: true, ..Default::default() };
                mk(d, PmiKind::Roughness { ra: s("0,5"), process: s(""), extra: r3 }, vec![[50., -20., 8.]], [50., -30., 28.], "");
                for (i, sis) in [SistemaSolda::A, SistemaSolda::B, SistemaSolda::Aws].into_iter().enumerate() {
                    let we = WeldExtra { sistema: sis, length: s("4×30 (60)"), contour: WeldContour::Convexo, acabamento: s("G"), penetracao: i == 2, ..Default::default() };
                    mk(d, PmiKind::Weld { kind: WeldKind::Filete, size: s("a5"), all_around: i == 0, extra: we }, vec![[-50. + i as f64 * 45., -30., 8.]], [0., -12., 22.], "");
                }
            }
            app.demo_pmi_caso(&modo);
            app.started = true;
        }
        // desenvolvimento: FENKRA_DEMO_DWG=1 abre um desenho da placa de exemplo (3 vistas, corte, detalhe, cotas, tabela)
        if std::env::var("FENKRA_DEMO_DWG").is_ok() {
            use fenkra_desenho::*;
            let dir = std::env::temp_dir().join("fenkra_demo_desenho");
            let _ = std::fs::create_dir_all(&dir);
            let mut doc_demo = fenkra_solidos::example_document();
            // B371: com FENKRA_DEMO_DWG=importar a placa já traz anotações 3D para importar
            if std::env::var("FENKRA_DEMO_DWG").as_deref() == Ok("importar") {
                use fenkra_core::pmi::{Pmi, PmiKind};
                let mk = |id: u64, nome: &str, kind: PmiKind, a: Vec<[f64; 3]>, t: &str| Pmi { id: Id(id), name: nome.into(), kind, anchors: a, offset: [0.; 3], text: t.into(), tol_plus: String::new(), tol_minus: String::new(), visible: true, plane: None, style: Default::default(), folder: String::new(), targets: vec![] };
                doc_demo.pmi.push(mk(9001, "Comprimento", PmiKind::Linear, vec![[-60., 0., 0.], [60., 0., 0.]], ""));
                doc_demo.pmi.push(mk(9002, "Profundidade", PmiKind::Linear, vec![[0., -36., 0.], [0., 36., 0.]], ""));
                doc_demo.pmi.push(mk(9003, "Rebarbar", PmiKind::Note, vec![[30., 0., 0.]], "Rebarbar"));
                doc_demo.pmi.push(mk(9004, "Notas gerais", PmiKind::Note, vec![[0., 0., 0.]], &"Nota geral
".repeat(8)));
                doc_demo.pmi.push(mk(9005, "Legenda 3D", PmiKind::TitleBlock { template: "{nome}".into() }, vec![[0.; 3]], ""));
            }
            let _ = std::fs::write(dir.join("placa.fkp"), doc_demo.to_json());
            let src = Source { path: "placa.fkp".into(), display_state: String::new(), hidden: vec![] };
            // B412: `FENKRA_DEMO_DWG=conjunto` põe o conjunto em escala 2:1 numa folha A1, onde o espaçamento
            // fixo de antes cobria as vistas
            let conjunto_grande = std::env::var("FENKRA_DEMO_DWG").as_deref() == Ok("conjunto");
            let mut d = Drawing::new("Placa de exemplo", if conjunto_grande { Format::A1 } else { Format::A3 });
            let sh = d.sheets[0].id;
            let mut m = fenkra_desenho::source::Models::new(Some(dir.clone()));
            // B412: a distancia entre vistas acompanha o tamanho da peca
            let (esc0, centro0) = if conjunto_grande { (2., [150., 440.]) } else { (1., [95., 235.]) };
            let (ids, _) = fenkra_desenho::conjunto::criar_sem_sobrepor(&mut d, &mut m, sh, src.clone(), centro0, esc0, 4.);
            let f = m.proj(&d, ids[0]);
            let t = m.proj(&d, ids[1]);
            let ym = (t.lo[1] + t.hi[1]) / 2.;
            d.add_view(sh, src.clone(), ViewKind::Section { parent: ids[1], a: [t.lo[0] - 6., ym], b: [t.hi[0] + 6., ym], label: "A".into() }, [95., 60.], 1.);
            d.add_view(sh, src.clone(), ViewKind::Detail { parent: ids[0], center: [f.hi[0] - 8., f.hi[1] - 2.], radius: 12., label: "B".into() }, [200., 125.], 2.);
            if let Some(ax) = f.axes {
                let id = d.alloc();
                d.dims.push(Dim { id, view: ids[0], kind: DimKind::Horizontal, anchors: vec![ax.unproject([f.lo[0], f.hi[1]]), ax.unproject([f.hi[0], f.hi[1]])], offset: 8., text: String::new(), tol: String::new(), ..Default::default() });
                let id = d.alloc();
                d.dims.push(Dim { id, view: ids[0], kind: DimKind::Vertical, anchors: vec![ax.unproject([f.lo[0], f.lo[1]]), ax.unproject([f.lo[0], f.hi[1]])], offset: 8., text: String::new(), tol: "±0,1".into(), ..Default::default() });
                // GD&T e referência presos às arestas da frente (associativos)
                let fv = d.view(ids[0]).cloned().unwrap();
                let tip = fenkra_desenho::layout::to_sheet(&fv, &f, [f.hi[0] - 10., f.hi[1]]);
                let id = d.alloc();
                let gdt = Some(DwgGdt { ch: fenkra_core::pmi::GdtChar::Planeza, tol: "0,05".into(), datums: String::new(), extra: Default::default() });
                d.notes.push(Note { id, sheet: sh, kind: NoteKind::Gdt, pos: [tip[0] + 12., tip[1] + 22.], leader: Some(tip), text: String::new(), size: 3.5, gdt, view: Some(ids[0]), anchor3: Some(ax.unproject([f.hi[0] - 10., f.hi[1]])), ..Default::default() });
                let tip = fenkra_desenho::layout::to_sheet(&fv, &f, [(f.lo[0] + f.hi[0]) / 2., f.lo[1]]);
                let id = d.alloc();
                d.notes.push(Note { id, sheet: sh, kind: NoteKind::Datum, pos: [tip[0], tip[1] - 14.], leader: Some(tip), text: "A".into(), size: 3.5, view: Some(ids[0]), anchor3: Some(ax.unproject([(f.lo[0] + f.hi[0]) / 2., f.lo[1]])), ..Default::default() });
            }
            // isométrica sombreada com arestas
            if let Some(v) = d.views.iter_mut().find(|v| v.id == ids[3]) {
                v.render = Render::SombreadoArestas;
            }
            let id = d.alloc();
            d.tables.push(Table { id, sheet: sh, kind: TableKind::Holes, source: src.clone(), pos: [270., 150.], level: Default::default(), cfg: Default::default() });
            let id = d.alloc();
            d.notes.push(Note { id, sheet: sh, kind: NoteKind::Text, pos: [25., 25.], leader: None, text: "Quebrar cantos vivos 0,5x45°
Tolerâncias gerais ISO 2768-m".into(), size: 3.5, weld: None, style: fenkra_core::pmi::PmiStyle { anchor: 6, frame: fenkra_core::pmi::PmiFrame::Caixa, ..Default::default() }, ..Default::default() });
            let mut demo_sel: Option<Id> = None;
            match std::env::var("FENKRA_DEMO_DWG").as_deref() {
                Ok("abnt") => d.title.style = TitleStyle::Abnt,
                Ok("ansi") => d.title.style = TitleStyle::Ansi,
                Ok("importar") => demo_sel = Some(ids[0]),
                // B370: nota com três setas (lados e pontas diferentes), selecionada para editar
                Ok("setas") => {
                    use fenkra_core::pmi::{PmiArrow, PmiFrame};
                    let id = d.alloc();
                    let mut n = Note { id, sheet: sh, kind: NoteKind::Text, pos: [200., 120.], leader: Some([150., 150.]), text: "Rebarbar
Todos os cantos".into(), size: 3.5, style: fenkra_core::pmi::PmiStyle { frame: PmiFrame::Caixa, ..Default::default() }, ..Default::default() };
                    let k = fenkra_desenho::setas_nota::adicionar(&mut n, [250., 170.]);
                    fenkra_desenho::setas_nota::definir_lado(&mut n, k, 3);
                    fenkra_desenho::setas_nota::definir_seta(&mut n, k, PmiArrow::Ponto);
                    let k = fenkra_desenho::setas_nota::adicionar(&mut n, [190., 80.]);
                    fenkra_desenho::setas_nota::definir_lado(&mut n, k, 4);
                    fenkra_desenho::setas_nota::definir_seta(&mut n, k, PmiArrow::Aberta);
                    // B370: a primeira seta extra presa ao modelo (canto da vista da frente): acompanha a peça
                    if let Some(ax) = f.axes {
                        n.view = Some(ids[0]);
                        let a3 = ax.unproject([f.hi[0] - 6., f.lo[1] + 4.]);
                        fenkra_desenho::setas_nota::prender(&mut n, 1, Some(a3));
                    }
                    d.notes.push(n);
                    demo_sel = Some(id);
                }
                // B415: tabela de furos com y = 30 (sobre a legenda), selecionada para ver o aviso
                Ok("tabela_fora") => {
                    if let Some(t) = d.tables.last_mut() {
                        t.pos = [270., 30.];
                        demo_sel = Some(t.id);
                    }
                }
                _ => {}
            }
            let f = dir.join("placa.fkd");
            let _ = std::fs::write(&f, d.to_json());
            let mut dst = crate::dwg_ui::DwgState::new(d, Some(f));
            crate::dwg_ui::demo_ajustar(&mut dst);
            // B602: carimbo importado de um DXF montado em código
            // B607: `camadas` e `destaque`
            if let Some(m) = std::env::var("FENKRA_DEMO_DWG").ok().filter(|m| m.starts_with("carimbo") || m == "camadas" || m == "destaque") {
                crate::dwg_ui::demo_carimbo(&mut dst, &m);
                demo_sel = None;
            }
            dst.sel = demo_sel.or(dst.sel);
            app.dwg = Some(dst);
            app.settings.bench = crate::settings::Bench::Desenho;
            app.started = true;
        }
        // desenvolvimento: FENKRA_VISTAS=1 abre o seletor de vistas ao iniciar
        if std::env::var("FENKRA_VISTAS").is_ok() {
            app.view_menu = true;
            app.started = true;
        }
        // desenvolvimento: FENKRA_DEMO_ARQUIVO=<caminho> abre esse .fkp, .fka ou .fkd ao iniciar
        if let Ok(p) = std::env::var("FENKRA_DEMO_ARQUIVO") {
            app.open_path(std::path::Path::new(&p));
            // o comando pedido em FENKRA_EDITAR é procurado depois de abrir
            if let Ok(n) = std::env::var("FENKRA_EDITAR") {
                app.open_pending = app.open.doc.features.iter().find(|f| f.name == n).map(|f| f.id);
            }
        }
        // desenvolvimento: FENKRA_ABRIR=<nome> abre esse comando para edição ao iniciar; se o valor for
        // o caminho de um .fkp, .fka ou .fkd, abre o arquivo (B390), como a linha de comando
        if let Some(arq) = std::env::var("FENKRA_ABRIR").ok().and_then(|n| crate::abertura::arquivo_da_linha(&[n])) {
            app.open_path(&arq);
        } else if let Ok(n) = std::env::var("FENKRA_ABRIR") {
            app.open_pending = app.open.doc.features.iter().find(|f| f.name == n).map(|f| f.id);
            if let Some(p) = app.open.doc.pmi.iter().find(|p| p.name == n) {
                app.sel = Sel::Pmi(p.id);
            }
        }
        crate::demo_foto::aparencia(&mut app.open.doc);
        crate::demo_foto::apresentacao(&mut app.open.doc);
        if let Some(st) = app.asm.as_mut() {
            crate::demo_foto::apresentacao_montagem(&mut st.asm);
        }
        app.demo_previa = crate::previa::demo_preparar(&mut app.open.doc);
        if let Some(id) = crate::sketch_demo::preparar(&mut app.open.doc) {
            app.begin_sketch_pending = Some(id);
            app.started = true;
        }
        app.started |= app.demo_previa.is_some() || crate::sketch_demo::sketch_fechado(&app.open.doc);
        app.gravar_preparar();
        app.request_recompute();
        app
    }

    pub fn doc(&self) -> &Document {
        &self.open.doc
    }

    /// Bancada de montagem ativa (com montagem aberta)?
    /// Montagem ou desenho na frente: não há linha do tempo de peça para a barra de estado mostrar (B430).
    pub fn sem_peca_em_edicao(&self) -> bool {
        self.in_asm() || (self.settings.bench == crate::settings::Bench::Desenho && self.dwg.is_some())
    }

    pub fn in_asm(&self) -> bool {
        self.settings.bench == crate::settings::Bench::Montagem && self.asm.is_some()
    }

    /// Leva a câmera até a caixa, com a mesma animação do enquadrar.
    pub fn enquadrar_caixa(&mut self, b: (glam::Vec3, glam::Vec3)) {
        if let Some(vp) = self.viewport.as_mut() {
            let antes = vp.camera;
            vp.camera.fit(b);
            vp.animate_from(antes);
        }
    }

    pub fn fit_now(&mut self) {
        self.fit_pending = true;
        self.enquadrar_abertura.depois_da_cena();
        self.scene_dirty = true;
    }

    pub fn load_doc_pub(&mut self, d: Document, file: Option<PathBuf>) {
        let d = match &file {
            Some(f) => d.na_pasta(f),
            None => d,
        };
        self.load_doc(d, None, None);
        self.open.file = file;
    }

    pub fn save_pub(&mut self) {
        self.save();
    }

    /// Tira o documento aberto de cena, com os desfazer dele, para outro ocupar o lugar.
    pub fn guardar_aberto(&mut self) -> DocGuardado {
        let vazio = OpenDoc { doc: Document::new("Peça"), entry: None, frozen: None, file: None, modified: false, ramo: None };
        let hist = crate::historico::Historico::new(self.settings.historico_mb);
        DocGuardado { open: std::mem::replace(&mut self.open, vazio), hist: std::mem::replace(&mut self.hist, hist) }
    }

    /// Devolve o documento guardado como estava.
    pub fn devolver_aberto(&mut self, g: DocGuardado) {
        let DocGuardado { open, hist } = g;
        self.load_doc(open.doc, open.entry, open.frozen);
        self.open.file = open.file;
        self.open.modified = open.modified;
        self.open.ramo = open.ramo;
        self.hist = hist;
    }

    /// A próxima mudança do documento entra no desfazer como passo próprio, sem juntar na rajada.
    pub(crate) fn novo_passo_de_desfazer(&mut self) {
        self.last_edit = f64::NEG_INFINITY;
    }

    /// Há o que desfazer no documento aberto?
    pub fn pode_desfazer(&self) -> bool {
        self.hist.pode_desfazer()
    }

    /// Guarda o estado de antes de uma mudança feita de fora do documento e pede o recálculo.
    pub fn push_undo_pub(&mut self, antes: Document) {
        let depois = self.open.doc.clone();
        self.hist.registrar(antes, &depois);
        self.open.modified = true;
        self.request_recompute();
    }

    /// Registra no desfazer uma mudança que não mexe na geometria (dados da bancada CAM): sem recálculo.
    pub fn push_undo_sem_recalculo(&mut self, antes: Document) {
        let depois = self.open.doc.clone();
        self.hist.registrar(antes, &depois);
        self.open.modified = true;
    }

    /// Câmera atual (para estados de exibição e animações).
    /// Id novo para uma anotação (não colide com os ids do documento nem da montagem).
    pub fn next_pmi_id(&mut self) -> u64 {
        if self.in_asm() {
            self.asm.as_mut().unwrap().asm.alloc().0
        } else {
            self.open.doc.alloc().0
        }
    }

    pub fn camera_get(&self) -> Option<fenkra_montagem::display::Cam> {
        self.viewport.as_ref().map(|v| {
            let c = v.camera;
            fenkra_montagem::display::Cam { target: c.target.to_array().map(|x| x as f64), yaw: c.yaw as f64, pitch: c.pitch as f64, dist: c.dist as f64, ortho: c.ortho }
        })
    }

    pub fn camera_set(&mut self, c: fenkra_montagem::display::Cam) {
        if let Some(v) = self.viewport.as_mut() {
            v.camera.target = Vec3::from(c.target.map(|x| x as f32));
            v.camera.yaw = c.yaw as f32;
            v.camera.pitch = c.pitch as f32;
            v.camera.dist = c.dist as f32;
            v.camera.ortho = c.ortho;
        }
    }

    pub fn take_open_pending(&mut self) -> Option<Id> {
        self.open_pending.take()
    }

    pub fn set_tree_hover(&self, id: Option<Id>) {
        if id.is_some() {
            self.hover_now.set(id);
        }
    }

    pub fn request_recompute(&mut self) {
        self.send_recompute(false);
    }

    /// O que acompanha cada pedido de quem edita: o comando aberto, para a rosca modelada dele não
    /// construir a hélice a cada alteração (B351).
    fn pedido_de_edicao(&self) -> polir::Pedido {
        polir::Pedido { leve: self.session.as_ref().map(|s| s.id), ..self.polir.pedido_de_edicao() }
    }

    /// Atualizar esta feature: calcula só até o comando; os de depois seguem desatualizados.
    fn atualizar_ate(&mut self, id: Id) {
        let Some(i) = self.open.doc.feature_index(id) else { return };
        let mut d = self.open.doc.clone();
        d.rollback = d.rollback.min(i + 1);
        self.gen_sent += 1;
        self.sent_doc = Some(d.clone());
        self.worker.enviar((self.gen_sent, d, false, self.qualidade_malha, self.pedido_de_edicao()));
    }

    /// B304: calcula a peça com as dobras abertas na fração `f`, sem trocar o documento. O
    /// `sent_doc` fica o documento de verdade, para a edição normal não achar que ele mudou.
    pub(crate) fn enviar_animacao(&mut self, f: f64) {
        self.chapa_anim = Some(f);
        self.gen_sent += 1;
        self.sent_doc = Some(self.open.doc.clone());
        let d = fenkra_solidos::chapa_animacao::doc_parcial(&self.open.doc, f);
        self.worker.enviar((self.gen_sent, d, false, self.qualidade_malha, self.pedido_de_edicao()));
    }

    /// O documento que o worker calculou por último: o `sent_doc`, ou a peça parcial durante a
    /// animação de dobrar (B304). Quem repede só a malha (polimento) usa este.
    pub(crate) fn doc_enviado(&self) -> Option<Document> {
        let d = self.sent_doc.clone()?;
        Some(match self.chapa_anim {
            Some(f) => fenkra_solidos::chapa_animacao::doc_parcial(&d, f),
            None => d,
        })
    }

    /// Pede o cálculo; `fresh` descarta o cache (reconstruir tudo do zero).
    fn send_recompute(&mut self, fresh: bool) {
        self.chapa_anim = None;
        self.gen_sent += 1;
        self.sent_doc = Some(self.open.doc.clone());
        self.worker.enviar((self.gen_sent, self.open.doc.clone(), fresh, self.qualidade_malha, self.pedido_de_edicao()));
    }

    /// A qualidade da malha mudou nas configurações: re-tessela a peça aberta e a montagem sem
    /// recalcular o modelo (o último documento enviado volta ao worker, cujo cache guarda os comandos).
    fn sincronizar_qualidade(&mut self) {
        // modo leve (B236): fios do malhador e transições da câmera acompanham as configurações
        let fios = self.settings.fios_malhador();
        if self.fios_malhador != Some(fios) {
            self.fios_malhador = Some(fios);
            fenkra_kernel::definir_fios_malhador(fios);
        }
        if let Some(v) = self.viewport.as_mut() {
            v.animar = self.settings.animacoes && !self.settings.acessibilidade.reduzir_movimento;
        }
        let q = self.settings.graficos.qualidade();
        if let Some(a) = self.asm.as_mut() {
            if a.cache.set_qualidade(q) {
                a.dirty = true;
            }
        }
        if q != self.qualidade_malha {
            self.qualidade_malha = q;
            let doc = self.doc_enviado().unwrap_or_else(|| self.open.doc.clone());
            if self.sent_doc.is_none() {
                self.sent_doc = Some(doc.clone());
            }
            self.gen_sent += 1;
            self.worker.enviar((self.gen_sent, doc, false, q, self.pedido_de_edicao()));
        }
    }

    /// Índice do primeiro comando desatualizado (a geometria mudou depois do último cálculo).
    /// Mudanças só de exibição (nome, ocultar, cor, pasta de organização) não desatualizam nada.
    pub fn stale_from(&self) -> Option<usize> {
        let Some(rd) = &self.result_doc else { return Some(0) };
        geo_stale_from(&self.open.doc, rd)
    }

    /// Comandos desatualizados: os que mudaram e os que dependem deles (mesmo corpo depois deles,
    /// ou que leem o que eles produzem). `true` = mudou algo global (tudo desatualizado).
    fn compute_stale(&self) -> (bool, std::collections::HashSet<Id>) {
        let mut set = std::collections::HashSet::new();
        let Some(rd) = &self.result_doc else { return (true, set) };
        let d = &self.open.doc;
        if geo_stale_from(d, rd).is_none() {
            return (false, set);
        }
        if geo_global_changed(d, rd) {
            return (true, set);
        }
        // parâmetros mudados (pelo nome) e referências mudadas: marcam só quem os usa
        let mut names: Vec<String> = d.params.iter().filter(|p| rd.params.iter().find(|q| q.name == p.name).is_none_or(|q| q.expr != p.expr || q.unit != p.unit || q.tipo != p.tipo)).map(|p| p.name.clone()).collect();
        names.extend(rd.params.iter().filter(|q| !d.params.iter().any(|p| p.name == q.name)).map(|q| q.name.clone()));
        let cites = |js: &str| names.iter().any(|n| js.match_indices(n.as_str()).any(|(i, _)| {
            let w = |c: char| c.is_alphanumeric() || c == '_';
            !js[..i].chars().next_back().is_some_and(w) && !js[i + n.len()..].chars().next().is_some_and(w)
        }));
        for _ in 0..3 {
            for r in &d.references {
                let js = serde_json::to_string(&r.kind).unwrap_or_default();
                let mut ids = vec![];
                r.kind.clone().walk(&mut |x| ids.push(*x), &mut |_| {});
                if rd.references.iter().find(|q| q.id == r.id).is_none_or(|q| q.kind != r.kind) || cites(&js) || ids.iter().any(|x| set.contains(x)) {
                    set.insert(r.id);
                }
            }
        }
        let same = |a: &Feature, b: &Feature| a.kind == b.kind && a.suppressed == b.suppressed && a.suppress_if == b.suppress_if && a.target == b.target && a.folder == b.folder;
        for f in &d.features {
            if cites(&serde_json::to_string(&f.kind).unwrap_or_default()) {
                set.insert(f.id);
            }
            if rd.features.iter().find(|g| g.id == f.id).is_none_or(|g| !same(g, f)) {
                set.insert(f.id);
            }
        }
        // cantos estruturais: um membro mudado mexe nos que encostam nele (marca todos)
        if d.features.iter().any(|f| set.contains(&f.id) && matches!(f.kind, FeatureKind::StructMember(_))) || d.props.stock_length != rd.props.stock_length {
            for f in d.features.iter().filter(|f| matches!(f.kind, FeatureKind::StructMember(_))) {
                set.insert(f.id);
            }
        }
        for _ in 0..2 {
            let mut dirty_bodies: Vec<Id> = vec![];
            for f in &d.features {
                let mut ids = vec![];
                f.kind.clone().walk(&mut |x| ids.push(*x), &mut |_| {});
                let sketch = matches!(f.kind, FeatureKind::Sketch(_));
                if set.contains(&f.id) || ids.iter().any(|x| set.contains(x)) || (!sketch && dirty_bodies.contains(&f.target)) {
                    set.insert(f.id);
                    if !sketch {
                        dirty_bodies.push(f.target);
                    }
                }
            }
        }
        (false, set)
    }

    /// O cálculo pedido por último ainda não voltou?
    /// Gravando a mídia de ajuda: os painéis ficam estreitos para a letra sair legível.
    pub fn gravando(&self) -> bool {
        self.gravador.is_some()
    }

    pub fn calculando(&self) -> bool {
        self.gen_done < self.gen_sent
    }

    /// Geração do último cálculo concluído (para quem guarda resultados derivados do documento).
    pub fn geracao(&self) -> u64 {
        self.gen_done
    }

    /// A geometria mudou desde o último pedido de cálculo?
    fn needs_recompute(&self) -> bool {
        match &self.sent_doc {
            Some(sd) => geo_stale_from(&self.open.doc, sd).is_some(),
            None => true,
        }
    }

    /// Mostra que o comando `i` ainda não foi atualizado: desatualizado (mudou e não recalculou)
    /// ou ainda não alcançado pela varredura visual depois do cálculo.
    fn row_pending(&self, i: usize, now: f64) -> (bool, bool) {
        let (all, set) = &*self.stale_set.borrow();
        let stale = *all || self.open.doc.features.get(i).is_some_and(|f| set.contains(&f.id));
        let swept = (now - self.sweep_t0) / 0.035 < i as f64 + 1.;
        (stale, swept && !stale)
    }

    /// Depois de medir o hardware (uma vez, na partida): se a máquina parece fraca e a pessoa ainda
    /// não viu a sugestão, guarda os motivos para o diálogo. Nunca liga nada sozinho.
    pub fn avaliar_perfil(&mut self, h: &crate::perfil::Hardware) {
        self.settings.efeitos_do_adaptador(h);
        if self.settings.sugestao_leve_vista || self.settings.modo_leve {
            return;
        }
        let m = crate::perfil::motivos(h);
        if !m.is_empty() {
            self.sugestao_leve = Some(m);
        }
    }

    /// Caixa única de sugestão do modo leve. Responder de qualquer jeito encerra a sugestão para sempre;
    /// o interruptor continua em Configurações > Exibição > Gráficos.
    fn sugestao_leve_ui(&mut self, ctx: &egui::Context) {
        let Some(motivos) = self.sugestao_leve.clone() else { return };
        if !self.started {
            return;
        }
        let mut resposta: Option<bool> = None;
        egui::Window::new(tr("Modo leve")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0., 0.]).show(ctx, |ui| {
            ui.set_max_width(420.);
            ui.label(tr("Este computador parece limitado para modelagem 3D:"));
            for m in &motivos {
                ui.label(format!("• {}", tr(m.texto())));
            }
            ui.add_space(4.);
            ui.label(tr("O modo leve usa malha de rascunho, sem anti-serrilhamento, iluminação simples e sem animações. Volume e medidas não mudam. Você pode ligar e desligar quando quiser em Configurações, Exibição, Gráficos."));
            ui.add_space(6.);
            ui.horizontal(|ui| {
                if ui.button(tr("Ligar o modo leve")).clicked() {
                    resposta = Some(true);
                }
                if ui.button(tr("Manter como está")).clicked() {
                    resposta = Some(false);
                }
            });
        });
        if let Some(ligar) = resposta {
            self.sugestao_leve = None;
            self.settings.sugestao_leve_vista = true;
            self.settings.definir_modo_leve(ligar);
            self.settings.apply(ctx);
            self.settings.save();
        }
    }

    /// Mostra o relatório da falha anterior, com o conteúdo inteiro, antes de qualquer decisão. Nada é
    /// enviado pelo programa: copiar ou abrir a pasta é um gesto da pessoa.
    fn relatorio_ui(&mut self, ctx: &egui::Context) {
        let Some(texto) = self.relatorio_pendente.clone() else { return };
        if !self.started {
            return;
        }
        enum Acao {
            Copiar,
            Pasta,
            Guardar,
            Descartar,
        }
        let mut acao: Option<Acao> = None;
        egui::Window::new(tr("O Fenkra fechou de forma inesperada")).collapsible(false).resizable(true).default_width(560.).anchor(egui::Align2::CENTER_CENTER, [0., 0.]).show(ctx, |ui| {
            ui.label(tr("Este é o relatório que ficou gravado só neste computador. Leia antes de decidir: o programa não envia nada, e o modelo nunca faz parte dele."));
            ui.add_space(4.);
            egui::ScrollArea::vertical().max_height(260.).show(ui, |ui| {
                let mut t = texto.as_str();
                ui.add(egui::TextEdit::multiline(&mut t).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY));
            });
            ui.add_space(6.);
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr("Copiar relatório")).on_hover_text(tr("copia o texto para você colar onde quiser, por sua conta")).clicked() {
                    acao = Some(Acao::Copiar);
                }
                if ui.button(tr("Guardar e abrir a pasta")).on_hover_text(tr("guarda o arquivo com a data e mostra a pasta, para você anexar se quiser")).clicked() {
                    acao = Some(Acao::Pasta);
                }
                if ui.button(tr("Guardar sem abrir")).clicked() {
                    acao = Some(Acao::Guardar);
                }
                if ui.button(tr("Descartar")).clicked() {
                    acao = Some(Acao::Descartar);
                }
            });
        });
        match acao {
            Some(Acao::Copiar) => ctx.copy_text(texto),
            Some(Acao::Pasta) => {
                crate::relatorio::arquivar_pendente();
                self.relatorio_pendente = None;
                if let Some(d) = crate::relatorio::pasta_dos_relatorios() {
                    let _ = std::process::Command::new("explorer").arg(d).spawn();
                }
            }
            Some(Acao::Guardar) => {
                crate::relatorio::arquivar_pendente();
                self.relatorio_pendente = None;
            }
            Some(Acao::Descartar) => {
                crate::relatorio::descartar_pendente();
                self.relatorio_pendente = None;
            }
            None => {}
        }
    }

    pub fn toast(&mut self, msg: impl Into<String>, error: bool) {
        self.toasts.push((msg.into(), 0., error));
    }

    pub fn status_of(&self, id: Id) -> Option<&Status> {
        self.result.as_ref().and_then(|r| r.status.get(&id))
    }

    pub fn vars(&self) -> std::collections::HashMap<String, f64> {
        self.result.as_ref().map(|r| r.params.clone()).unwrap_or_default()
    }

    fn load_doc(&mut self, doc: Document, entry: Option<u64>, frozen: Option<String>) {
        // o comando, o sketch e a seleção falam do documento que está saindo
        self.finish_sketch();
        self.session = None;
        self.sketch_wait_plane = false;
        self.picks.clear();
        self.hover_pick = None;
        self.ctx_pick = None;
        self.open = OpenDoc { doc, entry, frozen, file: None, modified: false, ramo: None };
        self.doc_trocado = true;
        self.sel = Sel::None;
        self.hist.limpar();
        self.salvar.esquecer();
        self.fit_pending = true;
        self.enquadrar_abertura.peca_aberta();
        self.request_recompute();
    }

    // ------------------------------------------------------------ arquivo e projeto

    fn save(&mut self) {
        if crate::asm_ui::salvar_peca_pendente(self) {
            return;
        }
        // o Scan só olha: o arquivo grava a peça na posição de antes dele
        crate::scan::sair(self);
        if self.open.doc.retrocedida() {
            self.toast(tr("Peça salva retrocedida: os comandos depois do objeto em trabalho ficam inativos até você voltar ao fim."), false);
        }
        if self.open.frozen.is_some() {
            self.toast("Revisão congelada não pode ser salva. Abra a versão de trabalho.", true);
            return;
        }
        if self.salvar_no_ramo_ativo() {
            return;
        }
        if let (Some(p), Some(id)) = (self.project.as_mut(), self.open.entry) {
            match p.save(id, &self.open.doc, "salvo") {
                Ok(()) => {
                    self.open.modified = false;
                    let n = p.entry(id).map(|e| e.versions.len()).unwrap_or(0);
                    // como o arquivo solto: a peça salva tem de aparecer ao inserir na montagem
                    let arquivo = p.entry(id).ok().map(|e| p.root.join(&e.file));
                    self.toast(format!("Versão {n} salva no projeto"), false);
                    if let Some(f) = arquivo {
                        self.settings.add_recent_file(&f);
                    }
                    self.visualizacao_ao_salvar(id);
                }
                Err(e) => self.toast(e.to_string(), true),
            }
            return;
        }
        let path = match &self.open.file {
            Some(f) => Some(f.clone()),
            // desenvolvimento: FENKRA_DEMO_PASTA=<pasta> grava sem perguntar
            None => std::env::var_os("FENKRA_DEMO_PASTA").map(|d| PathBuf::from(d).join(format!("{}.fkp", self.open.doc.name))).or_else(|| {
                crate::dialogo_dono::novo().add_filter("Peça Fenkra", &["fkp"]).set_file_name(format!("{}.fkp", self.open.doc.name)).save_file()
            }),
        };
        if let Some(path) = path {
            match fenkra_project::seguro::gravar_atomico(&path, self.open.doc.to_json().as_bytes()) {
                Ok(()) => {
                    self.settings.add_recent_file(&path);
                    self.open.doc.definir_pasta(&path);
                    self.open.file = Some(path);
                    self.open.modified = false;
                    self.toast("Peça salva", false);
                }
                Err(e) => self.toast(format!("Erro ao salvar: {e}"), true),
            }
        }
    }

    fn open_file(&mut self) {
        let Some(path) = crate::dialogo_dono::novo().add_filter("Peça Fenkra", &["fkp"]).pick_file() else { return };
        self.open_path(&path);
    }

    /// Abre um arquivo pelo tipo: peça, montagem ou desenho (tela inicial e recentes).
    pub fn open_path(&mut self, path: &std::path::Path) {
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if ext == "fka" {
            self.salvar.esquecer();
            // o mesmo caminho do menu: referências movidas e links atualizados ao abrir (B382)
            crate::asm_ui::abrir_arquivo(self, path.to_path_buf());
            if self.asm.is_some() {
                self.settings.bench = crate::settings::Bench::Montagem;
                self.started = true;
            }
            return;
        }
        if ext == "fkd" {
            self.salvar.esquecer();
            match std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|t| fenkra_desenho::Drawing::from_json(&t)) {
                Ok(d) => {
                    self.dwg = Some(crate::dwg_ui::DwgState::new(d, Some(path.to_path_buf())));
                    self.settings.bench = crate::settings::Bench::Desenho;
                    self.settings.add_recent_file(path);
                    self.started = true;
                }
                Err(e) => self.toast(format!("Não foi possível abrir: {e}"), true),
            }
            return;
        }
        let path = path.to_path_buf();
        match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| Document::from_json(&s).map_err(|e| e.to_string())) {
            Ok(d) => {
                let bench = Some(crate::abertura::bancada_do_conteudo(&d));
                // formato mais novo que este programa: abre travado para não regravar por cima (B64)
                let futuro = d.formato_futuro().then(|| format!("de formato v{}", d.format_version));
                if let Some(f) = &futuro {
                    self.toast(tr("Arquivo de formato mais novo: abre somente para leitura. Atualize o Fenkra para editar.").to_string() + &format!(" ({f})"), true);
                }
                self.load_doc(d.na_pasta(&path), None, futuro);
                self.settings.add_recent_file(&path);
                self.open.file = Some(path);
                if let Some(b) = bench {
                    self.settings.bench = b;
                }
                self.started = true;
            }
            Err(e) => self.toast(format!("Não foi possível abrir: {e}"), true),
        }
    }

    fn export(&mut self, ext: &str, preset: fenkra_core::PresetStl) {
        let Some(path) = crate::dialogo_dono::novo()
            .add_filter(ext.to_uppercase(), &[ext])
            .set_file_name(format!("{}.{ext}", self.open.doc.name))
            .save_file()
        else {
            return;
        };
        match fenkra_solidos::export_com_preset(&self.open.doc, None, &path.to_string_lossy(), preset) {
            Ok(()) => self.toast(format!("Exportado: {}", path.display()), false),
            Err(e) => self.toast(format!("Falha ao exportar: {e}"), true),
        }
    }

    fn new_project(&mut self) {
        let Some(dir) = crate::dialogo_dono::novo().set_title("Pasta do novo projeto").pick_folder() else { return };
        let name = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or("Projeto".into());
        match Project::create(&dir, &name) {
            Ok(p) => {
                self.settings.add_recent(&dir.to_string_lossy());
                self.project = Some(p);
                self.left = LeftTab::Projeto;
                self.started = true;
                self.toast(format!("Projeto '{name}' criado"), false);
            }
            Err(e) => self.toast(e.to_string(), true),
        }
    }

    fn open_project(&mut self) {
        let Some(dir) = crate::dialogo_dono::novo().set_title("Pasta do projeto").pick_folder() else { return };
        self.open_project_at(&dir);
    }

    fn open_project_at(&mut self, dir: &std::path::Path) {
        match Project::open(dir) {
            Ok(p) => {
                self.settings.add_recent(&dir.to_string_lossy());
                self.project = Some(p);
                self.left = LeftTab::Projeto;
                self.started = true;
            }
            Err(e) => self.toast(format!("Não é um projeto Fenkra: {e}"), true),
        }
    }

    /// Tela de carregamento: fênix com anéis girando, nome e barra de progresso com brilho correndo.
    fn splash(&mut self, root: &mut egui::Ui) -> bool {
        let now = root.ctx().input(|i| i.time);
        let t0 = *self.splash_t0.get_or_insert(now);
        let el = (now - t0) as f32;
        let ready = self.gen_done >= 1 || self.gen_done == self.gen_sent;
        let min_time = 1.6;
        let p = if ready { (el / min_time).min(1.) } else { (el / min_time).min(0.85) };
        if ready && el >= min_time + 0.25 {
            return false;
        }
        let accent = brand_accent();
        let tx = crate::inicio_tema::Paleta::atual().texto;
        // some suavemente no fim
        let fade = if ready { (1. - (el - min_time) / 0.25).clamp(0., 1.) } else { 1. };
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(root, |ui| {
            let rect = ui.max_rect();
            // B455: o mesmo fundo calmo da tela inicial, parado
            crate::tela_inicial::fundo(ui.painter(), rect, &crate::inicio_tema::Paleta::atual(), 0.);
            let painter = ui.painter().with_clip_rect(rect);
            let c = rect.center() - egui::vec2(0., 40.);
            let appear = ease_out((el / 0.6).min(1.));
            // brilho pulsando atrás da fênix
            let pulse = 0.5 + 0.5 * (el * 2.2).sin();
            for k in 0..14 {
                let r = 150. - k as f32 * 8. + pulse * 10.;
                painter.circle_filled(c, r, accent.gamma_multiply(0.018 * appear * fade));
            }
            // anéis girando em sentidos opostos
            ring(&painter, c, 118., el * 1.4, 1.6, 2.5, accent.gamma_multiply(0.9 * fade));
            ring(&painter, c, 132., -el * 0.9 + 1., 0.9, 1.5, tx.gamma_multiply(90. / 255. * fade));
            ring(&painter, c, 104., -el * 2.1, 0.5, 1.2, accent.gamma_multiply(0.5 * fade));
            let sz = 150. * (0.85 + 0.15 * appear);
            let img = egui::Image::new(egui::include_image!("../../../assets/app/fenix-256.png")).corner_radius(26.).tint(Color32::WHITE.gamma_multiply(appear * fade));
            img.paint_at(ui, Rect::from_center_size(c, egui::vec2(sz, sz)));
            wordmark(&painter, c + egui::vec2(0., 160.), 34., tx.gamma_multiply(fade), accent.gamma_multiply(fade));
            painter.text(c + egui::vec2(0., 192.), egui::Align2::CENTER_CENTER, tr(BRAND_TAGLINE), egui::FontId::proportional(13.5), tx.gamma_multiply(160. / 255. * fade));
            let bar = Rect::from_center_size(c + egui::vec2(0., 226.), egui::vec2(340., 5.));
            painter.rect_filled(bar, 3., tx.gamma_multiply(28. / 255. * fade));
            let mut fill = bar;
            fill.set_width(bar.width() * p);
            painter.rect_filled(fill, 3., accent.gamma_multiply(fade));
            // brilho correndo sobre a barra
            let sx = fill.left() + ((el * 0.9).fract()) * (fill.width() + 80.) - 40.;
            let sh = Rect::from_min_max(egui::pos2(sx.max(fill.left()), fill.top()), egui::pos2((sx + 40.).min(fill.right()), fill.bottom()));
            if sh.width() > 0. {
                painter.rect_filled(sh, 3., tx.gamma_multiply(120. / 255. * fade));
            }
            let stage = if p < 0.3 { "Iniciando o kernel OpenCASCADE…" } else if p < 0.6 { "Carregando ferramentas e ícones…" } else if p < 0.95 { "Calculando a peça…" } else { "Pronto" };
            // forma livre convertendo na abertura: a tela diz quanto falta em vez de só "calculando" (B426)
            let stage = crate::forma_progresso::texto(fenkra_solidos::forma_brep_cache::andamento::atual()).unwrap_or_else(|| tr(stage).to_string());
            painter.text(bar.center_bottom() + egui::vec2(0., 16.), egui::Align2::CENTER_CENTER, stage, egui::FontId::proportional(12.), tx.gamma_multiply(140. / 255. * fade));
            painter.text(rect.right_bottom() - egui::vec2(16., 14.), egui::Align2::RIGHT_BOTTOM, concat!("v", env!("CARGO_PKG_VERSION")), egui::FontId::monospace(11.), tx.gamma_multiply(90. / 255. * fade));
        });
        root.ctx().request_repaint();
        true
    }

    /// Tela inicial (B455): desenho em `tela_inicial.rs`; aqui só se executa a escolha da pessoa.
    fn start_screen(&mut self, root: &mut egui::Ui) {
        use crate::tela_inicial::Escolha;
        let mut action: Option<u8> = None;
        let mut recent_open: Option<String> = None;
        let mut file_open: Option<String> = None;
        let mut example: Option<usize> = None;
        let ligada = crate::tela_inicial::animacao_ligada(crate::tela_inicial::contexto_de(&self.settings));
        let (now, dt) = root.ctx().input(|i| (i.time, i.stable_dt.min(0.1)));
        let t0 = *self.start_t0.get_or_insert(now);
        let ex_meta: Vec<(&'static str, &'static str, crate::settings::Bench)> = crate::examples::all().into_iter().map(|e| (e.name, e.desc, e.bench)).collect();
        let arquivos = self.settings.recent_files.clone();
        let projetos = self.settings.recent.clone();
        let contexto = crate::tela_inicial::contexto_de(&self.settings);
        let giro = std::cell::RefCell::new(std::mem::take(&mut self.card_spin));
        let entrada = crate::tela_inicial::Entrada {
            pal: crate::inicio_tema::Paleta::atual(),
            ligada,
            gira: crate::tela_inicial::gira_com_mouse(contexto),
            t: (now - t0) as f32,
            dt,
            voltar: self.inicio_pelo_menu,
            arquivos: &arquivos,
            projetos: &projetos,
            mostrar_ao_iniciar: &mut self.settings.show_start,
            previews: &self.previews,
            giro: &giro,
            exemplos: &ex_meta,
        };
        let escolha = crate::tela_inicial::mostrar(root, entrada);
        self.card_spin = giro.into_inner();
        match escolha {
            Some(Escolha::Voltar) => self.started = true,
            Some(Escolha::Comecar(c)) => action = Some(c),
            Some(Escolha::Projeto(r)) => recent_open = Some(r),
            Some(Escolha::Arquivo(f)) => file_open = Some(f),
            Some(Escolha::Exemplo(i)) => example = Some(i),
            None => {}
        }
        if let Some(r) = recent_open {
            self.open_project_at(std::path::Path::new(&r));
        }
        if let Some(f) = file_open {
            self.com_confirmacao(Acao::AbrirCaminho(PathBuf::from(&f)));
        }
        if let Some(i) = example {
            // B471: o exemplo nunca substitui a aba da frente se ela tiver o que guardar
            self.abrir_exemplo_da_tela(i);
        }
        match action {
            Some(0) => self.new_project(),
            Some(1) => self.open_project(),
            Some(2) => self.com_confirmacao(Acao::NovaPeca),
            Some(3) => self.com_confirmacao(Acao::AbrirDialogo),
            // B480: "novo" da tela inicial nunca substitui a aba da frente que tem o que guardar
            Some(5) => self.nova_montagem_da_tela(),
            Some(6) => self.novo_desenho_da_tela(),
            _ => {}
        }
    }

    fn open_entry(&mut self, id: u64, version: Option<(String, String)>) {
        if self.open.modified && self.open.entry.is_some() && self.open.frozen.is_none() {
            self.save(); // salvamento automático ao trocar de documento (RNF-007)
        }
        let Some(p) = &self.project else { return };
        let r = match &version {
            Some((hash, _)) => p.load_version(hash),
            None => p.load(id),
        };
        match r {
            Ok(d) => self.load_doc(d, Some(id), version.map(|v| v.1)),
            Err(e) => self.toast(e.to_string(), true),
        }
    }

    // ------------------------------------------------------------ edição

    /// Grava no documento as chaves v2 que o recompute calculou para referências antigas (só o
    /// ponto). Não é uma edição do usuário: não marca o documento como modificado nem entra no
    /// desfazer. Só vale para o comando que ainda é o mesmo que foi calculado (`sent_doc`); o
    /// documento calculado recebe as chaves também, para o comando não aparecer como desatualizado.
    /// A primeira contagem de uma extração vira a referência dela: mudar depois é aviso. Os três
    /// documentos mudam juntos, como na promoção: não é edição e não pede novo cálculo.
    fn apply_counts(&mut self, notes: &std::collections::HashMap<Id, fenkra_solidos::RefNote>) {
        let put = |d: &mut Document| {
            for r in d.references.iter_mut() {
                let n = notes.get(&r.id).and_then(|x| x.count).map(|c| c.0);
                if let (RefKind::SurfExtract { expected, .. } | RefKind::CurveBoundary { expected, .. }, Some(n)) = (&mut r.kind, n) {
                    if expected.is_none() {
                        *expected = Some(n);
                    }
                }
                // a solução escolhida pelo número ganha âncora no primeiro cálculo
                let anchor = notes.get(&r.id).and_then(|x| x.anchor);
                match (&mut r.kind, anchor) {
                    (RefKind::CurveIntersect { near, .. }, Some(p)) if near.is_none() => *near = Some(p),
                    (RefKind::CurveBoundary { near, prop, .. }, Some(p)) if near.is_none() => {
                        *near = Some(p);
                        *prop = Propagation::Ponto;
                    }
                    _ => {}
                }
            }
        };
        put(&mut self.open.doc);
        self.sent_doc.as_mut().into_iter().for_each(|d| put(d));
        self.result_doc.as_mut().into_iter().for_each(|d| put(d));
    }

    /// Menu de contexto de um campo de superfície: cria o Extrair e o coloca no campo.
    fn apply_extract_req(&mut self, ctx: &egui::Context) {
        use crate::geo_ui::{swap_ref, ExtractReq, EXTRACT_CURVE_REQ, EXTRACT_REQ};
        let target = self.session.as_ref().map(|s| s.id).or(match self.sel {
            Sel::Ref(id) | Sel::Feature(id) => Some(id),
            _ => None,
        });
        let chave = egui::Id::unique(EXTRACT_CURVE_REQ);
        if let Some((old, prop)) = ctx.data_mut(|m| {
            let q = m.get_temp::<(CurveRef, Propagation)>(chave);
            m.remove::<(CurveRef, Propagation)>(chave);
            q
        }) {
            let d = &mut self.open.doc;
            // aresta do modelo: extração com a propagação gravada (B21); curva de sketch: cópia
            let kind = match &old {
                CurveRef::Edge(_) | CurveRef::BodyEdge { .. } => RefKind::CurveExtract { edge: old.clone(), surface: None, prop, expected: None },
                _ => RefKind::CurveCopy { curve: old.clone(), mais: vec![] },
            };
            let new = CurveRef::Ref(d.add_geometry(kind));
            if let Some(r) = d.references.iter_mut().find(|r| Some(r.id) == target) {
                swap_ref(&mut r.kind, &old, &new);
            } else if let Some(f) = target.and_then(|t| d.feature_mut(t)) {
                swap_ref(&mut f.kind, &old, &new);
            }
        }
        // campo de ponto: o vértice, o centro ou o ponto de sketch vira um ponto extraído, que
        // continua seguindo a origem
        let chave = egui::Id::unique(crate::geo_ui::EXTRACT_POINT_REQ);
        if let Some(old) = ctx.data_mut(|m| {
            let q = m.get_temp::<PointRef>(chave);
            m.remove::<PointRef>(chave);
            q
        }) {
            let d = &mut self.open.doc;
            let new = PointRef::Ref(d.add_geometry(crate::sketch_pub::kind_de_ponto(old)));
            if let Some(r) = d.references.iter_mut().find(|r| Some(r.id) == target) {
                swap_ref(&mut r.kind, &old, &new);
            } else if let Some(f) = target.and_then(|t| d.feature_mut(t)) {
                swap_ref(&mut f.kind, &old, &new);
            }
        }
        // campo de eixo: aresta reta vira aresta extraída; eixo de face, a linha do eixo dela
        let chave = egui::Id::unique(crate::geo_ui::EXTRACT_AXIS_REQ);
        if let Some(old) = ctx.data_mut(|m| {
            let q = m.get_temp::<AxisRef>(chave);
            m.remove::<AxisRef>(chave);
            q
        }) {
            let d = &mut self.open.doc;
            let kind = match old {
                AxisRef::Edge { mid, key: Some(key) } => Some(RefKind::CurveExtract { edge: CurveRef::BodyEdge { pts: vec![mid, mid], key }, surface: None, prop: Propagation::Nenhuma, expected: None }),
                AxisRef::Edge { mid, key: None } => Some(RefKind::CurveExtract { edge: CurveRef::Edge(vec![mid, mid]), surface: None, prop: Propagation::Nenhuma, expected: None }),
                AxisRef::Face { point, .. } => Some(RefKind::LineAxis { face: point }),
                _ => None,
            };
            if let Some(kind) = kind {
                let new = AxisRef::Ref(d.add_geometry(kind));
                if let Some(r) = d.references.iter_mut().find(|r| Some(r.id) == target) {
                    swap_ref(&mut r.kind, &old, &new);
                } else if let Some(f) = target.and_then(|t| d.feature_mut(t)) {
                    swap_ref(&mut f.kind, &old, &new);
                }
            }
        }
        let key = egui::Id::unique(EXTRACT_REQ);
        let Some(q) = ctx.data_mut(|m| {
            let q = m.get_temp::<ExtractReq>(key);
            m.remove::<ExtractReq>(key);
            q
        }) else {
            return;
        };
        let d = &mut self.open.doc;
        let key = if let SurfRef::Face { key, .. } = q.old { key } else { None };
        let id = d.add_geometry(RefKind::SurfExtract { face: q.face, owner: q.owner, prop: Propagation::Nenhuma, complement: q.complement, expected: None, key });
        if let Some(r) = d.references.iter_mut().find(|r| Some(r.id) == target) {
            swap_ref(&mut r.kind, &q.old, &SurfRef::Ref(id));
        } else if let Some(f) = target.and_then(|t| d.feature_mut(t)) {
            swap_ref(&mut f.kind, &q.old, &SurfRef::Ref(id));
        }
    }

    fn apply_promoted(&mut self, promoted: &std::collections::HashMap<Id, fenkra_solidos::Promoted>) {
        use fenkra_solidos::Promoted;
        fn put(f: &mut fenkra_core::Feature, p: &Promoted) {
            // B516: âncoras dos campos de ponto ficam no comando, fora do tipo dele
            if let Promoted::Ancoras(a) = p {
                f.guardar_ancoras(a);
                return;
            }
            match (&mut f.kind, p) {
                (FeatureKind::Fillet(o) | FeatureKind::Chamfer(o), Promoted::Edges(k)) => {
                    if matches!(&o.edges, EdgeSel::Edges(m) if m.len() == k.len()) {
                        o.keys = k.clone();
                    }
                }
                (FeatureKind::SmFlange(a), Promoted::Edges(k)) if k.len() == 1 => a.edge_key = k[0].clone(),
                (FeatureKind::SmHem(a), Promoted::Edges(k)) if k.len() == 1 => a.edge_key = k[0].clone(),
                (FeatureKind::SmCurveFlange(a), Promoted::Edges(k)) if k.len() == 1 => a.edge_key = k[0].clone(),
                // B516: aba por laço (uma chave por aresta) e término "até a face"
                (FeatureKind::SmFlangeLoop(a), Promoted::Edges(k)) if k.len() == a.edges.len() => a.edge_keys = k.clone(),
                (FeatureKind::Extrude(e), Promoted::Ate(k)) => {
                    if let fenkra_core::Extent::UpToSurface(SurfRef::Face { key, .. }) = &mut e.extent {
                        *key = Some(*k);
                    }
                }
                (FeatureKind::Hole(h), Promoted::Ate(k)) => {
                    if let fenkra_core::Extent::UpToSurface(SurfRef::Face { key, .. }) = &mut h.depth {
                        *key = Some(*k);
                    }
                }
                (FeatureKind::StructMember(m), Promoted::Caminhos(c)) if c.len() == m.paths.len() => m.paths = c.clone(),
                (FeatureKind::Shell(s), Promoted::Faces(k)) if s.faces.len() == k.len() => s.face_keys = k.clone(),
                (FeatureKind::Draft(d), Promoted::Faces(k)) if d.faces.len() == k.len() => d.face_keys = k.clone(),
                (FeatureKind::Thickness(t), Promoted::Faces(k)) if t.faces.len() == k.len() => t.face_keys = k.clone(),
                (FeatureKind::DirectEdit(t), Promoted::Faces(k)) if t.faces.len() == k.len() => t.face_keys = k.clone(),
                // B15: rosca (uma face) e filete face-face (duas) ou completo (três)
                (FeatureKind::Thread(t), Promoted::Faces(k)) if k.len() == 1 => t.face_key = k[0].clone(),
                (FeatureKind::Fillet(o), Promoted::Faces(k))
                    if matches!((&o.mode, k.len()), (fenkra_core::EdgeMode::FaceFace(..), 2) | (fenkra_core::EdgeMode::FullRound { .. }, 3)) =>
                {
                    o.extra.face_keys = k.clone()
                }
                // B15: centro e direção fixos do furo passam a seguir a face ou a aresta clicada
                (FeatureKind::Hole(h), Promoted::Furo { pontos, dir }) if pontos.len() == h.points.len() => {
                    h.points = pontos.clone();
                    if let Some(d) = dir {
                        h.dir = Some(d.clone());
                    }
                }
                _ => {}
            }
        }
        for (id, p) in promoted {
            // o comando do documento aberto tem que ser o mesmo que foi calculado
            let same = match (self.sent_doc.as_ref().and_then(|d| d.feature(*id)), self.open.doc.feature(*id)) {
                (Some(a), Some(b)) => a.kind == b.kind,
                _ => false,
            };
            if !same {
                continue;
            }
            if let Some(f) = self.open.doc.feature_mut(*id) {
                put(f, p);
            }
            if let Some(f) = self.sent_doc.as_mut().and_then(|d| d.feature_mut(*id)) {
                put(f, p);
            }
            if let Some(f) = self.result_doc.as_mut().and_then(|d| d.feature_mut(*id)) {
                put(f, p);
            }
        }
        // B516: referências da pasta (plano de face, face extraída, eixo de face ou aresta) que só
        // tinham o ponto ganham a chave calculada no fim da linha do tempo
        fn put_ref(kind: &mut RefKind, ch: &fenkra_core::ChaveAncora) {
            use fenkra_core::ChaveAncora as C;
            match (kind, ch) {
                (RefKind::FacePlane { key: k @ None, .. } | RefKind::SurfExtract { key: k @ None, .. }, C::Face(f)) => *k = Some(*f),
                (RefKind::AxisLine { axis: AxisRef::Face { key: k @ None, .. }, .. }, C::Face(f)) => *k = Some(*f),
                (RefKind::AxisLine { axis: AxisRef::Edge { key: k @ None, .. }, .. }, C::Aresta(e)) => *k = Some(*e),
                _ => {}
            }
        }
        for (id, p) in promoted {
            let Promoted::Referencia(ch) = p else { continue };
            let same = match (self.sent_doc.as_ref().and_then(|d| d.reference(*id)), self.open.doc.reference(*id)) {
                (Some(a), Some(b)) => a.kind == b.kind,
                _ => false,
            };
            if !same {
                continue;
            }
            for d in [Some(&mut self.open.doc), self.sent_doc.as_mut(), self.result_doc.as_mut()].into_iter().flatten() {
                if let Some(r) = d.references.iter_mut().find(|r| r.id == *id) {
                    put_ref(&mut r.kind, ch);
                }
            }
        }
    }

    fn undo(&mut self) {
        let atual = self.open.doc.clone();
        if let Some((d, nome)) = self.hist.desfazer(atual) {
            self.open.doc = d;
            self.open.modified = true;
            self.toast(format!("{}: {nome}", tr("Desfeito")), false);
            self.request_recompute();
        }
    }

    fn redo(&mut self) {
        let atual = self.open.doc.clone();
        if let Some((d, nome)) = self.hist.refazer(atual) {
            self.open.doc = d;
            self.open.modified = true;
            self.toast(format!("{}: {nome}", tr("Refeito")), false);
            self.request_recompute();
        }
    }

    /// Plano a usar para um novo sketch/plano: o selecionado, ou XY.
    /// Plano para um novo sketch/plano: o plano ou a face clicada na viewport, senão o da árvore.
    /// Chave v2 da face escolhida, se ela for de um corpo e tiver papel conhecido.
    pub(crate) fn face_key_of(&self, p: Option<&crate::picking::Pick>) -> Option<FaceKey> {
        let crate::picking::Pick::Face { body, face, .. } = *p? else { return None };
        let r = self.result.as_ref()?;
        // B515: a face de uma superfície de referência tem chave própria (a superfície e o índice)
        if body >= crate::picking::SURF_BASE {
            return r.surfaces.get(body - crate::picking::SURF_BASE)?.face_key(face);
        }
        r.bodies.get(body)?.face_key(face)
    }

    /// Chave v2 da aresta escolhida (de corpo ou de superfície de referência, borda incluída).
    pub(crate) fn edge_key_of(&self, body: usize, edge: usize) -> Option<EdgeKey> {
        let r = self.result.as_ref()?;
        if body >= crate::picking::SURF_BASE {
            return r.surfaces.get(body - crate::picking::SURF_BASE)?.edge_key(edge);
        }
        r.bodies.get(body)?.edge_key(edge)
    }

    /// Ponta de aresta com chave no vértice clicado: o ponto passa a seguir a aresta.
    pub(crate) fn vertex_ref(&self, body: usize, pos: [f64; 3]) -> PointRef {
        let found = self.result.as_ref().and_then(|r| {
            // B515: vértice de superfície de referência também segue a aresta dela
            let m = crate::picking::mesh_of(r, body)?;
            (0..m.edge_ranges.len()).find_map(|e| {
                let l = crate::picking::edge_polyline(r, body, e);
                let near = |q: &[f64; 3]| (0..3).map(|i| (q[i] - pos[i]).powi(2)).sum::<f64>() < 1e-4;
                (l.first().is_some_and(near) || l.last().is_some_and(near)).then(|| self.edge_key_of(body, e)).flatten()
            })
        });
        found.map_or(PointRef::Fixed(pos), |edge| PointRef::Vertex { point: pos, edge })
    }

    fn plane_for_new(&mut self) -> PlaneRef {
        use crate::picking::Pick;
        match self.picks.first().copied() {
            Some(Pick::Plane(p)) => p,
            Some(Pick::Face { point, normal, owner, .. }) => {
                let n = normal.map(|v| v as f64);
                let helper = if n[2].abs() < 0.9 { [0., 0., 1.] } else { [1., 0., 0.] };
                // x = helper × n (no plano da face)
                let x = fenkra_kernel::cross(helper, n);
                let l = (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt().max(1e-12);
                let x = x.map(|v| v / l);
                let id = self.open.doc.add_face_plane(point.map(|v| v as f64), x, n, Some(owner));
                let k = self.face_key_of(self.picks.first());
                if let Some(RefKind::FacePlane { key, .. }) = self.open.doc.references.iter_mut().find(|r| r.id == id).map(|r| &mut r.kind) {
                    *key = k;
                }
                PlaneRef::Datum(id)
            }
            _ => self.selected_plane(),
        }
    }

    /// Pontos clicados nas faces selecionadas na viewport.
    pub fn picked_faces(&self) -> Vec<[f64; 3]> {
        self.picks
            .iter()
            .filter_map(|p| if let crate::picking::Pick::Face { point, .. } = p { Some(point.map(|v| v as f64)) } else { None })
            .collect()
    }

    /// Pontos médios das arestas selecionadas na viewport.
    pub fn picked_edges(&self) -> Vec<[f64; 3]> {
        self.picks
            .iter()
            .filter_map(|p| if let crate::picking::Pick::Edge { mid, .. } = p { Some(mid.map(|v| v as f64)) } else { None })
            .collect()
    }

    /// Chave v2 de cada face selecionada (paralelo a `picked_faces`): o picking sabe o corpo e o
    /// índice da face, e o resultado sabe o dono e o papel dela. `None` = só o ponto.
    pub fn picked_face_keys(&self) -> Vec<Option<FaceKey>> {
        self.picks
            .iter()
            .filter_map(|p| match p {
                crate::picking::Pick::Face { body, face, .. } => Some(self.result.as_ref().and_then(|r| r.bodies.get(*body)).and_then(|b| b.face_key(*face))),
                _ => None,
            })
            .collect()
    }

    /// Chave v2 de cada aresta selecionada (paralelo a `picked_edges`): as duas faces vizinhas.
    pub fn picked_edge_keys(&self) -> Vec<Option<EdgeKey>> {
        self.picks
            .iter()
            .filter_map(|p| match p {
                crate::picking::Pick::Edge { body, edge, .. } => Some(self.result.as_ref().and_then(|r| r.bodies.get(*body)).and_then(|b| b.edge_key(*edge))),
                _ => None,
            })
            .collect()
    }

    /// Entradas para geometria de referência a partir da seleção (viewport e, se `with_sel`, árvore).

    /// Seleção em cadeia: uma curva só escolhida puxa as vizinhas que a tocam nas pontas, entre as do
    /// mesmo sketch, as curvas de referência ou as arestas da mesma superfície.
    pub(crate) fn chained(&self, picked: Vec<CurveRef>) -> Vec<CurveRef> {
        use crate::picking::{edge_polyline, Pick, SURF_BASE};
        use fenkra_solidos::geo3d::{chain_indices, Curve3};
        let (Some(r), [one]) = (self.result.as_ref(), picked.as_slice()) else { return picked };
        let to64 = |p: &Vec<[f32; 3]>| p.iter().map(|q| q.map(|v| v as f64)).collect::<Vec<_>>();
        let mut all: Vec<(CurveRef, Vec<[f64; 3]>)> = vec![];
        match one {
            CurveRef::SketchCurve { sketch, .. } => {
                if let Some(sk) = r.sketches.iter().find(|s| s.feature == *sketch) {
                    all.extend(sk.ents.iter().filter(|(_, cons, _)| !*cons).map(|(c, _, p)| (CurveRef::SketchCurve { sketch: *sketch, curve: *c }, to64(p))));
                }
            }
            CurveRef::Ref(_) => all.extend(r.curves.iter().map(|c| (CurveRef::Ref(c.id), c.pts.clone()))),
            CurveRef::Edge(_) | CurveRef::BodyEdge { .. } => {
                for p in &self.picks {
                    if let Pick::Edge { body, .. } = *p {
                        if body >= SURF_BASE {
                            let lines = (0..).map(|e| edge_polyline(r, body, e)).take_while(|l| !l.is_empty());
                            all.extend(lines.map(|l| (CurveRef::Edge(l.clone()), l)));
                        }
                    }
                }
            }
            _ => {}
        }
        let same = |c: &CurveRef| match (c, one) {
            (CurveRef::Edge(a), _) if one.edge_pts().is_some() => one.edge_pts().is_some_and(|b| a.first() == b.first() && a.last() == b.last()),
            _ => c == one,
        };
        let Some(start) = all.iter().position(|(c, _)| same(c)) else { return picked };
        let Ok(cs) = all.iter().map(|(_, p)| Curve3::poly(p.clone(), false)).collect::<Result<Vec<_>, _>>() else { return picked };
        chain_indices(&cs, start, 1e-3).into_iter().map(|i| all[i].0.clone()).collect()
    }

    pub fn seed(&self, with_sel: bool) -> crate::geo_ui::Seed {
        use crate::picking::Pick;
        let mut s = crate::geo_ui::Seed::default();
        let d = self.doc();
        let add_ref = |s: &mut crate::geo_ui::Seed, id: Id| match d.reference(id).map(|r| r.kind.class()) {
            Some(RefClass::Plane) => s.planes.push(PlaneRef::Datum(id)),
            Some(RefClass::Point) => s.points.push(PointRef::Ref(id)),
            Some(RefClass::Curve) => s.curves.push(CurveRef::Ref(id)),
            Some(RefClass::Surface) => s.surface = Some(SurfRef::Ref(id)),
            None => {}
        };
        if with_sel {
            match self.sel {
                Sel::Origin(o) => s.planes.push(PlaneRef::Origin(o)),
                Sel::Ref(id) => add_ref(&mut s, id),
                // B511: forma livre aberta escolhida na árvore entra como superfície inteira
                Sel::Feature(id) if matches!(d.feature(id).map(|f| &f.kind), Some(FeatureKind::Forma(fm)) if fm.e_superficie()) => s.surface = Some(SurfRef::Ref(id)),
                // sketch escolhido na árvore: vale o plano dele e as curvas de verdade (os perfis)
                Sel::Feature(id) if crate::sketch_pub::plano(d, id).is_some() => {
                    s.planes.extend(crate::sketch_pub::plano(d, id));
                    if let Some(r) = &self.result {
                        s.curves.extend(crate::sketch_pub::perfis(r, id).into_iter().flatten());
                    }
                }
                _ => {}
            }
        }
        // elemento de sketch clicado sem plano nenhum: o plano do sketch preenche os campos de plano
        let plano_sk = self.picks.iter().find_map(|p| match p {
            Pick::SkCurve { sketch, .. } | Pick::SkPoint { sketch, .. } => crate::sketch_pub::plano(d, *sketch),
            _ => None,
        });
        for p in &self.picks {
            match *p {
                Pick::Vertex { pos, body } => s.points.push(self.vertex_ref(body, pos.map(|v| v as f64))),
                Pick::Edge { body, edge, .. } => {
                    if let Some(r) = &self.result {
                        let pts = crate::picking::edge_polyline(r, body, edge);
                        if pts.len() >= 2 {
                            let c = match self.edge_key_of(body, edge) {
                                Some(key) => CurveRef::BodyEdge { pts, key },
                                None => CurveRef::Edge(pts),
                            };
                            if let Some(a) = crate::sup3d::apoio_da_aresta(r, body, edge) {
                                s.apoios.push((c.clone(), a));
                            }
                            s.curves.push(c);
                        }
                    }
                }
                Pick::Face { body, point, normal, .. } if body >= crate::picking::SURF_BASE => {
                    if let Some(id) = self.result.as_ref().and_then(|r| crate::picking::surface_of(r, body)) {
                        s.surface = Some(SurfRef::Ref(id));
                        // B534: a face clicada, para a extração (dona = a superfície, chave = o índice)
                        s.face_sup = Some(SurfRef::Face { point: point.map(|v| v as f64), normal: normal.map(|v| v as f64), owner: Some(id), key: self.face_key_of(Some(p)) });
                    }
                }
                Pick::Face { point, normal, owner, .. } => {
                    s.surface = Some(SurfRef::Face { point: point.map(|v| v as f64), normal: normal.map(|v| v as f64), owner: Some(owner), key: self.face_key_of(Some(p)) })
                }
                Pick::Plane(pr) => s.planes.push(pr),
                Pick::Geo(id) => add_ref(&mut s, id),
                Pick::SkCurve { sketch, curve, .. } => s.curves.push(CurveRef::SketchCurve { sketch, curve }),
                Pick::SkPoint { sketch, point, .. } => s.points.push(PointRef::SketchPoint { sketch, point }),
                Pick::CurveVtx { curve, index, .. } => s.points.push(PointRef::CurveVertex { curve, index }),
            }
        }
        if s.planes.is_empty() {
            s.planes.extend(plano_sk);
        }
        s
    }

    fn selected_plane(&self) -> PlaneRef {
        match self.sel {
            Sel::Origin(o) => PlaneRef::Origin(o),
            Sel::Ref(id) if self.doc().reference(id).is_some_and(|r| r.kind.class() == RefClass::Plane) => PlaneRef::Datum(id),
            _ => PlaneRef::Origin(OriginPlane::XY),
        }
    }

    /// Sketch para um novo comando: o selecionado, ou o último antes do marcador.
    fn selected_sketch(&self, need_points: bool) -> Option<Id> {
        let d = self.doc();
        let ok = |f: &Feature| match &f.kind {
            FeatureKind::Sketch(s) => !need_points || !s.data.hole_points().is_empty(),
            _ => false,
        };
        if let Sel::Feature(id) = self.sel {
            // B578: um domínio escolhido na árvore é o perfil no lugar do sketch
            if !need_points && d.dominio(id).is_some() {
                return Some(id);
            }
            if let Some(f) = d.feature(id) {
                if ok(f) {
                    return Some(id);
                }
            }
        }
        // curva do wireframe pré-selecionada também serve de perfil
        if let Sel::Ref(id) = self.sel {
            if !need_points && d.reference(id).is_some_and(|r| r.kind.class() == RefClass::Curve) {
                return Some(id);
            }
        }
        // sketch clicado na viewport (uma curva ou ponto dele)
        for p in &self.picks {
            if let crate::picking::Pick::SkCurve { sketch, .. } | crate::picking::Pick::SkPoint { sketch, .. } = p {
                if d.feature(*sketch).is_some_and(|f| ok(f)) {
                    return Some(*sketch);
                }
            }
        }
        // o sketch concluído há pouco (marcado como atual na árvore)
        if matches!(self.sel, Sel::None) {
            if let Some(f) = self.recem.and_then(|id| d.feature(id)).filter(|f| ok(f)) {
                if let FeatureKind::Sketch(s) = &f.kind {
                    if !s.data.curves.iter().all(|c| c.construction) {
                        return Some(f.id);
                    }
                }
            }
        }
        // nada escolhido: o sketch recém-concluído (último da linha do tempo) com perfil
        if matches!(self.sel, Sel::None) || matches!(self.sel, Sel::Feature(id) if d.feature(id).is_some_and(|f| matches!(f.kind, FeatureKind::Sketch(_)))) {
            if let Some(f) = d.features.last().filter(|f| ok(f)) {
                if let FeatureKind::Sketch(s) = &f.kind {
                    if !s.data.curves.iter().all(|c| c.construction) {
                        return Some(f.id);
                    }
                }
            }
        }
        None
    }

    fn command(&mut self, c: Cmd) {
        // B554: escolher um comando (inclusive o mesmo ícone de novo) solta o preso; só a reabertura mantém
        if !self.reabrindo {
            self.preso.soltar();
        }
        // B441: lembra o comando para sugerir os próximos quando ele terminar
        crate::proximo::registrar(c, &crate::proximo::contexto(self));
        self.repetir.registrar(c);
        if let Cmd::Pmi(i) = c {
            crate::pmi_ui::command(self, i);
            return;
        }
        if let Cmd::Dwg(i) = c {
            crate::dwg_ui::command(self, i);
            return;
        }
        if crate::asm_ui::command(self, c) {
            return;
        }
        if let Cmd::Forma(p) = c {
            crate::forma_ui::comecar(self, p);
            return;
        }
        // B509: Medir não cria recurso; abre o painel do paquímetro
        if let Cmd::Medir = c {
            self.sair_da_sessao();
            crate::medir_ui::abrir(self);
            return;
        }
        self.medir = None;
        self.sair_da_sessao();
        let snapshot = self.open.doc.clone();
        let sel_now = self.sel;
        let s = |v: &str| v.to_string();
        let uses_plane = matches!(c, Cmd::Sketch | Cmd::Hole | Cmd::HoleCounterbore | Cmd::HoleCountersink | Cmd::HoleTapped | Cmd::Prim(_));
        let plane = if uses_plane { self.plane_for_new() } else { self.selected_plane() };
        let sketch = self.selected_sketch(false);
        let edges = self.picked_edges();
        let faces = self.picked_faces();
        let edge_keys = self.picked_edge_keys();
        let face_keys = self.picked_face_keys();
        // B95: faces escolhidas por regra (tangentes, concêntricas) gravam só a semente e a regra
        let (faces_r, keys_r, regras_f) = crate::selecao_regras::faces_com_regra(&self.picks, &faces, &face_keys);
        let seed = match c {
            Cmd::Rib | Cmd::Slot | Cmd::PatternLinear | Cmd::PatternCircular | Cmd::PatternPoints => self.seed(true),
            Cmd::StMember | Cmd::StPlate | Cmd::StGusset => self.seed(true),
            Cmd::SplitBody | Cmd::ThickSurface | Cmd::CloseSurface | Cmd::SewSurface | Cmd::BoundaryFill => self.seed(true),
            Cmd::Geo(k) => {
                let mut s = self.seed(true);
                if matches!(k, crate::geo_ui::GeoKind::SurfFill | crate::geo_ui::GeoKind::OpJoin | crate::geo_ui::GeoKind::CurveJoin) {
                    s.curves = self.chained(std::mem::take(&mut s.curves));
                }
                // face clicada para um tipo que usa plano: vira um plano da face
                if k.uses_plane() && s.planes.is_empty() && s.surface.is_some() {
                    s.planes.push(self.plane_for_new());
                }
                s
            }
            _ => Default::default(),
        };
        // plano pré-selecionado (árvore ou viewport) — sem ele, os campos de plano ficam a escolher
        let pre_plane = matches!(self.sel, Sel::Origin(_))
            || matches!(self.sel, Sel::Ref(id) if self.doc().reference(id).is_some_and(|r| r.kind.class() == RefClass::Plane))
            || self.picks.iter().any(|p| matches!(p, crate::picking::Pick::Plane(_) | crate::picking::Pick::Face { .. }));
        let opt_plane = if pre_plane { plane } else { crate::slots::plane() };
        let up_to = opt_plane;
        let sk_or_unset = sketch.unwrap_or(crate::slots::UNSET_SKETCH);
        if c == Cmd::Sketch && !pre_plane {
            // sketch precisa de um plano: espera o clique num plano/face (ou na árvore)
            self.sketch_wait_plane = true;
            self.toast("Escolha o plano ou a face do sketch (na viewport ou na árvore) — Esc cancela", false);
            return;
        }
        let d = &mut self.open.doc;
        let new_sel = match c {
            Cmd::Sketch => {
                let on_face = matches!(plane, PlaneRef::Datum(id) if d.reference(id).is_some_and(|r| matches!(r.kind, RefKind::FacePlane { .. })));
                let geo = match sel_now {
                    Sel::Folder(fo) if d.folder(fo).is_some_and(|x| x.kind == FolderKind::Geometria) => Some(fo),
                    _ if self.settings.sketch_in_geometry && !on_face => Some(
                        d.folders.iter().find(|f| f.kind == FolderKind::Geometria).map(|f| f.id).unwrap_or_else(|| d.default_geometry_folder()),
                    ),
                    _ => None,
                };
                let id = match geo {
                    Some(fo) => d.add_free_sketch(plane, fo),
                    None => d.add_feature(FeatureKind::Sketch(Sketch { plane, data: Default::default() })),
                };
                self.begin_sketch_pending = Some(id);
                Sel::Feature(id)
            }
            Cmd::Extrude | Cmd::ExtrudeMid | Cmd::ExtrudeUpTo | Cmd::Cut | Cmd::CutBlind | Cmd::CutUpTo => {
                let sk = sk_or_unset;
                let cut = matches!(c, Cmd::Cut | Cmd::CutBlind | Cmd::CutUpTo);
                let extent = match c {
                    Cmd::Extrude => Extent::Blind(s("20")),
                    Cmd::ExtrudeMid => Extent::Symmetric(s("20")),
                    Cmd::CutBlind => Extent::Blind(s("5")),
                    Cmd::ExtrudeUpTo | Cmd::CutUpTo => Extent::UpTo(up_to),
                    _ => Extent::ThroughAll,
                };
                Sel::Feature(d.add_feature(FeatureKind::Extrude(Extrude { thin_side: 0, sketch: sk, op: if cut { BoolOp::Cut } else { BoolOp::Add }, extent, reverse: false, taper: s("0"), thin: None, dir: None, ends: Default::default() })))
            }
            Cmd::Revolve | Cmd::Groove => {
                let sk = sk_or_unset;
                let axis = self.seed(true).curves.first().map(crate::geo_ui::axis_of).unwrap_or_else(crate::slots::axis);
                let d = &mut self.open.doc;
                Sel::Feature(d.add_feature(FeatureKind::Revolve(Revolve { thin_side: 0,
                    sketch: sk,
                    axis,
                    angle: s("360"),
                    symmetric: false,
                    op: if c == Cmd::Groove { BoolOp::Cut } else { BoolOp::Add },
                    thin: None,
                    angle2: None,
                })))
            }
            Cmd::Rib | Cmd::Slot => {
                let sk = sk_or_unset;
                let spine = seed.curves.first().cloned().unwrap_or_else(crate::slots::curve);
                Sel::Feature(d.add_feature(FeatureKind::Sweep(Sweep {
                    sketch: sk,
                    spine,
                    mode: SweepMode::Corrigido,
                    op: if c == Cmd::Slot { BoolOp::Cut } else { BoolOp::Add },
                    thin: None,
                })))
            }
            Cmd::Loft | Cmd::LoftCut => {
                // só o sketch pré-selecionado; os outros entram clicando na árvore
                let sections: Vec<Id> = sketch.into_iter().collect();
                Sel::Feature(d.add_feature(FeatureKind::Loft(Loft { sections, ruled: false, closed: false, op: if c == Cmd::LoftCut { BoolOp::Cut } else { BoolOp::Add }, torcao: vec![], inicio: Default::default(), fim: Default::default() })))
            }
            Cmd::Prim(kind) => {
                let v: [&str; 4] = match kind {
                    PrimKind::Caixa => ["40", "30", "20", "0"],
                    PrimKind::Cilindro => ["10", "30", "0", "0"],
                    PrimKind::Esfera => ["15", "0", "0", "0"],
                    PrimKind::Cone => ["15", "5", "30", "0"],
                    PrimKind::Toro => ["20", "5", "0", "0"],
                    PrimKind::Cunha => ["40", "30", "20", "10"],
                    PrimKind::Prisma => ["6", "15", "20", "0"],
                };
                Sel::Feature(d.add_feature(FeatureKind::Primitive(Primitive { kind, plane, a: s(v[0]), b: s(v[1]), c: s(v[2]), d: s(v[3]), op: BoolOp::Add })))
            }
            Cmd::Pmi(_) | Cmd::Dwg(_) => return,
            Cmd::StLibrary => {
                self.st_lib_open = true;
                return;
            }
            Cmd::StCutList => {
                self.st_cut_open = true;
                return;
            }
            Cmd::StCorners => {
                self.st_cantos_open = true;
                return;
            }
            Cmd::StAcesso => {
                crate::st_acesso_ui::abrir(self);
                return;
            }
            Cmd::StAssembly => {
                crate::st_montagem_ui::abrir(self);
                return;
            }
            Cmd::StMember => {
                let paths: Vec<CurveRef> = seed.curves.clone();
                let fam = crate::st_ui::families(&self.settings).into_iter().next().unwrap();
                let (des, dims) = fam.sizes[3.min(fam.sizes.len() - 1)].clone();
                let rule = self.settings.user_profiles.iter().find(|u| u.name == fam.name).map(|u| (u.anchor, u.angle)).unwrap_or((0, 0.));
                if paths.is_empty() {
                    // o comando abre pedindo o esqueleto: cada clique em linha entra no membro; sem linhas, ao concluir, nada é criado
                    self.toast(crate::i18n::tr("Clique nas linhas do esqueleto no 3D (arestas, linhas ou curvas de referência); sem linhas o membro não é criado"), false);
                }
                // B226: linhas contíguas formam um grupo; cada grupo vira um membro com perfil, rotação e
                // folgas próprios (sem linhas, um único membro vazio espera o esqueleto)
                let grupos: Vec<Vec<CurveRef>> = if paths.len() > 1 {
                    fenkra_solidos::skeleton_groups(&self.open.doc, &paths).into_iter().map(|g| g.into_iter().map(|i| paths[i].clone()).collect()).collect()
                } else {
                    vec![paths]
                };
                let d = &mut self.open.doc;
                let ids: Vec<Id> = grupos
                    .into_iter()
                    .map(|paths| {
                        d.add_feature(FeatureKind::StructMember(StructMember {
                            paths,
                            family: fam.name.clone(),
                            designation: des.clone(),
                            kind: fam.kind,
                            dims: dims.iter().map(|v| fmt(*v)).collect(),
                            anchor: rule.0,
                            angle: fmt(rule.1),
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
                        }))
                    })
                    .collect();
                if ids.len() > 1 {
                    self.toast(format!("{} {}", ids.len(), crate::i18n::tr("grupos de linhas contíguas: um membro para cada, com perfil próprio")), false);
                }
                Sel::Feature(ids[0])
            }
            Cmd::StPlate | Cmd::StGusset => {
                let at = seed.points.iter().find_map(|p| match p {
                    PointRef::Fixed(q) => Some(*q),
                    _ => None,
                });
                // B255: a placa também nasce de uma face clicada (a da ponta) e o reforço de uma aresta
                let at = at.or_else(|| if c == Cmd::StPlate { faces.first().copied() } else { edges.first().copied() });
                let Some(at) = at else {
                    self.toast("Selecione a face da ponta (placa) ou a aresta de encontro dos membros (reforço)", true);
                    return;
                };
                Sel::Feature(d.add_feature(if c == Cmd::StPlate {
                    FeatureKind::StructPlate(StructPlate::nova(at, "8", "10"))
                } else {
                    FeatureKind::StructGusset(StructGusset::novo(at, "80", "6", "10"))
                }))
            }
            Cmd::SmParams => {
                if d.sheet.is_none() {
                    d.sheet = Some(SheetParams::default());
                }
                self.sheet_open = true;
                return;
            }
            Cmd::SmUnfold => {
                let sp = d.sheet.get_or_insert_with(SheetParams::default);
                sp.flat = !sp.flat;
                let msg = if sp.flat { "Planificada (desdobrada) — o mesmo comando dobra de novo" } else { "Dobrada" };
                self.toast(msg, false);
                return;
            }
            Cmd::SmLoftFlange | Cmd::SmUnfoldPartial(_) | Cmd::SmConvert => {
                if d.sheet.is_none() {
                    d.sheet = Some(SheetParams::default());
                }
                let face = self.picks.iter().find_map(|p| match p {
                    crate::picking::Pick::Face { point, .. } => Some(point.map(|v| v as f64)),
                    _ => None,
                });
                let d = &mut self.open.doc;
                Sel::Feature(d.add_feature(match c {
                    Cmd::SmLoftFlange => FeatureKind::SmLoftFlange(SmLoftFlange { a: crate::slots::UNSET_SKETCH, b: crate::slots::UNSET_SKETCH, ruled: true, flip: false }),
                    Cmd::SmUnfoldPartial(refold) => FeatureKind::SmUnfoldPartial(SmUnfoldPartial { features: vec![], refold }),
                    _ => FeatureKind::SmConvert(SmConvert { face: face.unwrap_or([0.; 3]), thickness: String::new(), open_faces: vec![], solido: false }),
                }))
            }
            Cmd::SmWall | Cmd::SmStamp | Cmd::SmFlangedHole | Cmd::SmCut | Cmd::SmProfileFlange => {
                if d.sheet.is_none() {
                    d.sheet = Some(SheetParams::default());
                }
                let sk = sk_or_unset;
                // furo flangeado sem sketch: os pontos clicados nas faces (como um furo)
                let face_pts: Vec<[f64; 3]> = self.picks.iter().filter_map(|p| match p {
                    crate::picking::Pick::Face { point, .. } => Some(point.map(|v| v as f64)),
                    _ => None,
                }).collect();
                let d = &mut self.open.doc;
                Sel::Feature(d.add_feature(match c {
                    Cmd::SmWall => FeatureKind::SmWall(SmWall { sketch: sk, reverse: false, offset: String::new(), mid: false, surface: None }),
                    Cmd::SmStamp => FeatureKind::SmStamp(SmStamp { sketch: sk, depth: s("3"), flip: false, kind: 0, width: String::new(), punch: None }),
                    Cmd::SmCut => FeatureKind::SmCut(SmCut { sketch: sk, mode: 0, offset: String::new(), draft: s("5"), height: s("4"), flip: false, normal_face: false }),
                    Cmd::SmProfileFlange => FeatureKind::SmProfileFlange(SmProfileFlange { sketch: sk, l1: s("0"), l2: s("40"), radius: None, flip: false }),
                    _ => FeatureKind::SmFlangedHole(SmFlangedHole {
                        sketch: sk,
                        diameter: s("8"),
                        height: s("4"),
                        flip: false,
                        points: if crate::slots::is_unset(sk) { face_pts } else { vec![] },
                        standard: String::new(),
                    }),
                }))
            }
            Cmd::SmCone => {
                if d.sheet.is_none() {
                    d.sheet = Some(SheetParams::default());
                }
                // o centro da boca menor é o vértice clicado, se houver; senão a origem
                let center = self.picks.iter().find_map(|p| match p {
                    crate::picking::Pick::Vertex { pos, .. } => Some(pos.map(|v| v as f64)),
                    _ => None,
                });
                let d = &mut self.open.doc;
                Sel::Feature(d.add_feature(FeatureKind::SmCone(SmCone { r1: s("20"), r2: s("40"), height: s("50"), center: center.unwrap_or([0.; 3]), k: None })))
            }
            Cmd::SmSurfFlange => {
                if d.sheet.is_none() {
                    d.sheet = Some(SheetParams::default());
                }
                // suporte: superfície/plano escolhido; face da web: o ponto clicado numa face do corpo
                let seed = self.seed(true);
                let face = self.picks.iter().find_map(|p| match p {
                    crate::picking::Pick::Face { point, .. } => Some(point.map(|v| v as f64)),
                    _ => None,
                });
                // B579: o suporte vem de uma superfície ou de um plano já escolhido; a face clicada sozinha é a da web, não o
                // suporte. Sem nada, nasce "a escolher": o campo fica ativo e o próximo clique numa face (de sólido ou de
                // superfície) o preenche (com o plano YZ de padrão o campo parecia pronto e o clique não entrava)
                let faces_clicadas = self.picks.iter().filter(|p| matches!(p, crate::picking::Pick::Face { .. })).count();
                let support = match seed.surface {
                    Some(SurfRef::Ref(id)) => SurfRef::Ref(id),
                    Some(face) if faces_clicadas >= 2 => face,
                    _ => seed.planes.last().map(|p| SurfRef::Plane(*p)).unwrap_or_else(crate::slots::surf),
                };
                let d = &mut self.open.doc;
                Sel::Feature(d.add_feature(FeatureKind::SmSurfFlange(SmSurfFlange { support, face: face.unwrap_or([0.; 3]), length: s("20"), radius: None, flip: false, keep_base: false, mode: 0, angle: "90".into(), limites: Default::default(), side: 0, inv_lado: false })))
            }
            Cmd::SmCurveFlange | Cmd::SmCornerRelief | Cmd::SmCornerClose | Cmd::SmArcSlot => {
                if d.sheet.is_none() {
                    d.sheet = Some(SheetParams::default());
                }
                use crate::picking::Pick;
                let edge: Vec<[f64; 3]> = self
                    .picks
                    .iter()
                    .find_map(|p| match (p, self.result.as_ref()) {
                        (Pick::Edge { body, edge, .. }, Some(r)) => Some(crate::picking::edge_polyline(r, *body, *edge)),
                        _ => None,
                    })
                    .unwrap_or_default();
                let at = self.picks.iter().find_map(|p| match p {
                    Pick::Vertex { pos, .. } => Some(pos.map(|v| v as f64)),
                    Pick::Face { point, .. } => Some(point.map(|v| v as f64)),
                    _ => None,
                });
                let d = &mut self.open.doc;
                Sel::Feature(d.add_feature(match c {
                    Cmd::SmCurveFlange => FeatureKind::SmCurveFlange(SmCurveFlange { edge, length: s("15"), flip: false, angle: s("90"), radius: None, side: 0, edge_key: None, so_aresta: true, reta: None }),
                    Cmd::SmArcSlot => FeatureKind::SmArcSlot(SmArcSlot { center: at.unwrap_or([0.; 3]), radius: s("20"), width: s("6"), start: s("0"), sweep: s("90") }),
                    Cmd::SmCornerClose => FeatureKind::SmCornerClose(SmCornerClose { at: at.unwrap_or([0.; 3]), kind: 1, gap: s("0.5"), ratio: s("1"), narrow: false, propagate: false, invert: false, relief_kind: 0, relief_size: String::new() }),
                    // o tamanho padrão do canto vem do estilo da chapa, quando ele define um
                    _ => {
                        let tam = d.sheet_efetivo().map(|e| e.corner).filter(|c| !c.trim().is_empty()).unwrap_or_else(|| s("4"));
                        FeatureKind::SmCornerRelief(SmCornerRelief { at: at.unwrap_or([0.; 3]), size: tam, kind: 0 })
                    }
                }))
            }
            Cmd::SmFlange | Cmd::SmFlangeLoop | Cmd::SmHem | Cmd::SmJoggle | Cmd::SmBend | Cmd::SmLouver => {
                if d.sheet.is_none() {
                    d.sheet = Some(SheetParams::default());
                }
                use crate::picking::Pick;
                let edge = self.picks.iter().find_map(|p| match p {
                    Pick::Edge { mid, .. } => Some(mid.map(|v| v as f64)),
                    _ => None,
                });
                let edges: Vec<[f64; 3]> = self.picks.iter().filter_map(|p| match p {
                    Pick::Edge { mid, .. } => Some(mid.map(|v| v as f64)),
                    _ => None,
                }).collect();
                let verts: Vec<[f64; 3]> = self.picks.iter().filter_map(|p| match p {
                    Pick::Vertex { pos, .. } => Some(pos.map(|v| v as f64)),
                    _ => None,
                }).collect();
                // comando de aba unificado (B31): várias arestas escolhidas já abrem no modo laço
                let c = if c == Cmd::SmFlange && edges.len() >= 2 { Cmd::SmFlangeLoop } else { c };
                // aresta curva escolhida antes: a aba já abre seguindo a curva (teste da alpha.38)
                let mut curva: Option<Vec<[f64; 3]>> = if c == Cmd::SmFlange && edges.len() == 1 {
                    self.picks.iter().find_map(|p| match (p, self.result.as_ref()) {
                        (Pick::Edge { body, edge, .. }, Some(r)) if !crate::slots::polilinha_reta(&crate::picking::edge_polyline(r, *body, *edge)) => Some(crate::picking::edge_polyline(r, *body, *edge)),
                        _ => None,
                    })
                } else {
                    None
                };
                curva = curva.filter(|p| p.len() >= 2);
                let d = &mut self.open.doc;
                Sel::Feature(d.add_feature(match c {
                    Cmd::SmFlange if curva.is_some() => FeatureKind::SmCurveFlange(SmCurveFlange { edge: curva.take().unwrap_or_default(), length: s("20"), flip: false, angle: s("90"), radius: None, side: 0, edge_key: None, so_aresta: true, reta: None }),
                    Cmd::SmFlange => FeatureKind::SmFlange(SmFlange {
                        edge: edge.unwrap_or([0.; 3]),
                        length: s("20"),
                        angle: s("90"),
                        radius: None,
                        off1: s("0"),
                        off2: s("0"),
                        flip: false,
                        relief: None,
                        relief_kind: 0,
                        side: 0,
                        miter: false,
                        min_gap: true,
                        edge_key: None,
                    }),
                    // uma aresta escolhida vira o laço da face; várias arestas valem como estão
                    Cmd::SmFlangeLoop => FeatureKind::SmFlangeLoop(SmFlangeLoop {
                        loop_all: edges.len() <= 1,
                        edges: if edges.is_empty() { vec![[0.; 3]] } else { edges },
                        edge_keys: vec![],
                        extent: ExtensaoAba::Inteira,
                        invert: false,
                        length: s("20"),
                        angle: s("90"),
                        radius: None,
                        flip: false,
                        side: 0,
                        miter: true,
                        relief: None,
                        relief_kind: 0,
                        seguir: false,
                    }),
                    Cmd::SmHem => FeatureKind::SmHem(SmHem { edge: edge.unwrap_or([0.; 3]), length: s("8"), gap: s("0"), flip: false, kind: 0, edge_key: None }),
                    // B469: sem dois vértices clicados a dobra nasce sem linha (pontas iguais): o
                    // clique na face fixa põe a linha no meio dela, em vez de uma linha solta na ponta
                    Cmd::SmBend => FeatureKind::SmBend(SmBend {
                        a: if verts.len() >= 2 { verts[0] } else { [0.; 3] },
                        b: if verts.len() >= 2 { verts[1] } else { [0.; 3] },
                        angle: s("90"),
                        radius: None,
                        flip: false,
                        down: false,
                        sketch: None,
                        position: 0, cega: None,
                    }),
                    Cmd::SmLouver => FeatureKind::SmLouver(SmLouver {
                        a: verts.first().copied().unwrap_or([0.; 3]),
                        b: verts.get(1).copied().unwrap_or([0., 10., 0.]),
                        width: s("12"),
                        height: s("5"),
                        flip: false,
                        down: false,
                    }),
                    _ => FeatureKind::SmJoggle(SmJoggle {
                        a: verts.first().copied().unwrap_or([0.; 3]),
                        b: verts.get(1).copied().unwrap_or([0., 10., 0.]),
                        depth: s("3"),
                        run: s("6"),
                        flip: false,
                        angle: None,
                        plane: None,
                        keep_length: false,
                    }),
                }))
            }
            // tratado no começo de `command`: nasce do arraste no plano
            Cmd::Forma(_) => return,
            Cmd::Stiffener => {
                let sk = sk_or_unset;
                Sel::Feature(d.add_feature(FeatureKind::Stiffener(Stiffener { sketch: sk, thickness: s("3"), depth: s("20"), reverse: false, to_body: false, side: 0 })))
            }
            Cmd::Plastico(t) => {
                let k = crate::plastico_rec_ui::criar(d, t, sk_or_unset);
                Sel::Feature(d.add_feature(k))
            }
            Cmd::StWeld => {
                // as faces já selecionadas formam o conjunto 1; o próximo clique entra no conjunto 2
                let mut w = StructWeld::novo("5");
                for (i, p) in faces.iter().enumerate() {
                    w.adicionar(*p, face_keys.get(i).cloned().flatten());
                }
                w.picking_b = !w.faces.is_empty();
                Sel::Feature(d.add_feature(FeatureKind::StructWeld(w)))
            }
            Cmd::Shell => Sel::Feature(d.add_feature(FeatureKind::Shell(Shell { espessuras: vec![], faces: faces_r.clone(), thickness: s("2"), outward: false, face_keys: keys_r.clone(), closed: false, regras: regras_f.clone() }))),
            Cmd::Draft => Sel::Feature(d.add_feature(FeatureKind::Draft(Draft { faces: faces_r.clone(), neutral: opt_plane, angle: s("3"), reverse: false, face_keys: keys_r.clone(), regras: regras_f.clone() }))),
            Cmd::Thickness => Sel::Feature(d.add_feature(FeatureKind::Thickness(Thickness { faces: faces_r.clone(), value: s("2"), face_keys: keys_r.clone(), remove: false, regras: regras_f.clone() }))),
            Cmd::DirectEdit(i) => {
                let mut e = fenkra_core::DirectEdit::novo(fenkra_core::OpDireta::ALL[i as usize % fenkra_core::OpDireta::ALL.len()]);
                e.faces = faces_r.clone();
                e.face_keys = keys_r.clone();
                e.regras = regras_f.clone();
                Sel::Feature(d.add_feature(FeatureKind::DirectEdit(e)))
            }
            Cmd::Thread => Sel::Feature(d.add_feature(FeatureKind::Thread(Thread { face: faces.last().copied().unwrap_or([0.; 3]), spec: s("M10x1.5"), length: s("15"), modeled: false, end: None, start: String::new(), face_key: None }))),
            Cmd::PatternLinear | Cmd::PatternCircular | Cmd::PatternPoints | Cmd::Mirror => {
                let sources: Vec<Id> = match sel_now {
                    Sel::Feature(id) if d.feature(id).is_some_and(|f| crate::feat_ui::is_shape(&f.kind)) => vec![id],
                    _ => vec![],
                };
                let kind = match c {
                    Cmd::PatternLinear => Some(0),
                    Cmd::PatternCircular => Some(1),
                    Cmd::PatternPoints => Some(2),
                    _ => None,
                };
                Sel::Feature(d.add_feature(match kind {
                    Some(i) => FeatureKind::Pattern(Pattern { kind: crate::feat_ui::default_pattern(i, &seed), sources, skip: Default::default() }),
                    None => FeatureKind::Mirror(Mirror { plane: opt_plane, sources }),
                }))
            }
            Cmd::Scale => Sel::Feature(d.add_feature(FeatureKind::Scale(Scale { center: PointRef::Origin, factor: s("2") }))),
            Cmd::MoveBody(i) => Sel::Feature(d.add_feature(FeatureKind::MoveBody(MoveBody { xf: crate::feat_ui::default_move(i as usize) }))),
            Cmd::ExtrudeDraftFillet => {
                // atalho de manufatura: extrusão com saída + filete nas arestas criadas por ela
                let sk = sk_or_unset;
                let ex = d.add_feature(FeatureKind::Extrude(Extrude { thin_side: 0, sketch: sk, op: BoolOp::Add, extent: Extent::Blind(s("20")), reverse: false, taper: s("3"), thin: None, dir: None, ends: Default::default() }));
                d.add_feature(FeatureKind::Fillet(EdgeOp { value: s("1"), edges: EdgeSel::CreatedBy(ex), mode: EdgeMode::Constant, prop: Default::default(), keys: vec![], extra: Default::default() }));
                Sel::Feature(ex)
            }
            Cmd::SplitBody | Cmd::ThickSurface | Cmd::CloseSurface | Cmd::SewSurface | Cmd::BoundaryFill => {
                // superfície da seleção (ou a última superfície de referência; senão, o plano)
                let surface = seed.surface.or_else(|| seed.planes.first().map(|p| SurfRef::Plane(*p))).unwrap_or_else(crate::slots::surf);
                Sel::Feature(d.add_feature(match c {
                    Cmd::SplitBody => FeatureKind::SplitBody(SplitBody { surface, flip: false }),
                    Cmd::ThickSurface => FeatureKind::ThickSurface(ThickSurface { surface, t1: s("2"), t2: s("0"), op: BoolOp::Add, simetrico: false, dir: None }),
                    Cmd::CloseSurface => FeatureKind::CloseSurface(CloseSurface { surface, tol: s("0.01"), op: BoolOp::Add }),
                    Cmd::SewSurface => FeatureKind::SewSurface(SewSurface { surface, remove: false, flip: false }),
                    _ => {
                        let mut tools = vec![surface];
                        tools.extend(seed.planes.iter().map(|p| SurfRef::Plane(*p)));
                        FeatureKind::BoundaryFill(BoundaryFill { tools, exclude: vec![], op: BoolOp::Add })
                    }
                }))
            }
            Cmd::PointRepeat => {
                let Some(curve) = self.seed(true).curves.first().cloned() else {
                    self.toast("Selecione uma curva (aresta, linha, curva do wireframe ou do sketch) e use Repetir pontos", true);
                    return;
                };
                self.repeat = Some(Repeat { curve, count: "5".into(), spacing: "10".into(), by_spacing: false, ends: true, planes: false });
                return;
            }
            Cmd::Extract => {
                self.extract = Some(self.extract_last);
                return;
            }
            Cmd::ImportarArquivo => {
                self.com_confirmacao(Acao::Importar);
                return;
            }
            Cmd::MeshImport => {
                let Some(p) = crate::dialogo_dono::novo().add_filter(tr("Malha"), &["stl", "obj", "ply", "3mf"]).pick_file() else { return };
                match crate::malha_ui::importar_para_doc(d, &p) {
                    Ok(id) => Sel::Feature(id),
                    Err(e) => {
                        self.toast(e, true);
                        return;
                    }
                }
            }
            Cmd::Cam(a) => {
                crate::cam_ui::acionar(self, a);
                return;
            }
            Cmd::Render => {
                crate::render_ui::abrir();
                return;
            }
            Cmd::Impressao => {
                self.abrir_impressao();
                return;
            }
            Cmd::Malha(a) => match crate::malha_ui::nova_op(a, d) {
                Ok(op) => Sel::Feature(d.add_feature(FeatureKind::MeshOp(fenkra_core::malha::MeshOp { op }))),
                Err(e) => {
                    self.toast(tr(e), true);
                    return;
                }
            },
            Cmd::Combine(op) => {
                let active = d.active_collector;
                let Some(tool) = d.collectors.iter().find(|c| c.id != active).map(|c| c.id) else {
                    self.toast("Crie outro coletor de corpos com o corpo ferramenta primeiro", true);
                    return;
                };
                Sel::Feature(d.add_feature(FeatureKind::Combine(Combine { tool, op, keep_tool: false })))
            }
            Cmd::FilletFaceFace | Cmd::FilletFull => {
                let f = |k: usize| faces.get(k).copied().unwrap_or([0.; 3]);
                let mode = if c == Cmd::FilletFull { EdgeMode::FullRound { mid: f(0), a: f(1), b: f(2) } } else { EdgeMode::FaceFace(f(0), f(1)) };
                Sel::Feature(d.add_feature(FeatureKind::Fillet(EdgeOp { value: s("2"), edges: EdgeSel::AllOfBody, mode, prop: Default::default(), keys: vec![], extra: Default::default() })))
            }
            Cmd::Hole | Cmd::HoleCounterbore | Cmd::HoleCountersink | Cmd::HoleTapped => {
                // vértices / pontos selecionados: um furo em cada, normal à superfície (sem sketch)
                // centros: sketch com pontos pré-selecionado, ou vértices/pontos clicados; senão a escolher
                let pts3: Vec<PointRef> = self.seed(true).points;
                let sk = match self.selected_sketch(true) {
                    Some(sk) => sk,
                    None if !pts3.is_empty() => Id(0),
                    None => crate::slots::UNSET_SKETCH,
                };
                let d = &mut self.open.doc;
                let m = fenkra_solidos::hardware::metric("M6").unwrap();
                let (kind, diameter, thread, std) = match c {
                    Cmd::HoleCounterbore => (
                        HoleKind::Rebaixado { diameter: m.cbore_diameter.to_string(), depth: m.cbore_depth.to_string() },
                        m.clearance[1],
                        None,
                        "M6 passagem normal",
                    ),
                    Cmd::HoleCountersink => (HoleKind::Escareado { diameter: m.csink_diameter.to_string(), angle: s("90") }, m.clearance[1], None, "M6 passagem normal"),
                    Cmd::HoleTapped => (HoleKind::Simples, m.tap_drill, Some(format!("M6x{}", m.pitch)), "M6 roscado"),
                    _ => (HoleKind::Simples, m.clearance[1], None, "M6 passagem normal"),
                };
                let mut furo = Hole {
                    sketch: sk,
                    kind,
                    diameter: diameter.to_string(),
                    depth: Extent::ThroughAll,
                    thread,
                    thread_modeled: false,
                    standard: Some(s(std)),
                    points: if sk == Id(0) { pts3 } else { vec![] }, dir: None, reverse: false, tip: None, taper: "0".into(), left_hand: false, extra: Default::default(),
                };
                // B495: o comando abre com as opções da última vez
                crate::furo_etapas::opcoes_da_ultima_vez(d, &mut furo, c == Cmd::Hole);
                Sel::Feature(d.add_feature(FeatureKind::Hole(furo)))
            }
            Cmd::Fillet | Cmd::FilletAll | Cmd::Chamfer | Cmd::ChamferAll | Cmd::FilletVar | Cmd::ChamferTwoDist | Cmd::ChamferDistAngle => {
                let all = matches!(c, Cmd::FilletAll | Cmd::ChamferAll);
                let mode = match c {
                    Cmd::FilletVar => EdgeMode::Variable(s("3")),
                    Cmd::ChamferTwoDist => EdgeMode::TwoDist(s("2")),
                    Cmd::ChamferDistAngle => EdgeMode::DistAngle(s("45")),
                    _ => EdgeMode::Constant,
                };
                let sel = if all { EdgeSel::AllOfBody } else { EdgeSel::Edges(edges.clone()) };
                if !all && edges.is_empty() {
                    self.toast("Clique nas arestas na viewport para pô-las no comando (clique de novo tira)", false);
                }
                let mut keys = if all { vec![] } else { edge_keys.clone() };
                // B95: seleção feita por regra (tangentes, cadeia, concêntricas): grava só a semente e a
                // regra, que o recompute refaz no modelo de cada momento
                let mut sel = sel;
                let mut extra = EdgeExtra::default();
                if let Some(g) = crate::selecao_regras::regra_da_selecao(&self.picks).and_then(|r| r.gravada()).filter(|_| !all && !edges.is_empty()) {
                    sel = EdgeSel::Edges(vec![edges[0]]);
                    keys.truncate(1);
                    extra.regras = vec![fenkra_core::RegraAresta { semente: 0, regra: g }];
                }
                // B289: o comando novo começa com o último valor usado (raio ou distância)
                let fillet = matches!(c, Cmd::Fillet | Cmd::FilletAll | Cmd::FilletVar);
                let ultimo = crate::arestas_ui::ultimo_valor_aresta(&self.open.doc, fillet);
                let op = EdgeOp { value: ultimo, edges: sel, mode, prop: Default::default(), keys, extra };
                let d = &mut self.open.doc;
                Sel::Feature(d.add_feature(if matches!(c, Cmd::Fillet | Cmd::FilletAll | Cmd::FilletVar) { FeatureKind::Fillet(op) } else { FeatureKind::Chamfer(op) }))
            }
            Cmd::Geo(k) => Sel::Ref(d.add_geometry(k.make(&seed))),
            // comandos de montagem são tratados em asm_ui::command
            Cmd::AsmNew | Cmd::AsmOpen | Cmd::AsmSave | Cmd::AsmInsert | Cmd::AsmSubAsm | Cmd::AsmNewPart | Cmd::AsmGroup | Cmd::AsmReplace | Cmd::AsmMate(_) | Cmd::AsmFix | Cmd::AsmRigid
            | Cmd::AsmSolve | Cmd::AsmNumber | Cmd::AsmInterf | Cmd::AsmPattern | Cmd::AsmJoint(_) | Cmd::AsmAutoJoints | Cmd::AsmSimulate | Cmd::AsmDisplay | Cmd::AsmBom
            | Cmd::AsmSubFromSel | Cmd::AsmFeat(_) | Cmd::AsmLink | Cmd::AsmFasteners | Cmd::AsmConjunto | Cmd::AsmRegrasCor | Cmd::AsmCatalogo | Cmd::AsmGears | Cmd::AsmChaveta | Cmd::AsmCalculo | Cmd::Medir => return,
            Cmd::Param => {
                let n = (1..).map(|i| format!("P{i}")).find(|n| !d.params.iter().any(|p| &p.name == n)).unwrap();
                let _ = d.add_param(&n, "10", Unit::Comprimento);
                Sel::Params
            }
            Cmd::Folder => {
                let n = format!("{} {}", tr("Geometria"), d.folders.iter().filter(|f| f.kind == FolderKind::Geometria).count() + 1);
                Sel::Folder(d.add_geometry_folder(&n))
            }
            Cmd::Collector => {
                let n = format!("{} {}", tr("Corpo"), d.collectors.len() + 1);
                let id = d.add_collector(&n);
                d.active_collector = id;
                Sel::Collector(id)
            }
        };
        self.picks.clear();
        // B198: casca, nervura e saída nascem seguindo a regra plástica da peça
        if let Sel::Feature(id) = new_sel {
            crate::plastico_ui::ao_criar(&mut self.open.doc, id);
        }
        match new_sel {
            Sel::Feature(id) if !scene::is_sketch_feature(&self.open.doc, id) => self.start_session(id, true, Some(snapshot)),
            Sel::Ref(id) => self.start_session(id, true, Some(snapshot)),
            _ => {}
        }
        if let Sel::Feature(id) | Sel::Ref(id) = new_sel {
            // entradas consumidas (sketch do comando, superfícies juntadas/divididas…) ficam ocultas;
            // voltam a aparecer se a operação for apagada
            self.open.doc.hide_consumed(id);
            if scene::is_sketch_feature(&self.open.doc, id) {
                self.align_pending = Some(id);
            }
        }
        if self.session.is_none() {
            self.sel = new_sel;
        }
    }

    /// Executa uma ação da barra de ferramentas.
    fn act(&mut self, a: Act) {
        self.roda_registrar(a);
        match a {
            Act::Cmd(c) => self.command(c),
            Act::Preso(a) => self.prender(a),
            Act::Fit => self.fit_pending = true,
            Act::Corte3d => self.corte3d_alternar(),
            Act::SelMode(m) => {
                self.settings.box_mode = m;
                let msg = ["Clique; Ctrl + arrastar faz caixa", "Arrastar faz caixa janela (inteiro dentro)", "Arrastar faz caixa cruzada (toca)", "Arrastar faz caixa: direita = janela, esquerda = cruzada"][m.min(3) as usize];
                self.toast(msg, false);
            }
            Act::Customize => self.abrir_personalizar(None),
            Act::Macros => self.macro_open = true,
            Act::Verificar => crate::verificar_ui::abrir(),
            Act::Sim(a) => crate::simulacao_ui::acao(self, a),
            Act::Esc(a) => crate::escoamento_ui::acao(self, a),
            Act::RegraPlastica => crate::plastico_ui::abrir(),
            Act::Custos => crate::custos_ui::abrir(),
            Act::Instrucoes => crate::asm_instrucoes::abrir(),
            Act::View(y, p) => {
                if let Some(v) = self.viewport.as_mut() {
                    let before = v.camera;
                    v.camera.set_view(y, p);
                    v.animate_from(before);
                }
            }
            Act::Normal => self.align_to_selection(),
            Act::Grafico(m) => self.aplicar_grafico(m),
            Act::Pincel(duplo) => self.pedir_pincel(duplo),
            Act::ZoomSelecao => self.zoom_na_selecao(),
            Act::IsoCiclica => self.iso_ciclica(),
            Act::OcultarMostrar => {
                self.toggle_hide_selected();
                self.scene_dirty = true;
            }
            // os menus abrem na própria barra
            Act::EstiloMenu | Act::MaterialMenu => {}
            Act::Ortho => {
                self.settings.ortho = !self.settings.ortho;
                if let Some(v) = self.viewport.as_mut() {
                    v.camera.ortho = self.settings.ortho
                }
            }
            Act::Display(m) => {
                self.settings.display = m;
                self.toast(m.label(), false);
            }
            Act::HiddenEnv => {
                self.hidden_env = !self.hidden_env;
                self.scene_dirty = true;
                let msg = if self.hidden_env { "Ambiente de ocultos: mostrando só os itens ocultos" } else { "Ambiente normal" };
                self.toast(msg, false);
            }
            Act::Origem => {
                let visivel = controle_visual::alternar_origem(&mut self.open.doc);
                self.scene_dirty = true;
                self.toast(tr(if visivel { "Origem visível" } else { "Origem escondida" }), false);
            }
            Act::Settings => self.settings_open = !self.settings_open,
            Act::Barra(b, d) => self.settings.mover_barra(b, d),
            Act::DockDrag(b, r) => self.comecar_arraste_de_barra(b, r),
            Act::SkTool(t) => {
                if let Some(e) = self.sketch.as_mut() {
                    // B554: clicar de novo no ícone preso o solta
                    if e.preso.esta(crate::preso::Alvo::Sk(t)) {
                        e.preso.soltar();
                    }
                    e.escolher(t)
                }
            }
            Act::SkConstruction => {
                if let Some(e) = self.sketch.as_mut() {
                    e.construction = !e.construction
                }
            }
            Act::SkGrid => self.settings.grid = !self.settings.grid,
            Act::SkSnap => self.settings.snaps = !self.settings.snaps,
            Act::SkAutoConstraints => self.settings.auto_constraints = !self.settings.auto_constraints,
            Act::SkAutoDims => self.settings.auto_dims = !self.settings.auto_dims,
            Act::SkFinish => self.finish_sketch(),
            Act::ClearPicks => self.picks.clear(),
            Act::SkCheck => {
                if let Some(e) = self.sketch.as_mut() {
                    e.check = !e.check
                }
            }
            Act::SkToggleConstruction => {
                let Some(e) = self.sketch.as_ref() else { return };
                let (id, sel) = (e.feature, e.sel.clone());
                if let Some(FeatureKind::Sketch(sk)) = self.open.doc.feature_mut(id).map(|f| &mut f.kind) {
                    for c in &mut sk.data.curves {
                        if sel.contains(&crate::sketch_ui::Ent::Cv(c.id)) {
                            c.construction = !c.construction;
                        }
                    }
                }
            }
        }
    }

    /// Abre um comando (ou plano) para edição como ambiente.
    pub fn start_session(&mut self, id: Id, is_new: bool, snapshot: Option<Document>) {
        if self.session.as_ref().is_some_and(|s| s.id == id) {
            return;
        }
        self.sair_da_sessao();
        if self.open.doc.feature(id).is_none() && self.open.doc.reference(id).is_none() {
            return;
        }
        if scene::is_sketch_feature(&self.open.doc, id) {
            self.begin_sketch(id);
            return;
        }
        let snapshot = snapshot.unwrap_or_else(|| self.open.doc.clone());
        let corpos_antes = crate::previa::corpos_base(self.result.as_ref());
        self.session = Some(Session { id, snapshot, is_new, corpos_antes, ultima_valida: vec![] });
        // B537: forma convertida abre na gaiola (o retrato de antes fica no snapshot, para o Cancelar)
        crate::forma_ui::ao_abrir(self, id);
        // rosca modelada aberta para edição: refaz já na versão leve (só linhas), sem esperar a primeira alteração
        if self.open.doc.feature(id).is_some_and(|f| fenkra_solidos::rosca_furo::modelada(&f.kind) || fenkra_solidos::previa_leve::cobre(&f.kind)) {
            self.request_recompute();
        }
        self.reframe_pending = true;
        self.sel = if self.open.doc.reference(id).is_some() { Sel::Ref(id) } else { Sel::Feature(id) };
    }

    /// O X do painel de comando: cancela o comando aberto, como o botão Cancelar.
    fn fechar_comando(&mut self) {
        if self.cena_no_painel() {
            crate::cena_ui::fechar();
        } else if self.compasso_no_painel() {
            self.compasso.devolver();
        } else if crate::medir_ui::no_painel(self) {
            crate::medir_ui::fechar(self);
        } else if self.session.is_some() {
            self.cancel_session();
        } else if self.sketch.is_some() {
            self.finish_sketch();
        } else if let Some(st) = self.asm.as_mut().filter(|s| s.cmd.is_some()) {
            st.cmd = None;
        } else if let Some(st) = self.asm.as_mut().filter(|s| s.sim_open) {
            crate::asm_estudo::fechar(st);
        } else if let Some(st) = self.asm.as_mut().filter(|s| s.inserir.is_some()) {
            crate::asm_inserir::fechar_pela_coluna(st);
        } else {
            self.sel = Sel::None;
        }
    }

    /// Saída sem Concluir (outro comando, clique fora): comando novo que não ficou válido não
    /// sobra na árvore; o restante é mantido.
    fn sair_da_sessao(&mut self) {
        if !self.reabrindo {
            self.preso.soltar();
        }
        let invalido = self.session.as_ref().is_some_and(|s| crate::selecao::descartar_ao_sair(s.is_new, self.status_of(s.id)));
        if invalido {
            self.cancel_session();
        } else {
            self.conclude_session();
        }
    }

    /// Concluir: mantém as alterações.
    pub fn conclude_session(&mut self) {
        self.reabrir_se_preso();
        if let Some(id) = self.session.as_ref().map(|s| s.id) {
            crate::forma_ui::ao_concluir(self, id);
        }
        if let Some(s) = self.session.take() {
            // B79: membro novo sem nenhuma linha guia não vira recurso vazio
            if s.is_new && crate::st_ui::membro_sem_linhas(&self.open.doc, s.id) {
                self.open.doc = s.snapshot;
                self.sel = Sel::None;
                self.toast(crate::i18n::tr("Membro descartado: nenhuma linha do esqueleto foi escolhida"), true);
                self.request_recompute();
                self.scene_dirty = true;
                return;
            }
            // B355: o recurso concluído não fica selecionado, senão a árvore o mantém no conjunto
            // único e a peça segue laranja até o próximo comando
            crate::selecao::limpar_ao_concluir(&mut self.sel, &mut self.multi.borrow_mut(), &mut self.picks, s.id);
            self.recem = Some(s.id);
            self.fim_de_comando = true;
            self.open.doc.hide_consumed(s.id);
            // concluir sempre atualiza (também no modo manual); a rosca modelada só vira sulco aqui (B351)
            if self.needs_recompute() || self.open.doc.feature(s.id).is_some_and(|f| fenkra_solidos::rosca_furo::modelada(&f.kind) || fenkra_solidos::previa_leve::cobre(&f.kind)) {
                self.request_recompute();
            }
            self.scene_dirty = true;
        }
    }

    /// Cancelar: volta ao estado de antes de abrir o comando (um comando novo some).
    pub fn cancel_session(&mut self) {
        self.preso.soltar();
        if let Some(s) = self.session.take() {
            self.open.doc = s.snapshot;
            if s.is_new {
                self.sel = Sel::None;
            }
            self.multi.borrow_mut().retain(|x| *x != s.id);
            self.picks.clear();
            if matches!(self.sel, Sel::Feature(x) | Sel::Ref(x) if x == s.id) {
                self.sel = Sel::None;
                self.recem = Some(s.id);
            }
            self.fim_de_comando = true;
            self.request_recompute();
            self.scene_dirty = true;
        }
    }

    /// Fundo claro? (para escolher cores legíveis)
    pub fn light_background(&self) -> bool {
        let lum = |c: [u8; 3]| 0.3 * c[0] as f32 + 0.59 * c[1] as f32 + 0.11 * c[2] as f32;
        lum(self.settings.bg_bottom) > 140.
    }

    /// Entra na edição interativa de um sketch: alinha a vista ao plano e liga a projeção ortogonal.
    pub fn begin_sketch(&mut self, id: Id) {
        if self.sketch.as_ref().is_some_and(|e| e.feature == id) {
            return;
        }
        self.finish_sketch();
        crate::sketch_ui::begin(self, id);
        if let Some(v) = self.viewport.as_mut() {
            v.camera.ortho = true;
        }
        self.align_pending = Some(id);
        self.scene_dirty = true;
    }

    /// Sai da edição do sketch e restaura a projeção.
    pub fn finish_sketch(&mut self) {
        if let Some(e) = self.sketch.take() {
            if let Some(v) = self.viewport.as_mut() {
                v.camera.ortho = e.prev_ortho;
            }
            // B608: o esboço fechado não fica aceso; segue como o atual da árvore
            if self.sel == Sel::Feature(e.feature) {
                self.sel = Sel::None;
                self.recem = Some(e.feature);
            }
            self.multi.borrow_mut().retain(|x| *x != e.feature);
            self.fim_de_comando = true;
            self.scene_dirty = true;
        }
    }

    /// B554: duplo clique no ícone. O 1º clique já abriu o comando; aqui só o prende. Comando que
    /// não passa por sessão (sem o que concluir) não prende.
    fn prender(&mut self, a: crate::preso::Alvo) {
        match a {
            crate::preso::Alvo::Sk(_) => {
                if let Some(e) = self.sketch.as_mut() {
                    e.preso.prender(a);
                }
            }
            crate::preso::Alvo::Cmd(_) => {
                if let Some(id) = self.session.as_ref().map(|s| s.id) {
                    self.preso.prender(a);
                    self.preso_sessao = Some(id);
                }
            }
        }
    }

    /// B554: ao concluir a sessão do comando preso, pede para reabri-lo (no começo do próximo quadro,
    /// para não abrir um comando dentro de outro).
    fn reabrir_se_preso(&mut self) {
        let id = self.session.as_ref().map(|s| s.id);
        if let (Some(crate::preso::Alvo::Cmd(c)), true) = (self.preso.0, id.is_some() && id == self.preso_sessao) {
            if self.preso.ao_concluir(crate::preso::Alvo::Cmd(c)) == crate::preso::Depois::Reabrir(crate::preso::Alvo::Cmd(c)) {
                self.reabrir_preso = Some(c);
            }
        }
    }

    fn reabrir_preso_no_quadro(&mut self) {
        if let Some(c) = self.reabrir_preso.take() {
            self.reabrindo = true;
            self.command(c);
            self.reabrindo = false;
            self.preso_sessao = self.session.as_ref().map(|s| s.id);
            if self.preso_sessao.is_none() {
                self.preso.soltar();
            }
        }
    }

    fn tool_state(&self) -> toolbar::ToolState {
        toolbar::ToolState {
            hidden_env: self.hidden_env,
            origem_oculta: !self.open.doc.origin_visible,
            sketch_tool: self.sketch.as_ref().map(|e| e.tool),
            construction: self.sketch.as_ref().is_some_and(|e| e.construction),
            check: self.sketch.as_ref().is_some_and(|e| e.check),
            chapa_plana: self.open.doc.sheet.as_ref().is_some_and(|sp| sp.flat),
            ctx: crate::proximo::contexto(self),
            grafico: self.estado_grafico(),
            pincel: self.pincel.modo,
            preso: self.preso.0.or(self.sketch.as_ref().and_then(|e| e.preso.0)),
        }
    }

    /// Olha de frente para o plano do item selecionado (sketch, plano da Origem ou referência).
    /// Há algo realçado em qualquer um dos lugares onde a seleção mora: o 3D (`picks`), a árvore
    /// (`sel` e `multi`).
    pub(crate) fn tem_selecao_qualquer(&self) -> bool {
        !self.picks.is_empty() || !matches!(self.sel, Sel::None) || !self.multi.borrow().is_empty()
    }

    /// Esvazia a parte da árvore da seleção (item único e multisseleção). Com um comando ou um
    /// esboço aberto o `sel` é o recurso em edição e fica: quem o solta é o fim do comando.
    pub(crate) fn limpar_selecao_da_arvore(&mut self) {
        let livre = self.session.is_none() && self.sketch.is_none();
        Self::soltar_arvore(&mut self.sel, &self.multi, livre);
    }

    /// O clique esquerdo na viewport, por campos (a viewport mantém `self.result` emprestado).
    /// Simples troca tudo: o novo item fica sozinho, também sobre o que veio da árvore, e o vazio
    /// limpa os dois lugares. Shift/Ctrl só mexem no conjunto do 3D, como sempre.
    fn clique_no_3d(picks: &mut Vec<crate::picking::Pick>, sel: &mut Sel, multi: &std::cell::RefCell<Vec<Id>>, livre: bool, alvo: Option<crate::picking::Pick>, ctrl: bool, add: bool) {
        if !add {
            Self::soltar_arvore(sel, multi, livre);
        }
        crate::selecao::aplicar(picks, alvo, crate::selecao::Modo::das_teclas(ctrl, add));
    }

    /// Versão por campos de `limpar_selecao_da_arvore`, para quem já tem `self.result` emprestado.
    fn soltar_arvore(sel: &mut Sel, multi: &std::cell::RefCell<Vec<Id>>, livre: bool) {
        multi.borrow_mut().clear();
        if livre {
            *sel = Sel::None;
        }
    }

    /// A regra única do desselecionar (clique no vazio do 3D ou da árvore, Esc): o que está no 3D e
    /// o que está na árvore saem juntos. Eram estados separados, e só o do 3D era zerado, então o
    /// realce de um item escolhido na árvore ficava preso (o conjunto que acende a peça soma os dois).
    pub(crate) fn limpar_toda_selecao(&mut self) {
        self.picks.clear();
        self.recem = None;
        self.limpar_selecao_da_arvore();
    }

    /// B608: tudo o que a cena 3D acende agora: a linha da árvore sob o mouse (ou o comando em
    /// edição), o conjunto selecionado e as linhas da lista de corte.
    pub(crate) fn realces_3d(&self) -> Vec<Id> {
        let montagem = self.in_asm();
        let extra = match &self.asm {
            Some(s) if montagem => &s.multi,
            _ => &self.st_cut_hi,
        };
        let visto: &[Id] = if montagem { &[] } else { &self.selecao_extra.visto };
        self.hover_item.or(self.session.as_ref().map(|s| s.id)).into_iter().chain(extra.iter().copied()).chain(visto.iter().copied()).collect()
    }

    /// B95: o conjunto único. Reúne a seleção da árvore e o dono de cada escolha do 3D; quando muda,
    /// a cena é refeita para mostrar no 3D o que a árvore selecionou (e a árvore realça o que o 3D escolheu).
    fn atualizar_conjunto(&mut self) {
        let r = self.result.as_ref();
        let coletor = |b: usize| r.and_then(|r| r.bodies.get(b)).map(|x| x.collector);
        let do_3d = self.picks.iter().filter_map(|p| crate::selecao::dono_na_arvore(p, coletor));
        let unico = match self.sel {
            Sel::Ref(i) | Sel::Folder(i) | Sel::Feature(i) | Sel::Collector(i) | Sel::Pmi(i) => Some(i),
            _ => None,
        };
        let ids = crate::selecao::ids_do_conjunto(&self.multi.borrow(), unico, do_3d);
        if ids != self.selecao_extra.visto {
            self.selecao_extra.visto = ids;
            self.scene_dirty = true;
        }
    }

    /// B95: cresce a seleção a partir de uma face ou aresta pela regra escolhida no menu.
    fn selecionar_por_regra(&mut self, p: crate::picking::Pick, regra: crate::selecao_regras::Regra) {
        let Some(r) = self.result.as_ref() else { return };
        let olho = self.viewport.as_ref().map(|v| v.camera.eye().to_array().map(|x| x as f64));
        let novos = crate::selecao_regras::por_regra(r, &p, regra, olho);
        let n = novos.len();
        crate::selecao_regras::lembrar(&novos, regra);
        self.picks = novos;
        self.toasts.push((format!("{n} {}", tr("elemento(s) na seleção")), 0., false));
    }

    /// B542: a câmera passa a orbitar em volta do ponto, que vai para o centro da vista.
    fn centrar_orbita_em(&mut self, p: [f32; 3]) {
        if let Some(vp) = self.viewport.as_mut() {
            let before = vp.camera;
            vp.camera.centrar_orbita(Vec3::from(p));
            vp.animate_from(before);
        }
        self.toast(tr("Órbita centrada no ponto escolhido"), false);
    }

    /// B542: atalho do centro da órbita: usa o ponto sob o cursor (o que está em destaque no 3D).
    fn centro_da_orbita_no_cursor(&mut self) {
        match self.hover_pick.and_then(|p| p.ponto_3d(self.result.as_ref())) {
            Some(q) => self.centrar_orbita_em(q),
            None => self.toast(tr("Aponte o cursor para uma face, aresta ou vértice para definir o centro da órbita"), true),
        }
    }

    /// B542: liga ou desliga a órbita livre. Ao voltar para a presa, uma vista que passou do polo é
    /// reposta em pé para a câmera não ficar fora do limite.
    fn alternar_orbita_livre(&mut self) {
        self.settings.orbita_limitada = !self.settings.orbita_limitada;
        if self.settings.orbita_limitada {
            if let Some(vp) = self.viewport.as_mut() {
                vp.camera.pitch = crate::camera_nav::limitar_inclinacao(vp.camera.pitch, false);
            }
        }
        self.toast(tr(if !self.settings.orbita_limitada { "Órbita livre ligada: gira 360° em qualquer direção" } else { "Órbita livre desligada: a inclinação para em 90°" }), false);
    }

    /// B544: olha de frente para uma face (plano: pela normal; curva: pela normal no ponto clicado ou
    /// pelo eixo). Devolve falso quando o pick não é uma face que dê direção.
    fn alinhar_a_face(&mut self, p: crate::picking::Pick, modo: crate::alinhar_vista::ModoCurva) -> bool {
        use crate::alinhar_vista::{alinhar, FaceAlvo};
        let crate::picking::Pick::Face { body, face, point, normal, .. } = p else { return false };
        let Some(info) = self.result.as_ref().and_then(|r| crate::picking::mesh_of(r, body)).and_then(|m| m.face_info.get(face)).copied() else { return false };
        let Some(v) = self.viewport.as_mut() else { return false };
        let alvo = FaceAlvo { tipo: info.kind, vetor: Vec3::from(info.dir.map(|x| x as f32)), ponto_face: Vec3::from(info.point.map(|x| x as f32)), clique: Vec3::from(point), normal_clique: Vec3::from(normal) };
        let Some((dir, centro)) = alinhar(&alvo, modo, v.camera.eye() - v.camera.target) else { return false };
        let before = v.camera;
        v.camera.look_along(dir, centro);
        v.animate_from(before);
        true
    }

    fn align_to_selection(&mut self) {
        // B544: com uma face escolhida (ou sob o cursor, sem nada escolhido) olha de frente para ela
        let face = self.picks.iter().rev().find(|p| matches!(p, crate::picking::Pick::Face { .. })).copied();
        let face = face.or_else(|| {
            let sem_escolha = self.picks.is_empty() && matches!(self.sel, Sel::None | Sel::Part);
            self.hover_pick.filter(|p| sem_escolha && matches!(p, crate::picking::Pick::Face { .. }))
        });
        if let Some(p) = face {
            if self.alinhar_a_face(p, crate::alinhar_vista::ModoCurva::NormalNoPonto) {
                return;
            }
        }
        let Some(r) = &self.result else { return };
        let frame = match self.sel {
            Sel::Feature(id) => r.sketches.iter().find(|s| s.feature == id).map(|s| s.frame),
            Sel::Ref(id) => r.planes.iter().find(|p| p.id == Some(id)).map(|p| p.frame),
            Sel::Origin(o) => Some(fenkra_solidos::origin_frame(o)),
            _ => None,
        };
        match (frame, self.viewport.as_mut()) {
            (Some(f), Some(v)) => {
                let c = r
                    .sketches
                    .iter()
                    .find(|s| matches!(self.sel, Sel::Feature(id) if id == s.feature))
                    .and_then(|s| {
                        let n = s.lines.len().max(1) as f32;
                        (!s.lines.is_empty()).then(|| s.lines.iter().fold(Vec3::ZERO, |a, p| a + Vec3::from(*p)) / n)
                    })
                    .unwrap_or(Vec3::from(f.origin.map(|x| x as f32)));
                let before = v.camera;
                v.camera.look_along(Vec3::from(f.normal.map(|x| x as f32)), c);
                v.animate_from(before);
            }
            _ => self.toast(tr("Selecione uma face, um sketch ou um plano para alinhar a vista"), true),
        }
    }

    /// Janela de automação: escreve e executa macros (ver `fenkra_core::macros`).
    fn macro_window(&mut self, ctx: &egui::Context) {
        if !self.macro_open {
            return;
        }
        let mut open = true;
        let mut run = false;
        crate::paineis::encaixado(ctx, "macros", tr("⚡ Automação (macros)"), &mut open, 500., |ui| {
            ui.horizontal(|ui| {
                if ui.button(RichText::new(tr("▶ Executar")).strong()).clicked() {
                    run = true;
                }
                if ui.button(tr("Exemplo")).clicked() {
                    self.settings.macro_src = fenkra_core::macros::EXAMPLE.to_string();
                }
                if ui.button(tr("📂 Abrir…")).clicked() {
                    if let Some(p) = crate::dialogo_dono::novo().add_filter("Macro", &["fkm", "txt"]).pick_file() {
                        match std::fs::read_to_string(&p) {
                            Ok(s) => self.settings.macro_src = s,
                            Err(e) => self.macro_log = vec![format!("⚠ {e}")],
                        }
                    }
                }
                if ui.button(tr("💾 Salvar…")).clicked() {
                    if let Some(p) = crate::dialogo_dono::novo().add_filter("Macro", &["fkm"]).set_file_name("macro.fkm").save_file() {
                        if let Err(e) = std::fs::write(&p, &self.settings.macro_src) {
                            self.macro_log = vec![format!("⚠ {e}")];
                        }
                    }
                }
            });
            egui::CollapsingHeader::new(tr("Comandos da macro")).default_open(false).show(ui, |ui| {
                ui.label(
                    RichText::new(
                        "param NOME = expr · plano NOME deslocado BASE DIST · sketch NOME em PLANO … fim\n\
                         retangulo x1 y1 x2 y2 · circulo cx cy r · linha x1 y1 x2 y2 · ponto x y\n\
                         extrusao NOME SKETCH DIST · recorte NOME SKETCH DIST|passante · furo NOME SKETCH Ø PROF|passante\n\
                         filete todas R · chanfro todas D · padrao linear|circular NOME COMANDO EIXO N ESP|ÂNGULO\n\
                         espelho NOME COMANDO PLANO · para i de A a B … fim · # comentário\n\
                         Números aceitam expressões com parâmetros e variáveis de laço: (L/2), (i*20). Também em inglês: plane, rect, circle, extrude, cut, hole, for, end…",
                    )
                    .monospace()
                    .small(),
                );
            });
            egui::ScrollArea::vertical().max_height(320.).id_salt("macro_src").show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.settings.macro_src).code_editor().desired_rows(16).desired_width(f32::INFINITY));
            });
            ui.separator();
            for l in &self.macro_log {
                let c = if l.starts_with('⚠') { Color32::from_rgb(255, 140, 120) } else { ui.visuals().text_color() };
                ui.label(RichText::new(l).color(c).small());
            }
        });
        if run {
            let src = self.settings.macro_src.clone();
            match fenkra_core::macros::run(&mut self.open.doc, &src) {
                Ok(log) => {
                    self.macro_log = log;
                    self.macro_log.push(format!("✔ {}", tr("macro executada")));
                }
                Err(e) => self.macro_log = vec![format!("⚠ {e}")],
            }
        }
        if !open {
            self.macro_open = false;
            self.settings.save();
        }
    }

    /// Lê a peça de origem de um link (relativo à pasta do projeto ou absoluto).
    fn load_link_source(&self, path: &str) -> Result<Document, String> {
        let p = std::path::Path::new(path);
        // caminho relativo vale a partir da pasta da peça que tem o link; só peça sem arquivo usa a do
        // projeto. Antes era sempre a pasta do projeto, e o link quebrava ao mover o projeto (B66).
        let full = if p.is_relative() {
            match (self.open.file.as_ref().and_then(|f| f.parent()), &self.project) {
                (Some(dir), _) => {
                    let daqui = dir.join(p);
                    match &self.project {
                        Some(pr) if !daqui.is_file() && pr.root.join(p).is_file() => pr.root.join(p),
                        _ => daqui,
                    }
                }
                (None, Some(pr)) => pr.root.join(p),
                (None, None) => p.to_path_buf(),
            }
        } else {
            p.to_path_buf()
        };
        let s = std::fs::read_to_string(&full).map_err(|e| format!("{}: {e}", full.display()))?;
        Document::from_json(&s).map_err(|e| e.to_string())
    }

    /// Relê as peças de origem e atualiza a cópia de cada link ativo.
    pub fn refresh_links(&mut self) {
        // o furo de série não tem cópia a reler: quem o atualiza é a montagem
        let exts: Vec<(Id, String, String)> = self.open.doc.external.iter().filter(|e| !fenkra_montagem::furos::e_recurso(e)).map(|e| (e.id, e.path.clone(), e.publication.clone())).collect();
        let mut cache: std::collections::HashMap<String, Option<Vec<(String, LinkedGeo)>>> = Default::default();
        let (mut ok, mut broken) = (0, 0);
        for (id, path, publ) in exts {
            let pubs = cache.entry(path.clone()).or_insert_with(|| self.load_link_source(&path).ok().map(|d| fenkra_montagem::publicacoes::com_apelidos(&d)));
            let geo = pubs.as_ref().and_then(|v| v.iter().find(|(n, _)| *n == publ).map(|(_, g)| g.clone()));
            if geo.is_some() {
                ok += 1;
            } else {
                broken += 1;
            }
            self.open.doc.refresh_link(id, geo);
        }
        self.toast(format!("Links: {ok} atualizado(s), {broken} quebrado(s)"), broken > 0);
    }

    /// Janela "Importar publicação": escolhe a peça de origem (do projeto ou arquivo) e as publicações.
    fn link_window(&mut self, ctx: &egui::Context) {
        if !self.link_open {
            return;
        }
        let mut open = true;
        let mut choose: Option<(String, String)> = None;
        let mut import: Option<(String, String, LinkedGeo)> = None;
        let parts: Vec<(String, String)> = self
            .project
            .as_ref()
            .map(|p| p.index.documents.iter().filter(|d| Some(d.id) != self.open.entry).map(|d| (format!("{} · {}", d.pn, d.name), d.file.clone())).collect())
            .unwrap_or_default();
        let relink = self.relink_ext;
        let title = if relink.is_some() { tr("🔗 Assistente de relink") } else { tr("🔗 Importar publicação") };
        let fechar = egui::Id::unique(("concluir_janela", "app.rs2"));
        if ctx.data_mut(|m| m.remove_temp::<bool>(fechar)).unwrap_or(false) {
            open = false;
        }
        crate::paineis::encaixado(ctx, "links", title, &mut open, 420., |ui| {
            if crate::app::done_bar(ui) {
                ui.ctx().data_mut(|m| m.insert_temp(fechar, true));
            }
            if let Some(e) = relink.and_then(|x| self.open.doc.external.iter().find(|e| e.id == x)) {
                ui.label(RichText::new(format!("Religando {} — hoje: {}.{} ({})", self.open.doc.name_of(e.target.unwrap_or(e.id)), e.source, e.publication, e.path)).strong());
                ui.label(RichText::new(tr("Escolha a peça e a publicação nova (mesmo tipo de geometria). Os comandos que usam o elemento continuam ligados a ele.")).weak().small());
                ui.separator();
            }
            ui.label(RichText::new(tr("Escolha a peça de origem; aparecem os planos, pontos, curvas, superfícies e parâmetros que ela publica (📤).")).weak().small());
            if !parts.is_empty() {
                ui.label(RichText::new(tr("Peças do projeto")).strong());
                for (n, f) in &parts {
                    if ui.selectable_label(self.link_src.as_ref().is_some_and(|(_, p, _)| p == f), n).clicked() {
                        choose = Some((n.clone(), f.clone()));
                    }
                }
            }
            if ui.button(tr("📂 Escolher arquivo .fkp…")).clicked() {
                if let Some(p) = crate::dialogo_dono::novo().add_filter("Peça Fenkra", &["fkp"]).pick_file() {
                    let n = p.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                    choose = Some((n, p.to_string_lossy().to_string()));
                }
            }
            ui.separator();
            match &self.link_src {
                None => {
                    ui.label(RichText::new(tr("nenhuma peça escolhida")).weak());
                }
                Some((name, path, pubs)) => {
                    ui.label(RichText::new(format!("Publicações de {name}")).strong());
                    if pubs.is_empty() {
                        ui.label(RichText::new(tr("essa peça não publica nada — na peça de origem, marque 📤 publicar no elemento ou parâmetro")).weak().small());
                    }
                    for (n, g) in pubs {
                        let kind: String = match g {
                            LinkedGeo::Plane { .. } => "▱ plano".into(),
                            LinkedGeo::Point(_) => "• ponto".into(),
                            LinkedGeo::Curve(_) => "∿ curva".into(),
                            LinkedGeo::Value(v) => format!("ƒ = {}", fmt(*v)),
                            LinkedGeo::Surface(_) => "◫ superfície".into(),
                        };
                        ui.horizontal(|ui| {
                            ui.label(format!("{n}  ({kind})"));
                            if ui.small_button(if relink.is_some() { tr("Religar a este") } else { tr("Importar") }).clicked() {
                                import = Some((name.clone(), path.clone(), g.clone()));
                                import.as_mut().unwrap().0 = format!("{}|{}", name, n);
                            }
                        });
                    }
                }
            }
        });
        if let Some((n, path)) = choose {
            match self.load_link_source(&path) {
                Ok(d) => {
                    let short = d.name.clone();
                    let _ = n;
                    self.link_src = Some((short, path, fenkra_solidos::publications(&d)));
                }
                Err(e) => self.toast(format!("Não foi possível ler a peça: {e}"), true),
            }
        }
        if let Some((key, path, g)) = import {
            let (src, publ) = key.split_once('|').unwrap_or((&key, ""));
            match relink {
                Some(ext) => {
                    let ok = self.open.doc.external.iter().find(|e| e.id == ext).and_then(|e| e.snapshot.as_ref()).is_none_or(|s| std::mem::discriminant(s) == std::mem::discriminant(&g));
                    if ok {
                        self.open.doc.relink(ext, src, &path, publ, g);
                        self.toast("Link religado", false);
                        open = false;
                    } else {
                        self.toast("Tipo diferente: escolha uma publicação do mesmo tipo (plano, ponto, curva, superfície ou valor)", true);
                    }
                }
                None if self.open.file.as_deref().is_some_and(|f| fenkra_montagem::links::fecha_ciclo(f, &path, self.project.as_ref().map(|p| p.root.as_path()))) => {
                    self.toast(tr("Referência circular: a peça de origem já usa geometria desta"), true);
                }
                None => {
                    let id = self.open.doc.add_link(src, &path, publ, g);
                    self.toast(format!("Link criado: {}", self.open.doc.name_of(id)), false);
                }
            }
        }
        if !open {
            self.link_open = false;
            self.link_src = None;
            self.relink_ext = None;
        }
    }

    /// Pasta de geometria de um item (ou a própria pasta-mãe, para pastas).
    fn folder_of(&self, id: Id) -> Option<Id> {
        let d = self.doc();
        if let Some(r) = d.reference(id) {
            return r.folder.or_else(|| d.folders.iter().find(|f| f.kind == FolderKind::Geometria).map(|f| f.id));
        }
        if let Some(f) = d.folder(id) {
            return f.parent.or(Some(id)).filter(|_| f.kind == FolderKind::Geometria);
        }
        d.feature(id).and_then(|f| f.folder)
    }

    fn sel_for(&self, id: Id) -> Sel {
        let d = self.doc();
        if d.reference(id).is_some() {
            Sel::Ref(id)
        } else if d.folder(id).is_some() {
            Sel::Folder(id)
        } else {
            Sel::Feature(id)
        }
    }

    /// Cola o item da área de transferência na pasta (recortar move; copiar duplica).
    fn paste_into(&mut self, fo: Id) {
        let Some((id, cut)) = self.clip else {
            self.toast("Nada copiado", false);
            return;
        };
        let d = &mut self.open.doc;
        if cut {
            if d.move_to_folder(id, fo).is_err() {
                self.toast("Não dá para mover para lá", true);
                return;
            }
            self.clip = None;
        } else if let Some(n) = d.duplicate_into(id, fo) {
            self.sel = self.sel_for(n);
        } else {
            self.toast("Não dá para colar aqui", true);
        }
    }

    pub fn ask_delete(&mut self, id: Id) {
        let deps = self.doc().dependents(id);
        if deps.is_empty() {
            self.open.doc.delete(id, false);
            self.sel = Sel::None;
        } else {
            self.delete_dialog = Some(DeleteDialog { target: id, dependents: deps, replacement: None });
        }
    }

    fn delete_selected(&mut self) {
        let many: Vec<Id> = self.multi.borrow().clone();
        if many.len() > 1 {
            for id in many.iter().rev() {
                if self.open.doc.folder(*id).is_some() {
                    self.open.doc.remove_folder(*id);
                } else {
                    self.open.doc.delete(*id, false);
                }
            }
            self.multi.borrow_mut().clear();
            self.sel = Sel::None;
            self.toast(format!("{} itens apagados (Ctrl+Z desfaz)", many.len()), false);
            return;
        }
        if let (Some(id), false) = (self.pmi_focus, matches!(self.sel, Sel::Pmi(_))) {
            crate::pmi_ui::list_mut(self).retain(|p| p.id != id);
            self.pmi_focus = None;
            return;
        }
        match self.sel {
            Sel::Pmi(id) => {
                crate::pmi_ui::list_mut(self).retain(|p| p.id != id);
                self.sel = Sel::None;
                self.pmi_focus = None;
            }
            Sel::Feature(id) | Sel::Ref(id) | Sel::Collector(id) => self.ask_delete(id),
            Sel::Folder(id) => {
                self.open.doc.remove_folder(id);
                self.sel = Sel::None;
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------ painéis

    fn top(&mut self, root: &mut egui::Ui) {
        egui::Panel::top("menu").frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(6, 1))).show(root, |ui| {
            // faixa do topo em degradê suave
            let r = ui.max_rect().expand2(egui::vec2(8., 2.));
            let (a, b) = (ui.visuals().panel_fill, ui.visuals().faint_bg_color);
            let mut m = egui::Mesh::default();
            m.colored_vertex(r.left_top(), a);
            m.colored_vertex(r.right_top(), a);
            m.colored_vertex(r.right_bottom(), b);
            m.colored_vertex(r.left_bottom(), b);
            m.add_triangle(0, 1, 2);
            m.add_triangle(0, 2, 3);
            ui.painter().add(egui::Shape::mesh(m));
            ui.horizontal(|ui| {
                // B434: o menu inteiro cabe num ícone; os menus de sempre viram submenus dele
                ui.menu_image_button(Self::icone_do_menu(), |ui| {
                    crate::acabamento_ui::menu(ui);
                ui.menu_button(tr("Arquivo"), |ui| self.menu_arquivo(ui));
                ui.menu_button(tr("Exibir"), |ui| {
                    crate::acabamento_ui::menu(ui);
                    if ui.button(tr("Restaurar a posição dos painéis")).on_hover_text(tr("Volta painéis e barras desta bancada ao lugar padrão")).clicked() {
                        self.settings.restaurar_paineis();
                        self.settings.restaurar_barras();
                        crate::barras_layout::esquecer_tamanhos(ui.ctx());
                        ui.close();
                    }
                    ui.menu_button(tr("Painéis"), |ui| {
                        crate::acabamento_ui::menu(ui);
                        crate::paineis::menu(ui, &mut self.settings)
                    });
                    let mut arvore = !self.settings.arvore_fechada;
                    if ui.checkbox(&mut arvore, tr("Árvore")).changed() {
                        self.settings.arvore_fechada = !arvore;
                    }
                    // B440: projeção, estilo, esconder/mostrar e ambiente de ocultos num lugar só
                    ui.menu_button(tr("Controle visual"), |ui| {
                        crate::acabamento_ui::menu(ui);
                        let mut acts = vec![];
                        self.controle_visual(ui, &mut acts);
                        acts.into_iter().for_each(|a| self.act(a));
                    });
                    ui.menu_button(tr("Barras de ferramentas"), |ui| {
                        crate::acabamento_ui::menu(ui);
                        self.menu_barras(ui)
                    });
                    if ui.button(tr("⚙ Personalizar comandos…")).clicked() {
                        self.abrir_personalizar(None);
                        ui.close();
                    }
                    if ui.button(tr("⚡ Automação (macros)…")).clicked() {
                        self.macro_open = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(tr("Configurações…")).clicked() {
                        self.settings_open = true;
                        ui.close();
                    }
                });
                ui.menu_button(tr("Editar"), |ui| self.menu_editar(ui));
                // B440: documentos abertos e arranjo das janelas
                ui.menu_button(tr("Janela"), |ui| self.menu_janela(ui));
                ui.menu_button(tr("Ajuda"), |ui| {
                    crate::acabamento_ui::menu(ui);
                    if ui.button(tr("Curso…")).clicked() {
                        self.curso_ui.aberto = true;
                        ui.close();
                    }
                    if ui.button(tr("Mapa de macroprocessos…")).clicked() {
                        self.curso_ui.abrir_mapa(self.settings.bench);
                        ui.close();
                    }
                    if ui.button(tr("De onde você vem?…")).clicked() {
                        self.curso_ui.abrir_perfil();
                        self.curso_ui.pergunta = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(tr("Sobre o Fenkra…")).clicked() {
                        self.about_open = true;
                        ui.close();
                    }
                });
                })
                .response
                .on_hover_text(tr("Menu: Arquivo, Exibir, Editar e Ajuda"));
                ui.separator();
                // abas de módulo (RF-UI-006), só ícones
                use crate::settings::Bench;
                self.abas_de_bancada(ui);
                if self.asm.as_ref().is_some_and(|s| s.editing_part.is_some()) && self.settings.bench != Bench::Montagem {
                    ui.add_space(8.);
                    if ui.button(RichText::new(tr("↩ Voltar à montagem")).strong().color(crate::theme::accent(ui.visuals()))).on_hover_text(tr("Fecha a peça ativa; com algo por salvar, pergunta antes")).clicked() {
                        crate::asm_ui::back_to_assembly(self);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // B434: à direita só o auxiliar; o nome do documento fica no título da janela
                    self.auxiliares_do_topo(ui);
                });
            });
        });
    }

    /// Seletor de vistas (Espaço): caixa central transparente com o cubo 3D translúcido,
    /// vistas padrão, opções de câmera e câmeras salvas.
    fn view_menu_window(&mut self, ctx: &egui::Context) {
        if !self.view_menu {
            return;
        }
        let Some(cam) = self.viewport.as_ref().map(|v| v.camera) else { return };
        let mut close = false;
        let mut apply: Option<fenkra_core::NamedView> = None;
        let mut remove: Option<usize> = None;
        let mut save = false;
        let mut drag = egui::Vec2::ZERO;
        let mut turn = 0f32;
        let mut act: Option<Act> = None;
        let dark = ctx.global_style().visuals.dark_mode;
        let fill = if dark { Color32::from_rgba_unmultiplied(20, 24, 32, 165) } else { Color32::from_rgba_unmultiplied(246, 249, 253, 170) };
        egui::Area::new(egui::Id::unique("seletor_vistas")).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0., 0.)).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::new()
                .fill(fill)
                .corner_radius(14.)
                .inner_margin(egui::Margin::same(14))
                .stroke(egui::Stroke::new(1., Color32::from_rgba_unmultiplied(80, 140, 230, 140)))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("Vistas")).strong().size(16.));
                        ui.label(RichText::new(tr("arraste o cubo para girar · clique numa face, aresta ou canto · Espaço fecha")).weak().small());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button(tr("✖")).clicked() {
                                close = true;
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(300., 300.), egui::Sense::hover());
                        let (d, dr) = crate::viewcube::cube(ui, r, &cam, "seletor", true);
                        if d.is_some() {
                            self.view_choice = d;
                        }
                        drag = dr;
                        ui.separator();
                        ui.vertical(|ui| {
                            ui.set_width(270.);
                            ui.label(RichText::new(tr("Vistas padrão")).strong());
                            egui::Grid::new("vistas_padrao").num_columns(3).spacing([4., 4.]).show(ui, |ui| {
                                for (i, (d, n)) in crate::viewcube::STANDARD.iter().chain(crate::viewcube::EXTRA.iter()).enumerate() {
                                    let icon = match *n {
                                        "Frente" | "Trás" => "vista_frente",
                                        "Topo" | "Base" => "vista_topo",
                                        "Esquerda" | "Direita" => "vista_direita",
                                        _ => "vista_iso",
                                    };
                                    let b = egui::Button::image_and_text(egui::Image::new(crate::icons::get(icon)).fit_to_exact_size(egui::vec2(18., 18.)), *n).min_size(egui::vec2(84., 26.));
                                    if ui.add(b).clicked() {
                                        self.view_choice = Some(Vec3::from(*d).normalize());
                                    }
                                    if i % 3 == 2 {
                                        ui.end_row();
                                    }
                                }
                            });
                            ui.add_space(8.);
                            ui.label(RichText::new(tr("Câmera")).strong());
                            ui.horizontal_wrapped(|ui| {
                                if ui.selectable_label(cam.ortho, tr("Ortogonal")).clicked() && !cam.ortho {
                                    act = Some(Act::Ortho);
                                }
                                if ui.selectable_label(!cam.ortho, tr("Perspectiva")).clicked() && cam.ortho {
                                    act = Some(Act::Ortho);
                                }
                                if ui.button(tr("⛶ Ajustar (F)")).clicked() {
                                    act = Some(Act::Fit);
                                }
                                if ui.button(tr("⊥ Normal à seleção (N)")).clicked() {
                                    act = Some(Act::Normal);
                                }
                                if ui.button(tr("⟲ 90°")).on_hover_text(tr("girar 90° em torno da vertical")).clicked() {
                                    turn = std::f32::consts::FRAC_PI_2;
                                }
                                if ui.button(tr("90° ⟳")).on_hover_text(tr("girar 90° em torno da vertical")).clicked() {
                                    turn = -std::f32::consts::FRAC_PI_2;
                                }
                            });
                            ui.add_space(8.);
                            ui.label(RichText::new(tr("Câmeras salvas")).strong());
                            if self.open.doc.views.is_empty() {
                                ui.label(RichText::new(tr("nenhuma ainda")).weak());
                            }
                            for (i, v) in self.open.doc.views.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    if ui.button(format!("📷 {}", v.name)).clicked() {
                                        apply = Some(v.clone());
                                    }
                                    if ui.small_button(tr("✖")).clicked() {
                                        remove = Some(i);
                                    }
                                });
                            }
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(&mut self.new_view_name).hint_text(tr("nome da vista")).desired_width(130.));
                                if ui.button(tr("💾 Salvar atual")).clicked() {
                                    save = true;
                                }
                            });
                            ui.label(RichText::new(tr("As câmeras ficam na peça e servirão para as vistas 2D e o detalhamento 3D.")).weak().small());
                        });
                    });
                });
        });
        if let Some(vp) = self.viewport.as_mut() {
            vp.camera.yaw -= drag.x * 0.008 + turn;
            vp.camera.pitch = (vp.camera.pitch + drag.y * 0.008).clamp(-1.5706, 1.5706);
        }
        if let Some(a) = act {
            self.act(a);
        }
        if save {
            let n = if self.new_view_name.trim().is_empty() { format!("Vista {}", self.open.doc.views.len() + 1) } else { self.new_view_name.trim().to_string() };
            self.open.doc.views.push(fenkra_core::NamedView {
                name: n,
                target: cam.target.to_array().map(|v| v as f64),
                yaw: cam.yaw as f64,
                pitch: cam.pitch as f64,
                dist: cam.dist as f64,
                ortho: cam.ortho,
                corte: self.corte3d.salvo(self.viewport.as_ref().and_then(|v| v.bounds)),
            });
            self.new_view_name.clear();
        }
        if let Some(i) = remove {
            self.open.doc.views.remove(i);
        }
        if let Some(v) = apply {
            self.apply_view(&v);
            close = true;
        }
        if close {
            self.view_menu = false;
        }
    }

    pub fn apply_view(&mut self, v: &fenkra_core::NamedView) {
        self.corte3d.restaurar(v.corte.as_ref());
        self.scene_dirty = true;
        if let Some(vp) = self.viewport.as_mut() {
            let before = vp.camera;
            let (alvo, dist) = crate::abertura::vista_enquadrada(Vec3::from(v.target.map(|x| x as f32)), v.dist as f32, vp.bounds);
            vp.camera.target = alvo;
            vp.camera.yaw = v.yaw as f32;
            vp.camera.pitch = v.pitch as f32;
            vp.camera.dist = dist;
            vp.camera.ortho = v.ortho;
            vp.animate_from(before);
        }
    }

    /// Janela de propriedades gráficas do objeto (cor, acabamento, textura, visibilidade), separada
    /// do comando: aberta pelo botão direito na árvore. Posição e tamanho ficam salvos.
    fn props_window(&mut self, ctx: &egui::Context) {
        let Some(t) = self.props_target else { return };
        let tex: Vec<String> = self.open.doc.textures.iter().map(|x| x.name.clone()).collect();
        // B435: o bloco comum do recurso (nome, estado, suprimir) mora aqui, fora do painel do comando
        let recurso = match t {
            AppTarget::Feature(id) => Some((self.status_of(id).cloned(), self.open.doc.clone(), self.session.as_ref().is_some_and(|s| s.id == id))),
            _ => None,
        };
        let d = &mut self.open.doc;
        let name = match t {
            AppTarget::Part => d.name.clone(),
            AppTarget::Collector(id) | AppTarget::Feature(id) | AppTarget::Ref(id) => d.name_of(id),
            AppTarget::Elem(id) => format!("{} #{}", tr("elemento"), id.0),
        };
        let mut open = true;
        let fechar = egui::Id::unique(("concluir_janela", "app.rs4"));
        if ctx.data_mut(|m| m.remove_temp::<bool>(fechar)).unwrap_or(false) {
            open = false;
        }
        crate::paineis::encaixado(ctx, "props", format!("{} — {name}", tr("Propriedades")), &mut open, 300., |ui| {
            if crate::app::done_bar(ui) {
                ui.ctx().data_mut(|m| m.insert_temp(fechar, true));
            }
                match t {
                    AppTarget::Elem(id) => {
                        // curva/ponto de sketch: espessura, tipo de linha e símbolo próprios
                        let cur = d.line_style(id);
                        let mut own = cur.is_some();
                        ui.checkbox(&mut own, tr("estilo próprio de linha/ponto"));
                        if own {
                            let mut st = cur.unwrap_or(fenkra_core::LineStyle { width: 2.5, dash: 0, point: 1, size: 8. });
                            line_style_ui(ui, &mut st, true, true);
                            d.set_line_style(id, Some(st));
                        } else if cur.is_some() {
                            d.set_line_style(id, None);
                        }
                    }
                    AppTarget::Part => {
                        ui.label(RichText::new(tr("Aparência da peça inteira (vale sobre os corpos)")).weak().small());
                        editor::appearance_opt(ui, "pg_peca", &mut d.appearance, &tex);
                    }
                    AppTarget::Collector(id) => {
                        if let Some(c) = d.collectors.iter_mut().find(|c| c.id == id) {
                            ui.checkbox(&mut c.visible, tr("visível"));
                            let mut a = Appearance { color: c.color, finish: c.finish, texture: c.texture };
                            editor::appearance_fields(ui, "pg_col", &mut a, &tex);
                            (c.color, c.finish, c.texture) = (a.color, a.finish, a.texture);
                        }
                    }
                    AppTarget::Feature(id) => {
                        if let (Some((status, doc_ro, em_sessao)), Some(i)) = (&recurso, d.feature_index(id)) {
                            let nomes: Vec<String> = d.params.iter().map(|p| p.name.clone()).chain(d.references.iter().map(|r| r.name.clone())).collect();
                            editor::bloco_comum(ui, &mut d.features[i], &nomes, status.as_ref(), doc_ro);
                            if *em_sessao {
                                crate::entradas::faixa(ui, id, &d.features[i].kind);
                            }
                            editor::section(ui, "Propriedades gráficas");
                        }
                        ui.label(RichText::new(tr("Cor das faces criadas por este comando (o corpo continua sendo um só).")).weak().small());
                        if let Some(f) = d.feature_mut(id) {
                            editor::appearance_opt(ui, "pg_feat", &mut f.appearance, &tex);
                        }
                    }
                    AppTarget::Ref(id) => {
                        let class = d.reference(id).map(|r| r.kind.class());
                        if let Some(r) = d.references.iter_mut().find(|r| r.id == id) {
                            ui.checkbox(&mut r.visible, tr("visível"));
                            editor::appearance_opt(ui, "pg_ref", &mut r.appearance, &tex);
                        }
                        // espessura, tipo de linha e símbolo próprios (pontos, linhas e curvas)
                        if matches!(class, Some(RefClass::Curve | RefClass::Point)) {
                            ui.separator();
                            let cur = d.line_style(id);
                            let mut own = cur.is_some();
                            ui.checkbox(&mut own, tr("estilo próprio de linha/ponto"));
                            if own {
                                let mut st = cur.unwrap_or(fenkra_core::LineStyle { width: 2., dash: 0, point: 1, size: 8. });
                                line_style_ui(ui, &mut st, class == Some(RefClass::Curve), class == Some(RefClass::Point));
                                d.set_line_style(id, Some(st));
                            } else if cur.is_some() {
                                d.set_line_style(id, None);
                            }
                        }
                    }
                }
            });
        if !open {
            self.props_target = None;
        }
    }

    /// Parâmetros de chapa (espessura, raio, fator K), estado dobrado/planificado e tabela de dobras.
    fn sheet_window(&mut self, ctx: &egui::Context) {
        // tabela de furos flangeados do usuário (fica nas configurações)
        crate::feat_ui::sync_user_holes(&mut self.settings);
        if !self.sheet_open {
            return;
        }
        let vars = self.vars();
        let mut open = true;
        // tabela do mapa: mesma ordem e etiqueta das linhas de dobra da vista
        // B304: durante a animação de dobrar o resultado é o da peça parcial; a tabela mostra a última
        // da peça de verdade
        let k_tab = egui::Id::new("tabela_dobras_real");
        let table = match (&self.result, self.chapa_anim) {
            (Some(_), Some(_)) => ctx.data(|m| m.get_temp::<Vec<fenkra_solidos::BendRow>>(k_tab)).unwrap_or_else(|| fenkra_solidos::bend_table(&self.open.doc)),
            (Some(r), None) => {
                let t = fenkra_solidos::tabela_dobras(&self.open.doc, &r.bend_lines);
                ctx.data_mut(|m| m.insert_temp(k_tab, t.clone()));
                t
            }
            (None, _) => fenkra_solidos::bend_table(&self.open.doc),
        };
        let k_blank = egui::Id::new("planificada_resultado");
        let anim = self.chapa_anim;
        let fixos: Vec<String> = fenkra_solidos::chapa_animacao::fixos(&self.open.doc).iter().filter_map(|id| self.open.doc.feature(*id).map(|f| f.name.clone())).collect();
        let blank: Option<Result<fenkra_solidos::planificada::Planificada, String>> = ctx.data(|m| m.get_temp(k_blank));
        let d = &mut self.open.doc;
        let sp_real = d.sheet.get_or_insert_with(SheetParams::default);
        // a janela edita a cópia efetiva (estilo aplicado); `aplica_edicao` grava só o que mudou,
        // marcando como sobrescrita (cadeado) o que difere do estilo
        let estilos = d.sheet_styles.clone();
        let antes = sp_real.efetivo(&estilos);
        let mut editado = antes.clone();
        let sp = &mut editado;
        let vars = antes.vars_com_espessura(&vars);
        let estilo_atual = sp_real.style.clone();
        let sobrescritas = sp_real.overrides.clone();
        let mut acoes = crate::chapa_estilo_ui::Acoes::default();
        let fechar = egui::Id::unique(("concluir_janela", "app.rs1"));
        if ctx.data_mut(|m| m.remove_temp::<bool>(fechar)).unwrap_or(false) {
            open = false;
        }
        crate::paineis::encaixado(ctx, "chapa", tr("▭ Chapa metálica"), &mut open, 380., |ui| {
            if crate::app::done_bar(ui) {
                ui.ctx().data_mut(|m| m.insert_temp(fechar, true));
            }
                crate::chapa_estilo_ui::topo(ui, &estilos, &estilo_atual, &mut acoes);
                editor::section(ui, "Material");
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("chapa_material").selected_text(if sp.material.is_empty() { tr("(à mão)").to_string() } else { sp.material.clone() }).width(220.).show_ui(ui, |ui| {
                        ui.selectable_value(&mut sp.material, String::new(), tr("(à mão)"));
                        for m in fenkra_core::SHEET_MATERIALS {
                            ui.selectable_value(&mut sp.material, m.0.to_string(), m.0);
                        }
                    });
                    crate::chapa_estilo_ui::cadeado(ui, &estilo_atual, &sobrescritas, "material", &mut acoes);
                });
                ui.horizontal(|ui| {
                    editor::expr(ui, "Espessura", &mut sp.thickness, &vars, "mm");
                    crate::chapa_estilo_ui::cadeado(ui, &estilo_atual, &sobrescritas, "espessura", &mut acoes);
                    egui::ComboBox::from_id_salt("chapa_bitola").selected_text(tr("comercial")).width(80.).show_ui(ui, |ui| {
                        for g in fenkra_core::SHEET_GAUGES {
                            if ui.selectable_label(false, format!("{} mm", fmt(g))).clicked() {
                                sp.thickness = fmt(g);
                            }
                        }
                    });
                });
                // tabela: raio mínimo, K e rampa mínima de joggle para o material e a espessura
                let t_now = fenkra_core::expr::eval_str(&sp.thickness, &vars).unwrap_or(0.);
                if let Some((rmin, k, jog)) = fenkra_core::sheet_suggest(&sp.material, t_now) {
                    ui.label(RichText::new(format!("{} {} mm · K {} · {} {} mm", tr("tabela: raio mínimo"), fmt(rmin), fmt(k), tr("rampa mínima de joggle"), fmt(jog))).small());
                    if ui.button(tr("Usar raio e K da tabela")).clicked() {
                        sp.radius = fmt(rmin.max(0.01));
                        sp.k = fmt(k);
                    }
                }
                ui.horizontal(|ui| {
                    editor::expr(ui, "Raio de dobra", &mut sp.radius, &vars, "mm");
                    crate::chapa_estilo_ui::cadeado(ui, &estilo_atual, &sobrescritas, "raio", &mut acoes);
                });
                ui.label(RichText::new(tr("O raio aceita fórmula da espessura, por exemplo 1.15*espessura.")).weak().small());
                editor::section(ui, "Compensação de dobra");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut sp.method, 0, tr("fator K"));
                    ui.radio_value(&mut sp.method, 1, tr("dedução (BD)"));
                    ui.radio_value(&mut sp.method, 2, tr("tolerância (BA)"));
                    crate::chapa_estilo_ui::cadeado(ui, &estilo_atual, &sobrescritas, "metodo", &mut acoes);
                });
                if sp.method == 0 {
                    ui.horizontal(|ui| {
                        editor::expr(ui, "Fator K", &mut sp.k, &vars, "");
                        crate::chapa_estilo_ui::cadeado(ui, &estilo_atual, &sobrescritas, "k", &mut acoes);
                    });
                    ui.label(RichText::new(tr("Fator K: posição da linha neutra (0 = face interna, 0,5 = meio). Comprimento desenvolvido de cada dobra = ângulo × (R + K·t).")).weak().small());
                } else {
                    if sp.allowance.trim().is_empty() {
                        sp.allowance = "0".into();
                    }
                    ui.horizontal(|ui| {
                        editor::expr(ui, if sp.method == 1 { "Dedução a 90°" } else { "Tolerância a 90°" }, &mut sp.allowance, &vars, "mm");
                        crate::chapa_estilo_ui::cadeado(ui, &estilo_atual, &sobrescritas, "tolerancia", &mut acoes);
                    });
                    let r = fenkra_core::expr::eval_str(&sp.radius, &vars).unwrap_or(0.);
                    let al = fenkra_core::expr::eval_str(&sp.allowance, &vars).unwrap_or(0.);
                    let k = fenkra_core::sheet_k(sp.method, 0.44, t_now, r, al);
                    ui.label(RichText::new(format!("{} {}", tr("convertido em fator K equivalente:"), fmt((k * 1000.).round() / 1000.))).small());
                }
                editor::section(ui, "Alívios padrão");
                ui.horizontal(|ui| {
                    let mut tem = !sp.relief.trim().is_empty();
                    if editor::check(ui, &mut tem, "Alívio padrão nas abas").changed() {
                        sp.relief = if tem { "2".into() } else { String::new() };
                    }
                    crate::chapa_estilo_ui::cadeado(ui, &estilo_atual, &sobrescritas, "alivio", &mut acoes);
                });
                if !sp.relief.trim().is_empty() {
                    editor::expr(ui, "Alívio padrão", &mut sp.relief, &vars, "mm");
                    ui.horizontal_wrapped(|ui| {
                        ui.label(tr("Tipo"));
                        for (k, n) in [(0u8, "retangular"), (1, "redondo"), (2, "rasgo")] {
                            ui.selectable_value(&mut sp.relief_kind, k, tr(n));
                        }
                        crate::chapa_estilo_ui::cadeado(ui, &estilo_atual, &sobrescritas, "alivio_forma", &mut acoes);
                    });
                }
                ui.horizontal(|ui| {
                    let mut tem = !sp.corner.trim().is_empty();
                    if editor::check(ui, &mut tem, "Tamanho padrão do canto").changed() {
                        sp.corner = if tem { "4".into() } else { String::new() };
                    }
                    crate::chapa_estilo_ui::cadeado(ui, &estilo_atual, &sobrescritas, "canto", &mut acoes);
                });
                if !sp.corner.trim().is_empty() {
                    editor::expr(ui, "Tamanho do canto", &mut sp.corner, &vars, "mm");
                }
                // B579: limite de alongamento da borda esticada de uma aba curva (conformação)
                ui.horizontal(|ui| {
                    let mut tem = !sp.trinca.trim().is_empty();
                    if editor::check(ui, &mut tem, "Limite de conformação da borda").changed() {
                        sp.trinca = if tem { "15".into() } else { String::new() };
                    }
                });
                if !sp.trinca.trim().is_empty() {
                    editor::expr(ui, "Alongamento limite da borda", &mut sp.trinca, &vars, "%");
                }
                ui.horizontal(|ui| {
                    ui.radio_value(&mut sp.flat, false, tr("dobrada"));
                    ui.radio_value(&mut sp.flat, true, tr("planificada"));
                });
                crate::chapa_anim_ui::controle(ui, &mut sp.flat, &fixos, anim);
                editor::section(ui, "Tabela de dobras");
                if table.is_empty() {
                    ui.label(RichText::new(tr("nenhuma dobra ainda")).weak());
                }
                egui::Grid::new("tab_dobras").striped(true).num_columns(7).show(ui, |ui| {
                    for h in ["Nº", "Etiqueta", "Dobra", "Ângulo", "Raio", "Desenvolvido", "Dedução"] {
                        ui.label(RichText::new(tr(h)).strong().small());
                    }
                    ui.end_row();
                    for r in &table {
                        ui.label(RichText::new(r.ordem.to_string()).small());
                        ui.label(RichText::new(&r.rotulo).small());
                        ui.label(RichText::new(&r.name).small());
                        ui.label(RichText::new(format!("{}°", fmt(r.angle))).small());
                        ui.label(RichText::new(fmt(r.radius)).small());
                        ui.label(RichText::new(fmt(r.allowance)).small());
                        ui.label(RichText::new(fmt(r.deduction)).small());
                        ui.end_row();
                    }
                });
                editor::section(ui, "Planificada");
                ui.horizontal(|ui| {
                    if ui.button(tr("Verificar planificada")).on_hover_text(tr("Recalcula a chapa plana, confere se algum comando some ou se sobrepõe e mostra as propriedades do blank.")).clicked() {
                        ui.ctx().data_mut(|m| m.insert_temp(egui::Id::new("planificada_pedido"), 1u8));
                    }
                    if ui.button(tr("Exportar DXF…")).on_hover_text(tr("DXF 1:1 em milímetros, com camadas fixas: contorno, furos, dobra para cima, dobra para baixo e ferramenta.")).clicked() {
                        ui.ctx().data_mut(|m| m.insert_temp(egui::Id::new("planificada_pedido"), 2u8));
                    }
                    if ui.button(tr("Nesting e dobra…")).on_hover_text(tr("Abre a janela de fabricação: nesting em chapas comerciais e simulação da sequência de dobra.")).clicked() {
                        crate::chapa_fab_ui::abrir(ui.ctx());
                    }
                });
                match &blank {
                    Some(Ok(p)) => {
                        let pr = &p.propriedades;
                        ui.label(RichText::new(format!("{} × {} mm · {} {} mm² · {} {}", fmt(pr.largura), fmt(pr.altura), tr("área"), fmt(pr.area), pr.dobras, tr("dobras"))).small());
                        if let Some(m) = pr.massa {
                            ui.label(RichText::new(format!("{} {} kg", tr("massa"), fmt((m * 1000.).round() / 1000.))).small());
                        }
                        for msg in p.problemas() {
                            ui.label(RichText::new(msg).small().color(ui.visuals().error_fg_color));
                        }
                        if p.valida() {
                            ui.label(RichText::new(tr("Nenhum comando some e nada se sobrepõe.")).small().weak());
                        }
                    }
                    Some(Err(e)) => {
                        ui.label(RichText::new(e).small().color(ui.visuals().error_fg_color));
                    }
                    None => {}
                }
            });
        // grava as edições (cadeado nas mudanças) e depois as ações do seletor de estilo
        let sp_real = d.sheet.get_or_insert_with(SheetParams::default);
        sp_real.aplica_edicao(&antes, &editado, &estilos);
        crate::chapa_estilo_ui::aplica(d, acoes);
        // pedidos dos botões da planificada
        let k_pedido = egui::Id::new("planificada_pedido");
        match ctx.data_mut(|m| m.remove_temp::<u8>(k_pedido)).unwrap_or(0) {
            1 => {
                let r = fenkra_solidos::planificada::planificar(&self.open.doc);
                ctx.data_mut(|m| m.insert_temp(k_blank, r));
            }
            2 => {
                if let Some(path) = crate::dialogo_dono::novo().add_filter("DXF", &["dxf"]).add_filter("DWG", &["dwg"]).set_file_name(format!("{}-planificada.dxf", self.open.doc.name)).save_file() {
                    let r = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("dwg")) {
                        fenkra_solidos::planificada::planificar(&self.open.doc).and_then(|p| {
                            if !p.valida() {
                                return Err(p.problemas().join("; "));
                            }
                            fenkra_conversor::dwg::de_dxf(&fenkra_solidos::planificada::dxf(&p), &path).map_err(|e| e.to_string())?;
                            Ok(p)
                        })
                    } else {
                        fenkra_solidos::planificada::exportar_dxf(&self.open.doc, &path.to_string_lossy(), true)
                    };
                    match &r {
                        Ok(_) => self.toast(format!("Exportado: {}", path.display()), false),
                        Err(e) => self.toast(format!("Falha ao exportar a planificada: {e}"), true),
                    }
                    ctx.data_mut(|m| m.insert_temp(k_blank, r));
                }
            }
            _ => {}
        }
        crate::chapa_anim_ui::processa(self, ctx);
        if !open {
            self.sheet_open = false;
        }
    }

    /// Assistente de referências quebradas: lista o que falhou e oferece reeditar, suprimir ou apagar.
    fn wizard_window(&mut self, ctx: &egui::Context) {
        if !self.wizard_open {
            return;
        }
        // B15: referências perdidas com as candidatas no 3D
        let lacunas = crate::reparo_ui::lacunas(self);
        let mut escolha_reparo = None;
        let Some(r) = &self.result else { return };
        let doc = &self.open.doc;
        let mut errs: Vec<(Id, String, String, bool)> = vec![];
        for f in &doc.features {
            if let Some(Status::Error(m)) = r.status.get(&f.id) {
                errs.push((f.id, f.name.clone(), m.clone(), true));
            }
        }
        for x in &doc.references {
            if let Some(Status::Error(m)) = r.status.get(&x.id) {
                errs.push((x.id, x.name.clone(), m.clone(), false));
            }
        }
        // B507: o assistente só existe com erro; corrigido o último, fecha sozinho (não fica preso na tela)
        if !crate::reparo_ui::assistente_aberto(errs.len()) {
            self.wizard_open = false;
            return;
        }
        // B532: erro novo mostra só um aviso pequeno; o clique abre o assistente
        if self.wizard_recolhido {
            let nomes: Vec<&str> = errs.iter().map(|(_, n, _, _)| n.as_str()).collect();
            match crate::reparo_ui::aviso_recolhido(ctx, &nomes) {
                Some(true) => self.wizard_recolhido = false,
                Some(false) => self.wizard_open = false,
                None => {}
            }
            return;
        }
        let ids_com_erro: Vec<Id> = errs.iter().map(|(id, ..)| *id).collect();
        let tipos = r.tipos_de_erro(doc);
        let diag: Vec<crate::erro_acao::Acionavel> = errs.iter().map(|(id, name, msg, _)| crate::erro_acao::diagnosticar(tipos.get(id).copied(), name, msg)).collect();
        let mut open = true;
        let mut act: Option<(Id, u8)> = None;
        let mut apagar_todos: Option<Vec<Id>> = None;
        // B507: flutua sobre a vista ou encaixa, à escolha, e lembra a posição
        let op = crate::paineis::Opcoes { flutua: true, ..Default::default() };
        crate::paineis::encaixado_com(ctx, "reparo", tr("🩹 Assistente de reparo"), &mut open, 460., op, |ui| {
                ui.label(RichText::new(tr("Estes itens não puderam ser calculados (referência apagada, face que mudou, entrada inválida). Escolha refazer a referência ou apagar.")).weak());
                ui.add_space(6.);
                // B528: apagar de uma vez tudo que ficou com erro, com confirmação
                if ui.button(format!("🗑 {} ({})", tr("Apagar todos os itens com erro"), ids_com_erro.len())).on_hover_text(tr("Mostra a lista do que será apagado e pede confirmação. Desfazer devolve tudo num passo só.")).clicked() {
                    apagar_todos = Some(ids_com_erro.clone());
                }
                ui.add_space(4.);
                egui::ScrollArea::vertical().max_height(380.).show(ui, |ui| {
                    for ((id, name, _msg, is_feat), d) in errs.iter().zip(&diag) {
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(format!("✖ {name}")).strong().color(crate::theme::st_err()));
                                ui.label(RichText::new(d.codigo).monospace().small().weak());
                                if let Some(c) = &d.campo {
                                    ui.label(RichText::new(format!("{}: {c}", tr("campo"))).small().weak());
                                }
                            });
                            ui.label(RichText::new(&d.causa).small());
                            ui.label(RichText::new(format!("💡 {}", tr(d.sugestao))).small().color(crate::theme::accent(ui.visuals())));
                            if let Some((_, l)) = lacunas.iter().find(|(x, _)| x == id) {
                                crate::reparo_ui::linhas(ui, *id, l, &mut escolha_reparo);
                            }
                            ui.horizontal(|ui| {
                                // o botão da ação certa vem primeiro e em destaque
                                let (rotulo, dica) = match d.acao {
                                    crate::erro_acao::Acao::CorrigirAntes(_) => (tr("✏ Corrigir o comando de antes"), tr("abre o primeiro comando que falhou na linha do tempo")),
                                    crate::erro_acao::Acao::AjustarValor => (tr("✏ Ajustar o valor"), tr("abre o comando para mudar o campo citado")),
                                    crate::erro_acao::Acao::RefazerContorno => (tr("✏ Refazer o contorno"), tr("abre o comando para escolher o contorno de novo")),
                                    crate::erro_acao::Acao::RefazerReferencia => (tr("✏ Refazer referência"), tr("abre o comando para escolher a nova entrada")),
                                };
                                let alvo = if let crate::erro_acao::Acao::CorrigirAntes(c) = d.acao { c } else { *id };
                                if ui.add(egui::Button::new(RichText::new(rotulo).strong())).on_hover_text(dica).clicked() {
                                    act = Some((alvo, 0));
                                }
                                if *is_feat && ui.button(tr("⏸ Suprimir")).clicked() {
                                    act = Some((*id, 1));
                                }
                                if ui.button(tr("🗑 Apagar")).clicked() {
                                    act = Some((*id, 2));
                                }
                            });
                        });
                    }
                });
            });
        if apagar_todos.is_some() {
            self.apagar_erros = apagar_todos;
        }
        match act {
            Some((id, 0)) => self.start_session(id, false, None),
            Some((id, 1)) => {
                if let Some(f) = self.open.doc.feature_mut(id) {
                    f.suppressed = true;
                }
            }
            Some((id, _)) => self.ask_delete(id),
            None => {}
        }
        if let Some((id, l, i)) = escolha_reparo {
            crate::reparo_ui::aplicar(self, id, &l, i);
        }
        if !open {
            self.wizard_open = false;
        }
    }

    /// Configurações em páginas (lista com ícones à esquerda, conteúdo com rolagem à direita).
    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        const PAGES: [(&str, &str); 11] = [
            ("🖥", "Interface"),
            ("🎨", "Fundo da viewport"),
            ("⌨", "Atalhos"),
            ("🖱", "Navegação e seleção"),
            ("👁", "Exibição"),
            ("🧰", "Barras e painéis"),
            ("⟳", "Recálculo"),
            ("📐", "Cotagem"),
            ("✏", "Sketch"),
            ("🗂", "Camadas e perfil"),
            ("🔌", "Programas externos"),
        ];
        // desenvolvimento: com `FENKRA_DEMO_JANELA=config_<página>`, desce a página para a foto
        let demo_rolagem = std::env::var("FENKRA_DEMO_ROLAR").ok().and_then(|v| v.parse::<f32>().ok());
        let mut open = true;
        let page = &mut self.settings_page;
        let s = &mut self.settings;
        let doc_cfg = &mut self.open.doc;
        egui::Window::new(tr("⚙ Configurações"))
            .id(egui::Id::unique("janela_config"))
            .open(&mut open)
            .default_size([760., 520.])
            .min_size([560., 360.])
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    // lista de páginas
                    ui.vertical(|ui| {
                        ui.set_width(190.);
                        for (k, (icon, name)) in PAGES.iter().enumerate() {
                            let b = egui::Button::selectable(*page == k, RichText::new(format!("{icon}  {}", tr(name))).size(14.)).min_size(egui::vec2(186., 30.));
                            if ui.add(b).clicked() {
                                *page = k;
                            }
                        }
                        ui.add_space(12.);
                        if ui.button(tr("Restaurar padrões")).clicked() {
                            *s = Settings::default();
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.heading(format!("{}  {}", PAGES[*page].0, tr(PAGES[*page].1)));
                        ui.separator();
                        let mut rolagem = egui::ScrollArea::vertical().id_salt("pagina_config").auto_shrink([false, false]);
                        if let Some(y) = demo_rolagem {
                            rolagem = rolagem.vertical_scroll_offset(y);
                        }
                        rolagem.show(ui, |ui| {
                            if *page == 9 {
                                crate::config_ui::pagina(ui, s, doc_cfg);
                            } else if *page == 10 {
                                crate::config_externos::pagina(ui, s);
                            } else {
                                settings_page(ui, *page, s);
                            }
                        });
                    });
                });
            });
        self.settings_open = open;
    }

    /// Curso, mapa de macroprocessos e pergunta "de onde você vem?". Só desenha e devolve pedidos; o
    /// documento muda pelos mesmos caminhos de sempre (com a pergunta de alterações não salvas).
    fn curso_quadro(&mut self, ctx: &egui::Context, area: Rect) {
        // primeira abertura: pergunta uma vez, depois de qualquer outro aviso e fora das capturas de desenvolvimento
        if !self.settings.curso.perfil_visto && self.started && !self.curso_ui.sem_auto && self.sugestao_leve.is_none() && self.relatorio_pendente.is_none() {
            self.curso_ui.pergunta = true;
        }
        if !self.curso_ui.aberto && !self.curso_ui.pergunta {
            return;
        }
        let (componentes, restricoes) = self.asm.as_ref().map_or((0, 0), |s| (s.asm.nodes.len(), s.asm.mates.len()));
        let (folhas, vistas, cotas, tabelas) = self.dwg.as_ref().map_or((0, 0, 0, 0), |s| (s.d.sheets.len(), s.d.views.len(), s.d.dims.len(), s.d.tables.len()));
        let (notas, vistas_planas, tabelas_dobras, carimbo) = self.dwg.as_ref().map_or((0, 0, 0, false), |s| {
            (
                s.d.notes.len(),
                s.d.views.iter().filter(|v| matches!(v.kind, fenkra_desenho::ViewKind::Flat)).count(),
                s.d.tables.iter().filter(|t| matches!(t.kind, fenkra_desenho::TableKind::Bends)).count(),
                !s.d.title.title.trim().is_empty() || !s.d.title.drawn_by.trim().is_empty(),
            )
        });
        // B297: os gestos da vista (girar, mover, zoom, cubo, selecionar) contam como os comandos usados
        if !self.picks.is_empty() {
            crate::curso::anotar("selecionar");
        }
        let mut usados = self.curso_ui.usados.clone();
        usados.extend(crate::curso::anotados());
        let nomes = [self.asm.as_ref().map_or("", |s| s.asm.name.as_str()), self.dwg.as_ref().map_or("", |s| s.d.name.as_str())];
        let cx = crate::curso::Contexto { doc: &self.open.doc, componentes, restricoes, folhas, vistas, cotas, tabelas, notas, vistas_planas, tabelas_dobras, carimbo, nomes, usados: &usados, alterados: &[] };
        let a = crate::curso_ui::painel(ctx, area, &mut self.curso_ui, &mut self.settings, &cx);
        let b = crate::curso_ui::pergunta_inicial(ctx, &mut self.curso_ui, &mut self.settings);
        for saida in [a, b] {
            if saida.mudou {
                self.settings.save();
            }
            for p in saida.pedidos {
                match p {
                    crate::curso_ui::Pedido::Exemplo(nome) => self.com_confirmacao(Acao::ExemploNomeado(nome.to_string())),
                    crate::curso_ui::Pedido::Comando(icone) => {
                        if let Some(c) = crate::compat::comando(icone) {
                            self.act(c.act);
                        }
                    }
                    crate::curso_ui::Pedido::Bancada(b) => self.settings.bench = b,
                }
            }
        }
    }

    /// Tela Sobre: versão, licença, créditos e aviso de marcas (B202).
    fn about_window(&mut self, ctx: &egui::Context) {
        if !self.about_open {
            return;
        }
        let mut open = true;
        egui::Window::new(tr("Sobre o Fenkra"))
            .id(egui::Id::unique("janela_sobre"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(460.)
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add(egui::Image::new(egui::include_image!("../../../assets/app/fenix-256.png")).corner_radius(16.).fit_to_exact_size(egui::vec2(88., 88.)));
                    ui.label(RichText::new("Fenkra").size(24.).strong());
                    ui.label(RichText::new(format!("{} {}", tr("Versão"), env!("CARGO_PKG_VERSION"))).weak());
                    ui.label(tr(BRAND_TAGLINE));
                });
                ui.add_space(8.);
                ui.separator();
                ui.label(RichText::new(tr("Licença")).strong());
                ui.label(tr("Software livre sob a GNU LGPL, versão 2.1 ou posterior. O texto está nos arquivos LICENSE e NOTICE que acompanham o programa."));
                ui.add_space(6.);
                ui.label(RichText::new(tr("Créditos")).strong());
                for linha in ABOUT_CREDITS {
                    ui.label(format!("•  {}", tr(linha)));
                }
                ui.add_space(6.);
                ui.label(RichText::new(tr("Aviso de marcas")).strong());
                ui.label(RichText::new(tr(ABOUT_MARCAS)).weak().small());
            });
        self.about_open = open;
    }

    pub(crate) fn renaming(&self) -> Option<Id> {
        self.renaming
    }

    pub(crate) fn set_renaming(&mut self, id: Option<Id>) {
        self.renaming = id;
    }

    /// B449: com a árvore em foco, ↑ e ↓ andam pelas linhas dela, na ordem desenhada no quadro
    /// anterior, e escolhem a linha como um clique. A árvore fica com as setas depois de um clique
    /// numa linha (ou com o foco do Tab numa linha) até um clique fora dela ou um Esc.
    fn setas_da_arvore(&mut self, ctx: &egui::Context) {
        let mut ativa = crate::teclado::arvore_ativa(ctx);
        if ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.pointer.any_pressed()) {
            ativa = false;
        }
        let linhas = crate::teclado::linhas_da_arvore(ctx);
        let foco = ctx.memory(|m| m.focused());
        let linha_em_foco = foco.and_then(|f| linhas.iter().find(|(_, w)| *w == f).map(|(i, _)| *i));
        let livre = self.session.is_none() && self.sketch.is_none();
        if livre && crate::teclado::setas_na_arvore(ativa, linha_em_foco.is_some(), foco.is_some() && linha_em_foco.is_none()) {
            if let Some(passo) = crate::teclado::passo_na_arvore(ctx.input(crate::teclado::Teclas::ler)) {
                let d = &self.open.doc;
                let ordem: Vec<Id> = self
                    .last_order
                    .borrow()
                    .iter()
                    .copied()
                    .filter(|i| d.feature(*i).is_some() || d.reference(*i).is_some() || d.folder(*i).is_some() || d.collectors.iter().any(|c| c.id == *i) || d.params.iter().any(|p| p.id == *i))
                    .collect();
                let atual = linha_em_foco.or(match self.sel {
                    Sel::Feature(i) | Sel::Ref(i) | Sel::Folder(i) | Sel::Collector(i) => Some(i),
                    Sel::Params => self.multi.borrow().first().copied(),
                    _ => None,
                });
                if let Some(novo) = crate::teclado::vizinho_na_lista(&ordem, atual, passo) {
                    self.sel = if d.params.iter().any(|p| p.id == novo) {
                        Sel::Params
                    } else if d.collectors.iter().any(|c| c.id == novo) {
                        Sel::Collector(novo)
                    } else {
                        self.sel_for(novo)
                    };
                    *self.multi.borrow_mut() = vec![novo];
                    self.multi_anchor.set(Some(novo));
                    // o foco do Tab acompanha a linha escolhida, sem o passo do próprio egui
                    if linha_em_foco.is_some() {
                        if let Some((_, w)) = linhas.iter().find(|(i, _)| *i == novo) {
                            ctx.memory_mut(|m| {
                                m.request_focus(*w);
                                m.move_focus(egui::FocusDirection::None);
                            });
                        }
                    }
                    ativa = true;
                }
                ctx.input_mut(|i| {
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp);
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown);
                });
            }
        }
        crate::teclado::marcar_arvore_ativa(ctx, ativa);
        crate::teclado::comecar_linhas_da_arvore(ctx);
    }

    fn tree(&mut self, ui: &mut egui::Ui) {
        crate::arvore_soltura_ui::inicio_do_quadro(ui.ctx());
        self.setas_da_arvore(ui.ctx());
        *self.stale_set.borrow_mut() = self.compute_stale();
        // ordem das linhas do quadro anterior (para o Shift+clique)
        let prev = std::mem::take(&mut *self.tree_order.borrow_mut());
        if !prev.is_empty() {
            *self.last_order.borrow_mut() = prev;
        }
        let doc = self.open.doc.clone();
        let sel = self.sel;
        let mut new_sel = None;
        let mut actions: Vec<TreeAction> = vec![];

        let pick = |ui: &mut egui::Ui, s: Sel, text: RichText| -> egui::Response {
            let r = ui.selectable_label(sel == s, text);
            if sel == s {
                crate::tree_ui::achar(r.rect);
            }
            r
        };
        // seções que o usuário ocultou (botão direito na peça → Seções da árvore)
        let hidden_secs = self.settings.tree_hidden.clone();
        let hide = |k: &str| hidden_secs.iter().any(|x| x == k);

        // B439: a peça ativa na montagem fica embaixo dos produtos dela; 2 cliques num deles voltam
        if let Some(st) = self.asm.as_mut() {
            crate::asm_estrutura::acima_da_peca(st, ui);
        }
        // ---------- peça
        let r = ui
            .horizontal(|ui| {
                crate::tree_ui::icone(ui, "nova_peca");
                pick(ui, Sel::Part, RichText::new(doc.name.as_str()).strong())
            })
            .inner;
        if r.clicked() {
            new_sel = Some(Sel::Part);
        }
        r.context_menu(|ui| {
            crate::acabamento_ui::menu(ui);
            // B408: material, PN e massa da peça
            if ui.button(tr("📋 Propriedades da peça (material, massa)…")).clicked() {
                new_sel = Some(Sel::Part);
                ui.close();
            }
            if ui.button(tr("🎨 Propriedades gráficas…")).clicked() {
                actions.push(TreeAction::Props(AppTarget::Part));
                ui.close();
            }
            appearance_menu(ui, doc.appearance, AppTarget::Part, &mut actions);
            if ui.button(tr("📁 Nova pasta de geometria")).clicked() {
                actions.push(TreeAction::NewGeometryFolder);
                ui.close();
            }
            if ui.button(tr("▣ Novo coletor de corpos")).clicked() {
                actions.push(TreeAction::NewCollector);
                ui.close();
            }
            ui.menu_button(tr("👁 Seções da árvore"), |ui| {
                crate::acabamento_ui::menu(ui);
                for (k, n) in TREE_SECTIONS {
                    let mut on = !hidden_secs.iter().any(|x| x == k);
                    if ui.checkbox(&mut on, tr(n)).changed() {
                        actions.push(TreeAction::ToggleSection(k.to_string()));
                    }
                }
            });
        });
        let r = if doc.props.pn.is_empty() { r } else { r.on_hover_text(format!("PN {} · {}", doc.props.pn, doc.props.part_type.label())) };
        let _ = r;

        diag::caixa_de_filtro(ui);
        crate::tree_ui::filhos(ui, |ui| {
        if !hide("origem") {
        // ---------- Origem (fixa)
        let origem_oculta = !doc.origin_visible;
        let aberto_origem = crate::tree_ui::no(ui, "arvore_origem", false, |ui| {
            // B16: a origem é pai dos três planos; o olho e o menu ficam no próprio item
            if eye(ui, origem_oculta) {
                actions.push(TreeAction::OriginVisible(origem_oculta));
            }
            crate::tree_ui::icone(ui, "ortho");
            let t = if origem_oculta { RichText::new(tr("Origem")).weak() } else { RichText::new(tr("Origem")) };
            let r = ui.selectable_label(false, t);
            r.context_menu(|ui| {
                crate::acabamento_ui::menu(ui);
                if ui.button(if origem_oculta { tr("Mostrar   H") } else { tr("Ocultar   H") }).clicked() {
                    actions.push(TreeAction::OriginVisible(origem_oculta));
                    ui.close();
                }
            });
            r
        });
        let _ = aberto_origem.corpo(ui, |ui| {
            for o in [OriginPlane::XY, OriginPlane::XZ, OriginPlane::YZ] {
                let no_conjunto = sel == Sel::Origin(o) || self.picks.contains(&crate::picking::Pick::Plane(PlaneRef::Origin(o)));
                let r = crate::tree_ui::linha(ui, "plano", no_conjunto, {
                    let nome = RichText::new(format!("{} {}", tr("Plano"), scene::plane_name(o)));
                    if origem_oculta { nome.weak() } else { nome }
                });
                if r.clicked() {
                    // B525: Shift soma e Ctrl alterna, como nos outros elementos (B501)
                    let (ctrl, shift) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
                    match crate::selecao::Modo::das_teclas(ctrl, shift) {
                        crate::selecao::Modo::Trocar => new_sel = Some(Sel::Origin(o)),
                        m => actions.push(TreeAction::PlanoOrigem(o, m)),
                    }
                }
                // B16: os três planos seguem o estado da origem (o pai); o menu deles também alterna
                let r = if origem_oculta { r.on_hover_text(tr("a origem está oculta: os planos voltam com ela")) } else { r };
                r.context_menu(|ui| {
                    crate::acabamento_ui::menu(ui);
                    if ui.button(if origem_oculta { tr("Mostrar origem") } else { tr("Ocultar origem") }).clicked() {
                        actions.push(TreeAction::OriginVisible(origem_oculta));
                        ui.close();
                    }
                    if ui.button(tr("✏ Novo sketch neste plano")).clicked() {
                        actions.push(TreeAction::SketchOn(PlaneRef::Origin(o)));
                        ui.close();
                    }
                });
            }
            let mut v = doc.origin_visible;
            crate::tree_ui::marca(ui);
            if ui.checkbox(&mut v, tr("mostrar origem")).changed() {
                actions.push(TreeAction::OriginVisible(v));
            }
        });
        }

        // grupos com conteúdo aparecem; os vazios ficam num nó recolhido no fim
        let (n_pmi, n_cap) = crate::pmi_ui::contagem(self);
        let cheio = |k: &str| match k {
            "externas" => !doc.external.is_empty(),
            "publicacoes" => Self::publicados(&doc) > 0,
            "pmi" => n_pmi > 0,
            "capturas" => n_cap > 0,
            _ => !doc.params.is_empty(),
        };
        const GRUPOS: [&str; 5] = ["externas", "publicacoes", "pmi", "capturas", "parametros"];
        let visivel = |k: &&&str| !hide(if **k == "capturas" { "pmi" } else { **k });
        for k in GRUPOS.iter().filter(visivel).filter(|k| cheio(k)) {
            self.secao_da_arvore(ui, k, &doc, sel, &mut new_sel, &mut actions);
        }

        // ---------- B182: cena de apresentação
        if !hide("cena") && crate::cena_ui::no_da_arvore(&doc, ui) {
            crate::cena_ui::abrir();
        }

        // ---------- B509: medidas mantidas (associativas)
        if !hide("medidas") {
            crate::medir_ui::no_da_arvore(self, ui, &doc);
        }

        if !hide("vistas") {
        // ---------- vistas salvas (câmeras)
        if !doc.views.is_empty() {
            let _ = crate::tree_ui::grupo(ui, "arvore_vistas", Some("vista_iso"), format!("{} ({})", tr("Vistas"), doc.views.len()), false).corpo(ui, |ui| {
                for (i, v) in doc.views.iter().enumerate() {
                    crate::tree_ui::marca(ui);
                    if ui.selectable_label(false, v.name.as_str()).on_hover_text(tr("aplicar esta vista")).clicked() {
                        actions.push(TreeAction::ApplyView(i));
                    }
                }
            });
        }
        }

        if !hide("geometria") {
        // ---------- pastas de geometria (sem linha do tempo), com subpastas
        let first_geo = doc.folders.iter().find(|f| f.kind == FolderKind::Geometria).map(|f| f.id);
        for fo in doc.folders.iter().filter(|f| f.kind == FolderKind::Geometria && f.parent.is_none_or(|p| doc.folder(p).is_none())) {
            self.geo_folder(ui, &doc, fo, first_geo, &mut new_sel, &mut actions);
        }
        // planos antigos sem pasta, quando ainda não existe pasta de geometria
        if first_geo.is_none() && !doc.references.is_empty() {
            let g = crate::tree_ui::grupo(ui, "arvore_geometria", Some("pasta"), tr("Geometria"), true);
            // B504: este grupo ainda não é pasta; soltar nele cria a pasta de geometria e põe o item lá
            crate::arvore_soltura_ui::ligar(ui, &g.cabeca, &doc, crate::arvore_soltura_ui::Alvo::GeometriaPadrao, &mut actions);
            let h = g.corpo(ui, |ui| {
                for r in &doc.references {
                    self.ref_row(ui, &doc, r, &mut new_sel, &mut actions);
                }
            });
            h.context_menu(|ui| {
                crate::acabamento_ui::menu(ui);
                if ui.button(tr("📁 Nova pasta de geometria")).clicked() {
                    actions.push(TreeAction::NewGeometryFolder);
                    ui.close();
                }
            });
        }
        }

        // ---------- coletores de corpos, cada um com a sua linha do tempo
        for c in &doc.collectors {
            let feats: Vec<(usize, &Feature)> = doc.features.iter().enumerate().filter(|(_, f)| f.target == c.id && !doc.is_free(f)).collect();
            let n = feats.len();
            // B59: o marcador mostra a barra de fim de peça (o objeto em trabalho); o marcador antigo do
            // coletor só vale em arquivo que ainda o tenha
            let antes_da_barra = feats.iter().filter(|(i, _)| *i < doc.rollback).count();
            let marker_at = c.marker.unwrap_or(n).min(n).min(antes_da_barra);
            crate::tree_ui::no(ui, ("col", c.id.0), true, |ui| {
                    if eye(ui, !c.visible) {
                        actions.push(TreeAction::CollectorVisible(c.id, !c.visible));
                    }
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(10., 10.), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 2., Color32::from_rgb(c.color[0], c.color[1], c.color[2]));
                    let active = doc.active_collector == c.id;
                    crate::tree_ui::icone(ui, "coletor");
                    let txt = if active { RichText::new(format!("{} {}", c.name, tr("(ativo)"))).strong() } else { RichText::new(&c.name) };
                    let resp = self.row_label(ui, c.id, &c.name, sel == Sel::Collector(c.id), txt, &mut actions);
                    // B446: soltar no corpo move o comando para ele, ou diz por que não
                    crate::arvore_soltura_ui::ligar(ui, &resp, &doc, crate::arvore_soltura_ui::Alvo::Corpo(c.id), &mut actions);
                    crate::st_coletor_ui::alvo(ui, &resp, &doc, None, &mut actions);
                    if resp.clicked() {
                        new_sel = Some(Sel::Collector(c.id));
                    }
                    if resp.double_clicked() {
                        actions.push(TreeAction::Activate(c.id));
                    }
                    resp.context_menu(|ui| {
                        crate::acabamento_ui::menu(ui);
                        ui.label(RichText::new(&c.name).strong());
            if ui.button(tr("✎ Renomear   F2")).clicked() {
                            actions.push(TreeAction::StartRename(c.id));
                            ui.close();
                        }
                        ui.menu_button(tr("👁 Exibição"), |ui| {
                            crate::acabamento_ui::menu(ui);
                            if ui.button(if c.visible { tr("Ocultar corpo   H") } else { tr("Mostrar corpo   H") }).clicked() {
                                actions.push(TreeAction::CollectorVisible(c.id, !c.visible));
                                ui.close();
                            }
                            if ui.button(tr("🎨 Propriedades gráficas…")).clicked() {
                                actions.push(TreeAction::Props(AppTarget::Collector(c.id)));
                                ui.close();
                            }
                        });
                        if ui.button(tr("Tornar ativo")).clicked() {
                            actions.push(TreeAction::Activate(c.id));
                            ui.close();
                        }
                        if ui.button(tr("🗀 Nova pasta de comandos")).clicked() {
                            actions.push(TreeAction::NewCommandFolder);
                            ui.close();
                        }
                        if ui.button(tr("Novo contêiner ordenado")).on_hover_text(tr("Os comandos de dentro consomem um ao outro, na ordem.")).clicked() {
                            actions.push(TreeAction::NovoConteiner(OrdemConteiner::Ordenado));
                            ui.close();
                        }
                        if ui.button(tr("Novo contêiner não ordenado")).on_hover_text(tr("Os comandos de dentro só referenciam, sem depender uns dos outros.")).clicked() {
                            actions.push(TreeAction::NovoConteiner(OrdemConteiner::NaoOrdenado));
                            ui.close();
                        }
                        if ui.button(tr("Marcador no fim")).clicked() {
                            actions.push(TreeAction::CollectorMarker(c.id, None));
                            ui.close();
                        }
                        appearance_menu(ui, Some(Appearance { color: c.color, finish: c.finish, texture: c.texture }), AppTarget::Collector(c.id), &mut actions);
                        let lbl = if c.published { tr("Despublicar corpo") } else { tr("📤 Publicar corpo para outras peças") };
                        if ui.button(lbl).clicked() {
                            actions.push(TreeAction::CollectorPublish(c.id, !c.published));
                            ui.close();
                        }
                        ui.separator();
                        if ui.button(tr("🗑 Apagar corpo…")).clicked() {
                            actions.push(TreeAction::Delete(c.id));
                            ui.close();
                        }
                    });
                })
                .corpo(ui, |ui| {
                    let mut drawn_folders = vec![];
                    for (k, (i, f)) in feats.iter().enumerate() {
                        if k == marker_at {
                            marker(ui, c.id, k, n, &mut actions);
                        }
                        // B557: o recurso gerado aparece dentro do gerador (desenhado por ele)
                        if doc.pai_na_arvore(f.id).is_some() {
                            continue;
                        }
                        match f.folder.filter(|fo| doc.folder(*fo).is_some_and(|x| x.kind == FolderKind::Comandos)) {
                            Some(fid) if drawn_folders.contains(&fid) => continue,
                            Some(fid) => {
                                drawn_folders.push(fid);
                                let name = doc.folder(fid).map(|x| x.name.clone()).unwrap_or_default();
                                // B16: a pasta de comandos também tem olho e menu no próprio item; oculta, os
                                // sketches de dentro somem e cada um guarda o próprio estado
                                let oculta = doc.folder(fid).is_some_and(|x| x.hidden);
                                let h = crate::tree_ui::no(ui, ("pasta", fid.0), true, |ui| {
                                    if eye(ui, oculta) {
                                        actions.push(TreeAction::FolderShown(fid, oculta));
                                    }
                                    crate::tree_ui::icone(ui, "pasta");
                                    let t = if oculta || !c.visible { RichText::new(name.as_str()).weak() } else { RichText::new(name.as_str()) };
                                    ui.selectable_label(self.sel == Sel::Folder(fid), t)
                                });
                                // B446: a pasta de comandos recebe comandos do mesmo corpo
                                crate::arvore_soltura_ui::ligar(ui, &h.cabeca, &doc, crate::arvore_soltura_ui::Alvo::Pasta(fid), &mut actions);
                                let h = h.corpo(ui, |ui| {
                                    for (j, g) in feats.iter().filter(|(_, g)| g.folder == Some(fid) && doc.pai_na_arvore(g.id).is_none()) {
                                        self.feature_row(ui, &doc, *j, g, &mut new_sel, &mut actions);
                                    }
                                });
                                if h.clicked() {
                                    new_sel = Some(Sel::Folder(fid));
                                }
                                h.context_menu(|ui| {
                                    crate::acabamento_ui::menu(ui);
                                    ui.label(RichText::new(&name).strong());
                                    if ui.button(tr("✎ Renomear   F2")).clicked() {
                                        actions.push(TreeAction::StartRename(fid));
                                        ui.close();
                                    }
                                    if ui.button(if oculta { tr("👁 Mostrar o conteúdo") } else { tr("👁 Ocultar o conteúdo") }).clicked() {
                                        actions.push(TreeAction::FolderShown(fid, oculta));
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui.button(tr("Remover pasta (os comandos ficam)")).clicked() {
                                        actions.push(TreeAction::RemoveFolder(fid));
                                        ui.close();
                                    }
                                });
                            }
                            None => self.feature_row(ui, &doc, *i, f, &mut new_sel, &mut actions),
                        }
                    }
                    if marker_at >= n && n > 0 {
                        marker(ui, c.id, n, n, &mut actions);
                    }
                });
        }
        // pastas de comandos vazias
        for fo in doc.folders.iter().filter(|fo| fo.kind == FolderKind::Comandos && !doc.features.iter().any(|f| f.folder == Some(fo.id))) {
            crate::tree_ui::marca(ui);
            let r = pick(ui, Sel::Folder(fo.id), RichText::new(format!("🗀 {} (vazia)", fo.name)).weak());
            crate::arvore_soltura_ui::ligar(ui, &r, &doc, crate::arvore_soltura_ui::Alvo::Pasta(fo.id), &mut actions);
            if r.clicked() {
                new_sel = Some(Sel::Folder(fo.id));
            }
            r.context_menu(|ui| {
                crate::acabamento_ui::menu(ui);
                if ui.button(tr("✎ Renomear   F2")).clicked() {
                    actions.push(TreeAction::StartRename(fo.id));
                    ui.close();
                }
                if ui.button(tr("🗑 Apagar pasta")).clicked() {
                    actions.push(TreeAction::RemoveFolder(fo.id));
                    ui.close();
                }
            });
        }


        let vazios: Vec<&str> = GRUPOS.iter().filter(visivel).filter(|k| !cheio(k)).copied().collect();
        if !vazios.is_empty() {
            let titulo = RichText::new(format!("{} ({})", tr("Grupos vazios"), vazios.len())).weak();
            let g = crate::tree_ui::grupo(ui, "arvore_vazios", None, titulo, false);
            crate::arvore_soltura_ui::ligar(ui, &g.cabeca, &doc, crate::arvore_soltura_ui::Alvo::Grupo("vazios"), &mut actions);
            let _ = g.corpo(ui, |ui| {
                for k in vazios {
                    self.secao_da_arvore(ui, k, &doc, sel, &mut new_sel, &mut actions);
                }
            });
        }
        });

        // B446: soltar não é clicar no alvo
        if crate::arvore_soltura_ui::soltando(ui.ctx()) {
            new_sel = None;
        }
        // clique no vazio da árvore: desseleciona, como no vazio do 3D
        let sobra = (ui.clip_rect().max.y - ui.cursor().min.y).max(8.);
        let vazio = ui.allocate_response(egui::vec2(ui.available_width(), sobra), egui::Sense::click());
        if vazio.clicked() && new_sel.is_none() && !crate::arvore_soltura_ui::soltando(ui.ctx()) {
            self.limpar_toda_selecao();
        }
        if let Some(s) = new_sel {
            self.sel = s;
            // escolher na árvore troca a seleção do 3D (só o novo fica realçado)
            if self.session.is_none() && self.sketch.is_none() {
                self.picks.clear();
            }
            // B449: escolheu na árvore, as setas ficam com ela
            crate::teclado::marcar_arvore_ativa(ui.ctx(), true);
        }
        for a in actions {
            self.tree_action(a);
        }
    }

    /// Itens desta peça que outras podem importar.
    fn publicados(doc: &Document) -> usize {
        doc.references.iter().filter(|r| r.published).count() + doc.params.iter().filter(|p| p.published).count() + doc.collectors.iter().filter(|c| c.published).count()
    }

    /// Uma seção que pode estar vazia: a mesma, com conteúdo ou dentro de "Grupos vazios".
    fn secao_da_arvore(&mut self, ui: &mut egui::Ui, k: &str, doc: &Document, sel: Sel, new_sel: &mut Option<Sel>, actions: &mut Vec<TreeAction>) {
        // B446: a cabeça de cada grupo também é alvo de soltura (aceita o que guarda, recusa o resto)
        let topo = ui.cursor().top();
        let chave: &'static str = match k {
            "externas" => "externas",
            "publicacoes" => "publicacoes",
            "pmi" => "pmi",
            "capturas" => "capturas",
            _ => "parametros",
        };
        self.secao_da_arvore_sem_alvo(ui, k, doc, sel, new_sel, actions);
        crate::arvore_soltura_ui::ligar_cabeca(ui, topo, chave, doc, actions);
    }

    fn secao_da_arvore_sem_alvo(&mut self, ui: &mut egui::Ui, k: &str, doc: &Document, sel: Sel, new_sel: &mut Option<Sel>, actions: &mut Vec<TreeAction>) {
        match k {
            "externas" => self.secao_externas(ui, doc, new_sel, actions),
            "publicacoes" => self.secao_publicacoes(ui, doc, new_sel, actions),
            "pmi" => crate::pmi_ui::tree_section(self, ui, true, false),
            "capturas" => crate::pmi_ui::tree_section(self, ui, false, true),
            _ => self.secao_parametros(ui, doc, sel, new_sel, actions),
        }
    }

    /// Referências externas: sempre separadas da geometria própria.
    fn secao_externas(&self, ui: &mut egui::Ui, doc: &Document, new_sel: &mut Option<Sel>, actions: &mut Vec<TreeAction>) {
        // ---------- referências externas (sempre separadas)
        let h = crate::tree_ui::grupo(ui, "arvore_externas", Some("asm_link"), format!("{} ({})", tr("Referências externas"), doc.external.len()), false).corpo(ui, |ui| {
            // filtro (texto e só os quebrados)
            let fkey = egui::Id::unique("filtro_externas");
            let mut filt: (String, bool) = ui.ctx().data(|m| m.get_temp(fkey)).unwrap_or_default();
            if doc.external.len() > 2 {
                ui.horizontal(|ui| {
                    ui.label("🔎");
                    ui.add(egui::TextEdit::singleline(&mut filt.0).desired_width(110.).hint_text(tr("filtrar")));
                    ui.checkbox(&mut filt.1, tr("só quebrados"));
                });
                ui.ctx().data_mut(|m| m.insert_temp(fkey, filt.clone()));
            }
            let needle = filt.0.to_lowercase();
            for e in &doc.external {
                if !needle.is_empty() && !format!("{} {} {}", e.name, e.source, e.publication).to_lowercase().contains(&needle) {
                    continue;
                }
                if filt.1 && e.state != LinkState::Quebrado {
                    continue;
                }
                let st = match e.state {
                    LinkState::Ativo => "●",
                    LinkState::Congelado => "❄",
                    LinkState::Quebrado => "⚠",
                    LinkState::Desativado => "⏸",
                };
                let ctx = if e.xform.is_some() { " ⚙" } else { "" };
                let txt = format!("🔗 {st} {} ← {}.{}{ctx}", e.target.map(|t| doc.name_of(t)).unwrap_or_default(), e.source, tr(fenkra_montagem::links::rotulo_publicacao(&e.publication)));
                crate::tree_ui::marca(ui);
                let r = self.row_label(ui, e.id, &e.name, e.target.is_some_and(|t| self.sel == Sel::Ref(t)), RichText::new(txt), actions);
                let r = drag_item(ui, r, e.id, self.renaming != Some(e.id)).on_hover_text(format!("caminho: {}", e.path));
                if r.clicked() {
                    if let Some(t) = e.target {
                        *new_sel = Some(if doc.reference(t).is_some() { Sel::Ref(t) } else { Sel::Params });
                    }
                }
                let (ext, state, path) = (e.id, e.state, e.path.clone());
                let alvo = e.target.and_then(|t| doc.reference(t));
                r.context_menu(|ui| {
                    crate::acabamento_ui::menu(ui);
                    if ui.button(tr("✎ Renomear   F2")).clicked() {
                        actions.push(TreeAction::StartRename(ext));
                        ui.close();
                    }
                    if let Some(rf) = alvo {
                        if ui.button(if rf.visible { tr("Ocultar   H") } else { tr("Mostrar   H") }).clicked() {
                            actions.push(TreeAction::RefVisible(rf.id, !rf.visible));
                            ui.close();
                        }
                    }
                    ui.label(RichText::new(crate::geo_ui::link_state_label(state).0).weak());
                    ui.label(RichText::new(format!("📂 {path}")).weak().small());
                    ui.separator();
                    crate::geo_ui::link_actions(ui, ext, state);
                });
            }
            crate::tree_ui::marca(ui);
            ui.horizontal(|ui| {
                if ui.small_button(tr("➕ Importar publicação…")).clicked() {
                    actions.push(TreeAction::ImportLink);
                }
                if !doc.external.is_empty() && ui.small_button(tr("⟳ Atualizar")).clicked() {
                    actions.push(TreeAction::RefreshLinks);
                }
            });
        });
        let h = h.on_hover_text(tr("Geometria importada de outras peças por link (planos, curvas, pontos e parâmetros publicados). Fica sempre separada da geometria própria."));
        h.context_menu(|ui| {
            crate::acabamento_ui::menu(ui);
            if ui.button(tr("➕ Importar publicação de outra peça…")).clicked() {
                actions.push(TreeAction::ImportLink);
                ui.close();
            }
            if ui.add_enabled(!doc.external.is_empty(), egui::Button::new(tr("⟳ Atualizar todos os links"))).clicked() {
                actions.push(TreeAction::RefreshLinks);
                ui.close();
            }
            ui.separator();
            if ui.button(tr("📤 Publicações desta peça…")).clicked() {
                actions.push(TreeAction::OpenPublications);
                ui.close();
            }
        });
    }

    /// Publicações desta peça: o que outras peças podem importar.
    fn secao_publicacoes(&self, ui: &mut egui::Ui, doc: &Document, new_sel: &mut Option<Sel>, actions: &mut Vec<TreeAction>) {
        // ---------- publicações desta peça (o que outras peças podem importar)
        let n_pub = Self::publicados(doc);
        let h = crate::tree_ui::grupo(ui, "arvore_pub", Some("asm_link"), format!("{} ({n_pub})", tr("Publicações")), false).corpo(ui, |ui| {
            let publicadas: Vec<&RefElement> = doc.references.iter().filter(|r| r.published).collect();
            // a lista longa se divide por classe (planos, pontos, curvas, superfícies)
            crate::arvore_grupos::por_classe(ui, ("pub_cls", 0), &publicadas, |ui, r| {
                crate::tree_ui::marca(ui);
                let resp = self.row_label(ui, r.id, &r.name, self.sel == Sel::Ref(r.id), RichText::new(format!("📤 {}", r.name)), actions);
                let resp = drag_item(ui, resp, r.id, self.renaming != Some(r.id));
                if resp.clicked() {
                    *new_sel = Some(Sel::Ref(r.id));
                }
                resp.context_menu(|ui| {
                    crate::acabamento_ui::menu(ui);
                    if ui.button(tr("✎ Renomear (o nome é a publicação)")).clicked() {
                        actions.push(TreeAction::StartRename(r.id));
                        ui.close();
                    }
                    if ui.button(tr("Despublicar")).clicked() {
                        actions.push(TreeAction::Publish(r.id, false));
                        ui.close();
                    }
                });
            });
            for c in doc.collectors.iter().filter(|c| c.published) {
                crate::tree_ui::marca(ui);
                let resp = self.row_label(ui, c.id, &c.name, self.sel == Sel::Collector(c.id), RichText::new(format!("📤 ▣ {}", c.name)), actions);
                let resp = drag_item(ui, resp, c.id, self.renaming != Some(c.id));
                if resp.clicked() {
                    *new_sel = Some(Sel::Collector(c.id));
                }
                resp.context_menu(|ui| {
                    crate::acabamento_ui::menu(ui);
                    if ui.button(tr("✎ Renomear   F2")).clicked() {
                        actions.push(TreeAction::StartRename(c.id));
                        ui.close();
                    }
                    if ui.button(tr("Despublicar")).clicked() {
                        actions.push(TreeAction::CollectorPublish(c.id, false));
                        ui.close();
                    }
                });
            }
            for p in doc.params.iter().filter(|p| p.published) {
                crate::tree_ui::marca(ui);
                let resp = self.row_label(ui, p.id, &p.name, self.multi.borrow().contains(&p.id), RichText::new(format!("📤 ƒ {}", p.name)), actions);
                let resp = drag_item(ui, resp, p.id, self.renaming != Some(p.id));
                if resp.clicked() {
                    *new_sel = Some(Sel::Params);
                }
                resp.context_menu(|ui| {
                    crate::acabamento_ui::menu(ui);
                    if ui.button(tr("✎ Renomear   F2")).clicked() {
                        actions.push(TreeAction::StartRename(p.id));
                        ui.close();
                    }
                    if ui.button(tr("Despublicar")).clicked() {
                        actions.push(TreeAction::ParamPublish(p.id, false));
                        ui.close();
                    }
                });
            }
        });
        let h = h.on_hover_text(tr("Nada publicado. Clique direito → Nova publicação para escolher planos, pontos, curvas, superfícies, corpos e parâmetros que outras peças podem usar por link."));
        h.context_menu(|ui| {
            crate::acabamento_ui::menu(ui);
            if ui.button(tr("➕ Nova publicação…")).clicked() {
                actions.push(TreeAction::OpenPublications);
                ui.close();
            }
        });
    }

    fn secao_parametros(&self, ui: &mut egui::Ui, doc: &Document, sel: Sel, new_sel: &mut Option<Sel>, actions: &mut Vec<TreeAction>) {
        let pick = |ui: &mut egui::Ui, s: Sel, text: RichText| -> egui::Response { ui.selectable_label(sel == s, text) };
        // ---------- parâmetros
        let h = crate::tree_ui::grupo(ui, "arvore_parametros", Some("parametro"), format!("{} ({})", tr("Parâmetros"), doc.params.len()), false).corpo(ui, |ui| {
            let vars = self.vars();
            let avisos = doc.avisos_param();
            for p in &doc.params {
                let v = crate::param_ui::valor_texto(p, &vars).unwrap_or("⚠".into());
                let aviso = crate::param_ui::avisos_do_param_texto(&avisos, p.id);
                crate::tree_ui::marca(ui);
                let mut r = self.row_label(ui, p.id, &p.name, sel == Sel::Params && self.multi.borrow().contains(&p.id), RichText::new(format!("{}{} = {v}{}", if p.published { "📤 " } else { "" }, p.name, if aviso.is_some() { " ⚠" } else { "" })), actions);
                r = drag_item(ui, r, p.id, self.renaming != Some(p.id));
                // B446: parâmetro solto sobre outro vai para o lugar dele
                crate::arvore_soltura_ui::ligar(ui, &r, doc, crate::arvore_soltura_ui::Alvo::Parametro(p.id), actions);
                if let Some(m) = aviso {
                    r = r.on_hover_text(m);
                }
                if r.clicked() {
                    *new_sel = Some(Sel::Params);
                }
                r.context_menu(|ui| {
                    crate::acabamento_ui::menu(ui);
                    ui.label(RichText::new(&p.name).strong());
                    if ui.button(tr("✎ Renomear   F2")).clicked() {
                        actions.push(TreeAction::StartRename(p.id));
                        ui.close();
                    }
                    if ui.button(tr("✏ Editar na tabela")).clicked() {
                        *new_sel = Some(Sel::Params);
                        ui.close();
                    }
                    let lbl = if p.published { tr("Despublicar") } else { tr("📤 Publicar para outras peças") };
                    if ui.button(lbl).clicked() {
                        actions.push(TreeAction::ParamPublish(p.id, !p.published));
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(tr("🗑 Apagar parâmetro")).clicked() {
                        actions.push(TreeAction::ParamDelete(p.id));
                        ui.close();
                    }
                });
            }
            crate::tree_ui::marca(ui);
            if doc.params.is_empty() && pick(ui, Sel::Params, RichText::new(tr("vazio — clique para editar")).weak().italics()).clicked() {
                *new_sel = Some(Sel::Params);
            }
            // B102: a tabela de projeto é um objeto da árvore, com a configuração ativa à vista
            if !doc.tabela.vazia() {
                crate::tree_ui::marca(ui);
                let ativa = if doc.tabela.ativa.is_empty() { tr("valores base").to_string() } else { doc.tabela.ativa.clone() };
                let erro = !doc.tabela.ativa.is_empty() && doc.tabela.linha(&doc.tabela.ativa).is_none();
                let txt = format!("▦ {} — {}: {ativa}{}", tr("Tabela de projeto"), tr("ativa"), if erro { " ⚠" } else { "" });
                let mut r = pick(ui, Sel::Params, RichText::new(txt));
                if erro {
                    r = r.on_hover_text(doc.com_configuracao(&doc.tabela.ativa).err().map(|e| e.to_string()).unwrap_or_default());
                }
                if r.clicked() {
                    *new_sel = Some(Sel::Params);
                }
            }
        });
        h.context_menu(|ui| {
            crate::acabamento_ui::menu(ui);
            if ui.button(tr("➕ Novo parâmetro")).clicked() {
                actions.push(TreeAction::Run(Cmd::Param));
                ui.close();
            }
            if ui.button(tr("✏ Editar tabela de parâmetros")).clicked() {
                *new_sel = Some(Sel::Params);
                ui.close();
            }
        });
    }

    /// Pasta de geometria (recursiva): subpastas, elementos de referência e sketches livres.
    /// Itens podem ser arrastados para outra pasta; o menu do botão direito copia, recorta, cola e cria.
    fn geo_folder(&self, ui: &mut egui::Ui, doc: &Document, fo: &Folder, first_geo: Option<Id>, new_sel: &mut Option<Sel>, actions: &mut Vec<TreeAction>) {
        let refs: Vec<&RefElement> = doc
            .references
            .iter()
            .filter(|r| !matches!(r.kind, RefKind::Linked { .. }) && (r.folder == Some(fo.id) || (r.folder.is_none() && Some(fo.id) == first_geo)))
            .collect();
        let sketches: Vec<(usize, &Feature)> = doc.features.iter().enumerate().filter(|(_, f)| f.folder == Some(fo.id) && doc.is_free(f)).collect();
        let subs: Vec<&Folder> = doc.folders.iter().filter(|f| f.parent == Some(fo.id) && f.kind == FolderKind::Geometria).collect();
        let has_clip = self.clip.is_some();
        let n = refs.len() + sketches.len() + subs.len();
        crate::tree_ui::no(ui, ("geo", fo.id.0), n > 0, |ui| {
                let all_hidden = fo.hidden;
                if eye(ui, all_hidden) {
                    actions.push(TreeAction::FolderShown(fo.id, all_hidden));
                }
                crate::tree_ui::icone(ui, "pasta");
                let r = self.row_label(ui, fo.id, &fo.name, self.sel == Sel::Folder(fo.id), {
                    // B16: pasta oculta, ou dentro de uma oculta, fica esmaecida (o estado de cada item é dele)
                    let t = RichText::new(format!("{}  ({n})", fo.name)).strong();
                    if doc.folder_hidden(Some(fo.id)) { t.weak() } else { t }
                }, actions);
                let r = if n == 0 { r.on_hover_text(tr("vazia — clique direito para criar, ou arraste itens para cá")) } else { r };
                let r = drag_item(ui, r, fo.id, self.renaming != Some(fo.id));
                if r.double_clicked() {
                    actions.push(TreeAction::StartRename(fo.id));
                }
                // soltar um item arrastado aqui move para esta pasta (B446: ou diz por que não)
                crate::arvore_soltura_ui::ligar(ui, &r, doc, crate::arvore_soltura_ui::Alvo::Pasta(fo.id), actions);
                if r.clicked() {
                    *new_sel = Some(Sel::Folder(fo.id));
                }
                r.context_menu(|ui| {
                    crate::acabamento_ui::menu(ui);
                    ui.label(RichText::new(&fo.name).strong());
                    if ui.button(tr("✎ Renomear   F2")).clicked() {
                        actions.push(TreeAction::StartRename(fo.id));
                        ui.close();
                    }
                    if ui.button(if all_hidden { tr("👁 Mostrar o conteúdo") } else { tr("👁 Ocultar o conteúdo") }).clicked() {
                        actions.push(TreeAction::FolderShown(fo.id, all_hidden));
                        ui.close();
                    }
                    ui.menu_button(tr("➕ Criar aqui"), |ui| {
                        crate::acabamento_ui::menu(ui);
                        if ui.button(tr("✏ Sketch")).clicked() {
                            actions.push(TreeAction::NewSketchIn(fo.id));
                            ui.close();
                        }
                        for (lbl, k) in [
                            ("▱ Plano", crate::geo_ui::GeoKind::PlaneOffset),
                            ("• Ponto", crate::geo_ui::GeoKind::PtCoords),
                            ("╱ Linha", crate::geo_ui::GeoKind::LinePts),
                            ("◯ Círculo", crate::geo_ui::GeoKind::Circle),
                            ("∿ Spline", crate::geo_ui::GeoKind::Spline),
                            ("⌇ Hélice", crate::geo_ui::GeoKind::Helix),
                        ] {
                            if ui.button(lbl).clicked() {
                                actions.push(TreeAction::NewGeoIn(fo.id, k));
                                ui.close();
                            }
                        }
                    });
                    if ui.button(tr("📁 Nova subpasta")).clicked() {
                        actions.push(TreeAction::NewSubfolder(fo.id));
                        ui.close();
                    }
                    ui.separator();
                    if ui.add_enabled(has_clip, egui::Button::new(tr("📋 Colar aqui  (Ctrl+V)"))).clicked() {
                        actions.push(TreeAction::Paste(fo.id));
                        ui.close();
                    }
                    if ui.button(tr("Copiar pasta")).clicked() {
                        actions.push(TreeAction::Copy(fo.id));
                        ui.close();
                    }
                    if ui.button(tr("Recortar pasta")).clicked() {
                        actions.push(TreeAction::Cut(fo.id));
                        ui.close();
                    }
                    if ui.button(tr("Duplicar pasta")).clicked() {
                        actions.push(TreeAction::Duplicate(fo.id));
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(tr("Remover pasta (o conteúdo sobe um nível)")).clicked() {
                        actions.push(TreeAction::RemoveFolder(fo.id));
                        ui.close();
                    }
                    if ui.button(tr("🗑 Apagar pasta e todo o conteúdo")).clicked() {
                        actions.push(TreeAction::DeleteFolderAll(fo.id));
                        ui.close();
                    }
                });
            })
            .corpo(ui, |ui| {
                for s in &subs {
                    self.geo_folder(ui, doc, s, first_geo, new_sel, actions);
                }
                crate::arvore_grupos::por_classe(ui, ("geo_cls", fo.id.0 as u64), &refs, |ui, r| self.ref_row(ui, doc, r, new_sel, actions));
                for (i, f) in &sketches {
                    self.feature_row(ui, doc, *i, f, new_sel, actions);
                }
            });
    }

    /// Rótulo da linha da árvore, ou o campo de renomear (F2) quando este item está sendo renomeado.
    pub(crate) fn row_label(&self, ui: &mut egui::Ui, id: Id, name: &str, selected: bool, text: RichText, actions: &mut Vec<TreeAction>) -> egui::Response {
        if self.renaming == Some(id) {
            let key = egui::Id::unique(("renomear", id.0));
            let mut buf: String = ui.ctx().data(|m| m.get_temp(key)).unwrap_or_else(|| name.to_string());
            let r = ui.add(egui::TextEdit::singleline(&mut buf).desired_width(150.));
            if !r.has_focus() && !r.lost_focus() {
                r.request_focus();
            }
            let (enter, esc) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
            if enter || (r.lost_focus() && !esc) {
                actions.push(TreeAction::Rename(id, buf.clone()));
                ui.ctx().data_mut(|m| m.remove::<String>(key));
            } else if esc {
                actions.push(TreeAction::RenameCancel);
                ui.ctx().data_mut(|m| m.remove::<String>(key));
            } else {
                ui.ctx().data_mut(|m| m.insert_temp(key, buf));
            }
            return r;
        }
        self.tree_order.borrow_mut().push(id);
        let in_multi = self.multi.borrow().contains(&id) && self.multi.borrow().len() > 1;
        let r = ui.selectable_label(selected || in_multi || self.selecao_extra.visto.contains(&id) || (self.recem == Some(id) && self.sel == Sel::None), text);
        crate::teclado::anotar_linha_da_arvore(ui.ctx(), id, r.id);
        if selected {
            crate::tree_ui::achar(r.rect);
        }
        if r.hovered() {
            self.hover_now.set(Some(id));
        }
        if r.clicked() && !crate::arvore_soltura_ui::soltando(ui.ctx()) {
            // B449: um foco de teclado que ficou em outro widget (não texto) prenderia as setas e os
            // atalhos; o clique na linha o solta e as setas passam para a árvore
            crate::teclado::soltar_foco_escondido(ui.ctx());
            // Ctrl soma/tira, Shift seleciona a faixa desde o último clicado, sem tecla = só este
            let (ctrl, shift) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
            let mut m = self.multi.borrow_mut();
            if ctrl {
                crate::selecao::aplicar(&mut m, Some(id), crate::selecao::Modo::Alternar);
                self.multi_anchor.set(Some(id));
            } else if shift {
                let order = self.tree_order.borrow();
                // a ordem desta passada ainda está sendo montada: usa a do quadro anterior junto
                let last = self.last_order.borrow();
                let all: Vec<Id> = if last.contains(&id) { last.clone() } else { order.clone() };
                let a = self.multi_anchor.get().and_then(|x| all.iter().position(|y| *y == x));
                let b = all.iter().position(|y| *y == id);
                if let (Some(a), Some(b)) = (a, b) {
                    let (lo, hi) = (a.min(b), a.max(b));
                    *m = all[lo..=hi].to_vec();
                } else {
                    *m = vec![id];
                }
            } else {
                crate::selecao::aplicar(&mut m, Some(id), crate::selecao::Modo::Trocar);
                self.multi_anchor.set(Some(id));
            }
        }
        r
    }

    fn ref_row(&self, ui: &mut egui::Ui, doc: &Document, r: &RefElement, new_sel: &mut Option<Sel>, actions: &mut Vec<TreeAction>) {
        let users = doc.dependents(r.id).len();
        let class = r.kind.class();
        let icon = match (&r.kind, class) {
            (RefKind::AnglePlane { .. }, _) => "plano_angulo",
            (RefKind::FacePlane { .. }, _) => "plano_tangente",
            (_, RefClass::Point) => "ponto_coord",
            (_, RefClass::Surface) => "sup_extraida",
            (RefKind::LinePoints { .. } | RefKind::LineDir { .. } | RefKind::LineAngle { .. } | RefKind::LineNormalSurface { .. }, _) => "linha_pontos",
            (_, RefClass::Curve) => "spline",
            _ => "plano",
        };
        let err = matches!(self.status_of(r.id), Some(Status::Error(_)));
        let stale = {
            let (all, set) = &*self.stale_set.borrow();
            *all || set.contains(&r.id)
        };
        let txt = format!(
            "{}{}{}{}",
            r.name,
            if r.published { " 📤" } else { "" },
            if users > 0 { format!("  ·{users}") } else { String::new() },
            if err { " ✖" } else if stale { " ⟳" } else { "" }
        );
        crate::tree_ui::marca(ui);
        let resp = ui
            .horizontal(|ui| {
                if eye(ui, !r.visible) {
                    actions.push(TreeAction::RefVisible(r.id, !r.visible));
                }
                crate::tree_ui::icone(ui, icon);
                if let Some(a) = r.appearance {
                    let (rr, _) = ui.allocate_exact_size(egui::vec2(8., 8.), egui::Sense::hover());
                    ui.painter().circle_filled(rr.center(), 4., Color32::from_rgb(a.color[0], a.color[1], a.color[2]));
                }
                let t = if err || stale {
                    RichText::new(txt).color(crate::theme::st_err())
                } else if doc.ref_shown(r) {
                    RichText::new(txt)
                } else {
                    RichText::new(txt).weak()
                };
                self.row_label(ui, r.id, &r.name, self.sel == Sel::Ref(r.id), t, actions)
            })
            .inner;
        let resp = drag_item(ui, resp, r.id, self.renaming != Some(r.id));
        // B504: soltar sobre um elemento põe o arrastado logo depois dele, na mesma pasta
        crate::arvore_soltura_ui::ligar(ui, &resp, doc, crate::arvore_soltura_ui::Alvo::Depois(r.id), actions);
        if resp.clicked() {
            *new_sel = Some(Sel::Ref(r.id));
        }
        if resp.double_clicked() {
            actions.push(TreeAction::EditSketch(r.id));
        }
        // B407: o `·N` e a origem do link ganham explicação; a mensagem de erro vem antes
        let dica = [self.status_of(r.id).and_then(|s| s.message()).map(str::to_string), crate::rotulo_ligado::dica_da_linha(doc, r, users)].into_iter().flatten().collect::<Vec<_>>().join("
");
        let resp = if dica.is_empty() { resp } else { resp.on_hover_text(dica) };
        resp.context_menu(|ui| {
            crate::acabamento_ui::menu(ui);
            ui.label(RichText::new(&r.name).strong());
            if ui.button(tr("✏ Editar   (duplo clique)")).clicked() {
                actions.push(TreeAction::EditSketch(r.id));
                ui.close();
            }
            if ui.button(tr("✎ Renomear   F2")).clicked() {
                actions.push(TreeAction::StartRename(r.id));
                ui.close();
            }
            ui.menu_button(tr("👁 Exibição"), |ui| {
                crate::acabamento_ui::menu(ui);
                if ui.button(if r.visible { tr("Ocultar   H") } else { tr("Mostrar   H") }).clicked() {
                    actions.push(TreeAction::RefVisible(r.id, !r.visible));
                    ui.close();
                }
                appearance_menu(ui, r.appearance, AppTarget::Ref(r.id), actions);
                if ui.button(tr("🎨 Propriedades gráficas…")).clicked() {
                    actions.push(TreeAction::Props(AppTarget::Ref(r.id)));
                    ui.close();
                }
            });
            ui.menu_button(tr("🔗 Publicação"), |ui| {
                crate::acabamento_ui::menu(ui);
                let lbl = if r.published { tr("Despublicar") } else { tr("📤 Publicar para outras peças") };
                if ui.button(lbl).clicked() {
                    actions.push(TreeAction::Publish(r.id, !r.published));
                    ui.close();
                }
                ui.label(RichText::new(tr("Publicado: outras peças importam este elemento por link (Referências externas).")).weak().small());
            });
            if class == RefClass::Plane && ui.button(tr("✏ Novo sketch neste plano")).clicked() {
                actions.push(TreeAction::SketchOn(PlaneRef::Datum(r.id)));
                ui.close();
            }
            ui.menu_button(tr("📁 Organizar"), |ui| {
                crate::acabamento_ui::menu(ui);
                clip_menu(ui, r.id, doc, &self.multi.borrow(), actions)
            });
            ui.separator();
            if ui.button(tr("🗑 Apagar   Del")).clicked() {
                actions.push(TreeAction::Delete(r.id));
                ui.close();
            }
        });
    }

    fn feature_row(&self, ui: &mut egui::Ui, doc: &Document, i: usize, f: &Feature, new_sel: &mut Option<Sel>, actions: &mut Vec<TreeAction>) {
        let st = self.status_of(f.id);
        let filtro = diag::filtro_atual(ui.ctx());
        if !filtro.vazio() && !filtro.passa(f, st) {
            // B557: o filtro não esconde os filhos que passam por ele
            for c in doc.filhos_na_arvore(f.id) {
                if let Some(j) = doc.feature_index(c) {
                    self.feature_row(ui, doc, j, &doc.features[j], new_sel, actions);
                }
            }
            return;
        }
        let now = ui.input(|x| x.time);
        let (stale, sweeping) = self.row_pending(i, now);
        let (badge, color) = match st {
            _ if stale => (" ⟳", crate::theme::st_err()),
            Some(Status::Error(_)) => (" ✖", crate::theme::st_err()),
            _ if sweeping => (" …", Color32::from_rgb(255, 150, 120)),
            Some(Status::Warning(_)) => (" ⚠", crate::theme::st_warn()),
            Some(Status::Inactive) => ("", Color32::GRAY),
            _ => ("", ui.visuals().text_color()),
        };
        let is_sketch = matches!(f.kind, FeatureKind::Sketch(_));
        let mut text = RichText::new(format!("{}{badge}", f.name)).color(color);
        if f.suppressed || doc.suprimido_por_expressao(f) {
            text = text.strikethrough();
        }
        if is_sketch && doc.sketch_hidden(f) {
            text = text.italics().weak();
        }
        // entradas do comando (sketch, pontos, curvas, superfícies) como subitens
        // B557: o gerador, quando o recurso está dentro dele, já é o pai na árvore: não repete aqui
        let pai = doc.pai_na_arvore(f.id);
        let inputs: Vec<Id> = if is_sketch { vec![] } else { doc.refs_com_donos(&f.kind).into_iter().filter(|x| Some(*x) != pai && (doc.reference(*x).is_some() || doc.feature(*x).is_some_and(|g| matches!(g.kind, FeatureKind::Sketch(_))))).collect() };
        let filhos = doc.filhos_na_arvore(f.id);
        let coletor = crate::st_coletor_ui::coletor(doc, f.id);
        let open_key = ui.make_persistent_id(("entradas", f.id.0));
        let mut open: bool = ui.ctx().data(|m| m.get_temp(open_key)).unwrap_or(coletor || !filhos.is_empty() || (is_sketch && crate::sketch_demo::sketch_fechado(doc)));
        crate::tree_ui::marca(ui);
        let mut tronco = 0.;
        let resp = ui
            .horizontal(|ui| {
                if coletor || !inputs.is_empty() || !filhos.is_empty() || crate::sketch_arvore::tem(f) {
                    let dica = if is_sketch && filhos.is_empty() { tr("geometrias, restrições e domínios do sketch") } else if filhos.is_empty() { tr("entradas do comando") } else { tr("recursos gerados e entradas (arraste um recurso para o nó do corpo para tirá-lo daqui, ou para esta linha para pô-lo de volta)") };
                    let c = crate::tree_ui::caixa(ui, open).on_hover_text(dica);
                    tronco = c.rect.center().x;
                    if c.clicked() {
                        open = !open;
                        ui.ctx().data_mut(|m| m.insert_temp(open_key, open));
                    }
                }
                // só sketches têm olho: os sólidos aparecem pelo corpo (a última feature junta tudo)
                if is_sketch && eye(ui, f.hidden) {
                    actions.push(TreeAction::Hide(f.id, !f.hidden));
                }
                if let Some(a) = f.appearance {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(8., 8.), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 4., Color32::from_rgb(a.color[0], a.color[1], a.color[2]));
                }
                crate::tree_ui::icone(ui, crate::tree_ui::icone_comando(&f.kind));
                // o objeto em trabalho vem sublinhado: é depois dele que o próximo comando entra
                let text = if doc.objeto_em_trabalho() == Some(f.id) { text.underline() } else { text };
                self.row_label(ui, f.id, &f.name, self.sel == Sel::Feature(f.id), text, actions)
            })
            .inner;
        if resp.double_clicked() {
            actions.push(TreeAction::EditSketch(f.id));
        }
        let free = doc.is_free(f);
        let resp = drag_item(ui, resp, f.id, self.renaming != Some(f.id));
        // B504: soltar sobre um comando põe o arrastado logo depois dele (no corpo e na pasta dele), com
        // a linha de inserção como prévia; o que a dependência proíbe é recusado com o motivo
        crate::arvore_soltura_ui::ligar(ui, &resp, doc, crate::arvore_soltura_ui::Alvo::Depois(f.id), actions);
        crate::st_coletor_ui::alvo(ui, &resp, doc, Some(f.id), actions);
        let resp = match st.and_then(|s| s.message()) {
            Some(m) => resp.on_hover_text(m),
            None => resp,
        };
        if resp.clicked() {
            *new_sel = Some(Sel::Feature(f.id));
        }
        resp.context_menu(|ui| {
            crate::acabamento_ui::menu(ui);
            ui.label(RichText::new(&f.name).strong());
            crate::st_coletor_ui::menu(ui, doc, f.id, &self.multi.borrow(), actions);
            if !free && ui.button(tr("Definir como objeto em trabalho")).clicked() {
                actions.push(TreeAction::ObjetoTrabalho(f.id));
                ui.close();
            }
            if !free && ui.button(tr("Atualizar esta feature")).clicked() {
                actions.push(TreeAction::AtualizarAte(f.id));
                ui.close();
            }
            if ui.button(tr("✏ Editar   (duplo clique)")).clicked() {
                actions.push(TreeAction::EditSketch(f.id));
                ui.close();
            }
            if ui.button(tr("✎ Renomear   F2")).clicked() {
                actions.push(TreeAction::StartRename(f.id));
                ui.close();
            }
            if ui.button(tr("Pais e filhos…")).clicked() {
                actions.push(TreeAction::ParentsChildren(f.id));
                ui.close();
            }
            // o sketch é fonte de geometria: publicar e extrair ficam à vista, não dentro de Exibição
            if is_sketch {
                if ui.button(tr("📤 Publicar sketch para outras peças")).on_hover_text(tr("Cada perfil (curvas ligadas pelas pontas) e cada ponto solto vira uma publicação associativa: Sketch.1, Sketch.2, Sketch.p1…")).clicked() {
                    actions.push(TreeAction::SketchPublish(f.id));
                    ui.close();
                }
                if ui.button(tr("◫ Extrair perfis e pontos do sketch")).on_hover_text(tr("Cria na pasta de geometria um elemento associativo por perfil e por ponto solto, para usar em qualquer comando de curva ou ponto.")).clicked() {
                    actions.push(TreeAction::ExtrairSketch(f.id));
                    ui.close();
                }
            }
            ui.menu_button(tr("👁 Exibição"), |ui| {
                crate::acabamento_ui::menu(ui);
                if is_sketch {
                    if ui.button(if f.hidden { tr("Mostrar   H") } else { tr("Ocultar   H") }).clicked() {
                        actions.push(TreeAction::Hide(f.id, !f.hidden));
                        ui.close();
                    }
                    if ui.button(tr("Alinhar vista ao sketch   N")).clicked() {
                        actions.push(TreeAction::Align(f.id));
                        ui.close();
                    }
                } else {
                    let vis = doc.collectors.iter().find(|c| c.id == f.target).is_some_and(|c| c.visible);
                    if ui.button(if vis { tr("Ocultar o corpo   H") } else { tr("Mostrar o corpo   H") }).clicked() {
                        actions.push(TreeAction::CollectorVisible(f.target, !vis));
                        ui.close();
                    }
                    if ui.button(tr("🎨 Propriedades gráficas…")).clicked() {
                        actions.push(TreeAction::Props(AppTarget::Feature(f.id)));
                        ui.close();
                    }
                    appearance_menu(ui, f.appearance, AppTarget::Feature(f.id), actions);
                }
            });
            ui.menu_button(tr("⚙ Linha do tempo"), |ui| {
                crate::acabamento_ui::menu(ui);
                if ui.button(if f.suppressed { tr("Reativar") } else { tr("Suprimir") }).clicked() {
                    actions.push(TreeAction::Suppress(f.id));
                    ui.close();
                }
                if !free && ui.button(tr("Marcador até aqui")).clicked() {
                    let k = doc.features[..=i].iter().filter(|g| g.target == f.target && !doc.is_free(g)).count();
                    actions.push(TreeAction::CollectorMarker(f.target, Some(k)));
                    ui.close();
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("◀ antes")).clicked() && i > 0 {
                        actions.push(TreeAction::Move(f.id, i - 1));
                    }
                    if ui.button(tr("depois ▶")).clicked() {
                        actions.push(TreeAction::Move(f.id, i + 1));
                    }
                });
            });
            ui.menu_button(tr("📁 Organizar"), |ui| {
                crate::acabamento_ui::menu(ui);
                if free {
                    clip_menu(ui, f.id, doc, &self.multi.borrow(), actions);
                    ui.separator();
                }
                ui.label(RichText::new(tr("Coletor (linha do tempo)")).weak().small());
                for c in &doc.collectors {
                    if ui.button(format!("▣ {}", c.name)).clicked() {
                        actions.push(TreeAction::ToCollector(f.id, c.id));
                        ui.close();
                    }
                }
                ui.label(RichText::new(if is_sketch { tr("Pasta (geometria livre / comandos)") } else { tr("Pasta de comandos") }).weak().small());
                for fo in doc.folders.iter().filter(|fo| is_sketch || fo.kind == FolderKind::Comandos) {
                    let icon = if fo.kind == FolderKind::Geometria { "📁" } else { "🗀" };
                    if ui.button(format!("{icon} {}", fo.name)).clicked() {
                        actions.push(TreeAction::ToFolder(f.id, Some(fo.id)));
                        ui.close();
                    }
                }
            });
            if is_sketch && ui.button(tr("⬆ Extrudar este sketch")).clicked() {
                actions.push(TreeAction::Select(f.id, Cmd::Extrude));
                ui.close();
            }
            ui.separator();
            if ui.button(tr("🗑 Apagar   Del")).clicked() {
                actions.push(TreeAction::Delete(f.id));
                ui.close();
            }
        });
        if open {
            crate::tree_ui::sublista(ui, tronco, |ui| {
                crate::st_coletor_ui::nos(self, ui, doc, f.id, actions);
                crate::sketch_arvore::nos(self, ui, f, new_sel, actions);
                for x in &inputs {
                    let name = doc.name_of(*x);
                    crate::tree_ui::marca(ui);
                    let r = ui.selectable_label(false, RichText::new(name).small().weak());
                    if r.hovered() {
                        self.hover_now.set(Some(*x));
                    }
                    if r.clicked() {
                        *new_sel = Some(if doc.reference(*x).is_some() { Sel::Ref(*x) } else { Sel::Feature(*x) });
                    }
                    if r.double_clicked() {
                        actions.push(TreeAction::EditSketch(*x));
                    }
                }
                // B557: recursos gerados por este, um nível abaixo
                for c in &filhos {
                    if let Some(j) = doc.feature_index(*c) {
                        self.feature_row(ui, doc, j, &doc.features[j], new_sel, actions);
                    }
                }
            });
        }
    }

    fn tree_action(&mut self, a: TreeAction) {
        let d = &mut self.open.doc;
        match a {
            TreeAction::OriginVisible(v) => d.origin_visible = v,
            TreeAction::PlanoOrigem(o, m) => {
                let atual = if let Sel::Origin(a) = self.sel { Some(a) } else { None };
                let resto = crate::selecao::clique_plano_origem(atual, &mut self.picks, o, m);
                // sem comando nem sketch aberto, o plano único sai de `sel` e o conjunto mora nos picks
                if self.session.is_none() && self.sketch.is_none() {
                    self.sel = resto.map_or(Sel::None, Sel::Origin);
                }
                self.multi.borrow_mut().clear();
            }
            TreeAction::CollectorVisible(id, v) => {
                if let Some(c) = d.collectors.iter_mut().find(|c| c.id == id) {
                    c.visible = v
                }
            }
            TreeAction::Activate(id) => d.active_collector = id,
            TreeAction::Suppress(id) => {
                if let Some(f) = d.feature_mut(id) {
                    f.suppressed = !f.suppressed
                }
            }
            TreeAction::ToFolder(id, Some(fo)) => {
                // B446: as mesmas regras do arraste (corpo da pasta e ordem válida)
                if let Err(e) = d.soltar_em_pasta(id, fo) {
                    self.toast(crate::arvore_soltura_ui::motivo(&e), true);
                }
            }
            TreeAction::ToFolder(id, None) => {
                if let Some(f) = d.feature_mut(id) {
                    f.folder = None
                }
            }
            TreeAction::Soltar(item, alvo) => match crate::arvore_soltura_ui::aplicar(d, item, alvo) {
                Ok(()) => self.sel = self.sel_for(item),
                Err(e) => self.toast(crate::arvore_soltura_ui::motivo(&e), true),
            },
            TreeAction::SolturaRecusada(m) => self.toast(m, true),
            TreeAction::Coletor(a) => self.acao_coletor(a),
            TreeAction::NoSketch(a) => self.acao_no_sketch(a),
            TreeAction::Move(id, to) => {
                // contêiner ordenado continua em bloco (B59)
                if let Err(e) = d.reordenar_comando(id, to) {
                    self.toast(e.to_string(), true);
                }
            }
            TreeAction::Delete(id) => self.ask_delete(id),
            TreeAction::ParentsChildren(id) => self.abrir_pais_filhos(id),
            TreeAction::SketchOn(p) => {
                self.sel = match p {
                    PlaneRef::Datum(id) => Sel::Ref(id),
                    PlaneRef::Origin(o) => Sel::Origin(o),
                };
                self.command(Cmd::Sketch);
            }
            TreeAction::Select(id, c) => {
                self.sel = Sel::Feature(id);
                self.command(c);
            }
            TreeAction::Hide(id, h) => {
                if let Some(f) = d.feature_mut(id) {
                    f.hidden = h
                }
            }
            TreeAction::RefVisible(id, v) => {
                if let Some(r) = d.references.iter_mut().find(|r| r.id == id) {
                    r.visible = v
                }
            }
            TreeAction::SetAppearance(t, a) if {
                let id = match t {
                    AppTarget::Ref(x) | AppTarget::Feature(x) | AppTarget::Collector(x) => Some(x),
                    AppTarget::Part | AppTarget::Elem(_) => None,
                };
                let m = self.multi.borrow();
                m.len() > 1 && id.is_some_and(|x| m.contains(&x))
            } => {
                // vários selecionados na árvore: a mesma aparência em todos
                let many: Vec<Id> = self.multi.borrow().clone();
                for x in many {
                    if let Some(r) = d.references.iter_mut().find(|r| r.id == x) {
                        r.appearance = a;
                    } else if let (Some(c), Some(a)) = (d.collectors.iter_mut().find(|c| c.id == x), a) {
                        c.color = a.color;
                        c.finish = a.finish;
                    } else if let Some(f) = d.feature_mut(x) {
                        f.appearance = a;
                    }
                }
            }
            TreeAction::SetAppearance(t, a) => match t {
                AppTarget::Part => d.appearance = a,
                AppTarget::Elem(_) => {}
                AppTarget::Ref(id) => {
                    if let Some(r) = d.references.iter_mut().find(|r| r.id == id) {
                        r.appearance = a
                    }
                }
                AppTarget::Feature(id) => {
                    if let Some(f) = d.feature_mut(id) {
                        f.appearance = a
                    }
                }
                AppTarget::Collector(id) => {
                    if let (Some(c), Some(a)) = (d.collectors.iter_mut().find(|c| c.id == id), a) {
                        c.color = a.color;
                        c.finish = a.finish;
                    }
                }
            },
            TreeAction::Customize(t) => {
                self.sel = match t {
                    AppTarget::Part | AppTarget::Elem(_) => Sel::Part,
                    AppTarget::Feature(id) => Sel::Feature(id),
                    AppTarget::Collector(id) => Sel::Collector(id),
                    AppTarget::Ref(id) => Sel::Ref(id),
                };
                self.props_target = Some(t);
            }
            TreeAction::EditSketch(id) => self.start_session(id, false, None),
            TreeAction::ApplyView(i) => {
                if let Some(v) = d.views.get(i).cloned() {
                    self.apply_view(&v);
                }
            }
            TreeAction::NewGeometryFolder => {
                let n = format!("{} {}", tr("Geometria"), d.folders.iter().filter(|f| f.kind == FolderKind::Geometria).count() + 1);
                self.sel = Sel::Folder(d.add_geometry_folder(&n));
            }
            TreeAction::ObjetoTrabalho(id) => {
                if let Err(e) = d.definir_objeto_em_trabalho(id) {
                    self.toast(format!("{e:?}"), true);
                }
            }
            TreeAction::AtualizarAte(id) => self.atualizar_ate(id),
            TreeAction::NovoConteiner(ordem) => {
                let n = format!("{} {}", tr("Contêiner"), d.folders.len() + 1);
                match d.add_conteiner(&n, ordem, None) {
                    Ok(id) => self.sel = Sel::Folder(id),
                    Err(e) => self.toast(format!("{e:?}"), true),
                }
            }
            TreeAction::NewCommandFolder => {
                let n = format!("{} {}", tr("Pasta"), d.folders.len() + 1);
                self.sel = Sel::Folder(d.add_folder(&n));
            }
            TreeAction::NewCollector => {
                let n = format!("{} {}", tr("Corpo"), d.collectors.len() + 1);
                let id = d.add_collector(&n);
                d.active_collector = id;
                self.sel = Sel::Collector(id);
            }
            TreeAction::NewSketchIn(fo) => {
                let id = d.add_free_sketch(PlaneRef::Origin(OriginPlane::XY), fo);
                self.begin_sketch(id);
            }
            TreeAction::RemoveFolder(fo) => {
                d.remove_folder(fo);
                self.sel = Sel::None;
            }
            TreeAction::NewSubfolder(parent) => {
                let n = d.nome_padrao("Pasta");
                let id = d.add_subfolder(&n, parent);
                self.sel = Sel::Folder(id);
            }
            TreeAction::NewGeoIn(fo, k) => {
                let snapshot = d.clone();
                let id = d.add_geometry(k.make(&Default::default()));
                let _ = d.move_to_folder(id, fo);
                self.start_session(id, true, Some(snapshot));
            }
            TreeAction::MoveTo(item, fo) => {
                if d.move_to_folder(item, fo).is_err() {
                    self.toast("Não dá para mover para lá (pasta dentro dela mesma, ou item de linha do tempo)", true);
                }
            }
            TreeAction::GroupInNewFolder(itens, pai) => {
                let n = d.nome_padrao("Pasta");
                match d.agrupar_em_pasta(&itens, pai, &n) {
                    Ok(id) => self.sel = Sel::Folder(id),
                    Err(_) => self.toast("Nenhum dos selecionados pode ir para uma pasta de geometria", true),
                }
            }
            TreeAction::ImportLink => self.link_open = true,
            TreeAction::RefreshLinks => self.refresh_links(),
            TreeAction::Copy(id) => self.clip = Some((id, false)),
            TreeAction::Cut(id) => self.clip = Some((id, true)),
            TreeAction::Paste(fo) => self.paste_into(fo),
            TreeAction::Duplicate(id) => {
                let to = self.folder_of(id);
                if let Some(to) = to {
                    if let Some(n) = self.open.doc.duplicate_into(id, to) {
                        self.sel = self.sel_for(n);
                    }
                }
            }
            TreeAction::ToCollector(f, c) => {
                if let Some(x) = d.feature_mut(f) {
                    x.target = c;
                    // sai de uma pasta de geometria ao entrar na linha do tempo
                    if x.folder.and_then(|fo| d.folder(fo)).is_some_and(|fo| fo.kind == FolderKind::Geometria) {
                        if let Some(x) = d.feature_mut(f) {
                            x.folder = None;
                        }
                    }
                }
            }
            // B59: o marcador da linha do tempo é o objeto em trabalho, não uma posição à parte
            TreeAction::CollectorMarker(c, m) => d.definir_marcador_do_coletor(c, m),
            TreeAction::Align(id) => {
                self.sel = Sel::Feature(id);
                self.align_to_selection();
            }
            TreeAction::StartRename(id) => self.renaming = Some(id),
            TreeAction::RenameCancel => self.renaming = None,
            TreeAction::Rename(id, n) => {
                self.renaming = None;
                // parâmetros trocam o nome também nas expressões; links externos só o rótulo
                let res = if d.params.iter().any(|p| p.id == id) {
                    d.rename_param(id, n.trim())
                } else if let Some(e) = d.external.iter_mut().find(|e| e.id == id) {
                    if !n.trim().is_empty() {
                        e.name = n.trim().to_string();
                    }
                    Ok(())
                } else {
                    d.rename_item(id, &n)
                };
                if let Err(e) = res {
                    self.toast(e.to_string(), true);
                }
            }
            TreeAction::Props(t) => self.props_target = Some(t),
            TreeAction::Publish(id, on) => {
                if let Some(r) = d.references.iter_mut().find(|r| r.id == id) {
                    r.published = on;
                }
            }
            TreeAction::DeleteFolderAll(fo) => {
                let inside: Vec<Id> = d.folders.iter().filter(|f| f.id == fo || d.folder_within(f.id, fo)).map(|f| f.id).collect();
                let items: Vec<Id> = d
                    .references
                    .iter()
                    .filter(|r| r.folder.is_some_and(|x| inside.contains(&x)))
                    .map(|r| r.id)
                    .chain(d.features.iter().filter(|f| f.folder.is_some_and(|x| inside.contains(&x)) && d.is_free(f)).map(|f| f.id))
                    .collect();
                for id in items.into_iter().rev() {
                    d.delete(id, false);
                }
                for f in inside.into_iter().rev() {
                    d.remove_folder(f);
                }
                self.sel = Sel::None;
            }
            TreeAction::Run(c) => self.command(c),
            TreeAction::ParamDelete(id) => {
                let n = d.params.iter().find(|p| p.id == id).map(|p| p.name.clone()).unwrap_or_default();
                let in_feats = serde_json::to_string(&d.features).unwrap_or_default();
                let used = d.params.iter().any(|p| p.id != id && p.expr.contains(&n)) || in_feats.contains(&n);
                if used {
                    self.toast(format!("'{n}' é usado em outras expressões — troque-as antes de apagar"), true);
                } else {
                    d.params.retain(|p| p.id != id);
                }
            }
            TreeAction::ParamPublish(id, on) => {
                if let Some(p) = d.params.iter_mut().find(|p| p.id == id) {
                    p.published = on;
                }
            }
            TreeAction::CollectorPublish(id, on) => {
                if let Some(c) = d.collectors.iter_mut().find(|c| c.id == id) {
                    c.published = on;
                }
            }
            // o sketch inteiro: um elemento publicado por perfil (contorno ligado) e por ponto solto
            TreeAction::SketchPublish(id) => {
                let Some(r) = self.result.as_ref() else { return };
                let (ids, novos) = crate::sketch_pub::extrair_sketch(&mut self.open.doc, r, id, true);
                if ids.is_empty() {
                    self.toast(tr("Este sketch não tem curvas nem pontos para publicar").to_string(), true);
                } else {
                    self.toast(format!("{} {} ({} {})", ids.len(), tr("publicação(ões) do sketch"), novos, tr("nova(s)")), false);
                    self.scene_dirty = true;
                }
            }
            TreeAction::ExtrairSketch(id) => {
                let Some(r) = self.result.as_ref() else { return };
                let (ids, novos) = crate::sketch_pub::extrair_sketch(&mut self.open.doc, r, id, false);
                match ids.last() {
                    None => self.toast(tr("Este sketch não tem curvas nem pontos para extrair").to_string(), true),
                    Some(&ultimo) => {
                        self.toast(format!("{novos} {}", tr("elemento(s) extraído(s) para a pasta de geometria")), false);
                        self.recem = Some(ultimo);
                        self.sel = Sel::None;
                        self.scene_dirty = true;
                    }
                }
            }
            TreeAction::PublicarSk(p) => {
                use crate::picking::Pick;
                let k = match p {
                    Pick::SkCurve { sketch, curve, .. } => RefKind::CurveCopy { curve: CurveRef::SketchCurve { sketch, curve }, mais: vec![] },
                    Pick::SkPoint { sketch, point, .. } => crate::sketch_pub::kind_de_ponto(PointRef::SketchPoint { sketch, point }),
                    _ => return,
                };
                let id = crate::sketch_pub::publicar_elemento(d, k);
                let nome = d.name_of(id);
                self.toast(format!("{} {nome}", tr("Publicado como")), false);
                self.recem = Some(id);
                self.sel = Sel::None;
                self.scene_dirty = true;
            }
            TreeAction::OpenPublications => self.pub_open = true,
            TreeAction::SelRegra(p, regra) => self.selecionar_por_regra(p, regra),
            TreeAction::SelOutro => self.selecao_extra.avancar += 1,
            TreeAction::SelLaco => {
                self.selecao_extra.laco_ligado = !self.selecao_extra.laco_ligado;
                self.selecao_extra.laco.clear();
                let msg = if self.selecao_extra.laco_ligado { "Laço: arraste no 3D para circundar o que quer selecionar" } else { "Laço desligado" };
                self.toast(tr(msg).to_string(), false);
            }
            TreeAction::WithPicks(p, c) => {
                self.picks = p;
                self.sel = Sel::None;
                self.command(c);
            }
            TreeAction::Act(x) => self.act(x),
            TreeAction::OrbitCenter(p) => self.centrar_orbita_em(p),
            TreeAction::AlinharFace(p, modo) => {
                if !self.alinhar_a_face(p, modo) {
                    self.toast(tr("Esta face não dá uma direção para alinhar a vista"), true);
                }
            }
            TreeAction::ToggleSection(k) => {
                if let Some(i) = self.settings.tree_hidden.iter().position(|x| *x == k) {
                    self.settings.tree_hidden.remove(i);
                } else {
                    self.settings.tree_hidden.push(k);
                }
            }
            TreeAction::SelectSel(s) => self.sel = s,

            // B16: a pasta guarda o próprio estado e esconde os filhos; cada filho guarda o seu
            TreeAction::FolderShown(fo, on) => {
                if let Some(f) = d.folders.iter_mut().find(|f| f.id == fo) {
                    f.hidden = !on;
                }
            }
        }
    }

    /// Menu do botão direito na viewport: opções do elemento clicado (face/aresta/vértice do corpo,
    /// referência, plano) ou, no vazio, da vista.
    fn viewport_menu(&self, ui: &mut egui::Ui, r: &RecomputeResult, target: Option<crate::picking::Pick>, acts: &mut Vec<TreeAction>) {
        use crate::picking::Pick;
        let doc = &self.open.doc;
        let item = |ui: &mut egui::Ui, txt: &str, a: TreeAction, acts: &mut Vec<TreeAction>| {
            if crate::acabamento_ui::com_atalho(ui, tr(txt)).clicked() {
                acts.push(a);
                ui.close();
            }
        };
        // ponto 3D do clique (para o centro de órbita)
        let at: Option<[f32; 3]> = target.and_then(|p| match p {
            Pick::SkCurve { .. } | Pick::SkPoint { .. } | Pick::CurveVtx { .. } => None,
            _ => p.ponto_3d(Some(r)),
        });
        // subelemento de superfície: menu da superfície (mais as opções de face/aresta)
        if let Some(sid) = match target {
            Some(Pick::Face { body, .. } | Pick::Edge { body, .. } | Pick::Vertex { body, .. }) => crate::picking::surface_of(r, body),
            _ => None,
        } {
            if let Some(p) = target {
                ui.label(RichText::new(p.label(doc)).weak().small());
                if matches!(p, Pick::Face { .. }) {
                    item(ui, "✏ Novo sketch nesta face", TreeAction::WithPicks(vec![p], Cmd::Sketch), acts);
                }
                item(ui, "◫ Extrair", TreeAction::WithPicks(vec![p], Cmd::Extract), acts);
                if let Some(q) = at {
                    item(ui, "⊙ Centro de órbita aqui", TreeAction::OrbitCenter(q), acts);
                }
                ui.separator();
            }
            return self.viewport_menu(ui, r, Some(Pick::Geo(sid)), acts);
        }
        if let Some(q) = at {
            item(ui, "⊙ Centro de órbita aqui", TreeAction::OrbitCenter(q), acts);
        }
        match target {
            Some(p @ (Pick::Face { .. } | Pick::Edge { .. } | Pick::Vertex { .. })) => {
                let body = match p {
                    Pick::Face { body, .. } | Pick::Edge { body, .. } | Pick::Vertex { body, .. } => body,
                    _ => 0,
                };
                let col = r.bodies.get(body).map(|b| b.collector);
                let owner = match p {
                    Pick::Face { owner, .. } => Some(owner),
                    _ => None,
                }
                .filter(|o| doc.feature(*o).is_some());
                ui.label(RichText::new(p.label(doc)).strong());
                // B95: seleção por intenção a partir do que está sob o ponteiro
                item(ui, "Selecionar outro   Alt + roda", TreeAction::SelOutro, acts);
                for regra in crate::selecao_regras::Regra::TODAS {
                    if matches!(p, Pick::Face { .. }) && !regra.vale_para_face() || matches!(p, Pick::Vertex { .. }) {
                        continue;
                    }
                    item(ui, regra.rotulo(), TreeAction::SelRegra(p, regra), acts);
                }
                item(ui, "Seleção por laço", TreeAction::SelLaco, acts);
                ui.separator();
                if let Some(o) = owner {
                    ui.label(RichText::new(format!("{} {}", tr("criada por"), doc.name_of(o))).weak().small());
                    item(ui, "✏ Editar o comando que criou", TreeAction::EditSketch(o), acts);
                    item(ui, "Selecionar na árvore", TreeAction::SelectSel(Sel::Feature(o)), acts);
                }
                ui.separator();
                if let Pick::Face { body, face, .. } = p {
                    // B544: alinhar à vista também pelo menu; na face de eixo, a segunda opção olha de ponta
                    item(ui, "⟂ Alinhar à vista   N", TreeAction::AlinharFace(p, crate::alinhar_vista::ModoCurva::NormalNoPonto), acts);
                    if crate::picking::mesh_of(r, body).and_then(|m| m.face_info.get(face)).is_some_and(|i| crate::alinhar_vista::tem_eixo(i.kind)) {
                        item(ui, "⟂ Olhar pelo eixo desta face", TreeAction::AlinharFace(p, crate::alinhar_vista::ModoCurva::Eixo), acts);
                    }
                    item(ui, "✏ Novo sketch nesta face", TreeAction::WithPicks(vec![p], Cmd::Sketch), acts);
                    item(ui, "▱ Plano nesta face", TreeAction::WithPicks(vec![p], Cmd::Geo(crate::geo_ui::GeoKind::PlaneOffset)), acts);
                    item(ui, "◫ Extrair face", TreeAction::WithPicks(vec![p], Cmd::Extract), acts);
                    item(ui, "▣ Casca a partir desta face", TreeAction::WithPicks(vec![p], Cmd::Shell), acts);
                    item(ui, "⦿ Furo nesta face", TreeAction::WithPicks(vec![p], Cmd::Hole), acts);
                }
                if matches!(p, Pick::Edge { .. }) {
                    item(ui, "◜ Filete nesta aresta", TreeAction::WithPicks(vec![p], Cmd::Fillet), acts);
                    item(ui, "◺ Chanfro nesta aresta", TreeAction::WithPicks(vec![p], Cmd::Chamfer), acts);
                    item(ui, "∿ Extrair aresta (curva)", TreeAction::WithPicks(vec![p], Cmd::Extract), acts);
                }
                if matches!(p, Pick::Vertex { .. }) {
                    item(ui, "• Extrair vértice (ponto)", TreeAction::WithPicks(vec![p], Cmd::Extract), acts);
                    item(ui, "⦿ Furo neste vértice", TreeAction::WithPicks(vec![p], Cmd::Hole), acts);
                }
                if let Some(c) = col {
                    ui.separator();
                    let vis = doc.collectors.iter().find(|x| x.id == c).is_some_and(|x| x.visible);
                    item(ui, if vis { "👁 Ocultar o corpo" } else { "👁 Mostrar o corpo" }, TreeAction::CollectorVisible(c, !vis), acts);
                    item(ui, "🎨 Propriedades gráficas do corpo…", TreeAction::Props(AppTarget::Collector(c)), acts);
                    if let Some(o) = owner {
                        item(ui, "🎨 Cor das faces deste comando…", TreeAction::Props(AppTarget::Feature(o)), acts);
                    }
                }
                if let Some(o) = owner {
                    ui.separator();
                    item(ui, "🗑 Apagar o comando…", TreeAction::Delete(o), acts);
                }
            }
            Some(Pick::Geo(id) | Pick::Plane(PlaneRef::Datum(id))) if doc.reference(id).is_some() => {
                let rf = doc.reference(id).unwrap();
                ui.label(RichText::new(&rf.name).strong());
                item(ui, "✏ Editar", TreeAction::EditSketch(id), acts);
                item(ui, "Selecionar na árvore", TreeAction::SelectSel(Sel::Ref(id)), acts);
                if rf.kind.class() == RefClass::Plane {
                    item(ui, "✏ Novo sketch neste plano", TreeAction::SketchOn(PlaneRef::Datum(id)), acts);
                }
                ui.separator();
                item(ui, if rf.visible { "👁 Ocultar" } else { "👁 Mostrar" }, TreeAction::RefVisible(id, !rf.visible), acts);
                item(ui, "🎨 Propriedades gráficas…", TreeAction::Props(AppTarget::Ref(id)), acts);
                item(ui, if rf.published { "Despublicar" } else { "📤 Publicar para outras peças" }, TreeAction::Publish(id, !rf.published), acts);
                ui.separator();
                item(ui, "🗑 Apagar", TreeAction::Delete(id), acts);
            }
            Some(Pick::SkCurve { sketch, curve, .. }) => {
                ui.label(RichText::new(format!("{} · {}", doc.name_of(sketch), tr("curva"))).strong());
                item(ui, "✏ Editar o sketch", TreeAction::EditSketch(sketch), acts);
                item(ui, "🎨 Estilo desta curva (espessura, tipo de linha)…", TreeAction::Props(AppTarget::Elem(curve)), acts);
                if let Some(p) = target {
                    item(ui, "∿ Superfície extrudada desta curva", TreeAction::WithPicks(vec![p], Cmd::Geo(crate::geo_ui::GeoKind::SurfExtrude)), acts);
                    item(ui, "▱ Plano normal a esta curva", TreeAction::WithPicks(vec![p], Cmd::Geo(crate::geo_ui::GeoKind::PlaneNormalCurve)), acts);
                    item(ui, "• Ponto nesta curva", TreeAction::WithPicks(vec![p], Cmd::Geo(crate::geo_ui::GeoKind::PtOnCurve)), acts);
                    ui.separator();
                    item(ui, "◫ Extrair (curva associativa)", TreeAction::WithPicks(vec![p], Cmd::Extract), acts);
                    item(ui, "📤 Publicar esta curva para outras peças", TreeAction::PublicarSk(p), acts);
                }
                item(ui, "📤 Publicar o sketch inteiro", TreeAction::SketchPublish(sketch), acts);
            }
            Some(p @ (Pick::SkPoint { .. } | Pick::CurveVtx { .. })) => {
                ui.label(RichText::new(p.label(doc)).strong());
                let owner = match p {
                    Pick::SkPoint { sketch, .. } => sketch,
                    Pick::CurveVtx { curve, .. } => curve,
                    _ => Id(0),
                };
                item(ui, "✏ Editar o dono", TreeAction::EditSketch(owner), acts);
                item(ui, "╱ Linha a partir deste ponto", TreeAction::WithPicks(vec![p], Cmd::Geo(crate::geo_ui::GeoKind::LineDir)), acts);
                item(ui, "▱ Plano normal por este ponto", TreeAction::WithPicks(vec![p], Cmd::Geo(crate::geo_ui::GeoKind::PlanePointNormal)), acts);
                item(ui, "⦿ Furo neste ponto", TreeAction::WithPicks(vec![p], Cmd::Hole), acts);
                if let Pick::SkPoint { sketch, .. } = p {
                    ui.separator();
                    item(ui, "◫ Extrair (ponto associativo)", TreeAction::WithPicks(vec![p], Cmd::Extract), acts);
                    item(ui, "📤 Publicar este ponto para outras peças", TreeAction::PublicarSk(p), acts);
                    item(ui, "📤 Publicar o sketch inteiro", TreeAction::SketchPublish(sketch), acts);
                }
            }
            Some(Pick::Plane(PlaneRef::Origin(o))) => {
                ui.label(RichText::new(format!("Plano {}", crate::scene::plane_name(o))).strong());
                item(ui, "✏ Novo sketch neste plano", TreeAction::SketchOn(PlaneRef::Origin(o)), acts);
                item(ui, "▱ Plano deslocado deste", TreeAction::WithPicks(vec![Pick::Plane(PlaneRef::Origin(o))], Cmd::Geo(crate::geo_ui::GeoKind::PlaneOffset)), acts);
            }
            _ => {
                // B617: o botão direito no vazio oferece o último comando em primeiro lugar
                if let Some(c) = self.repetir.ultimo().filter(|_| self.session.is_none()) {
                    if let Some(i) = crate::proximo::item_de(Act::Cmd(c)) {
                        if ui.button(format!("↻ {} {}   Enter", tr("Repetir"), tr(i.name))).clicked() {
                            acts.push(TreeAction::Run(c));
                            ui.close();
                        }
                        ui.separator();
                    }
                }
                ui.label(RichText::new(tr("Vista")).strong());
                item(ui, "Seleção por laço", TreeAction::SelLaco, acts);
                item(ui, "⤢ Ajustar tudo   F", TreeAction::Act(Act::Fit), acts);
                item(ui, "⟂ Normal à seleção   N", TreeAction::Act(Act::Normal), acts);
                item(ui, if self.corte3d.ligado { "Desligar o corte 3D   Shift+X" } else { "Corte 3D   Shift+X" }, TreeAction::Act(Act::Corte3d), acts);
                item(ui, if self.settings.ortho { "Perspectiva" } else { "Ortogonal" }, TreeAction::Act(Act::Ortho), acts);
                item(ui, if self.hidden_env { "Sair do ambiente de ocultos" } else { "Ambiente de ocultos" }, TreeAction::Act(Act::HiddenEnv), acts);
                ui.separator();
                item(ui, "✏ Novo sketch…", TreeAction::Run(Cmd::Sketch), acts);
                item(ui, "📁 Nova pasta de geometria", TreeAction::NewGeometryFolder, acts);
                if !self.picks.is_empty() {
                    item(ui, "Limpar seleção   Esc", TreeAction::Act(Act::ClearPicks), acts);
                }
            }
        }
    }

    /// Barra Concluir/Cancelar para o que está aberto fora dos comandos (anotação 3D, parâmetros,
    /// montagem, desenho, espera do plano do sketch). Os comandos e o sketch têm a barra deles.
    fn conclude_bar(&mut self, ui: &mut egui::Ui) {
        use crate::settings::Bench;
        let big = |ui: &mut egui::Ui, t: &str| ui.add(egui::Button::new(RichText::new(tr(t)).strong()).min_size(egui::vec2(110., 28.)));
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter)) && !ui.ctx().egui_wants_keyboard_input();
        match self.settings.bench {
            Bench::Desenho => {
                let Some(st) = self.dwg.as_mut() else { return };
                if !st.active() {
                    return;
                }
                ui.horizontal(|ui| {
                    if big(ui, "✔ Concluir").on_hover_text("Enter").clicked() || enter {
                        st.conclude();
                    }
                    if let Some(id) = st.sel.filter(|_| st.tool.is_none()) {
                        if big(ui, "🗑 Apagar").clicked() {
                            st.d.delete(id);
                            st.conclude();
                        }
                    } else if big(ui, "✖ Cancelar").clicked() {
                        st.conclude();
                    }
                });
            }
            Bench::Montagem => {
                let Some(st) = self.asm.as_mut() else { return };
                // componentes, restrições e juntas têm a barra no próprio painel; aqui só anotações 3D
                let pmi_sel = st.sel.is_some_and(|s| st.asm.pmi.iter().any(|p| p.id == s));
                if st.cmd.is_some() || !pmi_sel {
                    return;
                }
                ui.horizontal(|ui| {
                    if big(ui, "✔ Concluir").on_hover_text("Enter").clicked() || enter {
                        st.sel = None;
                    }
                    if let Some(id) = st.sel {
                        if big(ui, "🗑 Excluir").on_hover_text("Del").clicked() {
                            ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique("asm_excluir"), id.0));
                        }
                    }
                });
                if let Some(id) = ui.ctx().data_mut(|m| m.remove_temp::<u64>(egui::Id::unique("asm_excluir"))).map(Id) {
                    crate::asm_ui::node_action(self, id, 0);
                }
            }
            _ => {
                if self.session.is_some() || self.sketch.is_some() {
                    return;
                }
                if self.sketch_wait_plane || self.pmi_pending.is_some() {
                    ui.label(RichText::new(tr(if self.sketch_wait_plane { "Escolha o plano ou a face do sketch…" } else { "Escolha os elementos da anotação no 3D…" })).color(Color32::from_rgb(255, 190, 80)));
                    if big(ui, "✖ Cancelar").clicked() {
                        self.sketch_wait_plane = false;
                        self.pmi_pending = None;
                    }
                    ui.separator();
                    return;
                }
                match self.sel {
                    Sel::Pmi(id) => {
                        ui.horizontal(|ui| {
                            if big(ui, "✔ Concluir").on_hover_text("Enter").clicked() || enter {
                                self.sel = Sel::None;
                            }
                            if big(ui, "🗑 Apagar").on_hover_text("Del").clicked() {
                                crate::pmi_ui::list_mut(self).retain(|p| p.id != id);
                                self.sel = Sel::None;
                            }
                        });
                    }
                    Sel::Params => {
                        if big(ui, "✔ Concluir").on_hover_text("Enter").clicked() || enter {
                            self.sel = Sel::None;
                        }
                    }
                    _ => return,
                }
            }
        }
        ui.separator();
    }

    /// Preenche os campos vazios do comando/elemento em edição com a seleção da viewport (`tree`
    /// = None) ou com o item clicado na árvore. Devolve se algo foi preenchido.
    /// ADR 0107: aplica o que a caixa de seleção pediu no quadro (a caixa só enxerga o documento de
    /// leitura): grava as junções e a opção de tangentes do campo, e expande a cadeia tangente de um
    /// item (duplo clique) com o código de sempre, entrando unida como subitens de uma junção.
    pub fn aplicar_pedidos_da_caixa(&mut self, ctx: &egui::Context) {
        use crate::caixa_selecao::Pedido;
        for p in crate::caixa_selecao::drenar(ctx) {
            match p {
                Pedido::Dados(d) => self.open.doc.set_dados_campo(d),
                Pedido::Cadeia { dono, campo, indice } => self.expandir_cadeia(dono, &campo, indice),
                Pedido::Selecionar { picks, somar } => {
                    if !somar {
                        self.picks.clear();
                    }
                    for p in picks {
                        if !self.picks.contains(&p) {
                            self.picks.push(p);
                        }
                    }
                    ctx.request_repaint();
                }
            }
        }
    }

    /// Duplo clique num item do campo de curvas: ele puxa a cadeia tangente dele. As curvas que ainda
    /// não estavam no campo entram, e a cadeia toda vira uma junção (subitens do próprio campo).
    fn expandir_cadeia(&mut self, dono: Id, campo: &str, indice: usize) {
        let Some(curva) = crate::contrato::editar_curvas(&mut self.open.doc, dono, campo, |l| l.get(indice).cloned()).flatten() else { return };
        let cadeia = self.chained(vec![curva]);
        if cadeia.len() < 2 {
            self.toast(tr("Esta curva não tem vizinhas tangentes para juntar.").to_string(), false);
            return;
        }
        let Some(indices) = crate::contrato::editar_curvas(&mut self.open.doc, dono, campo, |lista| {
            let mut indices = vec![];
            for c in cadeia {
                match lista.iter().position(|y| crate::geo_ui::mesma_curva(y, &c)) {
                    Some(k) => indices.push(k),
                    None => {
                        lista.push(c);
                        indices.push(lista.len() - 1);
                    }
                }
            }
            indices
        }) else {
            return;
        };
        let mut d = self.open.doc.dados_campo(dono, campo).cloned().unwrap_or_else(|| fenkra_core::DadosCampo::novo(dono, campo));
        d.unir(&indices);
        self.open.doc.set_dados_campo(d);
    }

    fn fill_from_selection(&mut self, id: Id, tree: Option<Sel>) -> bool {
        use crate::picking::Pick;
        use crate::slots::*;
        let incomplete = match (self.open.doc.feature(id), self.open.doc.reference(id)) {
            (Some(f), _) => feature_incomplete(&f.kind),
            (_, Some(r)) => crate::contrato::incompleto(crate::contrato::Alvo::Ref(&r.kind)),
            _ => false,
        };
        if !incomplete {
            return false;
        }
        let mut seed = crate::geo_ui::Seed::default();
        let (mut sketch, mut shape) = (None, None);
        match tree {
            None => {
                seed = self.seed(false);
                // face clicada onde se espera um plano: vira plano da face
                // onda 1: o que o comando ainda espera sai do descritor (campos vazios por tipo), não de
                // uma busca dos marcadores `UNSET_*` no JSON do comando
                use crate::contrato::TipoEntrada as T;
                let espera = |tipos: &[T]| crate::contrato::spec_do(&self.open.doc, id).is_some_and(|s| s.entradas.iter().any(|e| e.vazio() && tipos.contains(&e.tipo)));
                let wants_plane = espera(&[T::Plano]);
                if wants_plane && seed.planes.is_empty() && self.picks.iter().any(|p| matches!(p, Pick::Face { .. })) {
                    let pl = self.plane_for_new();
                    seed.planes.push(pl);
                } else if wants_plane && seed.planes.is_empty() {
                    // curva plana (aresta, curva do wireframe) onde se espera um plano: o plano da curva,
                    // se nenhum campo de curva/eixo/perfil estiver esperando por ela
                    let wants_curve = espera(&[T::Curva, T::Eixo, T::Sketch]);
                    let straight = |p: &[[f64; 3]]| {
                        let (a, b) = (p[0], *p.last().unwrap());
                        let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                        let l = (ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2]).sqrt();
                        l > 1e-9
                            && p.iter().all(|q| {
                                let c = fenkra_kernel::cross(ab, [q[0] - a[0], q[1] - a[1], q[2] - a[2]]);
                                (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt() / l < 1e-4 * l + 1e-6
                            })
                    };
                    let usable = |c: &CurveRef| match c {
                        CurveRef::Edge(p) => p.len() >= 3 && !straight(p),
                        CurveRef::Ref(_) | CurveRef::SketchCurve { .. } => true,
                        _ => false,
                    };
                    if !wants_curve {
                        if let Some(i) = seed.curves.iter().position(usable) {
                            let c = seed.curves.remove(i);
                            let pid = self.open.doc.add_geometry(RefKind::PlaneCurve { curve: c });
                            seed.planes.push(PlaneRef::Datum(pid));
                        }
                    }
                }
            }
            Some(Sel::Origin(o)) => seed.planes.push(PlaneRef::Origin(o)),
            Some(Sel::Ref(r)) if r != id => match self.doc().reference(r).map(|x| x.kind.class()) {
                Some(RefClass::Plane) => seed.planes.push(PlaneRef::Datum(r)),
                Some(RefClass::Point) => seed.points.push(PointRef::Ref(r)),
                Some(RefClass::Curve) => seed.curves.push(CurveRef::Ref(r)),
                Some(RefClass::Surface) => seed.surface = Some(SurfRef::Ref(r)),
                None => {}
            },
            Some(Sel::Feature(f)) if f != id => match self.doc().feature(f).map(|x| &x.kind) {
                Some(FeatureKind::Sketch(_)) => sketch = Some(f),
                Some(k) if crate::feat_ui::is_shape(k) => shape = Some(f),
                // B578: domínio: perfil onde se espera sketch, guia onde se espera curva
                None if self.doc().dominio(f).is_some() => {
                    let espera_perfil = crate::contrato::spec_do(&self.open.doc, id).is_some_and(|s| s.entradas.iter().any(|e| e.vazio() && e.tipo == crate::contrato::TipoEntrada::Sketch));
                    if espera_perfil {
                        sketch = Some(f);
                    } else {
                        seed.curves.push(CurveRef::SketchCurve { sketch: self.doc().sketch_dono(f), curve: f });
                    }
                }
                _ => {}
            },
            _ => return false,
        }
        let edge_mid = self.picks.iter().find_map(|p| if let Pick::Edge { mid, .. } = p { Some(mid.map(|v| v as f64)) } else { None });
        let face_pt = self.picks.iter().find_map(|p| if let Pick::Face { point, .. } = p { Some(point.map(|v| v as f64)) } else { None });
        let verts: Vec<[f64; 3]> = self.picks.iter().filter_map(|p| if let Pick::Vertex { pos, .. } = p { Some(pos.map(|v| v as f64)) } else { None }).collect();
        let mut c = Cands::from_seed(&seed, sketch);
        self.geo_alternatives(&mut c, sketch, tree.is_some());
        let tree_pick = tree.is_some();
        let d = &mut self.open.doc;
        let filled = if let Some(f) = d.feature_mut(id) {
            let a = fill(&mut f.kind, &mut c);
            let dado = crate::contrato::Dado { aresta: if tree_pick { None } else { edge_mid }, face: if tree_pick { None } else { face_pt }, vertices: &verts };
            let b = crate::contrato::preencher(&mut f.kind, &dado) | fill_special(&mut f.kind, &seed, sketch, shape);
            a || b
        } else if let Some(r) = d.references.iter_mut().find(|r| r.id == id) {
            let antes = r.kind.clone();
            let preencheu = fill(&mut r.kind, &mut c);
            crate::sup_loft::aplicar_apoios(&mut r.kind, &seed);
            preencheu || r.kind != antes
        } else {
            false
        };
        if filled {
            d.hide_consumed(id);
            self.scene_dirty = true;
        }
        filled
    }

    /// Alternativas geométricas para os campos que não acharam o tipo exato na seleção: aresta
    /// circular → centro e eixo; face plana → normal; cilindro/cone → eixo; face → ponto clicado;
    /// sketch (ou curva de sketch) → o plano dele.
    fn geo_alternatives(&self, c: &mut crate::slots::Cands, sketch: Option<Id>, tree: bool) {
        use crate::geom_fit::{self, FaceKind};
        use crate::picking::Pick;
        let plane_of = |id: Id| match self.doc().feature(id).map(|f| &f.kind) {
            Some(FeatureKind::Sketch(s)) => Some(s.plane),
            _ => None,
        };
        if let Some(p) = sketch.and_then(plane_of) {
            c.alt_planes.push_back(p);
        }
        if tree {
            return;
        }
        let Some(r) = &self.result else { return };
        for p in &self.picks {
            match *p {
                Pick::Edge { body, edge, .. } => {
                    let pts = crate::picking::edge_polyline(r, body, edge);
                    if let Some((ctr, n, _)) = geom_fit::circle(&pts) {
                        // com chave, centro e eixo seguem a aresta circular
                        match self.edge_key_of(body, edge) {
                            Some(k) => {
                                c.alt_points.push_back(PointRef::Center { point: ctr, edge: k });
                                c.alt_axes.push_back(AxisRef::Edge { mid: pts[pts.len() / 2], key: Some(k) });
                            }
                            None => {
                                c.alt_points.push_back(PointRef::Fixed(ctr));
                                c.alt_axes.push_back(AxisRef::Fixed { origin: ctr, dir: n });
                            }
                        }
                    }
                }
                Pick::Face { body, face, point, .. } => {
                    let pt = point.map(|v| v as f64);
                    let chave = self.face_key_of(Some(p));
                    if let Some(m) = crate::picking::mesh_of(r, body) {
                        let s1 = m.face_ranges.get(face + 1).map(|x| *x as usize).unwrap_or(m.indices.len()).min(m.indices.len());
                        let s0 = (m.face_ranges.get(face).copied().unwrap_or(0) as usize).min(s1);
                        match geom_fit::face(&m.positions, &m.normals, &m.indices[s0..s1]) {
                            FaceKind::Plane(n) => c.alt_axes.push_back(match chave {
                                Some(k) => AxisRef::Face { point: pt, key: Some(k) },
                                None => AxisRef::Fixed { origin: pt, dir: n },
                            }),
                            FaceKind::Axis(o, d) => c.alt_axes.push_back(match chave {
                                Some(k) => AxisRef::Face { point: pt, key: Some(k) },
                                None => AxisRef::Fixed { origin: o, dir: d },
                            }),
                            FaceKind::Other => {}
                        }
                    }
                    c.alt_points.push_back(chave.map_or(PointRef::Fixed(pt), |key| PointRef::OnFace { point: pt, key }));
                }
                Pick::SkCurve { sketch, .. } | Pick::SkPoint { sketch, .. } => {
                    if let Some(p) = plane_of(sketch) {
                        c.alt_planes.push_back(p);
                    }
                }
                _ => {}
            }
        }
    }

    /// Janela de extração: simples = um elemento por item clicado (com o que a propagação juntar);
    /// múltipla = tudo num elemento só. Propagação por ponto, tangente ou curvatura.
    fn extract_window(&mut self, ctx: &egui::Context) {
        use crate::extract::Prop;
        let Some(mut o) = self.extract else { return };
        let (mut open, mut done) = (true, false);
        let n = self.picks.len();
        crate::paineis::encaixado(ctx, "extrair", tr("◫ Extrair"), &mut open, 340., |ui| {
            done = crate::app::done_bar(ui);
            ui.label(RichText::new(format!("{} {}", n, tr("item(ns) selecionado(s) — clique faces, arestas, vértices ou curvas e pontos de sketch no 3D (Shift soma); sem nada clicado, vale o sketch escolhido na árvore"))).weak().small());
            ui.horizontal(|ui| {
                ui.radio_value(&mut o.multi, false, tr("simples"))
                    .on_hover_text(tr("Cada item clicado vira um elemento (com o que a propagação juntar a ele)."));
                ui.radio_value(&mut o.multi, true, tr("múltipla"))
                    .on_hover_text(tr("Tudo o que foi clicado vira um elemento só (arestas juntadas numa curva; faces numa superfície)."));
            });
            ui.horizontal(|ui| {
                ui.label(tr("Propagação"));
                for (p, t) in [(Prop::Nenhuma, "nenhuma"), (Prop::Ponto, "ponto"), (Prop::Tangente, "tangente"), (Prop::Curvatura, "curvatura"), (Prop::Completo, "completo")] {
                    ui.radio_value(&mut o.prop, p, tr(t));
                }
            });
            ui.label(RichText::new(tr("Ponto: tudo o que está ligado. Tangente: continua enquanto não houver canto vivo. Curvatura: também para onde a curvatura muda (no modo simples, gravada no elemento, vale como tangente).")).weak().small());
            ui.checkbox(&mut o.publish, tr("publicar o resultado (outras peças podem usar)"));
        });
        self.extract_last = o;
        if !open {
            self.extract = None;
            return;
        }
        self.extract = Some(o);
        if done {
            self.extract = None;
            self.run_extract(o);
        }
    }

    fn run_extract(&mut self, o: ExtractOpts) {
        use crate::extract::{edge_pts, edge_set, face_point, face_set, Prop};
        let mut gravadas: Vec<([f64; 3], Id, Option<FaceKey>)> = vec![];
        let mut arestas_gravadas: Vec<(CurveRef, Option<Id>)> = vec![];
        use crate::picking::Pick;
        // o resultado sai emprestado durante a coleta e volta logo depois
        let Some(r) = self.result.take() else { return };
        let (mut edges, mut faces, mut made): (Vec<Vec<CurveRef>>, Vec<Vec<([f64; 3], Option<FaceKey>)>>, Vec<Id>) = (vec![], vec![], vec![]);
        // chave v2 da face (ADR 0010): de corpo, ou de superfície de referência e forma livre (B534)
        let chave = |body: usize, f: usize| {
            if body >= crate::picking::SURF_BASE {
                r.surfaces.get(body - crate::picking::SURF_BASE).and_then(|s| s.face_key(f))
            } else {
                r.bodies.get(body).and_then(|b| b.face_key(f))
            }
        };
        let mut seen_e: Vec<(usize, usize)> = vec![];
        let mut seen_f: Vec<(usize, usize)> = vec![];
        let mut seen_sk: Vec<CurveRef> = vec![];
        for p in self.picks.clone() {
            match p {
                Pick::Face { body, face, point, owner, .. } => {
                    // a propagação fica gravada e o recálculo a refaz; a face vai por dono e papel. Na
                    // superfície (de referência ou forma livre) a dona é ela e o papel, o índice (B534)
                    if !o.multi {
                        let dono = if body >= crate::picking::SURF_BASE { crate::picking::surface_of(&r, body) } else { Some(owner) };
                        if let Some(dono) = dono {
                            gravadas.push((point.map(|v| v as f64), dono, chave(body, face)));
                            continue;
                        }
                    }
                    let Some(m) = crate::picking::mesh_of(&r, body) else { continue };
                    let set: Vec<([f64; 3], Option<FaceKey>)> = face_set(m, face, o.prop)
                        .into_iter()
                        .filter(|f| {
                            let new = !seen_f.contains(&(body, *f));
                            if new {
                                seen_f.push((body, *f));
                            }
                            new
                        })
                        .filter_map(|f| face_point(m, f).map(|p| (p, chave(body, f))))
                        .collect();
                    if !set.is_empty() {
                        faces.push(set);
                    }
                }
                Pick::Edge { body, edge, .. } if !o.multi => {
                    // aresta solta: a propagação fica gravada e o recálculo a refaz (B21); o que
                    // ela alcança agora só serve para não repetir a mesma cadeia
                    let Some(m) = crate::picking::mesh_of(&r, body) else { continue };
                    if seen_e.contains(&(body, edge)) {
                        continue;
                    }
                    seen_e.extend(edge_set(m, edge, o.prop).into_iter().map(|e| (body, e)));
                    let pts = edge_pts(m, edge);
                    if pts.len() < 2 {
                        continue;
                    }
                    let seed = match r.bodies.get(body).and_then(|b| b.edge_key(edge)) {
                        Some(key) => CurveRef::BodyEdge { pts, key },
                        None => CurveRef::Edge(pts),
                    };
                    let surface = if body >= crate::picking::SURF_BASE { crate::picking::surface_of(&r, body) } else { None };
                    arestas_gravadas.push((seed, surface));
                }
                Pick::Edge { body, edge, .. } => {
                    let Some(m) = crate::picking::mesh_of(&r, body) else { continue };
                    let set: Vec<CurveRef> = edge_set(m, edge, o.prop)
                        .into_iter()
                        .filter(|e| {
                            let new = !seen_e.contains(&(body, *e));
                            if new {
                                seen_e.push((body, *e));
                            }
                            new
                        })
                        .map(|e| (e, edge_pts(m, e)))
                        .filter(|(_, p)| p.len() >= 2)
                        // aresta de corpo vai por dono e papel (ADR 0010); a polilinha fica de reserva
                        .map(|(e, pts)| match r.bodies.get(body).and_then(|b| b.edge_key(e)) {
                            Some(key) => CurveRef::BodyEdge { pts, key },
                            None => CurveRef::Edge(pts),
                        })
                        .collect();
                    if !set.is_empty() {
                        edges.push(set);
                    }
                }
                Pick::Vertex { pos, .. } => {
                    let q = pos.map(|v| crate::app::fmt(v as f64));
                    made.push(self.open.doc.add_geometry(RefKind::PointCoords { x: q[0].clone(), y: q[1].clone(), z: q[2].clone(), frame: None }));
                }
                // curva de sketch: cópia associativa, com a cadeia que a propagação alcança; na
                // múltipla, entra no mesmo conjunto das arestas
                Pick::SkCurve { sketch, curve, .. } => {
                    use crate::sketch_pub::Juntar;
                    let modo = match o.prop {
                        Prop::Nenhuma => Juntar::Nada,
                        Prop::Tangente | Prop::Curvatura => Juntar::Tangente,
                        Prop::Ponto | Prop::Completo => Juntar::Ponto,
                    };
                    let set: Vec<CurveRef> = crate::sketch_pub::cadeia(&r, sketch, curve, modo).into_iter().filter(|c| !seen_sk.contains(c)).collect();
                    seen_sk.extend(set.iter().cloned());
                    if !set.is_empty() {
                        edges.push(set);
                    }
                }
                // ponto de sketch: cópia associativa (segue o ponto quando o sketch muda)
                Pick::SkPoint { sketch, point, .. } => made.push(self.open.doc.add_geometry(crate::sketch_pub::kind_de_ponto(PointRef::SketchPoint { sketch, point }))),
                _ => {}
            }
        }
        // nada clicado e um sketch escolhido na árvore: o sketch inteiro (um elemento por perfil e
        // por ponto solto)
        if self.picks.is_empty() {
            if let Sel::Feature(id) = self.sel {
                made.extend(crate::sketch_pub::extrair_sketch(&mut self.open.doc, &r, id, false).0);
            }
        }
        crate::ref_nome::atualizar(&r);
        self.result = Some(r);
        if o.multi {
            let all_e: Vec<CurveRef> = edges.drain(..).flatten().collect();
            if !all_e.is_empty() {
                edges.push(all_e);
            }
            let all_f: Vec<([f64; 3], Option<FaceKey>)> = faces.drain(..).flatten().collect();
            if !all_f.is_empty() {
                faces.push(all_f);
            }
        }
        let d = &mut self.open.doc;
        // B576: o conjunto extraído é um Extrair (cópia associativa), nunca uma Junção de curvas
        for set in edges {
            let mut it = set.into_iter();
            let Some(curve) = it.next() else { continue };
            made.push(d.add_geometry(RefKind::CurveCopy { curve, mais: it.collect() }));
        }
        for set in faces {
            made.push(if set.len() == 1 {
                let (face, key) = set[0];
                d.add_geometry(RefKind::SurfExtract { face, owner: key.map(|k| k.owner), prop: Propagation::Nenhuma, complement: false, expected: None, key })
            } else {
                let (faces, keys) = set.into_iter().unzip();
                d.add_geometry(RefKind::SurfMulti { faces, keys })
            });
        }
        for (face, owner, key) in gravadas {
            made.push(d.add_geometry(RefKind::SurfExtract { face, owner: Some(owner), prop: o.prop.gravada(), complement: false, expected: None, key }));
        }
        for (edge, surface) in arestas_gravadas {
            made.push(d.add_geometry(RefKind::CurveExtract { edge, surface, prop: o.prop.gravada(), expected: None }));
        }
        if made.is_empty() {
            self.toast("Selecione faces, arestas, vértices ou elementos de sketch na viewport e conclua a extração", true);
            return;
        }
        if o.publish {
            for r in d.references.iter_mut().filter(|r| made.contains(&r.id)) {
                r.published = true;
            }
        }
        self.toast(format!("{} elemento(s) extraído(s) para a pasta de geometria", made.len()), false);
        self.recem = made.last().copied();
        self.sel = Sel::None;
        self.picks.clear();
        self.scene_dirty = true;
    }

    /// Repetição de pontos ao longo de uma curva: cada ponto é um "ponto na curva" associativo
    /// (razão ou distância), numa pasta própria; opcionalmente um plano normal à curva em cada um.
    fn repeat_window(&mut self, ctx: &egui::Context) {
        // B505: o painel do elemento pede repetir pontos, lembrar o tipo ou extrair pedaços
        self.pedidos_dos_elementos(ctx);
        if self.repeat.is_none() {
            return;
        }
        let vars = self.vars();
        let Some(rp) = self.repeat.as_mut() else { return };
        let (mut open, mut done) = (true, false);
        crate::paineis::encaixado(ctx, "repetir_pontos", tr("⋯ Repetir pontos na curva"), &mut open, 340., |ui| {
            done = crate::app::done_bar(ui);
            ui.label(RichText::new(tr("Pontos associativos: se a curva mudar, eles acompanham.")).weak().small());
            ui.horizontal(|ui| {
                ui.radio_value(&mut rp.by_spacing, false, tr("por quantidade"));
                ui.radio_value(&mut rp.by_spacing, true, tr("por espaçamento"));
            });
            ui.horizontal(|ui| {
                ui.label(tr("Quantidade"));
                let r = ui.add(egui::TextEdit::singleline(&mut rp.count).desired_width(70.));
                crate::ui_ext::wheel_text(ui, &r, &mut rp.count);
            });
            if rp.by_spacing {
                ui.horizontal(|ui| {
                    ui.label(tr("Espaçamento"));
                    let r = ui.add(egui::TextEdit::singleline(&mut rp.spacing).desired_width(70.));
                    crate::ui_ext::wheel_text(ui, &r, &mut rp.spacing);
                    ui.label("mm");
                });
            } else {
                ui.checkbox(&mut rp.ends, tr("incluir as pontas da curva"));
            }
            ui.checkbox(&mut rp.planes, tr("criar também um plano normal à curva em cada ponto"));
        });
        if !open {
            self.repeat = None;
            return;
        }
        if !done {
            return;
        }
        let rp = self.repeat.take().unwrap();
        let n = fenkra_core::expr::eval_str(&rp.count, &vars).map(|v| v.round() as i64).unwrap_or(0);
        if !(1..=500).contains(&n) {
            self.toast("Quantidade entre 1 e 500", true);
            self.repeat = Some(rp);
            return;
        }
        let n = n as usize;
        let d = &mut self.open.doc;
        let folder = d.add_geometry_folder(&format!("{} ({n})", tr("Repetição")));
        let mut last = None;
        for i in 0..n {
            let at = if rp.by_spacing {
                OnCurve::Distance(format!("({})*{i}", rp.spacing))
            } else if rp.ends {
                OnCurve::Ratio(if n == 1 { "0.5".into() } else { format!("{i}/{}", n - 1) })
            } else {
                OnCurve::Ratio(format!("{}/{}", i + 1, n + 1))
            };
            let p = d.add_geometry(RefKind::PointOnCurve { curve: rp.curve.clone(), at: at.clone(), reverse: false });
            if let Some(r) = d.references.iter_mut().find(|r| r.id == p) {
                r.folder = Some(folder);
            }
            if rp.planes {
                let pl = d.add_geometry(RefKind::PlaneNormalCurve { curve: rp.curve.clone(), at, reverse: false, point: None, project: false });
                if let Some(r) = d.references.iter_mut().find(|r| r.id == pl) {
                    r.folder = Some(folder);
                }
            }
            last = Some(p);
        }
        if let Some(p) = last {
            self.recem = Some(p);
            self.sel = Sel::None;
        }
        self.scene_dirty = true;
        self.toast(format!("{n} ponto(s) criados na pasta de geometria"), false);
    }

    /// Publicações: marca planos, pontos, curvas, superfícies, corpos e parâmetros que outras peças
    /// podem importar por link (o nome do elemento é o nome da publicação).
    fn pub_window(&mut self, ctx: &egui::Context) {
        if !self.pub_open {
            return;
        }
        let mut open = true;
        let d = &mut self.open.doc;
        let fechar = egui::Id::unique(("concluir_janela", "app.rs3"));
        if ctx.data_mut(|m| m.remove_temp::<bool>(fechar)).unwrap_or(false) {
            open = false;
        }
        crate::paineis::encaixado(ctx, "publicacoes", tr("📤 Publicações desta peça"), &mut open, 420., |ui| {
            if crate::app::done_bar(ui) {
                ui.ctx().data_mut(|m| m.insert_temp(fechar, true));
            }
            ui.label(RichText::new(tr("Marque o que outras peças podem usar. Na outra peça: Referências externas → Importar publicação. O nome do elemento é o nome da publicação.")).weak().small());
            let mut filter: String = ctx.data(|m| m.get_temp(egui::Id::unique("pub_filtro"))).unwrap_or_default();
            ui.horizontal(|ui| {
                ui.label("🔍");
                ui.text_edit_singleline(&mut filter);
            });
            ctx.data_mut(|m| m.insert_temp(egui::Id::unique("pub_filtro"), filter.clone()));
            let ok = |n: &str| filter.is_empty() || n.to_lowercase().contains(&filter.to_lowercase());
            egui::ScrollArea::vertical().max_height(420.).show(ui, |ui| {
                for (class, title) in [(RefClass::Plane, "Planos"), (RefClass::Point, "Pontos"), (RefClass::Curve, "Linhas e curvas"), (RefClass::Surface, "Superfícies")] {
                    let items: Vec<usize> = (0..d.references.len()).filter(|i| d.references[*i].kind.class() == class && ok(&d.references[*i].name)).collect();
                    if items.is_empty() {
                        continue;
                    }
                    ui.label(RichText::new(tr(title)).strong());
                    for i in items {
                        let r = &mut d.references[i];
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut r.published, "");
                            ui.add(egui::TextEdit::singleline(&mut r.name).desired_width(240.));
                        });
                    }
                }
                if !d.collectors.is_empty() {
                    ui.label(RichText::new(tr("Corpos (forma exata)")).strong());
                    for c in d.collectors.iter_mut().filter(|c| ok(&c.name)) {
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut c.published, "");
                            ui.add(egui::TextEdit::singleline(&mut c.name).desired_width(240.));
                        });
                    }
                }
                if !d.params.is_empty() {
                    ui.label(RichText::new(tr("Parâmetros (valor)")).strong());
                    for p in d.params.iter_mut().filter(|p| ok(&p.name)) {
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut p.published, "");
                            ui.label(&p.name);
                        });
                    }
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(tr("Publicar todos os visíveis")).clicked() {
                    for r in d.references.iter_mut().filter(|r| r.visible) {
                        r.published = true;
                    }
                }
                if ui.button(tr("Despublicar tudo")).clicked() {
                    d.references.iter_mut().for_each(|r| r.published = false);
                    d.collectors.iter_mut().for_each(|c| c.published = false);
                    d.params.iter_mut().for_each(|p| p.published = false);
                }
            });
            ui.label(RichText::new(tr("Para valer nas outras peças, salve esta peça.")).weak().small());
        });
        self.pub_open = open;
    }

    /// Pasta (B16): alterna só o estado da pasta; o que está dentro guarda o próprio estado e
    /// volta como estava quando a pasta é mostrada.
    fn toggle_folder(d: &mut Document, fo: Id) {
        if let Some(f) = d.folders.iter_mut().find(|f| f.id == fo) {
            f.hidden = !f.hidden;
        }
    }

    /// Alterna ocultar/mostrar o item selecionado (tecla H).
    fn toggle_hide_selected(&mut self) {
        let many: Vec<Id> = self.multi.borrow().clone();
        if many.len() > 1 {
            let d = &mut self.open.doc;
            for id in many {
                if d.folder(id).is_some() {
                    Self::toggle_folder(d, id);
                } else if let Some(r) = d.references.iter_mut().find(|r| r.id == id) {
                    r.visible = !r.visible;
                } else if let Some(c) = d.collectors.iter_mut().find(|c| c.id == id) {
                    c.visible = !c.visible;
                } else if let Some(f) = d.feature_mut(id) {
                    f.hidden = !f.hidden;
                }
            }
            return;
        }
        let d = &mut self.open.doc;
        match self.sel {
            Sel::Feature(id) => {
                let target = d.feature(id).filter(|f| !matches!(f.kind, FeatureKind::Sketch(_))).map(|f| f.target);
                match target {
                    // sólidos não se ocultam um a um: oculta o corpo inteiro
                    Some(c) => {
                        if let Some(c) = d.collectors.iter_mut().find(|x| x.id == c) {
                            c.visible = !c.visible
                        }
                    }
                    None => {
                        if let Some(f) = d.feature_mut(id) {
                            f.hidden = !f.hidden
                        }
                    }
                }
            }
            Sel::Ref(id) => {
                if let Some(r) = d.references.iter_mut().find(|r| r.id == id) {
                    r.visible = !r.visible
                }
            }
            Sel::Collector(id) => {
                if let Some(c) = d.collectors.iter_mut().find(|c| c.id == id) {
                    c.visible = !c.visible
                }
            }
            Sel::Origin(_) => d.origin_visible = !d.origin_visible,
            Sel::Folder(fo) => Self::toggle_folder(d, fo),
            _ => {}
        }
        self.scene_dirty = true;
    }

    fn project_panel(&mut self, ui: &mut egui::Ui) {
        let Some(p) = &self.project else {
            ui.add_space(8.);
            ui.label(tr("Nenhum projeto aberto."));
            ui.label(RichText::new(tr("Um projeto é uma pasta com as peças, o histórico de versões e as revisões liberadas.")).weak());
            ui.add_space(8.);
            if ui.button(tr("📁 Novo projeto…")).clicked() {
                self.new_project();
            }
            if ui.button(tr("📂 Abrir projeto…")).clicked() {
                self.open_project();
            }
            return;
        };
        ui.label(RichText::new(format!("📁 {}", p.index.name)).strong());
        ui.label(RichText::new(p.root.display().to_string()).weak().small());
        ui.add_space(4.);

        let mut open = None;
        let mut select = None;
        egui::Grid::new("docs").striped(true).num_columns(4).show(ui, |ui| {
            ui.label(RichText::new(tr("PN")).strong());
            ui.label(RichText::new(tr("Nome")).strong());
            ui.label(RichText::new(tr("Estado")).strong());
            ui.label(RichText::new(tr("Rev")).strong());
            ui.end_row();
            for d in &p.index.documents {
                let current = self.open.entry == Some(d.id);
                let r = ui.selectable_label(self.project_sel == Some(d.id), if current { RichText::new(&d.pn).strong() } else { RichText::new(&d.pn) });
                if r.clicked() {
                    select = Some(d.id);
                }
                if r.double_clicked() {
                    open = Some(d.id);
                }
                match &d.origem {
                    Some(o) => {
                        let dica = format!("{}…\n{} · {}", &o.hash[..o.hash.len().min(12)], o.esquema, o.unidades);
                        ui.label(format!("{} ({} {})", d.name, tr("derivado de"), o.nome)).on_hover_text(dica);
                    }
                    None => {
                        ui.label(&d.name);
                    }
                }
                let c = self.cor_do_estado(ui, d.state);
                ui.label(RichText::new(tr(d.state.label())).color(c));
                ui.label(d.current_revision().map(|r| r.label.as_str()).unwrap_or("-"));
                ui.end_row();
            }
        });
        if p.index.documents.is_empty() {
            ui.label(RichText::new(tr("Sem documentos. Adicione a peça aberta ou crie uma nova.")).weak());
        }
        if let Some(id) = select {
            self.project_sel = Some(id);
        }
        if let Some(id) = open {
            self.open_entry(id, None);
        }

        ui.add_space(6.);
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("➕ Nova peça")).clicked() {
                let p = self.project.as_mut().unwrap();
                match p.add_document(Document::new("Peça")) {
                    Ok(id) => {
                        self.project_sel = Some(id);
                        self.open_entry(id, None);
                    }
                    Err(e) => self.toast(e.to_string(), true),
                }
            }
            if self.open.entry.is_none() && ui.button(tr("⤵ Adicionar peça aberta")).clicked() {
                let p = self.project.as_mut().unwrap();
                match p.add_document(self.open.doc.clone()) {
                    Ok(id) => {
                        self.open.entry = Some(id);
                        self.open.doc.props.pn = p.entry(id).map(|e| e.pn.clone()).unwrap_or_default();
                        self.open.modified = false;
                        self.project_sel = Some(id);
                    }
                    Err(e) => self.toast(e.to_string(), true),
                }
            }
            let (rotulo, frase, passos) = estado_doc::SALVAR_VERSAO;
            if estado_doc::botao(ui, true, "salvar", rotulo, frase, passos).clicked() {
                self.save();
            }
            let (rotulo, frase, passos) = estado_doc::IMPORTAR;
            if estado_doc::botao(ui, true, "importar_arquivo", rotulo, frase, passos).clicked() {
                self.com_confirmacao(Acao::Importar);
            }
            let (rotulo, frase, passos) = estado_doc::EXPORTAR;
            if estado_doc::botao(ui, true, "exportar_arquivo", rotulo, frase, passos).clicked() {
                self.abrir_painel_exportar(fenkra_conversor::Formato::Step);
            }
            if ui.button(tr("Árvore do produto")).on_hover_text(tr("Grafo navegável das montagens e peças do projeto, com miniatura, PN e estado de cada nó.")).clicked() {
                self.abrir_arvore_produto();
            }
            if ui.button(tr("Mudanças e liberação")).on_hover_text(tr("Pedidos de mudança (ECR), avisos de mudança (ECN) e o pacote de liberação com STEP, PDF, DXF e lista de peças.")).clicked() {
                self.abrir_liberacao(0);
            }
            if ui.button(tr("📄 Estrutura CSV")).clicked() {
                if let Some(path) = crate::dialogo_dono::novo().add_filter("CSV", &["csv"]).set_file_name("estrutura.csv").save_file() {
                    if let Err(e) = self.project.as_ref().unwrap().export_csv(&path) {
                        self.toast(e.to_string(), true);
                    }
                }
            }
        });

        self.painel_pn(ui);
        let Some(sel) = self.project_sel else { return };
        let Ok(e) = self.project.as_ref().unwrap().entry(sel).cloned() else { return };
        ui.separator();
        ui.label(RichText::new(format!("{} — {}", e.pn, e.name)).strong());
        self.painel_onde_usado(ui, sel);
        if !e.description.is_empty() {
            ui.label(&e.description);
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Abrir")).clicked() {
                self.open_entry(sel, None);
            }
            let (rotulo, frase, passos) = estado_doc::LIBERAR;
            if estado_doc::botao(ui, e.dirty_since_release(), "liberar_revisao", rotulo, frase, passos).clicked() {
                self.release_dialog = Some((sel, String::new()));
            }
            let (rotulo, frase, passos) = estado_doc::COMPARAR;
            if estado_doc::botao(ui, !e.revisions.is_empty(), "comparar", rotulo, frase, passos).clicked() {
                self.comparar_com_revisao(sel);
            }
            if ui.button(tr("Duplicar")).clicked() {
                if let Err(err) = self.project.as_mut().unwrap().duplicate(sel) {
                    self.toast(err.to_string(), true);
                }
            }
            self.botoes_de_transicao(ui, sel);
        });
        self.comparacao_ui(ui, sel);
        egui::CollapsingHeader::new(format!("Revisões ({})", e.revisions.len())).default_open(true).show(ui, |ui| {
            for r in e.revisions.iter().rev() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Rev {}", r.label)).strong());
                    ui.label(RichText::new(&r.comment).weak());
                    if ui.small_button(tr("abrir 🔒")).on_hover_text(tr("Abrir congelada (somente leitura)")).clicked() {
                        self.open_entry(sel, Some((r.hash.clone(), r.label.clone())));
                    }
                });
            }
        });
        let mut restaurar: Option<usize> = None;
        egui::CollapsingHeader::new(format!("Versões ({})", e.versions.len())).show(ui, |ui| {
            for (i, v) in e.versions.iter().enumerate().rev().take(30) {
                ui.horizontal(|ui| {
                    ui.label(format!("v{}", i + 1));
                    let mut linha = format!("{} · {}", v.note, &v.hash[..8]);
                    if !v.author.is_empty() {
                        linha += &format!(" · {}", v.author);
                    }
                    let r = ui.label(RichText::new(linha).weak());
                    if !v.comment.is_empty() {
                        r.on_hover_text(&v.comment);
                    }
                    self.menu_versao(ui, sel, i + 1, e.versions.len(), &mut restaurar);
                });
            }
        });
        self.secao_ramos(ui, sel);
        self.secao_qualidade(ui, sel);
        self.secao_visualizador(ui, sel);
        if let Some(n) = restaurar {
            let reabrir = self.open.entry == Some(sel);
            match self.project.as_mut().unwrap().restaurar_versao(sel, n, "") {
                Ok(()) => {
                    self.toast(format!("Versão v{n} restaurada como versão nova"), false);
                    if reabrir {
                        self.open_entry(sel, None);
                    }
                }
                Err(err) => self.toast(err.to_string(), true),
            }
        }
    }

    /// B601: o que o comando aberto espera da pessoa, na faixa única; o filete e o chanfro falam de
    /// arestas, a casca e afins de faces.
    fn propor_instrucao(&self, ui: &egui::Ui) {
        let Some(id) = self.session.as_ref().map(|x| x.id) else { return };
        let Some(k) = self.open.doc.feature(id).map(|f| &f.kind) else { return };
        let ctx = ui.ctx();
        let texto = match k {
            FeatureKind::Fillet(o) | FeatureKind::Chamfer(o) => match &o.edges {
                EdgeSel::Edges(lista) => crate::faixa_instrucao::arestas(lista.len()),
                _ => return,
            },
            k if crate::feat_ui::wants_faces(k) && !crate::entradas::clique_vai_para_plano(ctx, id, k) => crate::faixa_instrucao::faces(crate::feat_ui::face_marks(k).len()),
            _ => return,
        };
        let cor = crate::theme::accent(ui.visuals());
        crate::faixa_instrucao::propor(ctx, crate::faixa_instrucao::Prioridade::Instrucao, texto, Some(cor));
    }

    /// Status em uma linha sobre o modelo, sem painel.
    fn viewport(&mut self, root: &mut egui::Ui, frame: &eframe::Frame) {
        let ctx = root.ctx().clone();
        let peca = match self.open.doc.appearance {
            Some(a) if a.color != crate::theme::PECA_PADRAO => a.color,
            _ => crate::theme::piece_colors().0.unwrap_or(crate::theme::PECA_PADRAO),
        };
        crate::estilo::definir_cena(self.settings.bg_top, self.settings.bg_bottom, peca, self.settings.intensidade_selecao);
        self.arvore_com_roda = ctx.input(|i| i.pointer.latest_pos()).is_some_and(|p| self.arvore.conteudo.contains(p)) && self.arvore.transborda();
        egui::CentralPanel::no_frame().show(root, |ui| {
            let rect = ui.max_rect();
            let resp = ui.allocate_rect(rect, egui::Sense::click_and_drag());
            let arvore_com_roda = self.arvore_com_roda;
            self.propor_instrucao(ui);
            let Some(vp) = self.viewport.as_mut() else {
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "Viewport requer wgpu", egui::FontId::proportional(16.), Color32::WHITE);
                crate::faixa_instrucao::mostrar(ui, rect);
                return;
            };

            // navegação
            let (shift, ctrl, scroll, ppp, right_down, left_down) = ctx.input(|i| {
                (i.modifiers.shift, i.modifiers.command, i.smooth_scroll_delta.y, i.pixels_per_point, i.pointer.secondary_down(), i.pointer.primary_down())
            });
            // roda de comandos aberta: a câmera fica parada, a rolagem e o mouse são dela
            let roda_aberta = self.roda.aberta();
            let scroll = if arvore_com_roda || roda_aberta || crate::forma_ui::roda_no_raio(&self.forma) { 0. } else { scroll };
            // B95: Alt + roda percorre o que está sob o ponteiro em vez de dar zoom
            let alt_roda = ctx.input(|i| i.modifiers.alt) && resp.hovered() && !ctrl;
            let passo_ciclo = if alt_roda { self.selecao_ciclo.roda(scroll) } else { 0 } + std::mem::take(&mut self.selecao_extra.avancar);
            let scroll = if alt_roda { 0. } else { scroll };
            let delta = if roda_aberta { egui::Vec2::ZERO } else { resp.drag_delta() };
            let (left, mid, right) = (
                !roda_aberta && resp.dragged_by(egui::PointerButton::Primary),
                !roda_aberta && resp.dragged_by(egui::PointerButton::Middle),
                !roda_aberta && resp.dragged_by(egui::PointerButton::Secondary),
            );
            let sketching = self.sketch.is_some();
            // (girar, mover, zoom arrastando) conforme o estilo de navegação escolhido
            // Ctrl + arrastar com o esquerdo = seleção em caixa (fora do sketch)
            if resp.drag_started_by(egui::PointerButton::Primary) && (ctrl || self.settings.box_mode > 0 || self.selecao_extra.laco_ligado || crate::asm_conjunto::cerca_ligada(&self.asm)) && !sketching {
                self.box_start = ctx.input(|i| i.pointer.press_origin());
            }
            let boxing = self.box_start.is_some();
            let left = left && !boxing;
            // B440: o perfil só escolhe a ação; a movimentação abaixo é a mesma em todos
            let gesto = crate::nav_perfil::Gesto { esq: left, meio: mid, dir: right, esq_preso: left_down, dir_preso: right_down, shift, ctrl, sketch: sketching };
            let acao = crate::nav_perfil::acao(self.settings.nav, gesto);
            use crate::nav_perfil::Acao;
            let (orbit, pan, zoom_drag) = (acao == Acao::Girar, acao == Acao::Mover, acao == Acao::Zoom);
            if pan || orbit || zoom_drag || (resp.hovered() && scroll != 0.) {
                vp.stop_anim();
            }
            if ((pan || orbit || zoom_drag) && delta != egui::Vec2::ZERO) || (resp.hovered() && scroll != 0.) {
                vp.navegou();
            }
            if (pan || orbit || zoom_drag) && delta != egui::Vec2::ZERO {
                crate::curso::anotar(if pan { "mover_vista" } else if orbit { "girar" } else { "zoom" });
            }
            if pan {
                let (r, u) = vp.camera.basis();
                let k = vp.camera.dist * 0.0012;
                vp.camera.target += (-r * delta.x + u * delta.y) * k;
            } else if zoom_drag {
                vp.camera.dist = (vp.camera.dist * (delta.y * 0.01).exp()).clamp(0.5, 1e6);
            } else if orbit {
                vp.camera.girar(delta.x, delta.y, !self.settings.orbita_limitada);
            }
            // B321: sem nada em foco, setas giram, Shift+setas movem e Page Up/Down aproximam a vista
            // B449: com a árvore em foco, ↑ e ↓ são dela (← e → continuam girando a vista)
            if self.sketch.is_none() && !ctx.egui_wants_keyboard_input() {
                let mut t = ctx.input(crate::teclado::Teclas::ler);
                if crate::teclado::arvore_ativa(&ctx) {
                    t.cima = false;
                    t.baixo = false;
                }
                if let Some(m) = crate::teclado::movimento(t) {
                    vp.stop_anim();
                    vp.navegou();
                    crate::teclado::aplicar(&mut vp.camera, m, !self.settings.orbita_limitada);
                }
            }
            // B17: a roda também vale enquanto uma alça 3D é arrastada (o passo do arrasto segue o zoom)
            let ponteiro_na_vista = ctx.input(|i| i.pointer.latest_pos()).filter(|p| rect.contains(*p));
            let arrastando_alca = ctx.dragged_id().is_some_and(|id| id != resp.id) && ponteiro_na_vista.is_some();
            if (resp.hovered() || arrastando_alca) && scroll != 0. {
                let inv = crate::nav_perfil::roda_invertida(self.settings.nav, self.settings.invert_zoom);
                let sc = if inv { scroll } else { -scroll };
                let nova = (vp.camera.dist * (sc * 0.0015).exp()).clamp(0.5, 1e6);
                crate::curso::anotar("zoom");
                match ponteiro_na_vista {
                    // pivô sob o cursor: o ponto apontado fica parado enquanto a vista aproxima
                    Some(p) if self.settings.zoom_no_cursor => vp.camera.zoom_em_ponto(rect, p, nova),
                    _ => vp.camera.dist = nova,
                }
            }
            // B322: mouse 3D. Sem aparelho nada chega e a câmera não muda.
            if self.settings.mouse3d.ativo {
                self.mouse3d.iniciar(&ctx);
                self.mouse3d.drenar();
                let mov = self.settings.mouse3d.processar(self.mouse3d.bruto());
                // na montagem, com uma peça escolhida, o aparelho move a peça (um desfazer por gesto)
                let peca = if self.settings.mouse3d.mover_peca { self.asm.as_ref().and_then(|st| st.sel) } else { None };
                let dt = ctx.input(|i| i.stable_dt);
                match (peca, crate::mouse3d::movimento_da_peca(&vp.camera, &mov, dt)) {
                    (Some(id), Some((t, w))) => {
                        let st = self.asm.as_mut().unwrap();
                        if let Some(pl) = st.asm.node(id).map(|n| n.placement) {
                            if !self.mouse3d.movendo_peca {
                                st.push_undo();
                                self.mouse3d.movendo_peca = true;
                            }
                            if let Some(n) = st.asm.node_mut(id) {
                                n.placement = pl.moved(t, w, pl.origin);
                            }
                            if st.respect {
                                st.solve();
                            }
                            st.dirty = true;
                            ctx.request_repaint();
                        }
                    }
                    _ if !mov.parado() => {
                        self.mouse3d.movendo_peca = false;
                        vp.stop_anim();
                        vp.navegou();
                        crate::mouse3d::aplicar_na_camera(&mut vp.camera, &mov, dt);
                        ctx.request_repaint();
                    }
                    _ => self.mouse3d.movendo_peca = false,
                }
                for b in self.mouse3d.botoes_novos() {
                    match crate::mouse3d::disparo_do_botao(&self.settings.mouse3d, b) {
                        crate::mouse3d::Disparo::Comando(a) => self.mouse3d.acoes.push(a),
                        crate::mouse3d::Disparo::Vista(v) => {
                            if !v.aplicar(&mut vp.camera) {
                                self.fit_pending = true;
                            }
                        }
                    }
                }
            }
            // duplo clique numa forma livre abre a forma, e não ajusta a vista
            let forma_clicada = if resp.double_clicked() && self.sketch.is_none() && self.session.is_none() {
                self.result.as_ref().zip(resp.interact_pointer_pos()).and_then(|(r, m)| crate::forma_ui::forma_sob_o_mouse(r, &vp.camera, rect, m))
            } else {
                None
            };
            if let Some(id) = forma_clicada {
                self.open_pending = Some(id);
            }
            // B448: duplo clique na seta de uma nota abre a nota, não ajusta a vista
            let na_seta = resp.interact_pointer_pos().and_then(|q| crate::pmi_setas::seta_em(ctx.cumulative_frame_nr(), q)).is_some();
            if (resp.double_clicked() && self.sketch.is_none() && !self.corte3d.medir && self.hover_pick.is_none() && forma_clicada.is_none() && !na_seta) || self.fit_pending {
                if let Some(b) = vp.bounds {
                    let before = vp.camera;
                    vp.camera.fit(b);
                    demo_camera(&mut vp.camera);
                    vp.animate_from(before);
                    self.fit_pending = false;
                }
            }
            // B542: duplo clique no botão do meio define o centro da órbita no ponto sob o cursor
            if resp.double_clicked_by(egui::PointerButton::Middle) && self.sketch.is_none() {
                if let Some(q) = self.hover_pick.and_then(|p| p.ponto_3d(self.result.as_ref())) {
                    let before = vp.camera;
                    vp.camera.centrar_orbita(Vec3::from(q));
                    vp.animate_from(before);
                    self.toasts.push((tr("Órbita centrada no ponto escolhido").into(), 0., false));
                }
            }
            // reenquadra ao abrir um comando, se o modelo não couber na tela
            if std::mem::take(&mut self.reframe_pending) {
                if let Some((lo, hi)) = vp.bounds {
                    let inside = (0..8).all(|c| {
                        let q = Vec3::new(if c & 1 == 0 { lo.x } else { hi.x }, if c & 2 == 0 { lo.y } else { hi.y }, if c & 4 == 0 { lo.z } else { hi.z });
                        vp.camera.project(rect, q).is_some_and(|p| rect.shrink(20.).contains(p))
                    });
                    let tiny = vp.camera.project(rect, lo).zip(vp.camera.project(rect, hi)).is_some_and(|(a, b)| (a - b).length() < rect.width().min(rect.height()) * 0.15);
                    if !inside || tiny {
                        let before = vp.camera;
                        vp.camera.fit((lo, hi));
                        vp.animate_from(before);
                    }
                }
            }
            if vp.step_anim() {
                vp.navegou();
                ctx.request_repaint();
            }
            if let Some(g) = crate::desempenho::giro_automatico() {
                vp.camera.yaw += g.to_radians();
                vp.navegou();
                ctx.request_repaint();
            }

            if let Some(rs) = frame.wgpu_render_state() {
                let size = [(rect.width() * ppp) as u32, (rect.height() * ppp) as u32];
                crate::demo_polimento::giro(&ctx, vp);
                let mut style = self.settings.style();
                // B601: o render mostra a peça sem as arestas pretas do desenho de trabalho
                if crate::render_ui::aberto() && style.mode == crate::render::DisplayMode::SombreadoArestas {
                    style.mode = crate::render::DisplayMode::Sombreado;
                }
                // entrar ou sair de um modo de cena limpa refaz a cena
                let limpa = matches!(self.settings.bench, crate::settings::Bench::Cam | crate::settings::Bench::Simulacao) || crate::render_ui::aberto() || crate::simulacao_ui::aberto() || crate::escoamento_ui::aberto();
                let id_limpa = egui::Id::new("cena_limpa");
                if ctx.data(|d| d.get_temp::<bool>(id_limpa)) != Some(limpa) {
                    ctx.data_mut(|d| d.insert_temp(id_limpa, limpa));
                    self.scene_dirty = true;
                }
                style.ppp = ui.ctx().pixels_per_point();
                style.navegando = vp.navegando();
                style.mapa = crate::sup_inclinacao::escala_do_mapa(&self.settings, &ctx.global_style().visuals).map(|e| e.gpu()).or_else(|| crate::sup_qualidade::mapa_das_listras(&self.settings));
                // B06: corte de seção para ver a parede da casca aberta
                let casca = self.session.as_ref().and_then(|s| self.open.doc.feature(s.id)).is_some_and(|f| matches!(f.kind, FeatureKind::Shell(_)));
                if casca && ctx.data(|d| d.get_temp::<bool>(crate::previa::chave_secao())).unwrap_or(false) {
                    style.secao = vp.bounds.map(|b| crate::previa::plano_de_secao(b, vp.camera.eye()));
                }
                // B274: corte no plano do sketch em edição, só para ver
                if let Some(p) = self.sketch.as_ref().and_then(|e| e.plano_de_corte(vp.camera.eye())) {
                    style.secao = Some(p);
                }
                // B180: plano de corte dinâmico das análises de superfície
                if let Some(p) = crate::sup_qualidade::plano(&self.settings, vp.bounds) {
                    style.secao = Some(p);
                }
                if style.simplificar && style.navegando {
                    // volta à qualidade total quando a câmera para: um redesenho logo depois da pausa
                    ctx.request_repaint_after(crate::render::PAUSA_NAVEGACAO + std::time::Duration::from_millis(20));
                }
                crate::desempenho::marca("vp_navegacao");
                // B182: luz, fundo, chão e reflexo da cena de apresentação
                if let Some(e) = crate::cena_ui::no_estilo(&self.open.doc, &mut style, vp, rs) {
                    self.toasts.push((e, 0., true));
                }
                if self.open.doc.cena.is_none() {
                    self.settings.acabamento.na_vista(&mut style.cena, &vp.camera);
                }
                // B601: com as peças explodidas, a sombra projetada cai longe de quem a fez e parece
                // um desenho solto na base; fica só a sombra de contato
                if self.asm.as_ref().is_some_and(|a| self.settings.bench == crate::settings::Bench::Montagem && !a.live.offsets.is_empty()) {
                    style.efeitos.sombra = false;
                }
                corte3d_app::no_quadro(&mut self.corte3d, vp, rs, &mut style, &ctx, &self.open.doc, self.result.as_ref());
                let tex = vp.render(rs, size, style);
                crate::desempenho::marca("vp_render_cpu");
                if let Some(m) = vp.aviso_efeitos.take() {
                    self.toasts.push((m, 0., false));
                }
                crate::desempenho::esperar_placa(&rs.device);
                if vp.inst.subindo {
                    ui.ctx().request_repaint();
                }
                crate::medir_quadros::valor("tris_copias", vp.inst.contagem.triangulos as f64);
                crate::medir_quadros::valor("bytes_copias", vp.inst.contagem.bytes_placa as f64);
                ui.painter().image(tex, rect, egui::Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.)), Color32::WHITE);
            }

            // texto legível sobre o fundo (claro ou escuro)
            let lum = |c: [u8; 3]| 0.3 * c[0] as f32 + 0.59 * c[1] as f32 + 0.11 * c[2] as f32;
            let light_bg = lum(self.settings.bg_bottom) > 140.;
            let ink = if light_bg { Color32::from_black_alpha(170) } else { Color32::from_white_alpha(150) };

            // rótulos dos planos
            let limpa = matches!(self.settings.bench, crate::settings::Bench::Cam | crate::settings::Bench::Simulacao) || crate::render_ui::aberto() || crate::simulacao_ui::aberto() || crate::escoamento_ui::aberto();
            if let (Some(r), true) = (&self.result, self.settings.filter.rotulos && !limpa) {
                // só os planos visíveis agora (o resultado traz também os ocultos)
                let d = &self.open.doc;
                let flt = &self.settings.filter;
                let env = self.hidden_env;
                let shown = |hidden: bool| hidden == env;
                for p in &r.planes {
                    let (vis, name) = match p.id {
                        Some(id) => match d.reference(id) {
                            Some(rf) => (flt.planos_ref && shown(!d.ref_shown(rf)), rf.name.clone()),
                            None => (false, String::new()),
                        },
                        None => (flt.planos_origem && d.origin_visible && !env, p.name.clone()),
                    };
                    // B571: o nome aparece com o plano sob o mouse ou escolhido
                    let ele = crate::picking::Pick::Plane(match p.id {
                        Some(id) => PlaneRef::Datum(id),
                        None => PlaneRef::Origin(match p.name.as_str() {
                            "XY" => OriginPlane::XY,
                            "XZ" => OriginPlane::XZ,
                            _ => OriginPlane::YZ,
                        }),
                    });
                    let em_foco = self.hover_pick == Some(ele) || self.picks.contains(&ele) || p.id.is_some_and(|i| self.hover_item == Some(i) || self.sel == Sel::Ref(i));
                    if !vis || !em_foco {
                        continue;
                    }
                    let f = &p.frame;
                    let at = Vec3::from(f.origin.map(|v| v as f32));
                    let size = 2. * crate::origem3d::meia_atual(crate::picking::plane_size(r) * if p.id.is_some() { 0.45 } else { 0.5 });
                    let corner = at + (Vec3::from(f.x.map(|v| v as f32)) + Vec3::from(f.y().map(|v| v as f32))) * size * 0.45;
                    if let Some(pos) = vp.project(rect, corner) {
                        ui.painter().text(pos, egui::Align2::LEFT_BOTTOM, &name, egui::FontId::proportional(crate::acessibilidade::fonte_3d(11.)), ink);
                    }
                }
            }

            // B571: os eixos da origem levam X, Y e Z nas pontas
            if let Some(r) = self.result.as_ref().filter(|_| self.settings.filter.eixos && self.open.doc.origin_visible && !limpa) {
                let h = crate::origem3d::meia_atual(crate::picking::plane_size(r) * 0.5) * 0.55;
                let cor = crate::estilo::cor32(crate::estilo::atual().referencia.cor);
                for (eixo, nome) in [(Vec3::X, "X"), (Vec3::Y, "Y"), (Vec3::Z, "Z")] {
                    if let Some(pos) = vp.project(rect, eixo * h) {
                        ui.painter_at(rect).text(pos + egui::vec2(4., -2.), egui::Align2::LEFT_BOTTOM, nome, egui::FontId::proportional(crate::acessibilidade::fonte_3d(11.)), cor);
                    }
                }
            }

            crate::st_ui::draw_falhas(ui, rect, &vp, &self.st_falhas);
            crate::st_cantos_ui::draw(ui, rect, &vp, &self.st_cantos, &mut self.st_cantos_sel);
            crate::st_limite_ui::draw(ui, rect, &vp);

            // rótulos de pontos e curvas de referência
            if let (Some(r), true) = (&self.result, self.settings.filter.rotulos) {
                let d = &self.open.doc;
                // B407: geometria ligada só leva rótulo (curto) quando selecionada
                // B571: só o que está sob o mouse ou escolhido leva o nome
                let vis = |id: Id| {
                    let escolhido = self.sel == Sel::Ref(id) || self.multi.borrow().contains(&id);
                    let em_foco = escolhido || self.hover_item == Some(id) || self.hover_pick == Some(crate::picking::Pick::Geo(id));
                    d.reference(id).filter(|rf| em_foco && d.ref_shown(rf) != self.hidden_env).and_then(|rf| crate::rotulo_ligado::rotulo_3d(d, rf, escolhido))
                };
                for p in &r.points {
                    let Some(name) = vis(p.id).filter(|_| self.settings.filter.pontos) else { continue };
                    if let Some(pos) = vp.project(rect, Vec3::from(p.p.map(|v| v as f32))) {
                        ui.painter().text(pos + egui::vec2(6., -4.), egui::Align2::LEFT_BOTTOM, &name, egui::FontId::proportional(crate::acessibilidade::fonte_3d(11.)), ink);
                    }
                }
                for c in &r.curves {
                    let Some(name) = vis(c.id).filter(|_| self.settings.filter.planos_ref) else { continue };
                    if c.pts.is_empty() {
                        continue;
                    }
                    let m = c.pts[c.pts.len() / 2];
                    if let Some(pos) = vp.project(rect, Vec3::from(m.map(|v| v as f32))) {
                        ui.painter().text(pos + egui::vec2(6., -4.), egui::Align2::LEFT_BOTTOM, &name, egui::FontId::proportional(crate::acessibilidade::fonte_3d(11.)), ink);
                    }
                }
            }

            crate::desempenho::marca("vp_rotulos");
            crate::chapa_estado::selo(ui, rect, &self.open.doc);
            let cam = vp.camera;
            // comando em edição: entradas realçadas com o papel de cada uma
            if let (Some(r), Some(sid)) = (&self.result, self.session.as_ref().map(|x| x.id)) {
                crate::roles::draw(ui, &self.open.doc, r, &cam, rect, sid);
            }
            // símbolos dos pontos em tamanho fixo na tela (estilo das configurações / do elemento)
            if let Some(r) = &self.result {
                scene::draw_points(
                    &ui.painter_at(rect),
                    &self.open.doc,
                    r,
                    &cam,
                    rect,
                    self.settings.point_style,
                    self.settings.point_size,
                    &self.settings.filter,
                    self.hidden_env,
                    self.sketch.as_ref().map(|e| e.feature),
                    self.hover_item,
                    &self.sel,
                );
            }
            // estado da vista no canto superior esquerdo
            // B434: projeção e modo de exibição estão na barra de baixo; aqui só o aviso do ambiente de ocultos
            if self.hidden_env {
                ui.painter().text(rect.center_top() + egui::vec2(0., 8.), egui::Align2::CENTER_TOP, tr("AMBIENTE DE OCULTOS"), egui::FontId::proportional(crate::acessibilidade::fonte_3d(12.)), Color32::from_rgb(255, 190, 80));
            }
            if self.hidden_env {
                ui.painter().rect_stroke(rect.shrink(2.), 0., egui::Stroke::new(3., Color32::from_rgb(255, 170, 60)), egui::StrokeKind::Inside);
            }

            if !fenkra_kernel::AVAILABLE {
                ui.painter().text(
                    rect.center_top() + egui::vec2(0., 40.),
                    egui::Align2::CENTER_TOP,
                    "Kernel geométrico indisponível — compile com o OpenCASCADE instalado para ver os sólidos",
                    egui::FontId::proportional(crate::acessibilidade::fonte_3d(14.)),
                    Color32::from_rgb(255, 180, 90),
                );
            }
            // cubo de vistas no canto superior direito
            // B434: cubo pequeno no canto, o único elemento sobre a área 3D
            // B438: o cubo é também o compasso, que se arrasta para a peça
            if let Some(dir) = crate::compasso::canto(self, ui, rect, &cam) {
                self.view_choice = Some(dir);
            }
            if self.sketch.is_some() {
                crate::sketch_ui::overlay(self, ui, rect, &resp, cam);
            } else if let Some(r) = &self.result {
                // comandos que escolhem faces da própria peça continuam clicando no que veem
                let aberto = self.session.as_ref().map(|x| x.id);
                let escolhe_faces = aberto.and_then(|id| self.open.doc.feature(id)).is_some_and(|f| crate::feat_ui::wants_faces(&f.kind));
                // B95: o comando aberto manda no filtro enquanto durar; a barra volta sozinha ao fechar
                let temp = aberto.and_then(|id| self.open.doc.feature(id)).and_then(|f| crate::selecao::tipos_do_comando(&f.kind));
                let filt = crate::picking::Filter {
                    faces: temp.map_or(self.settings.sel_faces, |t| t.faces),
                    edges: temp.map_or(self.settings.sel_edges, |t| t.arestas),
                    vertices: temp.map_or(self.settings.sel_vertices, |t| t.vertices),
                    planes: true,
                    hidden_env: self.hidden_env,
                    exclude_sketch: None,
                    fantasma: aberto.filter(|_| !escolhe_faces),
                    planos_origem: self.settings.filter.planos_origem,
                    planos_ref: self.settings.filter.planos_ref,
                };
                // sem mouse na medição: a seleção no meio da vista dá o custo de passar o mouse
                if crate::medir_quadros::ativo() && crate::partida::quadros() % 25 == 0 {
                    let caixas = self.asm.as_ref().filter(|_| self.in_asm()).map(|s| s.caixas.as_slice());
                    crate::medir_quadros::fase("pick_caixas", || crate::picking::pick_com_caixas(r, &self.open.doc, &cam, rect, rect.center(), &filt, caixas));
                }
                let dragging = resp.dragged();
                let quadro = ctx.cumulative_frame_nr();
                self.hover_pick = match (resp.hover_pos(), dragging) {
                    // B611: a régua na face cortada toma o clique
                    _ if self.corte3d.medir => None,
                    // B448: a seta de uma nota fica à frente do modelo no teste de clique
                    (Some(h), false) if crate::pmi_setas::seta_em(quadro, h).is_some() => None,
                    (Some(h), false) => {
                        let doc = &self.open.doc;
                        let outro = self.selecao_ciclo.escolher(h, passo_ciclo, || crate::picking::pilha_de_faces(r, doc, &cam, rect, h, &filt));
                        if let (Some(_), Some((i, n))) = (outro, self.selecao_ciclo.posicao()) {
                            let cor = ui.visuals().text_color();
                            ui.painter().text(h + egui::vec2(14., 18.), egui::Align2::LEFT_TOP, format!("{i}/{n}  {}", tr("Alt + roda: selecionar outro")), egui::FontId::proportional(crate::acessibilidade::fonte_3d(12.)), cor);
                        }
                        let caixas = self.asm.as_ref().filter(|_| self.in_asm()).map(|s| s.caixas.as_slice());
                        // B59: ao criar sketch, planos vêm antes das faces
                        let plano = if self.sketch_wait_plane { crate::picking::plano_primeiro(r, doc, &cam, rect, h, &filt) } else { None };
                        outro.or(plano).or_else(|| crate::picking::pick_com_caixas(r, doc, &cam, rect, h, &filt, caixas))
                    }
                    _ => {
                        self.selecao_ciclo.reiniciar();
                        None
                    }
                };
                // filete/chanfro aberto com arestas escolhidas: clicar numa aresta põe/tira do comando
                let edge_cmd = self.session.as_ref().map(|x| x.id).filter(|id| {
                    matches!(self.open.doc.feature(*id).map(|f| &f.kind), Some(FeatureKind::Fillet(o) | FeatureKind::Chamfer(o)) if matches!(o.edges, EdgeSel::Edges(_)))
                });
                // casca/saída/espessura/rosca abertos: clicar numa face a acrescenta ao comando
                let face_cmd = self.session.as_ref().map(|x| x.id).filter(|id| self.open.doc.feature(*id).is_some_and(|f| crate::feat_ui::wants_faces(&f.kind) && !crate::entradas::clique_vai_para_plano(&ctx, *id, &f.kind)));
                // booleana aberta: clicar num corpo o faz de ferramenta (B247)
                let combine_cmd = self.session.as_ref().map(|x| x.id).filter(|id| self.open.doc.feature(*id).is_some_and(|f| crate::entradas::escolhe_corpos(&f.kind)));
                // corte por região aberto: clicar num pedaço troca entre ficar e sair (B277)
                let regiao = self.session.as_ref().map(|x| x.id).zip(resp.hover_pos()).and_then(|(id, h)| crate::sup3d::regiao_sob(r, id, &cam, rect, h).map(|i| (id, i)));
                // B493: extrusão aberta: clicar numa região do esboço a marca ou desmarca
                let regiao_ex = resp.hover_pos().and_then(|h| crate::regioes_ui::regiao_sob(self, &cam, rect, h));
                if regiao.is_some() || regiao_ex.is_some() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                // B520: pincel de aparência; o clique escolhe a origem e depois cada destino
                let pincel = self.pincel_vale();
                if pincel && resp.hovered() {
                    crate::pincel_aparencia::cursor(&ctx, resp.hover_pos(), &self.pincel);
                }
                if pincel && resp.clicked_by(egui::PointerButton::Primary) {
                    let alvo = self.hover_pick.and_then(|p| crate::propriedades_graficas::alvos(&self.open.doc, Sel::None, &[], &[p]).first().copied());
                    if self.pincel.clique_com_aviso(&mut self.open.doc, alvo) == crate::pincel_aparencia::Resultado::Aplicou {
                        self.scene_dirty = true;
                    }
                } else if let (Some((rid, i)), true) = (regiao, resp.clicked_by(egui::PointerButton::Primary)) {
                    crate::sup3d::alternar_regiao(&mut self.open.doc, r, rid, i);
                } else if let (Some((rid, i)), true) = (regiao_ex, resp.clicked_by(egui::PointerButton::Primary)) {
                    if let Some(r) = self.result.as_ref() {
                        crate::regioes_ui::clicar(&mut self.open.doc, r, rid, i);
                    }
                } else if let (Some(Some(sid)), true, Some(crate::picking::Pick::Face { body, face, .. })) = (
                    self.session.as_ref().map(|x| x.id).map(|id| self.open.doc.feature(id).filter(|f| matches!(f.kind, FeatureKind::SmFlangeLoop(_) | FeatureKind::SmFlange(_) | FeatureKind::SmCurveFlange(_))).map(|f| f.id)),
                    resp.clicked_by(egui::PointerButton::Primary),
                    self.hover_pick,
                ) {
                    // B530: laço de abas aberto: clicar numa face pega o contorno inteiro dela (B531: na aba de aresta ou curva também, que vira laço)
                    if let Some(b) = r.bodies.get(body) {
                        if let Some(e) = crate::slots::aresta_externa_da_face(&b.mesh, face) {
                            let m = [b.mesh.edge_mids[e * 3] as f64, b.mesh.edge_mids[e * 3 + 1] as f64, b.mesh.edge_mids[e * 3 + 2] as f64];
                            let key = b.edge_key(e);
                            if let Some(f) = self.open.doc.feature_mut(sid) {
                                crate::slots::face_clicada_na_aba(&mut f.kind, m, key);
                            }
                        }
                    }
                } else if let (Some(fid), true, Some(crate::picking::Pick::Face { point, body, face, .. })) = (face_cmd, resp.clicked_by(egui::PointerButton::Primary), self.hover_pick) {
                    // a mesma face do corpo (pela malha atual) é tirada em vez de repetida
                    let same = |a: [f64; 3], b: [f64; 3]| crate::picking::same_face(r, body, a, b);
                    // referência v2: o picking sabe a face; o resultado sabe o dono e o papel dela
                    let key = r.bodies.get(body).and_then(|b| b.face_key(face));
                    let tira = ctx.input(|i| i.modifiers.shift);
                    if let Some(f) = self.open.doc.feature_mut(fid) {
                        // cordão de solda: Shift+clique só tira a face; sem Shift o clique alterna
                        if !(tira && crate::st_solda_ui::tirar_face(&mut f.kind, point.map(|v| v as f64), same)) {
                            crate::feat_ui::toggle_face(&mut f.kind, point.map(|v| v as f64), key, same);
                        }
                    }
                } else if let (Some(cid), true, Some(crate::picking::Pick::Face { body, .. })) = (combine_cmd, resp.clicked_by(egui::PointerButton::Primary), self.hover_pick) {
                    let coletor = r.bodies.get(body).map(|b| b.collector);
                    if let (Some(col), Some(f)) = (coletor, self.open.doc.feature_mut(cid)) {
                        // B300: o primeiro clique escolhe o alvo, o segundo a ferramenta
                        let papel = crate::entradas::papel_do_clique(&ctx, cid);
                        let mut alvo = f.target;
                        if let Some(dado) = crate::entradas::clique_no_corpo(&mut f.kind, &mut alvo, col, papel) {
                            f.target = alvo;
                            let prox = crate::entradas::depois_do_clique(&f.kind, dado);
                            crate::entradas::definir_papel_do_clique(&ctx, cid, prox);
                        }
                    }
                } else if let (Some(Some(sid)), true, Some(crate::picking::Pick::Edge { mid, body, edge })) = (
                    self.session.as_ref().map(|x| x.id).map(|id| self.open.doc.feature(id).filter(|f| crate::slots::recebe_aresta_clicada(&f.kind)).map(|f| f.id)),
                    resp.clicked_by(egui::PointerButton::Primary),
                    self.hover_pick,
                ) {
                    // aba/bainha aberta: clicar numa aresta troca a aresta da dobra; B514: o laço de abas
                    // soma a aresta (clicar de novo tira) e a aba curva troca a cadeia tangente
                    let m = mid.map(|v| v as f64);
                    let key = r.bodies.get(body).and_then(|b| b.edge_key(edge));
                    let _ = key;
                    if let Some(f) = self.open.doc.feature_mut(sid) {
                        // B560: a aba de arestas é um modo só; a lista soma retas e curvas
                        let clique = crate::aba_arestas::clique(r, body, edge, m, &f.kind);
                        crate::slots::aresta_clicada_lista(&mut f.kind, &clique);
                    }
                } else if let (Some(sid), true) = (
                    self.session.as_ref().map(|x| x.id).filter(|id| crate::sup_spline::editavel(&self.open.doc, *id)),
                    resp.clicked_by(egui::PointerButton::Primary),
                ) {
                    // B291: curva por pontos aberta: cada clique é um ponto
                    if let Some(h) = resp.interact_pointer_pos() {
                        if let Some(p) = crate::sup_spline::ponto_do_clique(self, &cam, rect, h, sid, self.hover_pick) {
                            crate::sup_spline::gravar_ponto(&mut self.open.doc, sid, p);
                        }
                    }
                } else if resp.double_clicked_by(egui::PointerButton::Primary) {
                    // duplo clique numa face abre o comando que a criou
                    let target = match self.hover_pick {
                        Some(crate::picking::Pick::Face { owner, .. }) => Some(owner),
                        Some(crate::picking::Pick::Geo(id) | crate::picking::Pick::Plane(PlaneRef::Datum(id))) => Some(id),
                        Some(crate::picking::Pick::Edge { body, .. } | crate::picking::Pick::Vertex { body, .. }) => crate::picking::surface_of(r, body),
                        Some(crate::picking::Pick::SkCurve { sketch, .. } | crate::picking::Pick::SkPoint { sketch, .. }) => Some(sketch),
                        Some(crate::picking::Pick::CurveVtx { curve, .. }) => Some(curve),
                        _ => None,
                    };
                    // B439: na montagem o documento aberto é a vista composta, e o dono da face é o
                    // componente (um coletor dela), não um comando: sem isto o duplo clique na peça
                    // não a ativava
                    let componente = |id: &Id| self.in_asm() && self.open.doc.collectors.iter().any(|c| c.id == *id);
                    if let Some(id) = target.filter(|id| self.open.doc.feature(*id).is_some() || self.open.doc.reference(*id).is_some() || componente(id)) {
                        if edge_cmd.is_none() {
                            self.open_pending = Some(id);
                        }
                    }
                } else if resp.clicked_by(egui::PointerButton::Primary) {
                    let add = ctx.input(|i| i.modifiers.shift || i.modifiers.command);
                    match (edge_cmd, self.hover_pick) {
                        (Some(fid), Some(crate::picking::Pick::Edge { mid, body, edge })) => {
                            let m = mid.map(|v| v as f64);
                            // referência v2: as duas faces vizinhas da aresta clicada
                            let key = r.bodies.get(body).and_then(|b| b.edge_key(edge));
                            if let Some(FeatureKind::Fillet(o) | FeatureKind::Chamfer(o)) = self.open.doc.feature_mut(fid).map(|f| &mut f.kind) {
                                if let EdgeSel::Edges(list) = &mut o.edges {
                                    let before = list.clone();
                                    let near = |q: &[f64; 3]| (0..3).map(|k| (q[k] - m[k]).powi(2)).sum::<f64>().sqrt() < 0.01;
                                    if let Some(k) = list.iter().position(near) {
                                        list.remove(k);
                                    } else {
                                        list.push(m);
                                    }
                                    let mut carried = carry_keys(&before, &o.keys, list);
                                    if list.len() == before.len() + 1 {
                                        if let Some(last) = carried.last_mut() {
                                            *last = key;
                                        }
                                    }
                                    o.keys = carried;
                                    o.extra.carry_flips(&before, list);
                                }
                            }
                        }
                        // B555: clicar numa face soma as arestas do contorno dela ao filete/chanfro (de novo, tira)
                        (Some(fid), Some(crate::picking::Pick::Face { body, face, .. })) => {
                            if let Some(b) = r.bodies.get(body) {
                                let novas = crate::arestas_face::arestas_da_face(b, face);
                                if let Some(FeatureKind::Fillet(o) | FeatureKind::Chamfer(o)) = self.open.doc.feature_mut(fid).map(|f| &mut f.kind) {
                                    crate::arestas_face::alternar_face(o, &novas);
                                }
                            }
                        }
                        (_, Some(p)) => {
                            // mesmas regras da árvore (B95): Ctrl soma/tira, Shift soma, simples troca
                            let ctrl = ctx.input(|i| i.modifiers.command);
                            let livre = self.session.is_none() && self.sketch.is_none();
                            Self::clique_no_3d(&mut self.picks, &mut self.sel, &self.multi, livre, Some(p), ctrl, add);
                        }
                        (_, None) => {
                            let livre = self.session.is_none() && self.sketch.is_none();
                            Self::clique_no_3d(&mut self.picks, &mut self.sel, &self.multi, livre, None, false, add);
                        }
                    }
                }
                // seleção em caixa: janela (da esquerda p/ a direita) ou cruzada (da direita p/ a esquerda)
                if let (Some(a0), Some(now)) = (self.box_start.filter(|_| !crate::asm_conjunto::cerca_ligada(&self.asm)), ctx.input(|i| i.pointer.latest_pos())) {
                    let b = Rect::from_two_pos(a0, now);
                    let crossing = match self.settings.box_mode {
                        1 => false,
                        2 => true,
                        _ => now.x < a0.x,
                    };
                    // só cores do tema: a janela usa o acento e a cruzada a cor de "ok" (B319)
                    let (fill, stroke) = {
                        let cor = if crossing { crate::theme::st_ok() } else { crate::theme::accent(ui.visuals()) };
                        (crate::theme::com_alfa(cor, 40), egui::Stroke::new(1.2, cor))
                    };
                    let laco = self.selecao_extra.laco_ligado;
                    if laco {
                        // B95: laço à mão livre; fecha sozinho entre o último ponto e o primeiro
                        if self.selecao_extra.laco.is_empty() {
                            self.selecao_extra.laco.push(a0);
                        }
                        self.selecao_extra.ponto(now);
                        let mut linha = self.selecao_extra.laco.clone();
                        linha.push(a0);
                        ui.painter().add(egui::Shape::line(linha, stroke));
                    } else {
                        ui.painter().rect_filled(b, 0., fill);
                    }
                    if laco {
                    } else if crossing {
                        let pts = [b.left_top(), b.right_top(), b.right_bottom(), b.left_bottom(), b.left_top()];
                        for w in pts.windows(2) {
                            ui.painter().extend(egui::Shape::dashed_line(&[w[0], w[1]], stroke, 6., 4.));
                        }
                    } else {
                        ui.painter().rect_stroke(b, 0., stroke, egui::StrokeKind::Middle);
                    }
                    ui.painter().text(now + egui::vec2(10., 10.), egui::Align2::LEFT_TOP, if crossing { "cruzada (toca)" } else { "janela (inteiro dentro)" }, egui::FontId::proportional(crate::acessibilidade::fonte_3d(11.)), stroke.color);
                    if !ctx.input(|i| i.pointer.primary_down()) {
                        let mut got = if laco {
                            crate::picking::laco_select(r, &self.open.doc, &cam, rect, &self.selecao_extra.laco, crossing, &filt)
                        } else {
                            crate::picking::box_select(r, &self.open.doc, &cam, rect, b, crossing, &filt)
                        };
                        self.selecao_extra.laco.clear();
                        if !ctx.input(|i| i.modifiers.shift) {
                            self.picks.clear();
                            Self::soltar_arvore(&mut self.sel, &self.multi, self.session.is_none() && self.sketch.is_none());
                        }
                        got.retain(|p| !self.picks.contains(p));
                        let n = got.len();
                        self.picks.extend(got);
                        self.box_start = None;
                        self.toasts.push((format!("{n} elemento(s) na seleção"), 0., false));
                    }
                }
                // botão direito (sem arrastar) no 3D: menu do elemento sob o mouse
                if resp.secondary_clicked() {
                    self.ctx_pick = self.hover_pick;
                }
                // (na montagem a cena é a composição das peças: o menu do 3D é o da montagem)
                if !self.in_asm() {
                    let mut acts: Vec<TreeAction> = vec![];
                    let target = self.ctx_pick;
                    resp.context_menu(|ui| {
                        crate::acabamento_ui::menu(ui);
                        self.viewport_menu(ui, r, target, &mut acts)
                    });
                    self.ctx_actions.extend(acts);
                } else {
                    // montagem: restrições possíveis entre as seleções e ações do componente
                    let target = self.ctx_pick;
                    let mut act = None;
                    resp.context_menu(|ui| {
                        crate::acabamento_ui::menu(ui);
                        act = crate::asm_ui::viewport_menu(self, ui, target)
                    });
                    if let (Some(x), Some(st)) = (act, self.asm.as_mut()) {
                        st.ctx_act = Some(x);
                    }
                }
                let painter = ui.painter_at(rect);
                for p in &self.picks {
                    crate::picking::draw(&painter, r, &cam, rect, p, true);
                }
                crate::caixa_selecao::desenhar_realce(&ctx, &painter, r, &cam, rect);
                if let Some(h) = self.hover_pick {
                    if !self.picks.contains(&h) {
                        crate::picking::draw(&painter, r, &cam, rect, &h, false);
                    }
                    // B571: pré-seleção com o nome junto do cursor
                    if let Some(m) = resp.hover_pos().filter(|_| !resp.dragged()) {
                        crate::origem3d::nome_no_cursor(ui, rect, m, &h.label(&self.open.doc));
                    }
                }
                if !self.picks.is_empty() {
                    let n = self.picks.len();
                    let txt = if n == 1 { self.picks[0].label(&self.open.doc) } else { format!("{n} {}", tr("itens selecionados")) };
                    ui.painter().text(rect.center_bottom() + egui::vec2(0., -32.), egui::Align2::CENTER_BOTTOM, format!("{} {txt}  ·  {}", tr("Seleção:"), tr("Esc limpa")), egui::FontId::proportional(crate::acessibilidade::fonte_3d(12.)), ui.visuals().text_color());
                }
            }
            if self.sketch.is_none() {
                crate::medir_ui::overlay(self, ui, rect, &cam);
                self.corte3d_na_vista(ui, rect, &cam, &resp);
                crate::pmi_ui::overlay(self, ui, rect, &cam);
                crate::asm_ui::context_overlay(self, ui, rect, &cam);
                crate::asm_cmd::overlay(self, ui, rect, &cam);
                crate::asm_limites::overlay(self, ui, rect, &cam);
                crate::asm_exibicao::overlay(self, ui, rect, &cam);
                crate::asm_ui::fasteners_overlay(self, ui, rect, &cam);
                crate::asm_ui::fasteners_handles(self, ui, rect, &cam);
                crate::engrenagens_ui::overlay(self, ui, rect, &cam);
                crate::transmissao_ui::overlay(self, ui, rect, &cam);
                crate::eixo_ui::alcas(self, ui, rect, &cam);
                crate::biblioteca_ui::candidatos_overlay(self, ui, rect, &cam);
                crate::reparo_ui::overlay(self, ui, rect, &cam);
                crate::biblioteca_ui::overlay(self, ui, rect, &cam);
                crate::asm_inserir::overlay(self, ui, rect, &cam);
                crate::asm_repeticao::overlay(self, ui, rect, &cam);
                crate::asm_fixadores::overlay(self, ui, rect, &cam);
                crate::asm_conjunto::overlay(self, ui, rect, &cam);
                crate::asm_conjunto::clique_nas_marcas(self, &ctx, ui.layer_id(), rect, &cam);
                if let (true, Some(a0), Some(now)) = (crate::asm_conjunto::cerca_ligada(&self.asm), self.box_start, ctx.input(|i| i.pointer.latest_pos())) {
                    let b = Rect::from_two_pos(a0, now);
                    crate::asm_conjunto::desenhar_cerca(ui, b);
                    if !ctx.input(|i| i.pointer.primary_down()) {
                        self.box_start = None;
                        crate::asm_conjunto::fechar_cerca(self, b, rect, &cam);
                    }
                }
                crate::asm_encaixe::overlay(self, ui, rect, &cam);
                crate::asm_chaveta::overlay(self, ui, rect, &cam);
                crate::feat_ui::bend_overlay(self, ui, rect, &cam);
                if let Some(r) = self.result.as_ref().filter(|_| !self.in_asm()) {
                    crate::chapa_fab_ui::overlay_inviaveis(ui, rect, &cam, r);
                }
                // B304: glifos da ordem de dobra com a janela de chapa aberta
                if self.sheet_open && !self.in_asm() {
                    crate::chapa_anim_ui::glifos(self, ui, rect, &cam);
                }
                crate::feat_ui::cut_overlay(self, ui, rect, &cam);
                crate::st_solda_ui::overlay(self, ui, rect, &cam);
                crate::previa::overlay(self, ui, rect, &cam);
                if !self.in_asm() {
                    crate::simulacao_ui::overlay(ui, rect, &cam);
                    crate::escoamento_ui::overlay(self, ui, rect, &cam);
                }
                crate::forma_ui::overlay(self, ui, rect, &cam, &resp);
            }
            // seta e cota 3D do comando aberto (fast 3D)
            if self.sketch.is_none() {
                if self.settings.bench == crate::settings::Bench::Montagem && self.asm.is_some() {
                    crate::asm_simbolos::overlay(self, ui, rect, &cam);
                    crate::asm_ui::gizmo(self, ui, rect, &cam);
                } else {
                    crate::st_coletor_ui::realce(self, ui, rect, &cam);
                    crate::regioes_ui::overlay(self, ui, rect, &cam);
                    crate::handles::overlay(self, ui, rect, cam);
                }
            }
            crate::confirmar_perto::mostrar(self, ui, rect, resp.id);
            crate::faixa_instrucao::mostrar(ui, rect);
        });
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        self.dialogos_de_gravacao(ctx);
        self.demo_janela(ctx);
        self.janelas_projeto(ctx);
        self.janelas_de_diagnostico(ctx);
        if let Some(dd) = &mut self.delete_dialog {
            let doc = &self.open.doc;
            let mut close = false;
            let mut action = None;
            // B541: o Enter confirma o menu aberto (a ação em destaque), em vez de ir para a peça
            let enter = ctx.input(|i| crate::reparo_ui::enter_confirma(true, i.key_pressed(egui::Key::Enter), i.modifiers.any()));
            egui::Modal::new(egui::Id::unique("apagar")).show(ctx, |ui| {
                ui.set_max_width(420.);
                ui.heading(format!("Apagar {}?", doc.name_of(dd.target)));
                ui.label(format!("{} objeto(s) dependem dele:", dd.dependents.len()));
                for d in &dd.dependents {
                    ui.label(format!("  • {}", doc.name_of(*d)));
                }
                ui.add_space(6.);
                // substituir referência por um objeto compatível (RF-NUC-023)
                let is_sketch = doc.feature(dd.target).is_some_and(|f| matches!(f.kind, FeatureKind::Sketch(_)));
                let cands: Vec<(Id, String)> = if is_sketch {
                    doc.features.iter().filter(|f| f.id != dd.target && matches!(f.kind, FeatureKind::Sketch(_))).map(|f| (f.id, f.name.clone())).collect()
                } else if doc.reference(dd.target).is_some() {
                    doc.references.iter().filter(|r| r.id != dd.target).map(|r| (r.id, r.name.clone())).collect()
                } else {
                    vec![]
                };
                if !cands.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label(tr("Substituir por:"));
                        let cur = dd.replacement.map(|id| doc.name_of(id)).unwrap_or("escolha…".into());
                        egui::ComboBox::from_id_salt("subst").selected_text(cur).show_ui(ui, |ui| {
                            for (id, n) in &cands {
                                ui.selectable_value(&mut dd.replacement, Some(*id), n);
                            }
                        });
                        if ui.add_enabled(dd.replacement.is_some(), egui::Button::new(tr("Substituir e apagar"))).clicked() {
                            action = Some(DelAction::Replace(dd.target, dd.replacement.unwrap()));
                        }
                    });
                }
                ui.add_space(6.);
                ui.horizontal(|ui| {
                    if ui.button(tr("Apagar junto com dependentes")).clicked() {
                        action = Some(DelAction::All(dd.target));
                    }
                    let padrao = ui.add(egui::Button::new(RichText::new(tr("Apagar só este")).strong()).fill(crate::theme::accent(ui.visuals()).gamma_multiply(0.35))).on_hover_text(format!("{}  ({})", tr("Os dependentes ficam com aviso de referência perdida e podem ser reapontados"), tr("Enter confirma")));
                    if padrao.clicked() {
                        action = Some(DelAction::Only(dd.target));
                    }
                    if ui.button(tr("Cancelar")).clicked() {
                        close = true;
                    }
                });
            });
            if enter && action.is_none() {
                action = Some(acao_do_enter(dd.target, dd.replacement));
            }
            if enter {
                ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
            }
            if let Some(a) = action {
                let d = &mut self.open.doc;
                match a {
                    DelAction::Replace(old, new) => {
                        let _ = d.replace_reference(old, new);
                        d.delete(old, false);
                    }
                    DelAction::All(id) => d.delete(id, true),
                    DelAction::Only(id) => d.delete(id, false),
                }
                self.sel = Sel::None;
                close = true;
            }
            if close {
                self.delete_dialog = None;
            }
        }
        self.apagar_erros_dialog(ctx);
    }

    /// B528: confirmação de "apagar todos os itens com erro": mostra quais são e apaga num passo só,
    /// que o desfazer devolve inteiro. O Enter confirma e o Esc cancela (B541).
    fn apagar_erros_dialog(&mut self, ctx: &egui::Context) {
        let Some(ids) = self.apagar_erros.clone() else { return };
        let nomes = crate::reparo_ui::nomes_para_apagar(&self.open.doc, &ids);
        let enter = ctx.input(|i| crate::reparo_ui::enter_confirma(true, i.key_pressed(egui::Key::Enter), i.modifiers.any()));
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let (mut confirma, mut cancela) = (enter, esc);
        egui::Modal::new(egui::Id::new("apagar_erros")).show(ctx, |ui| {
            ui.set_max_width(420.);
            ui.heading(format!("{} ({})", tr("Apagar todos os itens com erro"), nomes.len()));
            ui.label(tr("Estes itens serão apagados. Desfazer (Ctrl+Z) devolve todos de uma vez:"));
            egui::ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                for n in &nomes {
                    ui.label(RichText::new(format!("  ✖ {n}")).color(crate::theme::st_err()));
                }
            });
            ui.add_space(6.);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(RichText::new(tr("Apagar todos")).strong()).fill(crate::theme::accent(ui.visuals()).gamma_multiply(0.35))).on_hover_text(tr("Enter confirma")).clicked() {
                    confirma = true;
                }
                if ui.button(tr("Cancelar")).on_hover_text(tr("Esc cancela")).clicked() {
                    cancela = true;
                }
            });
        });
        if enter || esc {
            ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
            });
        }
        if confirma {
            let n = crate::reparo_ui::apagar_todos(&mut self.open.doc, &ids);
            self.sel = Sel::None;
            self.multi.borrow_mut().clear();
            self.toast(format!("{n} {}", tr("itens apagados (Ctrl+Z desfaz)")), false);
            self.apagar_erros = None;
        } else if cancela {
            self.apagar_erros = None;
        }
    }

    fn toasts(&mut self, ctx: &egui::Context) {
        let dt = ctx.input(|i| i.stable_dt).min(0.1) as f64;
        self.toasts.retain_mut(|t| {
            t.1 += dt;
            t.1 < crate::avisos::duracao(&t.0)
        });
        if self.toasts.is_empty() {
            return;
        }
        crate::avisos::desenhar(ctx, &self.toasts);
        ctx.request_repaint();
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    Sketch,
    Extrude,
    ExtrudeMid,
    ExtrudeUpTo,
    Cut,
    CutBlind,
    CutUpTo,
    Revolve,
    Hole,
    HoleCounterbore,
    HoleCountersink,
    HoleTapped,
    Fillet,
    FilletAll,
    Chamfer,
    ChamferAll,
    /// plano, ponto, linha ou curva de referência
    Geo(crate::geo_ui::GeoKind),
    /// forma livre: espera o arraste no plano
    Forma(fenkra_core::subd_ops::PrimitivaForma),
    Groove,
    Rib,
    Slot,
    Loft,
    LoftCut,
    Prim(PrimKind),
    Stiffener,
    /// B148: recurso de plástico (boss, snap-fit, grelha, lip)
    Plastico(crate::plastico_rec_ui::Tipo),
    FilletVar,
    ChamferTwoDist,
    ChamferDistAngle,
    Shell,
    Draft,
    Thickness,
    Thread,
    PatternLinear,
    PatternCircular,
    PatternPoints,
    Mirror,
    Scale,
    Combine(BoolOp),
    FilletFaceFace,
    FilletFull,
    /// extrair a seleção da viewport como geometria de referência
    Extract,
    /// repetir pontos (e planos normais) ao longo de uma curva
    PointRepeat,
    // ---- montagem
    AsmNew,
    AsmOpen,
    AsmSave,
    AsmInsert,
    AsmSubAsm,
    AsmNewPart,
    AsmGroup,
    AsmReplace,
    AsmMate(crate::asm_ui::MateCmd),
    AsmFix,
    AsmRigid,
    AsmSolve,
    AsmNumber,
    AsmInterf,
    AsmPattern,
    /// junta: 0 revolução … 7 ponto em curva
    AsmJoint(u8),
    AsmAutoJoints,
    AsmSimulate,
    AsmDisplay,
    /// lista de peças por nível
    AsmBom,
    /// subconjunto novo com os componentes selecionados
    AsmSubFromSel,
    /// recurso entre peças: 0 recorte pela peça, 1 furo
    AsmFeat(u8),
    /// copiar geometria de outra peça por link (publicação automática)
    AsmLink,
    /// preencher os furos da montagem com parafuso, arruela e porca da biblioteca (janela de opções)
    AsmFasteners,
    AsmConjunto,
    AsmRegrasCor,
    /// navegador do catálogo de normas (painel Biblioteca) e inserção de item avulso
    AsmCatalogo,
    /// gerar engrenagens (par engrenado ou peça avulsa) com cálculo ao vivo (janela)
    AsmGears,
    /// pareia eixo e cubo e insere a chaveta restrita aos rasgos (painel + fantasma)
    AsmChaveta,
    /// calculadoras de projeto: parafuso, ajuste forçado, mola e viga (painel)
    AsmCalculo,
    // ---- chapa metálica
    SmParams,
    SmWall,
    SmFlange,
    SmHem,
    SmJoggle,
    SmBend,
    SmCone,
    SmLouver,
    SmStamp,
    SmFlangedHole,
    SmUnfold,
    /// recorte na chapa (normal, com saída, flangeado)
    SmCut,
    /// aba por perfil (aba complexa)
    SmProfileFlange,
    /// aba numa aresta curva
    SmCurveFlange,
    /// abas por extensão lateral e por laço de arestas
    SmFlangeLoop,
    /// alívio de canto
    SmCornerRelief,
    /// fechamento de canto entre duas abas (topo, sobreposto ou sob)
    SmCornerClose,
    /// aba entre dois perfis (lofted)
    SmLoftFlange,
    /// desdobrar (false) ou redobrar (true) só algumas abas
    SmUnfoldPartial(bool),
    /// converter sólido em chapa
    SmConvert,
    /// rasgo circular
    SmArcSlot,
    /// aba por superfície (suporte)
    SmSurfFlange,
    // ---- estrutural
    StMember,
    StPlate,
    StGusset,
    /// cordão de solda por conjuntos de faces (B285)
    StWeld,
    StLibrary,
    StCutList,
    StCorners,
    /// B136: escada, plataforma e guarda-corpo
    StAcesso,
    StAssembly,
    /// anotação 3D: 0 linear … 8 tolerância geométrica
    Pmi(u8),
    /// detalhamento 2D (ver `dwg_ui::c`)
    Dwg(u8),
    /// mover o corpo: 0 translação, 1 rotação, 2 simetria, 3 afinidade
    MoveBody(u8),
    /// edição direta de faces (B33): 0 mover, 1 apagar, 2 deslocar, 3 raio do filete
    DirectEdit(u8),
    /// extrusão com ângulo de saída e filetes num clique
    ExtrudeDraftFillet,
    SplitBody,
    ThickSurface,
    CloseSurface,
    SewSurface,
    BoundaryFill,
    /// painel de preparo de impressão
    Impressao,
    /// bancada CAM (B308)
    Cam(crate::cam_ui::AcaoCam),
    /// painel Render: imagem e filme
    Render,
    /// comando sobre o corpo de malha
    Malha(crate::malha_ui::AcaoMalha),
    MeshImport,
    ImportarArquivo,
    Param,
    Folder,
    Collector,
    /// B509: medir item ou entre elementos (paquímetro)
    Medir,
}

#[derive(Clone, Copy, PartialEq)]
pub enum AppTarget {
    Part,
    Collector(Id),
    Feature(Id),
    Ref(Id),
    /// subelemento (curva/ponto de sketch): só o estilo de linha/ponto
    Elem(Id),
}

/// Submenu "Aparência" com predefinições, personalizar e remover.
fn appearance_menu(ui: &mut egui::Ui, current: Option<Appearance>, t: AppTarget, actions: &mut Vec<TreeAction>) {
    ui.menu_button(tr("🎨 Aparência"), |ui| {
        crate::acabamento_ui::menu(ui);
        for (name, a) in APPEARANCE_PRESETS {
            let resp = ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(12., 12.), egui::Sense::hover());
                ui.painter().rect_filled(r, 3., Color32::from_rgb(a.color[0], a.color[1], a.color[2]));
                ui.selectable_label(current == Some(a), name)
            });
            if resp.inner.clicked() {
                actions.push(TreeAction::SetAppearance(t, Some(a)));
                ui.close();
            }
        }
        ui.separator();
        // cores salvas pelo usuário e copiar/colar
        let user = crate::palette::USER.lock().unwrap().clone();
        if !user.is_empty() {
            ui.menu_button(tr("Minhas cores"), |ui| {
                crate::acabamento_ui::menu(ui);
                for (n, c) in user {
                    if ui.button(RichText::new(format!("■ {n}")).color(Color32::from_rgb(c[0], c[1], c[2]))).clicked() {
                        let base = current.unwrap_or(APPEARANCE_PRESETS[0].1);
                        actions.push(TreeAction::SetAppearance(t, Some(Appearance { color: c, ..base })));
                        ui.close();
                    }
                }
            });
        }
        if ui.add_enabled(current.is_some(), egui::Button::new(tr("📋 Copiar aparência"))).clicked() {
            *crate::palette::CLIP.lock().unwrap() = current;
            ui.close();
        }
        let clip = *crate::palette::CLIP.lock().unwrap();
        if ui.add_enabled(clip.is_some(), egui::Button::new(tr("📋 Colar aparência (vale para todos os selecionados)"))).clicked() {
            actions.push(TreeAction::SetAppearance(t, clip));
            ui.close();
        }
        if ui.button(tr("Personalizar cor e acabamento…")).clicked() {
            actions.push(TreeAction::Customize(t));
            ui.close();
        }
        if !matches!(t, AppTarget::Collector(_)) && current.is_some() && ui.button(tr("Remover aparência")).clicked() {
            actions.push(TreeAction::SetAppearance(t, None));
            ui.close();
        }
    });
}

/// Ícone de olho clicável; devolve true se clicado.
pub fn eye_button(ui: &mut egui::Ui, hidden: bool) -> bool {
    eye(ui, hidden)
}

/// Chave do grupo solto nas preferências.
fn nome_do_grupo(g: crate::settings::Group) -> String {
    format!("grupo_{g:?}")
}

fn eye(ui: &mut egui::Ui, hidden: bool) -> bool {
    let img = egui::Image::new(crate::icons::get(if hidden { "ocultar" } else { "mostrar" })).fit_to_exact_size(egui::vec2(15., 15.));
    let img = if hidden { img.tint(Color32::from_white_alpha(120)) } else { img };
    ui.add(egui::Button::image(img).frame(false)).on_hover_text(if hidden { "mostrar" } else { "ocultar" }).clicked()
}

pub(crate) enum TreeAction {
    /// B446: item arrastado solto num alvo que aceita (pasta, corpo, parâmetro, grupo)
    Soltar(Id, crate::arvore_soltura_ui::Alvo),
    /// B490: destacar, soltar, incorporar e multiedição de membros
    Coletor(crate::st_coletor_ui::Acao),
    /// B578: item da subárvore do sketch
    NoSketch(crate::sketch_arvore::Acao),
    /// B446: soltura recusada; o texto é o motivo, já traduzido
    SolturaRecusada(String),
    ObjetoTrabalho(Id),
    AtualizarAte(Id),
    NovoConteiner(OrdemConteiner),
    SketchPublish(Id),
    /// publica a curva ou o ponto de sketch clicado (cria o elemento associativo e marca)
    PublicarSk(crate::picking::Pick),
    /// extrai o sketch inteiro (perfis e pontos soltos) para a pasta de geometria
    ExtrairSketch(Id),
    ParentsChildren(Id),
    ApplyView(usize),
    NewGeometryFolder,
    NewCommandFolder,
    NewCollector,
    NewSketchIn(Id),
    RemoveFolder(Id),
    ToCollector(Id, Id),
    CollectorMarker(Id, Option<usize>),
    Hide(Id, bool),
    RefVisible(Id, bool),
    SetAppearance(AppTarget, Option<Appearance>),
    Customize(AppTarget),
    Align(Id),
    EditSketch(Id),
    OriginVisible(bool),
    /// B525: Shift ou Ctrl num plano da origem
    PlanoOrigem(OriginPlane, crate::selecao::Modo),
    CollectorVisible(Id, bool),
    Activate(Id),
    Suppress(Id),
    ToFolder(Id, Option<Id>),
    Move(Id, usize),
    Delete(Id),
    SketchOn(PlaneRef),
    Select(Id, Cmd),
    NewSubfolder(Id),
    NewGeoIn(Id, crate::geo_ui::GeoKind),
    MoveTo(Id, Id),
    /// B24: itens, pasta-mãe da pasta nova
    GroupInNewFolder(Vec<Id>, Option<Id>),
    Copy(Id),
    Cut(Id),
    Paste(Id),
    Duplicate(Id),
    ImportLink,
    RefreshLinks,
    StartRename(Id),
    Rename(Id, String),
    RenameCancel,
    Props(AppTarget),
    Publish(Id, bool),
    /// mostra/oculta todo o conteúdo de uma pasta de geometria
    FolderShown(Id, bool),
    /// apaga a pasta e tudo o que está nela (subpastas inclusive)
    DeleteFolderAll(Id),
    /// executa um comando da barra
    Run(Cmd),
    ParamDelete(Id),
    ParamPublish(Id, bool),
    CollectorPublish(Id, bool),
    OpenPublications,
    /// mostra/oculta uma seção da árvore (Origem, Parâmetros…)
    ToggleSection(String),
    /// usa estes elementos do 3D como seleção e executa o comando
    WithPicks(Vec<crate::picking::Pick>, Cmd),
    /// seleção por intenção a partir de uma face ou aresta (B95)
    SelRegra(crate::picking::Pick, crate::selecao_regras::Regra),
    /// "Selecionar outro" pelo menu: avança um candidato sob o ponteiro (B95)
    SelOutro,
    /// liga/desliga o laço no arrasto (B95)
    SelLaco,
    /// ação da barra (vistas, ajustar…)
    Act(Act),
    /// a câmera passa a orbitar em volta deste ponto
    OrbitCenter([f32; 3]),
    /// B544: olha para a face pelo modo escolhido (normal no ponto ou eixo)
    AlinharFace(crate::picking::Pick, crate::alinhar_vista::ModoCurva),
    /// seleciona na árvore
    SelectSel(Sel),
}

/// Item da árvore de geometria sendo arrastado.
#[derive(Clone, Copy)]
pub(crate) struct DragItem(pub Id);

/// Botão "Concluir" no topo das janelas de comando: devolve true quando clicado.
/// Opções da extração.
#[derive(Clone, Copy, Default)]
pub struct ExtractOpts {
    pub multi: bool,
    pub prop: crate::extract::Prop,
    pub publish: bool,
}

/// Arraste de uma barra pela alça, para outra borda ou para flutuar (B502).
#[derive(Clone, Copy)]
pub struct DockDrag {
    pub barra: crate::barras_layout::Barra,
    /// onde o cursor pegou o bloco
    pub grab: egui::Vec2,
    pub size: egui::Vec2,
    /// retângulo do fantasma (anima até o destino)
    pub ghost: Rect,
}

/// Repetição de pontos ao longo de uma curva (janela em edição).
pub struct Repeat {
    pub curve: CurveRef,
    pub count: String,
    pub spacing: String,
    pub by_spacing: bool,
    pub ends: bool,
    pub planes: bool,
}

pub fn done_bar(ui: &mut egui::Ui) -> bool {
    let r = ui.add(egui::Button::new(RichText::new(tr("✔ Concluir")).strong()).min_size(egui::vec2(100., 26.))).clicked();
    ui.separator();
    r
}

/// Seções da árvore da peça que podem ser ocultadas: (chave, nome).
pub const TREE_SECTIONS: [(&str, &str); 8] = [
    ("origem", "📍 Origem"),
    ("externas", "🔗 Referências externas"),
    ("publicacoes", "📤 Publicações"),
    ("pmi", "📐 PMI"),
    ("parametros", "ƒ Parâmetros"),
    ("medidas", "📏 Medidas mantidas"),
    ("vistas", "📷 Vistas salvas"),
    ("geometria", "📁 Pastas de geometria"),
];

/// Primeiro comando cuja geometria difere entre `d` e `rd` (0 = algo global mudou: parâmetros,
/// referências, links, chapa, marcadores); `None` = mesma geometria.
fn geo_stale_from(d: &Document, rd: &Document) -> Option<usize> {
    let refs_eq = d.references.len() == rd.references.len() && d.references.iter().zip(&rd.references).all(|(a, b)| a.id == b.id && a.kind == b.kind);
    let params_eq = d.params.len() == rd.params.len() && d.params.iter().zip(&rd.params).all(|(a, b)| a.name == b.name && a.expr == b.expr && a.unit == b.unit && a.tipo == b.tipo);
    if geo_global_changed(d, rd) || !refs_eq || !params_eq {
        return Some(0);
    }
    let same = |a: &Feature, b: &Feature| a.id == b.id && a.kind == b.kind && a.suppressed == b.suppressed && a.suppress_if == b.suppress_if && a.target == b.target && a.folder == b.folder;
    (0..d.features.len())
        .find(|i| rd.features.get(*i).is_none_or(|g| !same(g, &d.features[*i])))
        .or_else(|| (rd.features.len() != d.features.len()).then_some(d.features.len()))
}

/// Mudou algo que vale para o modelo inteiro (parâmetros, referências, links, chapa, marcadores)?
fn geo_global_changed(d: &Document, rd: &Document) -> bool {
    let cols_eq = d.collectors.len() == rd.collectors.len() && d.collectors.iter().zip(&rd.collectors).all(|(a, b)| a.id == b.id && a.marker == b.marker);
    !cols_eq || d.external != rd.external || d.sheet != rd.sheet || d.rollback != rd.rollback
}

/// Torna o próprio rótulo arrastável (clique, duplo clique e botão direito continuam nele — uma
/// área de arraste por cima engolia o menu de contexto).
pub(crate) fn drag_item(ui: &mut egui::Ui, resp: egui::Response, id: Id, enabled: bool) -> egui::Response {
    if !enabled {
        return resp;
    }
    let r = resp.interact(egui::Sense::click_and_drag());
    r.dnd_set_drag_payload(DragItem(id));
    if r.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    r
}

/// Copiar / recortar / duplicar / mover para pasta.
fn clip_menu(ui: &mut egui::Ui, id: Id, doc: &Document, multi: &[Id], actions: &mut Vec<TreeAction>) {
    if ui.button(tr("Copiar  (Ctrl+C)")).clicked() {
        actions.push(TreeAction::Copy(id));
        ui.close();
    }
    if ui.button(tr("Recortar  (Ctrl+X)")).clicked() {
        actions.push(TreeAction::Cut(id));
        ui.close();
    }
    if ui.button(tr("Duplicar  (Ctrl+D)")).clicked() {
        actions.push(TreeAction::Duplicate(id));
        ui.close();
    }
    ui.menu_button(tr("Mover para pasta"), |ui| {
        crate::acabamento_ui::menu(ui);
        fn level(ui: &mut egui::Ui, doc: &Document, parent: Option<Id>, depth: usize, id: Id, actions: &mut Vec<TreeAction>) {
            for g in doc.folders.iter().filter(|f| f.kind == FolderKind::Geometria && f.parent == parent) {
                if g.id != id && ui.button(format!("{}📁 {}", "   ".repeat(depth), g.name)).clicked() {
                    actions.push(TreeAction::MoveTo(id, g.id));
                    ui.close();
                }
                if g.id != id {
                    level(ui, doc, Some(g.id), depth + 1, id, actions);
                }
            }
        }
        level(ui, doc, None, 0, id, actions);
    });
    // B24: os selecionados da árvore viram uma pasta nova, no pai escolhido (ou na raiz)
    let grupo: Vec<Id> = if multi.len() > 1 && multi.contains(&id) { multi.to_vec() } else { vec![id] };
    ui.menu_button(tr("Selecionados → nova pasta"), |ui| {
        crate::acabamento_ui::menu(ui);
        fn pai(ui: &mut egui::Ui, doc: &Document, parent: Option<Id>, depth: usize, grupo: &[Id], actions: &mut Vec<TreeAction>) {
            for g in doc.folders.iter().filter(|f| f.kind == FolderKind::Geometria && f.parent == parent) {
                if ui.button(format!("{}📁 {}", "   ".repeat(depth), g.name)).clicked() {
                    actions.push(TreeAction::GroupInNewFolder(grupo.to_vec(), Some(g.id)));
                    ui.close();
                }
                pai(ui, doc, Some(g.id), depth + 1, grupo, actions);
            }
        }
        if ui.button(tr("📂 Na raiz")).clicked() {
            actions.push(TreeAction::GroupInNewFolder(grupo.clone(), None));
            ui.close();
        }
        pai(ui, doc, None, 0, &grupo, actions);
    });
}

enum DelAction {
    Replace(Id, Id),
    All(Id),
    Only(Id),
}

/// B541: o que o Enter faz no menu de apagar. Com um substituto escolhido, substitui e apaga; sem ele,
/// apaga só este (a ação em destaque): os dependentes ficam com o aviso de referência perdida, que o
/// assistente de reparo trata, e o desfazer devolve tudo. Apagar junto com os dependentes é um clique.
fn acao_do_enter(alvo: Id, substituto: Option<Id>) -> DelAction {
    match substituto {
        Some(novo) => DelAction::Replace(alvo, novo),
        None => DelAction::Only(alvo),
    }
}

/// Marcador da linha do tempo de um coletor: os comandos abaixo dele ficam desativados.
fn marker(ui: &mut egui::Ui, collector: Id, at: usize, n: usize, actions: &mut Vec<TreeAction>) {
    crate::tree_ui::marca(ui);
    ui.horizontal(|ui| {
        let destaque = crate::theme::accent(ui.visuals());
        ui.label(RichText::new(tr("━━ marcador ━━")).small().color(destaque))
            .on_hover_text(tr("Comandos abaixo do marcador ficam desativados; novos comandos deste coletor entram aqui"));
        if at > 0 && ui.small_button(tr("▲")).on_hover_text(tr("subir o marcador")).clicked() {
            actions.push(TreeAction::CollectorMarker(collector, Some(at - 1)));
        }
        if at < n && ui.small_button(tr("▼")).on_hover_text(tr("descer o marcador")).clicked() {
            actions.push(TreeAction::CollectorMarker(collector, if at + 1 >= n { None } else { Some(at + 1) }));
        }
        if at < n && ui.small_button(tr("⏬")).on_hover_text(tr("marcador no fim")).clicked() {
            actions.push(TreeAction::CollectorMarker(collector, None));
        }
    });
}

pub fn fmt(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    let s = if s == "-0" { "0" } else { s };
    // separador decimal do idioma (vírgula em português)
    if crate::i18n::english() { s.into() } else { s.replace('.', ",") }
}

/// Ponto com `dec` casas, no separador do idioma: (1.5, 2, 3) em inglês, (1,5; 2; 3) em português.
pub fn p3(p: impl P3, dec: usize) -> String {
    let p = p.xyz();
    let en = crate::i18n::english();
    let f = |v: f64| {
        let s = format!("{v:.dec$}");
        if en { s } else { s.replace('.', ",") }
    };
    format!("({}{sep}{}{sep}{})", f(p[0]), f(p[1]), f(p[2]), sep = if en { ", " } else { "; " })
}

/// Pontos aceitos por `p3` (por valor ou referência, f64 ou f32).
pub trait P3 {
    fn xyz(&self) -> [f64; 3];
}
impl P3 for [f64; 3] {
    fn xyz(&self) -> [f64; 3] {
        *self
    }
}
impl P3 for [f32; 3] {
    fn xyz(&self) -> [f64; 3] {
        self.map(|v| v as f64)
    }
}
impl<T: P3> P3 for &T {
    fn xyz(&self) -> [f64; 3] {
        (**self).xyz()
    }
}
impl<T: P3> P3 for &mut T {
    fn xyz(&self) -> [f64; 3] {
        (**self).xyz()
    }
}

/// Texto com números no separador decimal do idioma.
pub fn loc(s: String) -> String {
    if crate::i18n::english() { s } else { s.replace('.', ",") }
}

/// Fontes das anotações 3D (as que existem no Windows), com os símbolos (GD&T) de reserva.
pub static PMI_FONTS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();

fn setup_fonts(_ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut names = vec![];
    for (name, file) in [
        ("Arial", "arial.ttf"),
        ("Arial negrito", "arialbd.ttf"),
        ("Arial itálico", "ariali.ttf"),
        ("Arial Narrow", "ARIALN.TTF"),
        ("Times New Roman", "times.ttf"),
        ("Consolas", "consola.ttf"),
        ("Calibri", "calibri.ttf"),
        ("Segoe UI", "segoeui.ttf"),
        ("ISOCPEUR", "isocpeur.ttf"),
        ("osifont", "osifont.ttf"),
    ] {
        if let Ok(bytes) = std::fs::read(format!(r"C:\Windows\Fonts\{file}")) {
            let key = format!("pmi_{name}");
            fonts.font_data.insert(key.clone(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
            let mut fam = vec![key];
            if std::path::Path::new(r"C:\Windows\Fonts\seguisym.ttf").exists() {
                fam.push("segoe_sym".into());
            }
            fam.extend(fonts.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default());
            fonts.families.insert(egui::FontFamily::Name(name.into()), fam);
            names.push(name.to_string());
        }
    }
    let _ = PMI_FONTS.set(names);
    for (name, file) in [("segoe", r"C:\Windows\Fonts\segoeui.ttf"), ("segoe_sym", r"C:\Windows\Fonts\seguisym.ttf")] {
        if let Ok(bytes) = std::fs::read(file) {
            fonts.font_data.insert(name.into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
            let fam = fonts.families.entry(egui::FontFamily::Proportional).or_default();
            if name == "segoe" {
                fam.insert(0, name.into());
            } else {
                fam.push(name.into());
            }
            fonts.families.entry(egui::FontFamily::Monospace).or_default().push(name.into());
        }
    }
    // as fontes de cada tema entram por cima destas, só ao trocar de tema (theme::apply)
    crate::theme::set_base_fonts(fonts);
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        crate::paineis_demo::eventos(raw);
        // B185: com a anotação armada, o Tab troca a variante da medida em vez de passar o foco
        crate::pmi_ui::segurar_tab(_ctx, self.pmi_pending.is_some(), raw);
        if let Some(g) = self.sketch.as_mut().and_then(|e| e.gesto.as_mut()) {
            g.eventos(raw);
        }
    }

    fn ui(&mut self, root: &mut egui::Ui, frame: &mut eframe::Frame) {
        // limite de quadros: só no primeiro passe do quadro (um segundo passe do egui não deve dormir de novo)
        if root.ctx().current_pass_index() == 0 {
            crate::desempenho::esperar_limite(self.settings.limite_quadros);
        }
        let _quadro = crate::desempenho::quadro_guardado();
        // B259: parede, CPU da thread e ociosidade da máquina nesta passada (com FENKRA_MEDIR_QUADROS)
        let _medida = crate::medir_quadros::inicio();
        crate::desempenho::aplicar_vsync(frame, self.settings.vsync);
        crate::desempenho::contar_quadro(root.ctx(), self.settings.contador_fps);
        crate::desempenho::fechar_se_acabou(root.ctx());
        crate::demo_foto::quadro(root.ctx(), || self.estado_demo());
        crate::partida::contar_quadro();
        // B449: o clique e a tecla mudam o estado no meio do quadro (ações da árvore, painéis,
        // comandos); mais um quadro mostra o resultado sem esperar o mouse se mexer
        if root.ctx().input(|i| crate::teclado::evento_muda_estado(&i.events)) {
            root.ctx().request_repaint();
        }
        crate::medir_quadros::quadro(frame.info().cpu_usage);
        let ctx = &root.ctx().clone();
        crate::i18n::set_english(self.settings.english);
        // camadas de configuração (B100): projeto aberto, travas, opções do documento e avisos
        crate::desempenho::marca("pre_inicio");
        crate::config_camadas::definir_projeto(self.project.as_ref().map(|p| p.root.as_path()));
        crate::desempenho::marca("pre_definir_projeto");
        crate::config_camadas::sincronizar(&mut self.settings, &mut self.open.doc);
        crate::desempenho::marca("pre_sincronizar");
        for aviso in crate::config_camadas::tirar_avisos() {
            self.toast(aviso, true);
        }
        crate::desempenho::marca("pre_avisos");
        crate::ajuda_cmd::publicar_atalhos(ctx, &self.settings.keys);
        if !self.settings.acabamento.atalhos {
            crate::ajuda_cmd::esquecer_atalhos(ctx);
        }
        self.personaliza_inicio_do_quadro(ctx);
        crate::desempenho::marca("pre_atalhos");
        crate::ui_ext::definir_modo_roda(crate::ui_ext::ModoRoda::de_u8(self.settings.wheel_mode));
        crate::dica_anim::definir(self.settings.dica_simples, self.settings.acessibilidade.reduzir_movimento);
        let segue = self.settings.icones_seguem_sistema;
        crate::icone_anim::definir(crate::icone_anim::permitida(
            self.settings.animar_icones,
            self.settings.acessibilidade.reduzir_movimento,
            segue,
            segue && crate::tela_inicial::sistema_reduz_movimento(),
        ));
        crate::ajuda_f1::definir_atraso(ctx, self.settings.atraso_dica_ms);
        crate::acabamento_ui::aplicar(ctx, &self.settings.acabamento);
        crate::ajuda_f1::janela(ctx);
        // cores salvas: preferências ↔ paleta usada pelos painéis
        {
            let mut dirty = crate::palette::DIRTY.lock().unwrap();
            let mut user = crate::palette::USER.lock().unwrap();
            if *dirty {
                self.settings.user_colors = user.clone();
                *dirty = false;
            } else if *user != self.settings.user_colors {
                *user = self.settings.user_colors.clone();
            }
        }
        crate::desempenho::marca("pre_paleta");
        // resultados do recompute
        while let Some((g, mut r)) = self.worker.receber() {
            if g >= self.gen_done {
                // o pedido da vista volta com a mesma geração: nada mudou no documento
                let novo = g > self.gen_done;
                self.gen_done = g;
                self.polir.resultado_chegou(&r);
                // B566: com o cálculo pronto e nenhum comando aberto, o worker calcula o outro estado
                // da chapa em segundo plano; alternar dobrado e planificado vira só troca de exibição
                if novo && g == self.gen_sent && self.chapa_anim.is_none() && self.session.is_none() {
                    if let Some(d) = self.sent_doc.clone().filter(fenkra_solidos::tem_dobras) {
                        self.worker.enviar((g, d, false, self.qualidade_malha, polir::Pedido { aquecer: true, ..self.pedido_de_edicao() }));
                    }
                }
                // referências antigas (só o ponto) que resolveram ganham a chave v2 no documento
                let promoted = std::mem::take(&mut r.promoted);
                if g == self.gen_sent && self.chapa_anim.is_none() && !promoted.is_empty() {
                    self.apply_promoted(&promoted);
                }
                // B517: filete entre superfícies e junção escondem as entradas quando o resultado sai
                // (a entrada visível por baixo do resultado brigava pelo pixel e a junção parecia
                // estranha); só as entradas novas, para não desfazer o que a pessoa mostrou de volta
                if g == self.gen_sent {
                    if let Sel::Ref(id) = self.sel {
                        if matches!(r.status.get(&id), Some(Status::Ok)) {
                            let ent = crate::sup3d::entradas_consumidas(&self.open.doc, id);
                            let antes = self.entradas_ocultas.get(&id).cloned().unwrap_or_default();
                            let novas: Vec<Id> = ent.iter().copied().filter(|x| !antes.contains(x)).collect();
                            if !novas.is_empty() {
                                for rf in self.open.doc.references.iter_mut().filter(|x| novas.contains(&x.id)) {
                                    rf.visible = false;
                                }
                                self.entradas_ocultas.insert(id, ent);
                                self.scene_dirty = true;
                            }
                        }
                    }
                }
                // B392: recorte recém-criado que foi para o lado sem material vira o sentido, uma vez
                if g == self.gen_sent && self.chapa_anim.is_none() && crate::sentido_corte_ui::ajusta(&mut self.open.doc, self.sent_doc.as_ref(), self.session.as_ref().filter(|s| s.is_new).map(|s| s.id), &r.status) {
                    self.toast(tr(crate::sentido_corte_ui::VIRADO), false);
                    self.request_recompute();
                }
                let editing = self.session.as_ref().map(|s| s.id);
                let errs = r.status.iter().filter(|(id, s)| Some(**id) != editing && matches!(s, Status::Error(_))).count();
                if errs > self.errors_prev && self.started {
                    // algo quebrou (referência apagada, entrada inválida): avisa; o assistente abre recolhido (B532)
                    self.wizard_open = true;
                    self.wizard_recolhido = true;
                }
                self.errors_prev = errs;
                self.st_falhas = match &self.sent_doc {
                    Some(d) if g == self.gen_sent && crate::st_ui::tem_falha_de_membro(&r.status) => fenkra_solidos::member_failures(d),
                    _ => vec![],
                };
                if g == self.gen_sent {
                    self.apply_counts(&r.notes);
                }
                self.apply_extract_req(ctx);
                // a barra de status fala do cálculo do documento, não da malha que a vista pediu
                if let Some(a) = self.result.as_ref().filter(|_| !novo) {
                    r.elapsed_ms = a.elapsed_ms;
                }
                crate::ref_nome::atualizar(&r);
                crate::chapa_laco_ui::atualiza_lacos(self.doc(), &r);
                self.result = Some(r);
                self.enquadrar_abertura.resultado(g == self.gen_sent);
                if g == self.gen_sent {
                    self.result_doc = self.sent_doc.clone();
                }
                if novo {
                    self.sweep_t0 = ctx.input(|i| i.time);
                }
                self.scene_dirty = true;
            }
        }
        self.polir_vista(ctx);
        if ctx.input(|i| i.time) - self.sweep_t0 < 0.035 * (self.open.doc.features.len() as f64 + 1.) {
            ctx.request_repaint();
        }

        crate::desempenho::marca("pre_worker");
        // atalhos (mapa configurável em Configurações → Atalhos e navegação)
        use crate::keymap::KeyAction as K;
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::K)) {
            self.busca_cmd.alternar();
        }
        let km = self.settings.keys.clone();
        let typing = ctx.egui_wants_keyboard_input() || self.sketch.as_ref().is_some_and(|e| e.entry.typing());
        self.pincel_teclas(ctx, typing);
        self.reabrir_preso_no_quadro();
        crate::desempenho::marca("pre_teclas");
        self.roda_passo(ctx, typing);
        crate::desempenho::marca("pre_roda");
        let (save, undo, redo) = (km.pressed(ctx, K::Save), !typing && km.pressed(ctx, K::Undo), !typing && km.pressed(ctx, K::Redo));
        // B555: com itens marcados numa caixa de seleção, o Del é da caixa e não apaga o comando
        let del = km.pressed(ctx, K::Delete) && !crate::caixa_selecao::ha_marcados(ctx);
        // Ctrl+S salva o documento ativo (com a checagem de mudança externa); Ctrl+Shift+S abre o plano
        if save {
            self.salvar_ativo();
        }
        if km.pressed(ctx, K::SaveAll) {
            self.abrir_plano();
        }
        // B579: Ctrl+O abre o diálogo de peça (o mesmo de Arquivo › Abrir peça, que confirma antes se há alteração)
        if km.pressed(ctx, K::Open) {
            self.com_confirmacao(Acao::AbrirDialogo);
        }
        let save = false;
        let asm_mode = self.in_asm();
        let dwg_mode = self.settings.bench == crate::settings::Bench::Desenho;
        if dwg_mode {
            crate::dwg_ui::keys(self, ctx, save, undo, redo, del);
        } else if asm_mode {
            crate::asm_inserir::teclas(self, ctx);
            crate::asm_repeticao::teclas(self, ctx);
            crate::asm_conjunto::teclas(self, ctx);
            crate::asm_encaixe::teclas(self, ctx);
            crate::asm_cmd::teclas(self, ctx);
            crate::asm_selecao::teclas(self, ctx);
            if save {
                crate::asm_ui::save(self);
            }
            if let Some(st) = self.asm.as_mut() {
                if undo {
                    if let Some(prev) = st.undo.pop() {
                        st.redo.push(std::mem::replace(&mut st.asm, prev));
                        st.dirty = true;
                    }
                }
                if redo {
                    if let Some(next) = st.redo.pop() {
                        st.undo.push(std::mem::replace(&mut st.asm, next));
                        st.dirty = true;
                    }
                }
                if !typing && ctx.input(|i| i.key_pressed(egui::Key::F2)) {
                    st.renaming = st.sel;
                }
            }
            if del && !ctx.egui_wants_keyboard_input() {
                crate::asm_selecao::em_lote(self, 0);
            }
            if !typing && km.pressed(ctx, K::Hide) {
                crate::asm_selecao::em_lote(self, 1);
            }
        } else {
            if save {
                self.save();
            }
            if undo {
                self.undo();
            }
            if redo {
                self.redo();
            }
        }
        crate::desempenho::marca("pre_modos");
        if !typing && self.sketch.is_none() && km.pressed(ctx, K::ViewMenu) {
            self.view_menu = !self.view_menu;
        }
        // B617: Enter repete o último comando quando não há nada aberto nem item escolhido na árvore
        if self.session.is_some() || self.sketch.is_some() || self.sketch_wait_plane || self.delete_dialog.is_some() || self.apagar_erros.is_some() || egui::Popup::is_any_open(ctx) || matches!(self.sel, Sel::Pmi(_) | Sel::Params) || self.pmi_pending.is_some() || self.medir.is_some() || self.asm.as_ref().is_some_and(|s| asm_mode && s.cmd.is_some()) {
            self.repetir.marcar_ocupado(ctx.cumulative_frame_nr());
        } else if !typing && !dwg_mode && !matches!(self.sel, Sel::Feature(_) | Sel::Ref(_)) && ctx.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.is_none()) {
            if let Some(c) = self.repetir.no_enter(ctx.cumulative_frame_nr()) {
                self.repetir.marcar_ocupado(ctx.cumulative_frame_nr());
                self.command(c);
            }
        }
        // B321: Alt+↑/↓ escolhe o comando vizinho na árvore e Enter abre o escolhido (antes do bloco da
        // sessão: o Enter que conclui não pode reabrir no mesmo quadro)
        if !typing && self.session.is_none() && self.sketch.is_none() && !asm_mode && !dwg_mode {
            let t = ctx.input(crate::teclado::Teclas::ler);
            let atual = if let Sel::Feature(id) = self.sel { Some(id) } else { None };
            if let Some(passo) = crate::teclado::passo_da_arvore(t) {
                if let Some(id) = crate::teclado::vizinho_na_arvore(&self.open.doc, atual, passo) {
                    self.sel = Sel::Feature(id);
                }
            } else if let Some(id) = atual.filter(|_| self.delete_dialog.is_none() && self.apagar_erros.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.is_none())) {
                // B541: com o menu de apagar aberto o Enter é dele, não da peça
                self.open_pending = Some(id);
            }
        }
        if self.session.is_some() && !ctx.egui_wants_keyboard_input() {
            if ctx.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command) && crate::continuar::pode(self) {
                // B20: Ctrl+Enter = aplicar e continuar
                crate::continuar::aplicar_e_continuar(self);
            } else if ctx.input(|i| i.key_pressed(egui::Key::Enter)) && !crate::campos::enter_avanca(ctx) {
                // B514: com um campo de seleção ativo e outro depois dele, o Enter é do painel (passa ao seguinte)
                self.conclude_session();
            } else if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                // B468: o Esc desfaz um nível por vez (lista aberta, seleção, comando)
                match esc_sessao::decidir(egui::Popup::is_any_open(ctx), !self.picks.is_empty()) {
                    esc_sessao::Esc::FechaLista => {}
                    esc_sessao::Esc::LimpaSelecao => self.limpar_toda_selecao(),
                    esc_sessao::Esc::Cancela => self.cancel_session(),
                }
            }
        } else if self.sketch.is_none() && self.tem_selecao_qualquer() && !ctx.text_edit_focused() && !egui::Popup::is_any_open(ctx) && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            // um clique numa linha da árvore deixa o foco no botão dela e o egui passa a "querer o teclado":
            // só campo de texto em edição segura o Esc (senão o realce da árvore ficava preso)
            self.limpar_toda_selecao();
        }
        if self.sketch.is_some() && crate::sketch_ui::keys(self, ctx) {
            self.finish_sketch();
        }
        if del && self.sketch.is_none() && !asm_mode && !dwg_mode && !ctx.egui_wants_keyboard_input() {
            // (fora da janela de comparação do quadro: registra o desfazer aqui)
            let before_del = self.open.doc.clone();
            self.delete_selected();
            if self.open.doc != before_del {
                let depois = self.open.doc.clone();
                self.hist.registrar(before_del, &depois);
                self.open.modified = true;
                self.scene_dirty = true;
            }
        }
        // atalhos de vista e de comandos (só quando não há campo de texto em edição)
        if !typing && !dwg_mode {
            let dir = |x: f32, y: f32, z: f32| Some(Vec3::new(x, y, z).normalize());
            for (k, d) in [
                (K::ViewFront, dir(0., -1., 0.)),
                (K::ViewBack, dir(0., 1., 0.)),
                (K::ViewTop, dir(0., 0., 1.)),
                (K::ViewBottom, dir(0., 0., -1.)),
                (K::ViewLeft, dir(-1., 0., 0.)),
                (K::ViewRight, dir(1., 0., 0.)),
                (K::ViewIso, dir(1., -1., 1.)),
            ] {
                // no meio de um desenho o dígito é do campo de valor, mesmo no perfil com vistas em 1, 2, 3
                let to_field = self.sketch.as_ref().is_some_and(|e| e.in_step()) && !ctx.input(|i| i.modifiers.any());
                if km.pressed(ctx, k) && !to_field {
                    self.view_choice = d;
                }
            }
            // B514: no painel de um comando aberto o Tab anda entre os campos (perfil com Tab = ocultar)
            let tab_do_painel = self.session.is_some() && crate::campos::tab_do_painel(ctx) && ctx.input(|i| i.key_pressed(egui::Key::Tab));
            for (k, a) in [(K::Fit, Act::Fit), (K::Normal, Act::Normal), (K::Ortho, Act::Ortho), (K::HiddenEnv, Act::HiddenEnv), (K::Origem, Act::Origem), (K::Corte3d, Act::Corte3d)] {
                if km.pressed(ctx, k) && !(tab_do_painel && k == K::HiddenEnv) {
                    self.act(a);
                }
            }
            if km.pressed(ctx, K::CentroOrbita) {
                self.centro_da_orbita_no_cursor();
            }
            if km.pressed(ctx, K::OrbitaLivre) {
                self.alternar_orbita_livre();
            }
            if km.pressed(ctx, K::Hide) && !tab_do_painel {
                self.toggle_hide_selected();
            }
            // F2 renomeia na árvore; F5 atualiza (no modo manual); Ctrl+F5 reconstrói tudo
            if ctx.input(|i| i.key_pressed(egui::Key::F2)) {
                // o item escolhido por último na árvore (inclui parâmetros, links, publicações,
                // anotações e capturas); sem ele, o recurso selecionado
                let unico = { let m = self.multi.borrow(); if m.len() == 1 { Some(m[0]) } else { None } };
                if let Some(id) = unico {
                    self.renaming = Some(id);
                } else if let Sel::Feature(id) | Sel::Ref(id) | Sel::Folder(id) | Sel::Collector(id) = self.sel {
                    self.renaming = Some(id);
                }
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F5)) {
                let fresh = ctx.input(|i| i.modifiers.command);
                self.send_recompute(fresh);
            }
            if self.sketch.is_none() {
                let item = match self.sel {
                    Sel::Ref(id) | Sel::Folder(id) | Sel::Feature(id) => Some(id),
                    _ => None,
                };
                let geo = item.filter(|id| self.folder_of(*id).is_some_and(|f| self.doc().folder(f).is_some_and(|x| x.kind == FolderKind::Geometria)));
                if let Some(id) = geo {
                    if km.pressed(ctx, K::ClipCopy) {
                        self.clip = Some((id, false));
                        self.toast("Copiado — Ctrl+V cola na pasta selecionada", false);
                    }
                    if km.pressed(ctx, K::ClipCut) {
                        self.clip = Some((id, true));
                        self.toast("Recortado — Ctrl+V move para a pasta selecionada", false);
                    }
                    if km.pressed(ctx, K::ClipDup) {
                        if let Some(to) = self.folder_of(id) {
                            if let Some(n) = self.open.doc.duplicate_into(id, to) {
                                self.sel = self.sel_for(n);
                            }
                        }
                    }
                }
                if km.pressed(ctx, K::ClipPaste) {
                    let to = match self.sel {
                        Sel::Folder(f) if self.doc().folder(f).is_some_and(|x| x.kind == FolderKind::Geometria) => Some(f),
                        Sel::Ref(id) | Sel::Feature(id) => self.folder_of(id),
                        _ => None,
                    };
                    match to {
                        Some(f) => self.paste_into(f),
                        None => self.toast("Selecione uma pasta de geometria para colar", true),
                    }
                }
            }
            if self.sketch.is_none() && self.session.is_none() {
                for (k, c) in [
                    (K::Sketch, Cmd::Sketch),
                    (K::Extrude, Cmd::Extrude),
                    (K::Cut, Cmd::Cut),
                    (K::Revolve, Cmd::Revolve),
                    (K::Hole, Cmd::Hole),
                    (K::Fillet, Cmd::Fillet),
                    (K::Chamfer, Cmd::Chamfer),
                    (K::Plane, Cmd::Geo(crate::geo_ui::GeoKind::PlaneOffset)),
                ] {
                    if km.pressed(ctx, k) {
                        self.command(c);
                    }
                }
            }
        }

        crate::desempenho::marca("pre");
        if self.splash(root) {
            return;
        }
        if !self.started {
            let show_before = self.settings.show_start;
            self.start_screen(root);
            if self.settings.show_start != show_before || self.started {
                self.settings.save();
            }
            return;
        }

        // B363: troca de documento pedida no quadro anterior (abas, Ctrl+Tab), antes de copiar o estado
        self.documentos_inicio_do_quadro(ctx);
        let before = self.open.doc.clone();
        self.doc_trocado = false;
        let sel_before = self.sel;
        let settings_before = self.settings.clone();
        let hidden_env_before = self.hidden_env;
        crate::desempenho::marca("copias");

        self.top(root);
        self.barra_de_documentos(root);
        // B502: barras que a pessoa encaixou no topo, abaixo do menu e das abas de documento
        self.barra_de_borda(root, crate::barras_layout::Borda::Topo);
        crate::desempenho::marca("top");
        self.hover_now.set(None);
        self.atualizar_conjunto();
        crate::desempenho::marca("conjunto");
        self.titulo_da_janela(ctx);
        self.barra_de_baixo(root);
        // o painel de comando só existe com um comando aberto
        let active = if self.settings.bench == crate::settings::Bench::Desenho {
            self.dwg.as_ref().is_some_and(|s| s.active())
        } else if self.in_asm() {
            // B456: o Inserir peça é comando da coluna, como os outros
            self.asm.as_ref().is_some_and(|s| s.editing() || s.inserir.is_some())
        } else {
            self.session.is_some() || self.sketch.is_some() || self.sketch_wait_plane || self.pmi_pending.is_some() || self.sel.abre_painel(crate::pmi_minibar::open())
        };
        // B433: a coluna da esquerda (árvore ou painel do comando) reserva espaço; nada flutua sobre a peça
        // comando de verdade toma a coluna; propriedades de uma seleção dividem a coluna com a árvore
        let comando = if self.settings.bench == crate::settings::Bench::Desenho {
            self.dwg.as_ref().is_some_and(|s| s.em_comando())
        } else if self.in_asm() {
            self.asm.as_ref().is_some_and(|s| s.cmd.is_some() || s.sim_open || s.inserir.is_some())
        } else {
            self.session.is_some() || self.sketch.is_some() || self.sketch_wait_plane || self.pmi_pending.is_some()
        };
        let active = active || self.compasso_no_painel() || crate::medir_ui::no_painel(self);
        // B182: o painel da cena divide a coluna com a árvore, como as propriedades de um item
        crate::cena_ui::preparar(self);
        let active = active || self.cena_no_painel();
        // B502: barras encaixadas à esquerda ficam na beira da janela, antes da coluna
        self.barra_de_borda(root, crate::barras_layout::Borda::Esquerda);
        // B503: sem comando, a árvore fica transparente sobre a vista; com comando, a coluna reserva espaço
        let arvore_sobre = self.coluna_esquerda(root, active, comando);
        // B434: recursos da bancada à direita, só ícones (B502: e o que mais a pessoa encaixar ali)
        if self.personaliza.na_barra {
            self.barra_em_personalizacao(root);
        } else {
            self.barra_de_borda(root, crate::barras_layout::Borda::Direita);
        }
        // `area`: onde os painéis encaixam (direita e base). A vista fica com o que sobra dela
        let area = root.available_rect_before_wrap();
        crate::paineis::publicar(ctx, area, &self.settings);
        let (reserva_direita, reserva_base) = crate::paineis::reservas(ctx, area);
        let fundo_reserva = egui::Frame::new().fill(root.visuals().panel_fill);
        if reserva_direita > 0. {
            egui::Panel::right("reserva_direita").resizable(false).exact_size(reserva_direita).frame(fundo_reserva).show(root, |_| {});
        }
        if reserva_base > 0. {
            egui::Panel::bottom("reserva_base").resizable(false).exact_size(reserva_base).frame(fundo_reserva).show(root, |_| {});
        }
        self.area_util = root.available_rect_before_wrap();
        self.gerenciador_ui(ctx, area);
        // B357: os painéis de análise existem enquanto a tela está no modo e fecham pelo ✕
        crate::sup_analise::painel_curvatura(self, ctx, area);
        crate::analise_janela::painel_listras(self, ctx, area);
        crate::sup_inclinacao::painel_inclinacao(self, ctx, area);
        crate::chapa_deformacao::legenda(self, ctx, area);
        crate::dfm_ui::painel(self, ctx, area);
        crate::verificar_ui::painel(self, ctx, area);
        crate::simulacao_ui::painel(self, ctx, area);
        crate::escoamento_ui::painel(self, ctx, area);
        crate::plastico_ui::painel(self, ctx, area);
        crate::custos_ui::painel(self, ctx, area);
        self.corte3d_painel(ctx);
        crate::asm_instrucoes::painel(self, ctx, area);
        crate::comparar_ui::painel(self, ctx, area);
        crate::forma_progresso::desenhar(ctx, area, self.gen_done < self.gen_sent);
        self.painel_importar(ctx, area);
        self.painel_features(ctx, area);
        self.painel_exportar(ctx, area);
        self.painel_visualizacao(ctx, area);
        self.painel_impressao(ctx, area);
        crate::cam_ui::painel(self, ctx, area);
        crate::render_ui::painel(self, ctx, area);
        crate::linhas_ui::painel(self, ctx, area);
        self.painel_lote(ctx, area);
        crate::pmi_baloes_ui::janela(self, ctx, area);
        if let Some(id) = ctx.data(|m| m.get_temp::<Id>(egui::Id::unique("fenkra_props"))) {
            ctx.data_mut(|m| m.remove::<Id>(egui::Id::unique("fenkra_props")));
            self.props_target = Some(if self.open.doc.reference(id).is_some() { AppTarget::Ref(id) } else { AppTarget::Feature(id) });
        }
        self.props_window(ctx);
        self.wizard_window(ctx);
        crate::asm_ui::sim_window(self, ctx);
        crate::asm_ui::bom_window(self, ctx);
        crate::asm_ui::fasteners_window(self, ctx);
        crate::biblioteca_ui::painel(self, ctx, area);
        crate::asm_interf::painel(self, ctx, area);
        crate::asm_repeticao::painel(self, ctx, area);
        crate::asm_exibicao::painel(self, ctx, area);
        crate::asm_fixadores::painel(self, ctx, area);
        crate::asm_conjunto::painel(self, ctx, area);
        crate::asm_chaveta::painel(self, ctx, area);
        crate::calculo_ui::painel(self, ctx, area);
        if let Some(st) = self.asm.as_mut() {
            crate::asm_resolver::janela(st, ctx);
        }
        crate::asm_ui::contexto_window(self, ctx);
        crate::asm_ui::gears_window(self, ctx);
        crate::transmissao_ui::janela(self, ctx);
        self.sheet_window(ctx);
        crate::chapa_fab_ui::janela(ctx, &self.open.doc);
        crate::st_ui::windows(self, ctx);
        self.ctx_pointer = ctx.input(|i| i.pointer.interact_pos().or(i.pointer.latest_pos()));
        // B502: barras flutuantes e o arraste de uma barra pela alça
        self.barras_flutuantes(ctx);
        self.arraste_de_barra(ctx);
        self.settings_window(ctx);
        self.about_window(ctx);
        self.curso_quadro(ctx, area);
        if let Some(a) = self.busca_cmd.ui(ctx) {
            self.act(a);
        }
        // B322: comandos ligados aos botões do mouse 3D
        for a in std::mem::take(&mut self.mouse3d.acoes) {
            self.act(a);
        }
        self.view_menu_window(ctx);
        self.dialogs(ctx);
        crate::desempenho::marca("paineis");
        if self.settings.bench == crate::settings::Bench::Desenho {
            crate::dwg_ui::canvas(self, root);
        } else if self.in_asm() {
            let st = self.asm.as_mut().unwrap();
            if crate::medir_quadros::fase("refresh_fundo", || st.refresh_fundo(ctx)) {
                self.scene_dirty = true;
            }
            let st = self.asm.as_mut().unwrap();
            std::mem::swap(&mut self.result, &mut st.view);
            std::mem::swap(&mut self.open.doc, &mut st.view_doc);
            crate::medir_quadros::fase("viewport", || self.viewport(root, frame));
            let st = self.asm.as_mut().unwrap();
            std::mem::swap(&mut self.result, &mut st.view);
            std::mem::swap(&mut self.open.doc, &mut st.view_doc);
            crate::asm_ui::after_viewport(self, ctx);
            crate::pmi_ui::after_viewport(self);
            if self.asm.as_mut().is_some_and(|s| s.dirty || std::mem::take(&mut s.fantasma_novo)) {
                self.scene_dirty = true;
            }
        } else {
            self.viewport(root, frame);
            crate::pmi_ui::after_viewport(self);
        }
        crate::desempenho::marca("viewport");
        // B503: depois da vista e na mesma camada: só as linhas capturam o mouse, o vazio continua sendo a peça
        if arvore_sobre {
            let area_vista = self.area_util;
            self.arvore_sobre_modelo(root, area_vista);
        }
        crate::paineis::recolher(ctx, &mut self.settings);
        crate::desempenho::marca("arvore_status");
        // B608: ao fechar um comando a árvore reaparece sob o mouse parado; ela só volta a acender a
        // peça quando a pessoa mexe o mouse
        let mouse = ctx.input(|i| i.pointer.latest_pos());
        if std::mem::take(&mut self.fim_de_comando) {
            self.arvore_parada = mouse;
        }
        if !sem_correcao_b608() && self.arvore_parada.is_some_and(|p| mouse.is_none_or(|q| q.distance(p) < 6.)) {
            self.hover_now.set(None);
        } else {
            self.arvore_parada = None;
        }
        // realce dinâmico do item sob o mouse
        if self.hover_now.get() != self.hover_item {
            self.hover_item = self.hover_now.get();
            self.scene_dirty = true;
            ctx.request_repaint();
        }
        self.toasts(ctx);
        self.sugestao_leve_ui(ctx);
        self.relatorio_ui(ctx);

        // edição não destrutiva + desfazer + bloqueio de revisão congelada. Documento trocado neste
        // quadro não é edição: sem isso ele nasceria modificado, com o anterior no desfazer (B362)
        if !self.doc_trocado && self.open.doc != before {
            crate::medir_quadros::valor("doc_mudou", 1.);
            if let Some(rev) = &self.open.frozen {
                let msg = format!("Revisão {rev} está congelada. Abra a versão de trabalho para editar.");
                self.open.doc = before;
                self.toast(msg, true);
            } else {
                // B613: a quantidade do padrão por parâmetro mudou: as cópias ganham lugar no desenho
                if self.sketch.is_none() {
                    let v = self.open.doc.eval_params().unwrap_or_default();
                    self.open.doc.sincronizar_padroes(&v);
                }
                let now = ctx.input(|i| i.time);
                if now - self.last_edit > 0.8 {
                    let depois = self.open.doc.clone();
                    self.hist.registrar(before, &depois);
                } else {
                    self.hist.invalidar_refazer();
                }
                self.last_edit = now;
                self.open.modified = true;
                self.scene_dirty = true;
            }
        }
        crate::desempenho::marca("comparar_doc");
        self.sincronizar_qualidade();
        self.hist.definir_limite_mb(self.settings.historico_mb);
        // atualização automática: compara com o último documento enviado (pega também mudanças
        // feitas fora deste trecho, como Del, desfazer, assistentes e janelas)
        // com um comando aberto calcula sempre: a prévia é o motivo de ele estar aberto, e o cálculo
        // fica no fio de trás, então o modo manual não ganha nada em segurar
        let automatica = self.settings.auto_update && self.open.doc.atualizacao == ModoAtualizacao::Automatica;
        if (automatica || self.session.is_some()) && self.open.frozen.is_none() && self.needs_recompute() {
            self.request_recompute();
        }
        crate::desempenho::marca("recompute");
        let link_key = egui::Id::unique("fenkra_link_acao");
        if let Some((ext, act)) = ctx.data(|m| m.get_temp::<(Id, u8)>(link_key)) {
            ctx.data_mut(|m| m.remove::<(Id, u8)>(link_key));
            match act {
                0 => self.refresh_links(),
                1 | 2 => {
                    let other = if act == 1 { LinkState::Congelado } else { LinkState::Desativado };
                    if act == 2 {
                        // desativar de propósito não deve abrir o assistente de reparo
                        self.errors_prev = usize::MAX;
                    }
                    if let Some(e) = self.open.doc.external.iter_mut().find(|e| e.id == ext) {
                        e.state = if e.state == other { LinkState::Ativo } else { other };
                    }
                }
                3 => {
                    self.open.doc.isolate_link(ext);
                    self.toast("Link isolado: a geometria ficou fixa nesta peça", false);
                }
                _ => {
                    // assistente de relink: a janela de importação passa a religar este link
                    self.relink_ext = Some(ext);
                    self.link_open = true;
                }
            }
        }
        self.link_window(ctx);
        self.importacao_window(ctx);
        self.pub_window(ctx);
        crate::pmi_ui::style_window(self, ctx);
        self.repeat_window(ctx);
        self.extract_window(ctx);
        for x in std::mem::take(&mut self.ctx_actions) {
            self.tree_action(x);
        }
        self.janela_personalizar(ctx);
        self.macro_window(ctx);
        if let Some(id) = self.open_pending.take() {
            self.start_session(id, false, None);
        }
        self.gravar_passo(ctx);
        crate::desempenho::marca("janelas");
        if self.result.is_some() && !self.calculando() {
            if let Some(k) = self.demo_previa.take() {
                let snapshot = self.open.doc.clone();
                let id = match k {
                    crate::previa::DemoPrevia::Comando(k) => self.open.doc.add_feature(k),
                    crate::previa::DemoPrevia::Ref(k) => self.open.doc.add_geometry(k),
                    crate::previa::DemoPrevia::Plano => self.open.doc.add_offset_plane(PlaneRef::Origin(OriginPlane::XY), "30"),
                };
                self.start_session(id, true, Some(snapshot));
                // desenvolvimento: `FENKRA_DEMO_CONCLUIR=1` conclui o comando logo depois de aberto
                if std::env::var_os("FENKRA_DEMO_CONCLUIR").is_some() {
                    self.conclude_session();
                }
                if std::env::var("FENKRA_DEMO_SECAO").is_ok() {
                    ctx.data_mut(|d| d.insert_temp(crate::previa::chave_secao(), true));
                }
            }
        }
        crate::scan::quadro(self);
        if let Some(id) = self.begin_sketch_pending.take() {
            self.begin_sketch(id);
        }
        // sketch esperando o plano: escolhido na árvore ou clicado na viewport
        if self.sketch_wait_plane {
            let tree_plane = self.sel != sel_before
                && (matches!(self.sel, Sel::Origin(_)) || matches!(self.sel, Sel::Ref(id) if self.doc().reference(id).is_some_and(|r| r.kind.class() == RefClass::Plane)));
            let pick_plane = self.picks.iter().any(|p| matches!(p, crate::picking::Pick::Plane(_) | crate::picking::Pick::Face { .. }));
            if tree_plane || pick_plane {
                self.sketch_wait_plane = false;
                self.command(Cmd::Sketch);
            } else if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.sketch_wait_plane = false;
            }
        }
        if let Some(sid) = self.session.as_ref().map(|s| s.id) {
            // campos vazios do comando em edição: a seleção (viewport ou árvore) preenche. B514: com uma
            // lista ou um campo escolhido pela pessoa ativo no painel, é o painel que usa o clique
            if !self.picks.is_empty() && crate::campos::painel_consome(ctx) {
                ctx.request_repaint();
            } else if !self.picks.is_empty() && self.fill_from_selection(sid, None) {
                self.picks.clear();
            }
            let still = matches!(self.sel, Sel::Feature(x) | Sel::Ref(x) if x == sid);
            if !still && self.sel != sel_before {
                let tree_sel = self.sel;
                // ADR 0107: com uma caixa de seleção (lista) ativa, o item clicado na árvore entra nela pelo
                // mesmo caminho do clique no 3D (vira seleção do 3D e o painel o consome), e o comando continua aberto
                let da_arvore = if crate::campos::painel_consome(ctx) { crate::contrato::picks_da_arvore(self.doc(), self.result.as_ref(), &tree_sel) } else { vec![] };
                if !da_arvore.is_empty() {
                    self.picks = da_arvore;
                    self.sel = if self.open.doc.reference(sid).is_some() { Sel::Ref(sid) } else { Sel::Feature(sid) };
                } else if self.fill_from_selection(sid, Some(tree_sel)) {
                    self.sel = if self.open.doc.reference(sid).is_some() { Sel::Ref(sid) } else { Sel::Feature(sid) };
                } else if coluna::arvore_pela_seta(ctx) {
                    // B433: a árvore aberta pela seta serve para escolher entradas. Item que não preenche
                    // nenhum campo não encerra o comando: a pessoa continua nele e é avisada
                    self.sel = if self.open.doc.reference(sid).is_some() { Sel::Ref(sid) } else { Sel::Feature(sid) };
                    self.toast(tr("Este item não preenche nenhum campo vazio do comando. Limpe o campo para trocar a entrada.").to_string(), false);
                } else {
                    self.sair_da_sessao();
                }
            }
        }
        if self.sel != sel_before || self.hidden_env != hidden_env_before {
            self.scene_dirty = true;
        }
        self.personaliza_fim_do_quadro(ctx);
        if self.settings != settings_before {
            crate::desempenho::settings_mudou(&settings_before, &self.settings);
            if self.settings.acabamento != settings_before.acabamento || self.settings.theme != settings_before.theme || self.settings.theme_name != settings_before.theme_name || self.settings.ui_scale != settings_before.ui_scale || self.settings.animacoes != settings_before.animacoes || self.settings.acessibilidade != settings_before.acessibilidade {
                self.settings.apply(ctx);
            }
            if let Some(v) = self.viewport.as_mut() {
                v.camera.ortho = self.settings.ortho;
            }
            self.settings.save();
            self.scene_dirty = true;
        }

        // a primeira composição ainda não chegou: sem ela a cena seria a da peça de trás
        let esperando_vista = self.in_asm() && self.asm.as_ref().is_some_and(|s| s.view.is_none() && (s.compondo || s.dirty));
        // B579: a opção "Mostrar deformação" do painel de aba muda a cor da cena
        if crate::chapa_deformacao::sincroniza(ctx, &mut self.settings.mostrar_deformacao) {
            self.scene_dirty = true;
        }
        // o conjunto aceso é refeito aqui: um Concluir clicado neste quadro já saiu dele
        if !sem_correcao_b608() {
            self.atualizar_conjunto();
        }
        // B571: planos e eixos da origem com tamanho mínimo na tela
        if let (Some(v), Some(r)) = (self.viewport.as_ref(), self.result.as_ref()) {
            let altura = ctx.content_rect().height();
            if crate::origem3d::atualizar(&v.camera, altura, crate::picking::plane_size(r) * 0.5) {
                self.scene_dirty = true;
                ctx.request_repaint();
            }
        }
        if self.scene_dirty && !esperando_vista {
            self.ultimos_realces = self.realces_3d();
            let forma_oculta = crate::forma_ui::oculta(self);
            let asm_view = if self.in_asm() { self.asm.as_ref().and_then(|s| s.view.as_ref().map(|v| (&s.view_doc, v))) } else { None };
            let (scene_doc, scene_res) = match asm_view {
                Some((d, v)) => (d, Some(v)),
                None => (&self.open.doc, self.result.as_ref()),
            };
            if let (Some(vp), Some(r), Some(rs)) = (self.viewport.as_mut(), scene_res, frame.wgpu_render_state()) {
                // B601: na usinagem, simulação e render a cena é só a peça; a escolha gravada não muda
                let mut filtro = self.settings.filter.clone();
                if matches!(self.settings.bench, crate::settings::Bench::Cam | crate::settings::Bench::Simulacao) || crate::render_ui::aberto() || crate::simulacao_ui::aberto() || crate::escoamento_ui::aberto() {
                    filtro.sketches = false;
                    filtro.planos_origem = false;
                }
                let lum = |c: [u8; 3]| 0.3 * c[0] as f32 + 0.59 * c[1] as f32 + 0.11 * c[2] as f32;
                let opts = scene::SceneOpts {
                    editing: self.sketch.as_ref().map(|e| e.feature),
                    sel: &self.sel,
                    filter: &filtro,
                    hidden_env: self.hidden_env,
                    dark_edges: !matches!(self.settings.display, crate::render::DisplayMode::Arame) || lum(self.settings.bg_bottom) > 140.,
                    tangent_edges: self.settings.tangent_edges || self.settings.linhas.tangentes != fenkra_core::linhas_cfg::ModoTangente::Oculta || matches!(self.settings.display, crate::render::DisplayMode::Arame),
                    hilite: self.hover_item.or(self.session.as_ref().map(|s| s.id)),
                    hilite_extra: &self.asm.as_ref().filter(|_| asm_view.is_some()).map_or(&self.st_cut_hi, |s| &s.multi).iter().chain(if asm_view.is_some() { &[][..] } else { &self.selecao_extra.visto[..] }).copied().collect::<Vec<Id>>(),
                    line_w: self.settings.ref_line_width * self.settings.linhas.referencia.espessura,
                    line_dash: self.settings.ref_line_dash,
                    point_style: self.settings.point_style,
                    fantasma: crate::previa::da_sessao(self.session.as_ref().filter(|_| asm_view.is_none()), &ctx.global_style().visuals),
                    forma_oculta,
                    sombra_perfil: !self.settings.display.e_analise(),
                    curvatura: crate::sup_inclinacao::escala_do_mapa(&self.settings, &ctx.global_style().visuals),
                    deformacao: self.settings.mostrar_deformacao.then(|| crate::sup_analise::paradas(&ctx.global_style().visuals)),
                    instancias: self.asm.as_ref().filter(|_| asm_view.is_some()).map_or(&[], |s| s.instancias.as_slice()),
                };
                crate::corte3d::publicar_livres(if self.corte3d.ligado { &self.corte3d.nao_cortam } else { &[] });
                let mut s = crate::medir_quadros::fase("cena", || scene::build(scene_doc, r, &opts));
                crate::dfm_ui::decorar(&self.settings, r, &ctx.global_style().visuals, &mut s);
                if asm_view.is_none() {
                    crate::sup_qualidade::decorar(&self.settings, scene_doc, self.gen_done, &ctx.global_style().visuals, &mut s);
                }
                crate::saida_faces::decorar(&self.settings, r, &ctx.global_style().visuals, &mut s);
                crate::comparar_ui::decorar(&ctx.global_style().visuals, &mut s);
                if asm_view.is_none() {
                    crate::simulacao_ui::decorar(r, &ctx.global_style().visuals, ctx.input(|i| i.time), &mut s);
                    crate::escoamento_ui::decorar(r, &ctx.global_style().visuals, &mut s);
                }
                if let Some(sess) = self.session.as_mut().filter(|_| asm_view.is_none()) {
                    crate::previa::reter_ultima(&mut sess.ultima_valida, &mut s, r.status.get(&sess.id));
                }
                crate::impressao_ui::na_cena(self.impressao.as_ref(), &mut s);
                if asm_view.is_none() {
                    crate::cam_cena::na_cena(&ctx.global_style().visuals, &mut s);
                }
                crate::asm_ui::contexto_na_cena(self.asm.as_ref(), &mut s);
                crate::asm_cmd::na_cena(self.asm.as_ref().filter(|_| asm_view.is_some()), &ctx.global_style().visuals, ctx.input(|i| i.time), &mut s);
                crate::asm_interf::na_cena(self.asm.as_ref().filter(|_| asm_view.is_some()), &ctx.global_style().visuals, &mut s);
                crate::asm_repeticao::na_cena(self.asm.as_ref().filter(|_| asm_view.is_some()), &ctx.global_style().visuals, &mut s);
                crate::engrenagens_ui::na_cena(self.asm.as_ref().filter(|_| asm_view.is_some()), &ctx.global_style().visuals, &mut s);
                crate::asm_chaveta::na_cena(self.asm.as_ref().filter(|_| asm_view.is_some()), &ctx.global_style().visuals, &mut s);
                crate::eixo_ui::na_cena(self.asm.as_ref().filter(|_| asm_view.is_some()), &ctx.global_style().visuals, &mut s);
                crate::transmissao_ui::na_cena(self.asm.as_ref().filter(|_| asm_view.is_some()), &ctx.global_style().visuals, &mut s);
                importar::defeitos_na_cena(self.importar_relatorio.as_ref(), self.importar_defeito, &mut s);
                features::na_cena(self.features.as_ref(), &ctx.global_style().visuals, &mut s);
                crate::camada3d::na_cena(&ctx.global_style().visuals, &mut s);
                crate::medir_quadros::valor("bytes_faces", (std::mem::size_of_val(s.mesh.as_slice()) + std::mem::size_of_val(s.indices.as_slice())) as f64);
                crate::medir_quadros::valor("bytes_arestas", std::mem::size_of_val(s.edges.as_slice()) as f64);
                crate::medir_quadros::fase("subir", || vp.set_scene(rs, &s));
                if self.enquadrar_abertura.cena_subiu() {
                    self.fit_pending = true;
                }
                let grande = vp.cena_grande;
                self.scene_dirty = false;
                if grande {
                    self.toast(tr("A cena passou do que a placa de vídeo aceita: as faces não aparecem. Oculte peças ou reduza a qualidade da malha."), true);
                }
                ctx.request_repaint();
            }
        }
        crate::desempenho::marca("cena");
        // texturas: recarrega as imagens quando a lista (arquivo, escala) muda
        let key: Vec<(String, f64)> = self.open.doc.textures.iter().map(|t| (t.path.clone(), t.scale)).collect();
        if key != self.tex_key {
            if let (Some(vp), Some(rs)) = (self.viewport.as_mut(), frame.wgpu_render_state()) {
                let root = self.project.as_ref().map(|p| p.root.clone());
                let imgs: Vec<(Vec<u8>, f32)> = self
                    .open
                    .doc
                    .textures
                    .iter()
                    .map(|t| {
                        if let Some(img) = crate::texturas_prontas::imagem(&t.path) {
                            return (img, t.scale as f32);
                        }
                        // B454: relativo vale da pasta da peça; a raiz do projeto fica de reserva
                        let p = std::path::Path::new(&t.path);
                        let perto = self.open.doc.arquivo_externo(&t.path);
                        let full = match (&root, p.is_relative() && !perto.is_file()) {
                            (Some(r), true) if r.join(p).is_file() => r.join(p),
                            _ => perto,
                        };
                        (crate::render::load_texture(&full).unwrap_or_default(), t.scale as f32)
                    })
                    .collect();
                vp.set_textures(rs, &imgs);
                self.tex_key = key;
                self.scene_dirty = true;
            }
        }
        if let (Some(d), Some(vp)) = (self.view_choice.take(), self.viewport.as_mut()) {
            let before = vp.camera;
            let t = vp.camera.target;
            vp.camera.look_along(d, t);
            if let (false, Some(b)) = (self.view_menu, vp.bounds) {
                vp.camera.fit(b);
            }
            vp.animate_from(before);
        }
        // alinha a vista ao sketch recém-criado assim que o resultado dele chega
        if let Some(id) = self.align_pending {
            if self.result.as_ref().is_some_and(|r| r.sketches.iter().any(|s| s.feature == id)) && self.gen_done == self.gen_sent {
                self.align_pending = None;
                let prev = self.sel;
                self.sel = Sel::Feature(id);
                self.align_to_selection();
                self.sel = prev;
            }
        }
    }
}

/// Lema da marca (tela de carregamento e inicial).
const BRAND_TAGLINE: &str = "Projete · Dobre · Monte · Detalhe";

/// Créditos da tela Sobre: só software livre, que pode ser citado pelo nome.
const ABOUT_CREDITS: [&str; 5] = [
    "OpenCASCADE Technology 8.0.1: modelagem de sólidos (LGPL-2.1 com a exceção do OpenCASCADE)",
    "egui e eframe: interface gráfica",
    "wgpu: desenho 3D na placa de vídeo",
    "A linguagem Rust e o ecossistema de crates abertos listados em THIRD-PARTY-LICENSES",
    "Colaboradoras e colaboradores do Fenkra",
];

/// Aviso único de marcas (também em docs/README.md).
const ABOUT_MARCAS: &str = "O Fenkra não é afiliado, patrocinado nem endossado por nenhum fabricante de software de CAD. Nomes de produtos de terceiros pertencem aos seus titulares e não são usados no programa.";

/// Cor de destaque da marca: a do tema em uso (ou o azul da fênix).
fn brand_accent() -> Color32 {
    crate::theme::current().map(|t| Color32::from_rgb(t.accent[0], t.accent[1], t.accent[2])).unwrap_or(Color32::from_rgb(90, 170, 255))
}

fn ease_out(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

/// Arco girando (anel da marca): `turn` em radianos, `span` = abertura do arco.
fn ring(p: &egui::Painter, c: egui::Pos2, r: f32, turn: f32, span: f32, w: f32, col: Color32) {
    for half in [0., std::f32::consts::PI] {
        let pts: Vec<egui::Pos2> = (0..=40)
            .map(|i| {
                let a = turn + half + span * i as f32 / 40.;
                c + egui::vec2(a.cos(), a.sin()) * r
            })
            .collect();
        p.add(egui::Shape::line(pts, egui::Stroke::new(w, col)));
        // ponta brilhante
        let a = turn + half + span;
        p.circle_filled(c + egui::vec2(a.cos(), a.sin()) * r, w * 1.4, col);
    }
}

/// Logotipo em texto: "Fenkra" na cor do texto e "CAD" na cor de destaque.
fn wordmark(p: &egui::Painter, c: egui::Pos2, size: f32, text: Color32, accent: Color32) {
    let mut job = egui::text::LayoutJob::default();
    let f = egui::FontId::proportional(size);
    job.append("Fenkra", 0., egui::TextFormat { font_id: f.clone(), color: text, ..Default::default() });
    job.append(" CAD", 0., egui::TextFormat { font_id: f, color: accent, ..Default::default() });
    let g = p.layout_job(job);
    let pos = c - g.size() / 2.;
    // sublinhado em degradê sob a marca
    let y = pos.y + g.size().y + 3.;
    let mut m = egui::Mesh::default();
    let (l, r) = (pos.x + g.size().x * 0.18, pos.x + g.size().x * 0.82);
    let clear = Color32::TRANSPARENT;
    for (x, col) in [(l, clear), (c.x, accent), (r, clear)] {
        m.colored_vertex(egui::pos2(x, y), col);
        m.colored_vertex(egui::pos2(x, y + 2.), col);
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 2, 3);
    m.add_triangle(2, 3, 4);
    m.add_triangle(3, 4, 5);
    p.galley(pos, g, text);
    p.add(egui::Shape::mesh(m));
}

/// Conteúdo de cada página da janela de configurações.
/// Estilo de linha/ponto (contínua, tracejada, pontilhada etc.).
pub fn line_style_ui(ui: &mut egui::Ui, st: &mut fenkra_core::LineStyle, lines: bool, points: bool) {
    if lines {
        ui.horizontal(|ui| {
            ui.label(tr("Espessura"));
            ui.add(crate::ui_ext::slider(&mut st.width, 0.5..=8.0).suffix(" px"));
        });
        ui.horizontal(|ui| {
            ui.label(tr("Tipo de linha"));
            for (i, n) in ["━━━ contínua", "─ ─ tracejada", "─ · ─ traço-ponto", "··· pontilhada"].iter().enumerate() {
                ui.selectable_value(&mut st.dash, i as u8, tr(n));
            }
        });
    }
    if points {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Símbolo do ponto"));
            for (i, n) in ["✛ cruz 3D", "✳ asterisco", "✕ X", "○ círculo", "□ quadrado", "• ponto"].iter().enumerate() {
                ui.selectable_value(&mut st.point, i as u8, tr(n));
            }
        });
        ui.horizontal(|ui| {
            ui.label(tr("Tamanho do símbolo"));
            ui.add(crate::ui_ext::slider(&mut st.size, 3.0..=24.0).suffix(" px"));
        });
    }
}

/// Seção "Gráficos" (página Exibição): qualidade da malha, anti-serrilhamento e iluminação.
fn graficos_ui(ui: &mut egui::Ui, s: &mut Settings) {
    use fenkra_core::PresetMalha as P;
    ui.add_space(10.);
    ui.separator();
    ui.label(RichText::new(tr("Gráficos")).strong());
    let mut leve = s.modo_leve;
    if ui.checkbox(&mut leve, tr("Modo leve (computador fraco)")).on_hover_text(tr("Malha de rascunho, sem anti-serrilhamento, simplificar ao girar, iluminação simples, 2 fios no malhador e sem animações. Volume e medidas não mudam.")).changed() {
        s.definir_modo_leve(leve);
    }
    ui.label(RichText::new(tr("Combina os ajustes abaixo. Desligar devolve cada um ao que estava antes.")).weak().small());
    let g = &mut s.graficos;
    let nome = |p: P| match p {
        P::Rascunho => tr("Rascunho"),
        P::Normal => tr("Normal"),
        P::Alta => tr("Alta"),
        P::Personalizada => tr("Personalizada"),
    };
    ui.horizontal(|ui| {
        ui.label(tr("Qualidade da malha"));
        let mut p = g.preset;
        egui::ComboBox::from_id_salt("preset_malha").selected_text(nome(p)).show_ui(ui, |ui| {
            for o in P::TODOS {
                ui.selectable_value(&mut p, o, nome(o));
            }
        });
        if p != g.preset {
            g.escolher(p);
        }
    });
    if g.preset == P::Personalizada {
        let (mut rel, mut ang) = ((g.livre.desvio_rel * 1000.) as f32, g.livre.angulo_graus as f32);
        let (r0, r1) = ((QualidadeMalha::REL_MIN * 1000.) as f32, (QualidadeMalha::REL_MAX * 1000.) as f32);
        if ui.add(crate::ui_ext::slider(&mut rel, r0..=r1).text(tr("Desvio máximo (‰ da diagonal)"))).changed() {
            g.livre.desvio_rel = rel as f64 / 1000.;
        }
        if ui.add(crate::ui_ext::slider(&mut ang, QualidadeMalha::ANG_MIN as f32..=QualidadeMalha::ANG_MAX as f32).text(tr("Ângulo máximo entre triângulos (°)"))).changed() {
            g.livre.angulo_graus = ang as f64;
        }
        g.livre = g.livre.saneada();
    }
    let q = g.qualidade();
    ui.label(RichText::new(format!("{:.2} ‰ · {:.0}°", q.desvio_rel * 1000., q.angulo_graus)).weak().small());
    ui.label(RichText::new(tr("Malha mais fina deixa as curvas mais lisas, mas pesa mais. Vale para peças e montagens e só refaz a exibição, não o modelo.")).weak().small());
    ui.horizontal(|ui| {
        ui.label(tr("Anti-serrilhamento (MSAA)"));
        egui::ComboBox::from_id_salt("msaa").selected_text(g.msaa.label()).show_ui(ui, |ui| {
            for m in crate::render::Msaa::ALL {
                ui.selectable_value(&mut g.msaa, m, m.label());
            }
        });
    });
    ui.label(RichText::new(tr("Se a placa de vídeo não aceitar o valor, usa o maior que ela aceita.")).weak().small());
    ui.checkbox(&mut g.simplificar_ao_girar, tr("Simplificar ao girar"));
    ui.label(RichText::new(tr("Durante órbita, pan e zoom desenha sem anti-serrilhamento e volta à qualidade total ao parar.")).weak().small());
    ui.checkbox(&mut g.iluminacao_realista, tr("Iluminação realista"));
    ui.label(RichText::new(tr("Sombreado com luz de três pontos, ambiente de céu e chão e brilho suave. Desligado usa o sombreado simples.")).weak().small());
    let realista = g.iluminacao_realista;
    crate::render_efeitos::ui(ui, &mut g.efeitos, realista);
    desempenho_ui(ui, s);
}

/// Seção "Desempenho" (B347): limite de quadros, sincronismo vertical e contador. Cada campo tem a
/// dica no texto de apoio e no balão; as três opções valem na hora, sem reiniciar.
fn desempenho_ui(ui: &mut egui::Ui, s: &mut Settings) {
    ui.add_space(10.);
    ui.separator();
    let titulo = ui.label(RichText::new(tr("Desempenho")).strong());
    if std::env::var_os("FENKRA_DEMO_DESEMPENHO").is_some() {
        titulo.scroll_to_me(Some(egui::Align::TOP));
    }
    let dica_limite = tr("Quantos quadros por segundo o Fenkra desenha, no máximo, enquanto algo se move (girar, animar, arrastar). Parado, ele não desenha nada. Um limite menor poupa a placa de vídeo e a bateria.");
    ui.horizontal(|ui| {
        ui.label(tr("Limite de quadros")).on_hover_text(dica_limite);
        egui::ComboBox::from_id_salt("limite_quadros").selected_text(s.limite_quadros.label()).show_ui(ui, |ui| {
            for l in crate::desempenho::Limite::ALL {
                ui.selectable_value(&mut s.limite_quadros, l, l.label());
            }
        });
    });
    ui.label(RichText::new(dica_limite).weak().small());
    let dica_vsync = tr("Liga: cada quadro espera a tela atualizar, sem rasgos na imagem e com a placa descansando entre os quadros. Desliga: desenha o mais rápido que o limite deixar, o que pode rasgar a imagem e esquentar a placa. Vale na hora.");
    ui.checkbox(&mut s.vsync, tr("Sincronismo vertical (vsync)")).on_hover_text(dica_vsync);
    ui.label(RichText::new(dica_vsync).weak().small());
    let dica_contador = tr("Mostra na barra de baixo quantos quadros por segundo o Fenkra está desenhando. Parado, mostra \"em repouso\".");
    ui.checkbox(&mut s.contador_fps, tr("Mostrar contador de quadros")).on_hover_text(dica_contador);
    ui.label(RichText::new(dica_contador).weak().small());
}

fn settings_page(ui: &mut egui::Ui, page: usize, s: &mut Settings) {
    match page {
        0 => {
                ui.label(RichText::new(tr("Tema")).strong());
                ui.horizontal_wrapped(|ui| {
                    for def in crate::theme::all() {
                        if crate::theme::swatch(ui, &def, s.theme_name == def.name).on_hover_text(tr("aplicar este tema (cores, barra e fundo da viewport)")).clicked() {
                            s.theme_name = def.name.clone();
                            s.theme = if def.dark { Theme::Escuro } else { Theme::Claro };
                            s.bg_top = def.bg_top;
                            s.bg_bottom = def.bg_bottom;
                            s.menu_theme = 4;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button(tr("＋ Criar tema a partir deste")).on_hover_text(tr("grava um .json editável na pasta de temas (extensão)")).clicked() {
                        if let Some(def) = crate::theme::find(&s.theme_name) {
                            if let Ok(p) = crate::theme::export_template(&def) {
                                if let Some(d) = p.parent() {
                                    let _ = std::process::Command::new("explorer").arg(d).spawn();
                                }
                            }
                        }
                    }
                    if ui.button(tr("📂 Pasta de temas")).clicked() {
                        if let Some(d) = crate::theme::user_dir() {
                            let _ = std::fs::create_dir_all(&d);
                            let _ = std::process::Command::new("explorer").arg(d).spawn();
                        }
                    }
                    if ui.button(tr("⟳ Recarregar")).on_hover_text(tr("relê os temas da pasta (extensões instaladas)")).clicked() {
                        crate::theme::reload_user();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Idioma"));
                    ui.radio_value(&mut s.english, false, "Português");
                    ui.radio_value(&mut s.english, true, "English");
                });
                ui.add(crate::ui_ext::slider(&mut s.ui_scale, 0.75..=1.75).text("escala (fontes e controles)"));
                ui.add(crate::ui_ext::slider(&mut s.acessibilidade.escala_fonte, 0.8..=1.6).text(tr("escala só da fonte"))).on_hover_text(tr("Aumenta ou diminui só o texto, além da escala da interface."));
                ui.checkbox(&mut s.acessibilidade.paleta_segura, tr("cores seguras para daltonismo")).on_hover_text(tr("Troca verde e vermelho por azul e laranja em ok, aviso, erro e na prévia. Todo estado também tem símbolo."));
                ui.checkbox(&mut s.acessibilidade.reduzir_movimento, tr("reduzir movimento")).on_hover_text(tr("A câmera salta em vez de deslizar e a interface não anima transições."));
                crate::tela_inicial::opcao_ui(ui, s);
                ui.add(crate::ui_ext::slider(&mut s.icon_size, 20.0..=48.0).text("tamanho dos ícones"));
                ui.checkbox(&mut s.animar_icones, tr("Animar ícones")).on_hover_text(tr("Ao passar o mouse ou chegar pelo teclado, o desenho do comando se move uma vez."));
                ui.add_enabled(s.animar_icones, egui::Checkbox::new(&mut s.icones_seguem_sistema, tr("parar os ícones quando o Windows pedir menos movimento")));
                ui.checkbox(&mut s.show_labels, tr("mostrar o nome embaixo dos ícones"));
                ui.checkbox(&mut s.dica_simples, tr("dicas simples (sem animação nem passo a passo)")).on_hover_text(tr("A dica mostra só o nome e a frase do comando. Desligada, parar o mouse sobre um botão mostra também a animação e o passo a passo."));
                ui.add(crate::ui_ext::slider(&mut s.atraso_dica_ms, 100..=3000).text(tr("atraso das dicas (ms)"))).on_hover_text(tr("Quanto o mouse fica parado sobre um botão antes da dica aparecer. A animação e o passo a passo vêm 0,7 s depois."));
                crate::teclado::resumo_ui(ui);
                ui.separator();
                ui.label(RichText::new(tr("Seções da árvore")).strong());
                ui.horizontal_wrapped(|ui| {
                    for (k, n) in TREE_SECTIONS {
                        let mut on = !s.tree_hidden.iter().any(|x| x == k);
                        if ui.checkbox(&mut on, tr(n)).changed() {
                            if on {
                                s.tree_hidden.retain(|x| x != k);
                            } else {
                                s.tree_hidden.push(k.to_string());
                            }
                        }
                    }
                });
            }
        1 => {
                ui.checkbox(&mut s.gradient, tr("degradê de duas cores"));
                ui.horizontal(|ui| {
                    ui.label(if s.gradient { "Topo" } else { "Cor" });
                    if s.gradient {
                        ui.color_edit_button_srgb(&mut s.bg_top);
                        ui.label(tr("Base"));
                    }
                    ui.color_edit_button_srgb(&mut s.bg_bottom);
                });
                ui.horizontal_wrapped(|ui| {
                    for (n, t, b) in BACKGROUNDS {
                        if ui.small_button(n).clicked() {
                            s.bg_top = t;
                            s.bg_bottom = b;
                            s.gradient = t != b;
                        }
                    }
                });
                ui.separator();
                ui.label(RichText::new(tr("Pontos, linhas e curvas de referência")).strong());
                let mut st = fenkra_core::LineStyle { width: s.ref_line_width, dash: s.ref_line_dash, point: s.point_style, size: s.point_size };
                line_style_ui(ui, &mut st, true, true);
                (s.ref_line_width, s.ref_line_dash, s.point_style, s.point_size) = (st.width, st.dash, st.point, st.size);
                ui.horizontal(|ui| {
                    ui.label(tr("Centro de furo no sketch"));
                    for (i, n) in ["✳ asterisco", "✛ cruz", "⊕ círculo com cruz"].iter().enumerate() {
                        ui.selectable_value(&mut s.hole_mark, i as u8, tr(n));
                    }
                });
                ui.label(RichText::new(tr("Cada elemento pode ter estilo próprio: botão direito → Exibição → Propriedades gráficas.")).weak().small());
                ui.separator();
                ui.checkbox(&mut s.sketch_in_geometry, tr("sketch novo num plano vai para a pasta de geometria (numa face do corpo fica na linha do tempo)"));
            }
        2 => {
                use crate::keymap::{Binding, KeyAction, Preset};
                ui.horizontal(|ui| {
                    ui.label(tr("Adaptar ao meu CAD:"));
                    let cur = s.keys.preset;
                    egui::ComboBox::from_id_salt("preset").selected_text(cur.label()).show_ui(ui, |ui| {
                        for p in Preset::ALL {
                            if ui.selectable_label(cur == p, p.label()).clicked() {
                                s.keys.preset = p;
                                s.keys.custom.clear();
                                s.nav = p.nav();
                            }
                        }
                    });
                });
                if ui.button(tr("Editar a roda de comandos…")).clicked() {
                    crate::roda::ui::pedir_abrir(ui.ctx());
                }
                ui.label(RichText::new(tr("Troca o teclado e o mouse juntos, com base nos atalhos de fábrica de cada software. Clique num atalho para gravar outro (Esc cancela, Delete remove).")).weak().small());
                let capturing: Option<KeyAction> = ui.ctx().data(|d| d.get_temp(egui::Id::unique("captura_atalho")));
                egui::ScrollArea::vertical().max_height(260.).id_salt("atalhos").show(ui, |ui| {
                    egui::Grid::new("grade_atalhos").num_columns(3).striped(true).show(ui, |ui| {
                        let mut group = "";
                        for a in KeyAction::ALL {
                            if a.group() != group {
                                group = a.group();
                                ui.label(RichText::new(group).strong());
                                ui.end_row();
                            }
                            ui.label(a.label());
                            let txt = if capturing == Some(a) { "pressione…".to_string() } else { s.keys.binding(a).map(|b| b.text()).unwrap_or_else(|| "—".into()) };
                            if ui.add(egui::Button::new(txt).min_size(egui::vec2(110., 0.))).clicked() {
                                ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("captura_atalho"), a));
                            }
                            let conf = s.keys.conflicts(a);
                            if conf.is_empty() {
                                ui.label(tr(""));
                            } else {
                                ui.label(RichText::new(format!("⚠ igual a {}", conf[0].label())).color(Color32::from_rgb(255, 170, 60)).small());
                            }
                            ui.end_row();
                        }
                    });
                });
                if let Some(a) = capturing {
                    let got = ui.ctx().input(|i| {
                        i.events.iter().find_map(|e| match e {
                            egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                            _ => None,
                        })
                    });
                    if let Some((key, m)) = got {
                        match key {
                            egui::Key::Escape => {}
                            egui::Key::Delete | egui::Key::Backspace if !m.any() => s.keys.set(a, None),
                            _ => s.keys.set(a, Some(Binding { key: key.name().to_string(), ctrl: m.command, shift: m.shift, alt: m.alt })),
                        }
                        ui.ctx().data_mut(|d| d.remove::<KeyAction>(egui::Id::unique("captura_atalho")));
                    }
                }
                if ui.small_button(tr("Restaurar atalhos da predefinição")).clicked() {
                    s.keys.custom.clear();
                }
            }
        3 => {
                egui::ComboBox::from_id_salt("nav").selected_text(s.nav.label()).show_ui(ui, |ui| {
                    for n in crate::settings::NavStyle::ALL {
                        ui.selectable_value(&mut s.nav, n, n.label());
                    }
                });
                ui.label(RichText::new(s.nav.help()).weak().small());
                // B440: o que cada botão faz no perfil, tirado da mesma função que move a câmera
                crate::nav_perfil::tabela_ui(ui, s.nav, s.invert_zoom);
                ui.checkbox(&mut s.invert_zoom, tr("inverter o sentido do zoom"));
                let mut livre = !s.orbita_limitada;
                ui.checkbox(&mut livre, tr("órbita livre (360° em qualquer direção)")).on_hover_text(tr("Ligada (padrão), a câmera passa do polo e gira por cima e por baixo sem limite, com a vista de cabeça para baixo. Desligada, a inclinação para em 90° como numa mesa giratória. Atalho: Alt+L. Para definir o centro da órbita: Alt+C ou duplo clique no botão do meio sobre o modelo."));
                s.orbita_limitada = !livre;
                ui.checkbox(&mut s.zoom_no_cursor, tr("zoom em direção ao cursor")).on_hover_text(tr("A roda aproxima o ponto sob o cursor, também enquanto uma alça 3D é arrastada. Desligado, o zoom fecha sobre o centro da vista."));
                ui.separator();
                crate::ui_ext::modo_roda_ui(ui, &mut s.wheel_mode);
                ui.separator();
                crate::mouse3d::painel(ui, &mut s.mouse3d);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(tr("Selecionar:"));
                    ui.checkbox(&mut s.sel_faces, tr("faces"));
                    ui.checkbox(&mut s.sel_edges, tr("arestas"));
                    ui.checkbox(&mut s.sel_vertices, tr("vértices"));
                });
            }
        4 => {
                for m in crate::render::DisplayMode::ALL {
                    ui.radio_value(&mut s.display, m, m.label());
                }
                ui.checkbox(&mut s.edges_in_render, tr("arestas no semi-renderizado"));
                ui.checkbox(&mut s.tangent_edges, tr("arestas de tangência (fim dos raios)"));
                crate::linhas_ui::atalho(ui);
                ui.horizontal(|ui| {
                    ui.label(tr("Força do realce da seleção"));
                    ui.add(crate::ui_ext::slider(&mut s.intensidade_selecao, 0.5..=2.0));
                });
                ui.checkbox(&mut s.ortho, tr("projeção ortogonal"));
                graficos_ui(ui, s);
            }
        5 => {
                for g in crate::settings::Group::ALL {
                    ui.horizontal(|ui| {
                        ui.add_sized([110., 18.], egui::Label::new(g.label()));
                        let antes = s.dock(g);
                        let mut d = antes;
                        egui::ComboBox::from_id_salt(("dock", g.label())).selected_text(d.label()).show_ui(ui, |ui| {
                            for o in Dock::ALL {
                                ui.selectable_value(&mut d, o, o.label());
                            }
                        });
                        if d != antes {
                            s.set_dock(g, d);
                        }
                    });
                }
                ui.label(RichText::new(tr("Dica: arraste a alça de um grupo para soltá-lo e solte perto de uma borda para encaixar. O clique direito no grupo também escolhe o lugar. O lugar vale para a bancada atual.")).weak().small());
            
            ui.add_space(8.);
            ui.label(RichText::new(tr("Painéis")).strong());
            if ui.button(tr("Restaurar a posição dos painéis")).on_hover_text(tr("Volta painéis e barras desta bancada ao lugar padrão")).clicked() {
                s.restaurar_paineis();
                s.restaurar_barras();
                crate::barras_layout::esquecer_tamanhos(ui.ctx());
            }
            ui.label(RichText::new(tr("Barras soltas encaixam quando soltas perto de qualquer borda; arraste a alça de uma barra encaixada para soltá-la. Posições e tamanhos ficam salvos por bancada.")).weak().small());
        }
        6 => {
            ui.checkbox(&mut s.auto_update, tr("atualizar automaticamente a cada mudança"));
            ui.horizontal(|ui| {
                ui.label(tr("Memória do histórico de desfazer (MB, 0 = sem limite)"));
                ui.add(crate::ui_ext::dv(&mut s.historico_mb).range(0..=4096));
            });
            ui.label(RichText::new(tr("Desligado: o que mudou fica em vermelho (⟳) na árvore até você atualizar (botão ⟳ ou F5). Ctrl+F5 reconstrói tudo do zero. Os botões ⏮ ◀ ▶ ⏭ da barra de status reconstroem passo a passo, comando a comando.")).weak().small());
        }
        7 => {
                ui.horizontal(|ui| {
                    ui.label(tr("Norma"));
                    egui::ComboBox::from_id_salt("norma").selected_text(s.dim_standard.clone()).show_ui(ui, |ui| {
                        for n in ["ABNT NBR 10126", "ISO 129-1", "ASME Y14.5"] {
                            ui.selectable_value(&mut s.dim_standard, n.to_string(), n);
                        }
                    });
                });
                ui.add(crate::ui_ext::slider(&mut s.dim_decimals, 0..=4).text("casas decimais"));
                ui.add(crate::ui_ext::slider(&mut s.dim_text_height, 1.8..=7.0).text("altura do texto (mm)"));
                ui.label(RichText::new(tr("Usado pela ferramenta de cotagem do sketch e pelo desenho técnico.")).weak().small());
            }
        _ => {
                ui.checkbox(&mut s.grid, tr("grade"));
                ui.add(crate::ui_ext::slider(&mut s.grid_step, 1.0..=50.0).text("passo da grade (mm)"));
                ui.checkbox(&mut s.snaps, tr("snaps"));
                ui.checkbox(&mut s.auto_constraints, tr("restrições automáticas"));
                ui.checkbox(&mut s.snap_restringe, tr("Snap vira restrição")).on_hover_text(tr(crate::sketch_snap::DICA_RESTRINGE));
                ui.checkbox(&mut s.juntar_ao_soltar, tr("Juntar pontos ao soltar")).on_hover_text(tr(crate::sketch_snap::DICA_JUNTAR));
                ui.checkbox(&mut s.auto_dims, tr("cotas automáticas"));
                ui.label(RichText::new(tr("Aplicado pelo editor de sketch interativo (próxima alpha).")).weak().small());
            }
    }
}

/// Aba de bancada no topo: destacada (fundo e sublinhado) quando ativa; apagada quando indisponível.
fn bench_tab(ui: &mut egui::Ui, active: bool, text: &str, enabled: bool) -> egui::Response {
    let font = egui::FontId::proportional(13.5);
    let col = if !enabled {
        ui.visuals().weak_text_color().gamma_multiply(0.7)
    } else if active {
        ui.visuals().strong_text_color()
    } else {
        ui.visuals().text_color()
    };
    let g = ui.painter().layout_no_wrap(text.to_string(), font, col);
    let size = g.size() + egui::vec2(18., 6.);
    let (r, resp) = ui.allocate_exact_size(size, if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    // B321: anel de foco quando o Tab chega aqui
    let resp = crate::teclado::anel(ui, resp);
    let p = ui.painter();
    if active {
        p.rect_filled(r, egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, Color32::from_rgba_unmultiplied(70, 140, 240, 50));
        p.rect_filled(Rect::from_min_max(egui::pos2(r.left() + 4., r.bottom() - 3.), egui::pos2(r.right() - 4., r.bottom())), 1.5, Color32::from_rgb(80, 160, 255));
    } else if resp.hovered() && enabled {
        p.rect_filled(r, 6., Color32::from_rgba_unmultiplied(120, 150, 200, 30));
    }
    p.galley(r.center() - g.size() / 2., g, col);
    resp
}

/// Desenvolvimento: `FENKRA_DEMO_CAMERA=yaw,pitch,fator` (graus, graus, distância × enquadrada) gira a
/// câmera no primeiro enquadramento, para capturas reproduzíveis.
fn demo_camera(c: &mut crate::render::Camera) {
    static FEITO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let Ok(v) = std::env::var("FENKRA_DEMO_CAMERA") else { return };
    if FEITO.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let n: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if let [yaw, pitch, fator] = n[..] {
        c.yaw = yaw.to_radians();
        c.pitch = pitch.to_radians();
        c.dist *= fator;
    }
}

/// B608: só os testes desligam a correção, para mostrar que o realce fica preso sem ela.
#[cfg(test)]
pub(crate) static SEM_CORRECAO_B608: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn sem_correcao_b608() -> bool {
    #[cfg(test)]
    return SEM_CORRECAO_B608.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(test))]
    false
}
