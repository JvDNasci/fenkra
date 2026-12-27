// SPDX-License-Identifier: LGPL-2.1-or-later
//! Editor de sketch interativo na viewport (alpha.3).
//!
//! Desenho livre com o mouse sobre o plano do sketch (a vista é alinhada ao entrar), snaps,
//! restrições e cotas automáticas, ferramenta de cotagem com expressões, aplicação de restrições,
//! arraste resolvido pelo solver e cores de estado (livre / totalmente restrito / conflito).

use crate::app::{fmt, App, Sel};
use crate::render::Camera;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke};
use glam::Vec3;
use fenkra_core::sketch::{Curve, Kind, LinkSrc, SolveReport};
use fenkra_core::{FeatureKind, Id, PlaneRef, SketchData};
use fenkra_kernel::Frame;
use std::collections::{HashMap, HashSet};
use crate::i18n::tr;
use crate::sketch_canto::{Canto, ModoChanfro, Pedido};
use crate::sketch_snap::TipoSnap;

#[path = "sketch_prende.rs"]
mod prende;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Line,
    Rect,
    RectCenter,
    /// B550: retângulo inclinado por 3 pontos (lado e altura)
    Rect3,
    /// B550: paralelogramo por 3 cantos
    Parallelogram,
    Circle,
    Circle3,
    /// B550: círculo tangente a 3 linhas, círculos ou arcos
    CircleTan3,
    /// B613: elipse por centro e dois eixos
    Ellipse,
    Arc3,
    ArcCenter,
    Slot,
    Polygon,
    Point,
    Dimension,
    DimH,
    DimV,
    DimAngle,
    DimRadius,
    DimDiameter,
    Move,
    Copy,
    /// B613: girar e escalar com o valor digitado ou pelo mouse
    Rotate,
    Scale,
    /// B613: padrões do sketch, com a quantidade editável
    PatLinear,
    PatCircular,
    Mirror,
    Offset,
    Fillet,
    /// chanfro (bevel) no canto entre duas linhas
    Chamfer,
    /// spline que passa pelos pontos clicados
    Spline,
    Trim,
    Extend,
    /// B573: uma curva vira duas, com o ponto do corte em comum
    Split,
    /// converter/projetar arestas, vértices e curvas do 3D no plano (associativo)
    Convert,
    /// interseção de faces/superfícies/arestas com o plano do sketch (associativo)
    Intersect,
    Constr(CKind),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CKind {
    Coincident,
    Horizontal,
    Vertical,
    Parallel,
    /// B613: duas linhas na mesma reta
    Collinear,
    Perpendicular,
    Tangent,
    Equal,
    Concentric,
    Midpoint,
    Fixed,
    Symmetric,
}

impl CKind {
    pub fn needs(self) -> usize {
        match self {
            CKind::Horizontal | CKind::Vertical | CKind::Fixed => 1,
            CKind::Symmetric => 3,
            _ => 2,
        }
    }
}

impl Tool {
    /// (ícone, nome curto, descrição breve, descrição avançada)
    pub fn info(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Tool::Select => ("sk_selecionar", "Selecionar", "Selecionar e arrastar", "Clique para selecionar (Shift soma). Clique na sombra de um perfil fechado para pegar todas as curvas da região, com os laços internos; Shift soma, Ctrl tira. Arraste pontos, linhas, arcos, splines ou a borda de círculos: o solver mantém as restrições. Passe o mouse para ver as setas do que ainda pode se mover. Delete apaga a seleção."),
            Tool::Line => ("sk_polilinha", "Linha", "Linha / polilinha  (L)", "Cada clique cria um segmento ligado ao anterior. Clique no primeiro ponto para fechar o perfil; Esc ou botão direito termina. Perto de 0° ou 90° a linha encaixa na horizontal ou vertical e recebe a restrição; as teclas H e V forçam o eixo e Ctrl segurado desliga o encaixe."),
            Tool::Rect => ("sk_retangulo", "Retângulo", "Retângulo por 2 cantos  (R)", "Clique em dois cantos opostos. Cria 4 linhas com restrições horizontal/vertical; com cotas automáticas, recebe largura e altura."),
            Tool::RectCenter => ("sk_retangulo_centro", "Ret. centro", "Retângulo pelo centro", "Clique no centro e depois num canto. O centro fica preso à diagonal (ponto médio), ótimo para peças simétricas na origem."),
            Tool::Circle => ("sk_circulo", "Círculo", "Círculo por centro e raio  (C)", "Clique no centro e depois em um ponto da borda. Com cotas automáticas recebe o diâmetro."),
            Tool::Rect3 => ("sk_retangulo3", "Ret. 3 pontos", "Retângulo por 3 pontos", "Clique nas duas pontas de um lado, em qualquer direção, e depois na altura. Lados vizinhos ficam perpendiculares e os opostos paralelos: o retângulo pode girar."),
            Tool::Parallelogram => ("sk_paralelogramo", "Paralelogramo", "Paralelogramo por 3 cantos", "Clique em três cantos seguidos; o quarto fecha a figura. Os lados opostos ficam paralelos."),
            Tool::Circle3 => ("sk_circulo3", "Círculo 3P", "Círculo por 3 pontos", "Clique em três pontos da circunferência. Ponto existente clicado fica preso ao círculo."),
            Tool::CircleTan3 => ("sk_circulo_tangente", "Círculo tangente", "Círculo tangente a 3 elementos", "Clique em três linhas, círculos ou arcos, do lado em que o círculo deve ficar. Ele nasce com as três tangências e fica definido por elas."),
            Tool::Ellipse => ("sk_elipse", "Elipse", "Elipse por centro e eixos", "Clique no centro, na ponta de um eixo e na abertura do outro. Os dois eixos nascem como linhas de construção: cote o comprimento e o ângulo deles e a elipse acompanha."),
            Tool::Arc3 => ("sk_arco3", "Arco 3P", "Arco por 3 pontos  (A)", "Clique no início, no fim e em um ponto intermediário do arco."),
            Tool::ArcCenter => ("sk_arco_centro", "Arco centro", "Arco por centro", "Clique no centro, no início e no fim. Entre os dois lados possíveis, sai o arco menor."),
            Tool::Slot => ("sk_rasgo", "Rasgo", "Rasgo centro a centro", "Clique nos dois centros e depois na borda do rasgo: a largura total é medida na perpendicular ao eixo. Cria dois arcos tangentes às linhas, com raios iguais."),
            Tool::Polygon => ("sk_poligono", "Polígono", "Polígono regular", "Clique no centro e depois num ponto do círculo de construção: inscrito, o ponto é um vértice; circunscrito, o meio de um lado. De 3 a 40 lados, no painel ou com as teclas + e -; a tecla do modo troca inscrito e circunscrito."),
            Tool::Point => ("sk_ponto", "Ponto", "Ponto  (P)", "Ponto isolado: serve de centro de furo ou referência para cotas."),
            Tool::DimH => ("cota_horizontal", "Horizontal", "Cota horizontal", "Dois pontos ou uma linha: distância na horizontal do sketch."),
            Tool::DimV => ("cota_vertical", "Vertical", "Cota vertical", "Dois pontos ou uma linha: distância na vertical do sketch."),
            Tool::DimAngle => ("cota_angulo", "Ângulo", "Cota de ângulo", "Clique em duas linhas."),
            Tool::DimRadius => ("cota_raio", "Raio", "Cota de raio", "Clique num círculo ou arco."),
            Tool::DimDiameter => ("cota_diametro", "Diâmetro", "Cota de diâmetro", "Clique num círculo ou arco."),
            Tool::Move => ("sk_mover", "Mover", "Mover seleção", "Selecione curvas (ou clique nelas com a ferramenta), depois clique no ponto base e no destino. As restrições continuam valendo."),
            Tool::Copy => ("sk_copiar", "Copiar", "Copiar seleção", "Selecione curvas, clique no ponto base e nos destinos: cada clique cria uma cópia, com as restrições e cotas internas, até o Esc."),
            Tool::Rotate => ("sk_girar", "Girar", "Girar seleção", "Selecione curvas, clique no centro do giro e depois na nova direção, ou digite o ângulo. Linhas horizontais e verticais passam a ter cota de ângulo; o que prendia a seleção ao resto e não vale mais sai, com aviso."),
            Tool::Scale => ("sk_escalar", "Escalar", "Escalar seleção", "Selecione curvas, clique no ponto que fica parado e depois no tamanho, ou digite o fator (2 dobra, 0,5 reduz à metade). As cotas da seleção mudam junto, inclusive as que usam parâmetros."),
            Tool::PatLinear => ("sk_padrao_linear", "Padrão linear", "Padrão linear no sketch", "Selecione curvas, clique no ponto base e na posição da 2ª instância, ou digite espaçamento e ângulo. A quantidade fica numa etiqueta sobre o desenho: clique nela e troque o número. Cotar o original muda todas."),
            Tool::PatCircular => ("sk_padrao_circular", "Padrão circular", "Padrão circular no sketch", "Selecione curvas e clique no centro do giro. A quantidade fica numa etiqueta no centro: clique nela e troque o número. Apagar uma cópia pula só essa posição."),
            Tool::Mirror => ("sk_espelhar", "Espelhar", "Espelhar seleção", "Selecione curvas e clique na linha de simetria: cria a cópia espelhada com restrições de simetria."),
            Tool::Offset => ("sk_offset", "Offset", "Offset (curva paralela)", "Clique numa linha, círculo ou arco e depois onde a nova curva deve passar. A distância vira cota."),
            Tool::Fillet => ("sk_filete", "Filete", "Filete de canto", "Passe sobre um canto entre linhas ou arcos, ou numa curva perto dele, e veja o arco em prévia. O clique insere o arco tangente e abre a cota do raio; os filetes seguintes de mesmo raio ficam iguais ao primeiro, sem cota nova. Manter canto, em Avançado, deixa um ponto com as cotas do canto antigo."),
            Tool::Chamfer => ("sk_chanfro", "Chanfro", "Chanfro de canto", "Passe sobre um canto entre linhas ou arcos, ou numa curva perto dele, e veja o corte em prévia. O clique corta o canto com uma linha reta e abre a cota da distância. No painel: distâncias iguais, duas distâncias ou distância e ângulo; a primeira medida vai no lado sob o cursor."),
            Tool::Spline => ("sk_spline", "Spline", "Spline por pontos", "Cada clique adiciona um ponto por onde a curva passa. Enter, duplo clique ou botão direito termina. Os pontos continuam editáveis e podem receber cotas e restrições."),
            Tool::Trim => ("sk_aparar", "Aparar", "Aparar", "Pare o cursor no trecho: ele fica vermelho tracejado e os cortes aparecem. Clique para remover. Corte rápido: arraste o cursor sobre vários trechos e todos saem ao soltar, num só desfazer. Vale para linha, arco, círculo, elipse e spline. Shift estende; clique no vazio, botão direito ou Esc encerra."),
            Tool::Extend => ("sk_estender", "Estender", "Estender", "Pare o cursor perto da ponta de uma linha, arco, arco de elipse ou spline: a prévia vai até a próxima curva no caminho. Clique para estender. Shift apara; clique no vazio, botão direito ou Esc encerra."),
            Tool::Split => ("sk_dividir", "Dividir", "Dividir em dois", "Pare o cursor sobre uma linha, arco, círculo, elipse ou spline: o ponto do corte e os dois pedaços aparecem. Clique para dividir; o desenho não muda. O corte procura pontos presos à curva, cruzamentos e o meio. Círculo e elipse inteira pedem dois cliques. Cotas e restrições que ainda valem continuam."),
            Tool::Convert => ("sk_projetar", "Converter", "Converter / projetar 3D", "Clique em faces, arestas, vértices ou curvas do modelo: a face traz todas as bordas dela. Viram geometria fixa do sketch, projetada no plano e ligada à origem — se o 3D mudar, o sketch acompanha."),
            Tool::Intersect => ("sk_intersecao", "Interseção", "Interseção com o plano", "Clique numa face do corpo, superfície ou aresta: a curva (ou ponto) onde ela corta o plano do sketch entra como geometria fixa e associativa."),
            Tool::Dimension => ("sk_cota", "Cota", "Cotagem inteligente  (D)", "Clique num elemento: a cota fica em prévia seguindo o mouse (acima/abaixo = horizontal, ao lado = vertical, na diagonal = alinhada) e o próximo clique no vazio a posiciona. Clique num segundo elemento para cotar entre os dois (distância, ângulo, centro a centro). Botão direito: todas as cotas e restrições possíveis. O valor aceita expressões e parâmetros (ex.: L/2)."),
            Tool::Constr(k) => match k {
                CKind::Coincident => ("r_coincidente", "Coincidente", "Coincidente", "Dois pontos viram um só; ponto + curva prende o ponto sobre a curva."),
                CKind::Horizontal => ("r_horizontal", "Horizontal", "Horizontal", "Linha horizontal, ou dois pontos na mesma altura."),
                CKind::Vertical => ("r_vertical", "Vertical", "Vertical", "Linha vertical, ou dois pontos alinhados na vertical."),
                CKind::Parallel => ("r_paralela", "Paralela", "Paralela", "Duas linhas paralelas."),
                CKind::Collinear => ("r_colinear", "Colinear", "Colinear", "Linhas na mesma reta: ao mover uma, a outra acompanha. O comprimento e o vão entre elas continuam livres. Vale com os eixos do sketch."),
                CKind::Perpendicular => ("r_perpendicular", "Perpend.", "Perpendicular", "Duas linhas a 90°."),
                CKind::Tangent => ("r_tangente", "Tangente", "Tangente", "Linha e círculo/arco, dois círculos, ou spline e outra curva. Com ponto comum, a spline sai na direção da curva; sem ponto comum, ela se move até encostar."),
                CKind::Equal => ("r_igual", "Igual", "Igual", "Duas linhas de mesmo comprimento, ou dois círculos/arcos de mesmo raio."),
                CKind::Concentric => ("r_concentrica", "Concêntrica", "Concêntrica", "Círculos/arcos com o mesmo centro."),
                CKind::Midpoint => ("r_ponto_medio", "Ponto médio", "Ponto médio", "Um ponto no meio de uma linha."),
                CKind::Fixed => ("r_fixa", "Fixa", "Fixar ponto", "O ponto não se move mais."),
                CKind::Symmetric => ("r_simetrica", "Simétrica", "Simétrica", "Dois pontos simétricos em relação a uma linha."),
            },
        }
    }
    pub(crate) fn clicks_needed(self) -> usize {
        match self {
            Tool::Rect | Tool::RectCenter | Tool::Circle => 2,
            Tool::Circle3 | Tool::Arc3 | Tool::ArcCenter | Tool::Slot => 3,
            Tool::Rect3 | Tool::Parallelogram | Tool::CircleTan3 | Tool::Ellipse => 3,
            Tool::Polygon => 2,
            Tool::Point => 1,
            Tool::Move | Tool::Copy | Tool::Rotate | Tool::Scale | Tool::PatLinear => 2,
            Tool::PatCircular => 1,
            _ => 0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Ent {
    Pt(Id),
    Cv(Id),
    Cs(Id),
}

#[derive(Clone, Copy, Debug)]
struct Snap {
    uv: [f64; 2],
    point: Option<Id>,
    origin: bool,
    /// o que o glifo mostra e em que curvas o ponto novo se apoia
    tipo: TipoSnap,
    apoio: [Option<Id>; 2],
    /// o apoio vira restrição no ponto novo (restrições automáticas ligadas)
    vincula: bool,
}

impl Snap {
    fn livre(uv: [f64; 2]) -> Self {
        Snap { uv, point: None, origin: false, tipo: TipoSnap::Livre, apoio: [None; 2], vincula: false }
    }
}

struct Drag {
    pts: Vec<(Id, [f64; 2])>,
    start: [f64; 2],
    circle: Option<Id>,
    /// arco ou spline agarrados pelo corpo
    corpo: Option<Corpo>,
}

/// Curva puxada por um ponto qualquer dela: o solver decide como o resto acompanha.
#[derive(Clone, Copy)]
enum Corpo {
    Arco(Id),
    /// spline e o parâmetro agarrado
    Spline(Id, f64),
}

impl Corpo {
    fn curva(self) -> Id {
        match self {
            Corpo::Arco(c) | Corpo::Spline(c, _) => c,
        }
    }
}

pub struct SketchEdit {
    pub feature: Id,
    pub tool: Tool,
    clicks: Vec<Snap>,
    chain_last: Option<Id>,
    chain_first: Option<Id>,
    /// B548: eixo forçado pelas teclas H e V para o próximo segmento da linha
    pub(crate) forca_hv: Option<fenkra_core::sketch::EixoHv>,
    /// B551: trechos marcados pelo arraste do corte rápido (aparados juntos ao soltar)
    pub(crate) pincel: Vec<crate::sketch_relimita::Marcado>,
    /// B551: onde o cursor estava no quadro anterior do arraste (o rastro entre os dois é varrido)
    pincel_ultimo: Option<Pos2>,
    /// B573: primeiro corte de Dividir numa curva fechada, à espera do segundo
    pub(crate) divide: Option<(Id, fenkra_core::sketch_divide::Corte)>,
    pub sel: Vec<Ent>,
    drag: Option<Drag>,
    /// canto em que começou o arrasto da seleção por janela
    janela: Option<Pos2>,
    pub dim_edit: Option<(Id, String, bool)>,
    /// B102: o campo da cota pede também o nome da configuração que recebe o valor
    pub(crate) dim_config: Option<crate::cota_config::ConfigDaCota>,
    /// B552: ferramenta presa por duplo clique no ícone (cadeia de linhas, repetição das outras)
    pub preso: crate::preso::Preso,
    /// B552: a ferramenta de um elemento só fez o elemento e espera a cota ou o passo fechar
    fim_pendente: bool,
    pub report: SolveReport,
    pub construction: bool,
    pub polygon_sides: usize,
    /// o círculo do polígono fica dentro, tangente aos lados, em vez de passar nos vértices
    pub polygon_circunscrito: bool,
    /// B580: a interseção com uma face pega a seção do corpo inteiro (contorno fechado)
    pub secao_corpo: bool,
    pub prev_ortho: bool,
    hits: Vec<(Rect, Ent)>,
    /// mostra a checagem de contornos
    pub check: bool,
    /// cota em prévia: segue o mouse até o clique que a posiciona
    pending: Option<Pending>,
    /// menu rápido do botão direito
    menu: Option<QuickMenu>,
    /// arrastando o texto de uma cota
    drag_label: Option<Id>,
    /// mostra os pontos de inflexão das splines
    pub inflex: bool,
    /// spline com as alças de tangência (Bézier) à mostra
    pub handles: Option<Id>,
    /// B549: spline editada pelo polígono de controle (B-spline cúbica C2)
    pub controle: Option<Id>,
    /// último raio de filete e última distância de chanfro: o próximo canto repete
    last_fillet: Option<f64>,
    last_chamfer: Option<f64>,
    /// segunda distância e ângulo do chanfro: o próximo canto repete
    pub(crate) chanfro_segundo: Option<f64>,
    pub(crate) chanfro_angulo: f64,
    pub(crate) chanfro_modo: ModoChanfro,
    /// o canto antigo fica como ponto de construção, com as suas cotas
    pub(crate) manter_canto: bool,
    /// canto que comanda os seguintes, com o tipo e o modo em que foi feito
    canto_mestre: Option<(Canto, bool, ModoChanfro)>,
    /// texto dos campos de raio ou distância do canto, no painel
    pub(crate) texto_canto: String,
    pub(crate) texto_canto2: String,
    pub(crate) texto_angulo: String,
    /// cota de filete (`false`) ou chanfro (`true`) aberta para digitar
    round_dim: Option<(Id, bool)>,
    /// campos de valor junto ao cursor
    pub entry: ValueEntry,
    /// valores já confirmados nos passos desta forma: (rótulo do campo, texto, valor)
    typed: Vec<(&'static str, String, f64)>,
    /// última posição do cursor no plano: o teclado continua valendo com o mouse fora da vista
    last_uv: Option<[f64; 2]>,
    /// um campo da interface tinha o teclado no quadro anterior
    keyboard_busy: bool,
    /// quadros em que o foco que o Tab deu a outro campo é devolvido
    tab_guard: u8,
    /// campos do passo atual, para o painel mostrar os mesmos da viewport
    pub(crate) campos: Vec<CampoVivo>,
    /// Enter num campo do painel confirma o passo, como na viewport
    pub(crate) confirmar_campo: bool,
    /// prévia das restrições e opções da barra de seleção
    barra: crate::sketch_barra::Memoria,
    /// o que aparece na tela e o corte dos corpos: só visão, nada disso vai para o documento
    pub exibir: crate::sketch_sombra::Exibir,
    pub fatiar: bool,
    /// plano do corte em vigor, para o renderizador
    corte: Option<Frame>,
    /// contornos sombreados e o sketch de onde saíram
    sombra: Option<(SketchData, Vec<[[f64; 2]; 4]>)>,
    /// `FENKRA_DEMO_SKETCH`: cursor e opção da barra sem mouse
    pub(crate) demo_cursor: Option<[f64; 2]>,
    pub(crate) demo_opcao: Option<CKind>,
    /// `FENKRA_DEMO_SKETCH`: Shift e Ctrl segurados
    pub(crate) demo_shift: bool,
    pub(crate) demo_ctrl: bool,
    /// `FENKRA_DEMO_SKETCH`: canto de onde a janela de seleção foi puxada
    pub(crate) demo_janela: Option<[f64; 2]>,
    /// `FENKRA_DEMO_SKETCH_GESTO`: eventos de ponteiro simulados
    pub(crate) gesto: Option<crate::sketch_gesto::Gesto>,
    /// B437: escolha da origem e dos eixos no 3D
    pub(crate) posicao: crate::sketch_posicao_ui::Escolha,
    /// imagem de referência: medida em andamento, alça em arraste e textura (ADR 0154)
    pub(crate) imagem: crate::sketch_imagem_ui::Estado,
    /// B613: valores do próximo padrão e a quantidade aberta sobre o desenho
    pub(crate) padrao: crate::sketch_padrao_ui::Estado,
    /// B617: a restrição nova que não coube, com as que podem sair no lugar dela
    pub(crate) conflito: Option<crate::sketch_conflito_ui::Conflito>,
    /// o painel pediu para mostrar o que sobra
    pub(crate) ver_conflito: bool,
}

/// Campo de valor aberto agora: o painel lê daqui o rótulo e a medida atual.
pub(crate) struct CampoVivo {
    pub label: &'static str,
    pub angle: bool,
    pub value: f64,
}

/// Tecla que os campos de valor tratam.
#[derive(Clone, Copy, PartialEq, Debug)]
enum EntryKey {
    Char(char),
    Back,
    Tab { back: bool },
    Enter,
}

/// Campos de valor do comando. O teclado é lido aqui, sem caixa de texto de verdade: uma caixa com foco
/// tomaria Esc e os atalhos do sketch durante todo o desenho. Por isso um dígito abre o campo sozinho e
/// uma letra só entra depois de Tab (ou com o campo já aberto), senão é atalho.
#[derive(Clone, Default, Debug)]
pub struct ValueEntry {
    focus: usize,
    /// campos travados: (campo, texto digitado, valor)
    locks: Vec<(usize, String, f64)>,
    text: String,
    /// Tab chegou neste campo: letras de expressão entram nele
    armed: bool,
}

impl ValueEntry {
    /// As letras pertencem ao campo, não aos atalhos.
    pub fn typing(&self) -> bool {
        !self.text.is_empty() || self.armed
    }
    pub fn active(&self) -> bool {
        self.typing() || !self.locks.is_empty()
    }
    /// Valor de cada campo: o travado ou o que está sendo digitado, se já for válido.
    fn values(&self, n: usize, vars: &HashMap<String, f64>) -> Vec<Option<f64>> {
        let typed = fenkra_core::expr::eval_str(&self.text, vars).ok().filter(|_| !self.text.trim().is_empty());
        (0..n).map(|i| if i == self.focus && typed.is_some() { typed } else { self.locks.iter().find(|l| l.0 == i).map(|l| l.2) }).collect()
    }
    /// Trava o campo em foco com o texto digitado. False se a expressão não vale.
    fn commit(&mut self, vars: &HashMap<String, f64>) -> bool {
        if self.text.trim().is_empty() {
            return true;
        }
        let Ok(v) = fenkra_core::expr::eval_str(&self.text, vars) else { return false };
        let focus = self.focus;
        self.locks.retain(|l| l.0 != focus);
        self.locks.push((focus, self.text.trim().to_string(), v));
        self.text.clear();
        true
    }
    /// Texto do campo `i`, o digitado ou o travado: o painel mostra o mesmo que a viewport.
    pub(crate) fn texto_do_campo(&self, i: usize) -> String {
        if i == self.focus && !self.text.is_empty() {
            return self.text.clone();
        }
        self.locks.iter().find(|l| l.0 == i).map_or(String::new(), |l| l.1.clone())
    }
    /// O painel escreve no campo `i` como se o teclado da viewport estivesse nele; vazio destrava.
    pub(crate) fn escrever(&mut self, i: usize, texto: &str, vars: &HashMap<String, f64>) {
        if self.focus != i {
            self.encerrar_digitacao(vars);
            self.focus = i;
        }
        if texto.trim().is_empty() {
            self.locks.retain(|l| l.0 != i);
            self.text.clear();
        } else {
            self.text = texto.to_string();
        }
    }
    /// O campo perdeu o foco: trava o que vale e larga o que ficou pela metade.
    pub(crate) fn encerrar_digitacao(&mut self, vars: &HashMap<String, f64>) {
        if !self.commit(vars) {
            self.text.clear();
        }
    }
    /// Trata a tecla: (a tecla foi usada, confirmar o passo).
    fn key(&mut self, k: EntryKey, n: usize, vars: &HashMap<String, f64>) -> (bool, bool) {
        match k {
            EntryKey::Char(c) => {
                let opens = c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '(');
                if !self.typing() && !opens {
                    return (false, false);
                }
                self.text.push(c);
                (true, false)
            }
            EntryKey::Back => {
                if self.text.pop().is_some() {
                    return (true, false);
                }
                let (focus, had) = (self.focus, self.locks.len());
                self.locks.retain(|l| l.0 != focus);
                (self.locks.len() != had, false)
            }
            EntryKey::Tab { back } => {
                if !self.commit(vars) {
                    return (true, false);
                }
                self.focus = (self.focus + if back { n - 1 } else { 1 }) % n;
                self.armed = true;
                (true, false)
            }
            EntryKey::Enter => {
                let had = self.active();
                (had, had && self.commit(vars) && !self.locks.is_empty())
            }
        }
    }
}

/// Cota ainda não criada: elementos clicados e, se escolhido no menu, o tipo fixo.
struct Pending {
    sel: Vec<Ent>,
    forced: Option<Kind>,
}

struct QuickMenu {
    pos: Pos2,
    sel: Vec<Ent>,
}

enum MenuAct {
    SplInflex,
    SplHandles(Id),
    SplControle(Id),
    SplAdd(Id, [f64; 2]),
    SplAuto(Id),
    SplTan(Id, Id, u8),
    SplRemove(Id, Id),
    /// B578: as curvas da seleção viram um domínio do sketch
    Dominio,
    Dim(Kind),
    DimRef(Id),
    /// B102: abre o campo da cota já pedindo a configuração
    DimConfig(Id),
    Constr(CKind),
    Construction,
    Delete,
    Tool(Tool),
}

impl SketchEdit {
    pub fn new(feature: Id, prev_ortho: bool) -> Self {
        SketchEdit {
            feature,
            tool: Tool::Select,
            clicks: vec![],
            chain_last: None,
            chain_first: None,
            forca_hv: None,
            pincel: vec![],
            pincel_ultimo: None,
            divide: None,
            dim_config: None,
            sel: vec![],
            drag: None,
            dim_edit: None,
            preso: Default::default(),
            fim_pendente: false,
            report: SolveReport::default(),
            construction: false,
            polygon_sides: 6,
            polygon_circunscrito: false,
            secao_corpo: true,
            prev_ortho,
            hits: vec![],
            check: false,
            pending: None,
            menu: None,
            drag_label: None,
            inflex: false,
            handles: None,
            controle: None,
            last_fillet: None,
            last_chamfer: None,
            chanfro_segundo: None,
            chanfro_angulo: 45.,
            chanfro_modo: ModoChanfro::Iguais,
            manter_canto: false,
            canto_mestre: None,
            texto_angulo: String::new(),
            texto_canto2: String::new(),
            round_dim: None,
            entry: ValueEntry::default(),
            typed: vec![],
            last_uv: None,
            keyboard_busy: false,
            tab_guard: 0,
            janela: None,
            texto_canto: String::new(),
            campos: vec![],
            confirmar_campo: false,
            barra: Default::default(),
            exibir: Default::default(),
            fatiar: false,
            corte: None,
            sombra: None,
            demo_cursor: None,
            demo_opcao: None,
            demo_shift: false,
            demo_ctrl: false,
            demo_janela: None,
            gesto: None,
            posicao: Default::default(),
            imagem: Default::default(),
            padrao: Default::default(),
            conflito: None,
            ver_conflito: false,
        }
    }
    /// Plano de corte dos corpos para o renderizador, com o olho em `olho`.
    pub fn plano_de_corte(&self, olho: Vec3) -> Option<[f32; 4]> {
        self.corte.as_ref().map(|f| crate::sketch_sombra::plano_de_corte(f, [olho.x as f64, olho.y as f64, olho.z as f64]))
    }
    /// Linha em andamento a partir de um ponto do sketch.
    pub(crate) fn demo_cadeia(&mut self, p: Option<Id>) {
        self.chain_first = p;
        self.chain_last = p;
    }

    /// Linha em andamento a partir do ponto do sketch mais perto de `uv`.
    pub(crate) fn demo_clique_linha(&mut self, sk: &SketchData, uv: [f64; 2]) {
        let p = sk.points.iter().min_by(|a, b| d2([a.x, a.y], uv).total_cmp(&d2([b.x, b.y], uv))).map(|p| p.id);
        self.demo_cadeia(p);
    }

    /// Põe um ponto em arraste, como se o botão tivesse descido sobre ele.
    pub(crate) fn demo_arraste(&mut self, p: Id, de: [f64; 2]) {
        self.drag = Some(Drag { pts: vec![(p, de)], start: de, circle: None, corpo: None });
    }

    pub(crate) fn demo_clique(&mut self, uv: [f64; 2]) {
        self.clicks.push(Snap::livre(uv));
    }
    /// Troca o modo do comando sem recomeçar: os cliques dados continuam valendo, salvo se o modo novo
    /// já estaria completo com eles. Os campos recomeçam porque medem outra coisa.
    pub fn trocar_modo(&mut self, t: Tool) {
        // outro modo do mesmo comando mantém o preso
        if self.preso.esta(crate::preso::Alvo::Sk(self.tool)) {
            self.preso.prender(crate::preso::Alvo::Sk(t));
        }
        // B550: no tangente a 3 os cliques escolhem elementos; os pontos de outro modo não valem lá
        let outro_sentido = (t == Tool::CircleTan3) != (self.tool == Tool::CircleTan3);
        self.tool = t;
        if (t.clicks_needed() > 0 && self.clicks.len() >= t.clicks_needed()) || outro_sentido {
            self.clicks.clear();
        }
        self.divide = None;
        self.menu = None;
        self.entry = ValueEntry::default();
        self.typed.clear();
    }
    /// Próximo modo do comando (tecla M).
    pub fn percorrer_modo(&mut self) {
        if self.tool == Tool::Polygon {
            self.polygon_circunscrito = !self.polygon_circunscrito;
            return;
        }
        self.trocar_modo(crate::sketch_painel::proximo_modo(self.tool));
    }
    /// Botão da barra ou do painel: outro modo do mesmo comando continua o passo; o resto recomeça.
    pub fn escolher(&mut self, t: Tool) {
        if crate::sketch_painel::modos(self.tool).contains(&t) {
            self.trocar_modo(t);
        } else {
            self.set_tool(t);
        }
    }
    /// Valor que o próximo canto repete: distância do chanfro ou raio do filete.
    pub(crate) fn valor_canto(&self, chanfro: bool) -> Option<f64> {
        if chanfro { self.last_chamfer } else { self.last_fillet }
    }
    pub(crate) fn definir_canto(&mut self, chanfro: bool, v: Option<f64>) {
        if chanfro {
            self.last_chamfer = v;
        } else {
            self.last_fillet = v;
        }
    }
    /// O que o painel pede do próximo canto.
    fn pedido_canto(&self, chanfro: bool) -> Pedido {
        let base = if chanfro { Pedido::chanfro(self.last_chamfer) } else { Pedido::filete(self.last_fillet) };
        Pedido { modo: if chanfro { self.chanfro_modo } else { ModoChanfro::Iguais }, segundo: self.chanfro_segundo, angulo: self.chanfro_angulo, manter: self.manter_canto, ..base }
    }
    /// Canto que o próximo deve seguir: o último feito, se o painel ainda pede o que ele mede. Com a
    /// cota dele aberta o valor é o que estiver lá, e o painel só o recebe quando ela fechar.
    fn mestre_canto(&self, sk: &SketchData, chanfro: bool) -> Option<Canto> {
        let (m, tipo, modo) = self.canto_mestre?;
        if tipo != chanfro || (chanfro && modo != self.chanfro_modo) {
            return None;
        }
        let valor = crate::sketch_canto::medida(sk, m.cota)?;
        let aberta = self.dim_edit.is_some() && self.round_dim.is_some_and(|r| r.0 == m.cota);
        // a medida vem da geometria resolvida, que guarda o resíduo do solver
        let perto = |a: f64, b: f64| (a - b).abs() < 1e-3;
        if !aberta && !self.valor_canto(chanfro).is_some_and(|v| perto(v, valor)) {
            return None;
        }
        let segunda = m.segunda.and_then(|id| crate::sketch_canto::medida(sk, id));
        let pedida = if modo == ModoChanfro::DistanciaAngulo { Some(self.chanfro_angulo) } else { self.chanfro_segundo };
        match (segunda, pedida) {
            (Some(a), Some(b)) if !perto(a, b) => None,
            _ => Some(m),
        }
    }
    /// Destino de Mover ou Copiar confirmado. Copiar repete do mesmo ponto base até o Esc.
    fn destino_feito(&mut self, copia: bool) {
        self.clicks.truncate(usize::from(copia));
    }
    /// Canto feito: o que nasceu com cota passa a comandar e abre a cota para digitar.
    fn canto_feito(&mut self, c: Canto, chanfro: bool, seguiu: bool) {
        if !seguiu {
            self.canto_mestre = Some((c, chanfro, self.chanfro_modo));
            self.dim_edit = Some((c.cota, String::new(), true));
            self.round_dim = Some((c.cota, chanfro));
        }
    }
    /// B552/B554: chamada a cada quadro pelas ferramentas que criam um elemento. `criou`: o quadro
    /// acrescentou curva ou restrição. Sem estar presa, a ferramenta volta à seleção quando o
    /// elemento (e a cota que ele abriu) termina; presa, segue como um comando novo.
    pub(crate) fn fim_do_elemento(&mut self, tool: Tool, criou: bool) {
        if !crate::preso::de_um_so(tool) || self.tool != tool {
            return;
        }
        let presa = self.preso.esta(crate::preso::Alvo::Sk(tool));
        if criou {
            self.fim_pendente = true;
            // a linha solta não encadeia: o 1º segmento já termina a cadeia
            if tool == Tool::Line && !presa {
                self.chain_last = None;
                self.chain_first = None;
            }
        }
        if self.fim_pendente && !self.em_passo() {
            self.fim_pendente = false;
            if let crate::preso::Depois::Selecao = self.preso.ao_concluir(crate::preso::Alvo::Sk(tool)) {
                self.set_tool(Tool::Select);
            }
        }
    }
    /// Há um passo de desenho em andamento, com campos de valor à espera.
    pub fn in_step(&self) -> bool {
        !self.clicks.is_empty() || self.chain_last.is_some()
    }
    pub fn set_tool(&mut self, t: Tool) {
        self.preso.escolher(crate::preso::Alvo::Sk(t));
        self.fim_pendente = false;
        self.tool = t;
        self.clicks.clear();
        self.chain_last = None;
        self.chain_first = None;
        self.forca_hv = None;
        self.pincel.clear();
        self.divide = None;
        self.pending = None;
        self.menu = None;
        self.entry = ValueEntry::default();
        self.typed.clear();
        self.canto_mestre = None;
        // seleção prévia: as ferramentas que a aproveitam (ver `sketch_fluxo::usa_selecao`) a mantêm
        if !crate::sketch_fluxo::usa_selecao(t) {
            self.sel.clear();
        } else if crate::sketch_fluxo::cota(t) && !self.sel.is_empty() {
            self.pending = Some(Pending { sel: self.sel.clone(), forced: None });
        }
    }
    /// Índice do passo atual da ferramenta (0 a n-1), para a contagem "1 de 3".
    pub fn indice_passo(&self) -> usize {
        let curvas = self.sel.iter().any(|e| matches!(e, Ent::Cv(_)));
        match self.tool {
            Tool::Constr(_) => self.sel.len(),
            Tool::Move | Tool::Copy | Tool::Rotate | Tool::Scale | Tool::PatLinear => {
                if !curvas {
                    0
                } else {
                    1 + self.clicks.len().min(1)
                }
            }
            Tool::Mirror | Tool::Offset | Tool::PatCircular => curvas as usize,
            // a linha não guarda cliques: o passo é a cadeia em andamento
            Tool::Line => self.chain_last.is_some() as usize,
            Tool::Split => self.divide.is_some() as usize,
            t if crate::sketch_fluxo::cota(t) => self.pending.is_some() as usize,
            _ => self.clicks.len(),
        }
    }
    /// Há um passo em curso que o Esc cancela (o mesmo critério de `cancel`).
    pub fn em_passo(&self) -> bool {
        self.in_step() || self.divide.is_some() || self.pending.is_some() || self.dim_edit.is_some() || self.padrao.aberto.is_some()
    }
    /// Dica do passo atual, com contagem e o que o Esc faz: junto ao cursor e na barra de status.
    pub fn dica_passo(&self) -> String {
        crate::sketch_fluxo::dica(self.tool, self.indice_passo(), None, self.em_passo(), !self.sel.is_empty())
    }
    /// Cancela a operação em andamento; devolve false se não havia nada a cancelar.
    pub fn cancel(&mut self) -> bool {
        // B552: Esc solta a ferramenta presa
        self.preso.soltar();
        self.fim_pendente = false;
        if self.imagem.cancela() {
            return true;
        }
        // a escolha da origem no 3D sai antes de tudo
        if self.posicao.pedido.take().is_some() {
            self.posicao.primeira = None;
            return true;
        }
        if self.menu.take().is_some() || self.conflito.take().is_some() || self.padrao.aberto.take().is_some() {
            return true;
        }
        if self.entry.active() {
            self.entry = ValueEntry::default();
            return true;
        }
        self.typed.clear();
        if self.pending.take().is_some() {
            self.sel.clear();
            return true;
        }
        if !self.pincel.is_empty() {
            // B551: Esc no meio do arraste desiste dos trechos marcados
            self.pincel.clear();
            return true;
        }
        if self.divide.take().is_some() {
            return true;
        }
        if !self.clicks.is_empty() || self.chain_last.is_some() || self.dim_edit.is_some() {
            self.clicks.clear();
            self.chain_last = None;
            self.chain_first = None;
            self.forca_hv = None;
            self.dim_edit = None;
            self.dim_config = None;
            true
        } else if self.tool != Tool::Select {
            self.tool = Tool::Select;
            true
        } else if !self.sel.is_empty() {
            self.sel.clear();
            true
        } else {
            false
        }
    }
}

// ---------------------------------------------------------------- acesso ao sketch e ao plano

pub fn data(app: &App) -> Option<&SketchData> {
    let id = app.sketch.as_ref()?.feature;
    match &app.open.doc.feature(id)?.kind {
        FeatureKind::Sketch(s) => Some(&s.data),
        _ => None,
    }
}

fn plane_of(app: &App) -> Option<PlaneRef> {
    let id = app.sketch.as_ref()?.feature;
    match &app.open.doc.feature(id)?.kind {
        FeatureKind::Sketch(s) => Some(s.plane),
        _ => None,
    }
}

pub fn frame(app: &App) -> Option<Frame> {
    let id = app.sketch.as_ref()?.feature;
    let r = app.result.as_ref();
    if let Some(f) = r.and_then(|r| r.sketches.iter().find(|s| s.feature == id)).map(|s| s.frame) {
        return Some(f);
    }
    let base = match plane_of(app)? {
        PlaneRef::Origin(o) => fenkra_solidos::origin_frame(o),
        PlaneRef::Datum(d) => r?.planes.iter().find(|p| p.id == Some(d)).map(|p| p.frame)?,
    };
    Some(fenkra_solidos::profile::posiciona(base, &data(app)?.pos))
}

pub(crate) struct View {
    cam: Camera,
    rect: Rect,
    f: Frame,
}

impl View {
    pub(crate) fn to_screen(&self, uv: [f64; 2]) -> Pos2 {
        let p = self.f.point(uv[0], uv[1]);
        self.cam.project(self.rect, Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32)).unwrap_or(Pos2::new(-1e4, -1e4))
    }
    pub(crate) fn to_uv(&self, pos: Pos2) -> Option<[f64; 2]> {
        let (o, d) = self.cam.ray(self.rect, pos);
        let n = Vec3::from(self.f.normal.map(|x| x as f32));
        let po = Vec3::from(self.f.origin.map(|x| x as f32));
        let den = d.dot(n);
        if den.abs() < 1e-6 {
            return None;
        }
        let t = (po - o).dot(n) / den;
        let hit = o + d * t - po;
        let (x, y) = (Vec3::from(self.f.x.map(|v| v as f32)), Vec3::from(self.f.y().map(|v| v as f32)));
        Some([hit.dot(x) as f64, hit.dot(y) as f64])
    }
    /// pixels por milímetro (aprox.)
    fn ppm(&self) -> f32 {
        (self.to_screen([1., 0.]) - self.to_screen([0., 0.])).length().max(1e-4)
    }
}

fn seg_dist(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0., 1.);
    (a + ab * t - p).length()
}

pub(crate) fn d2(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn circum(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> Option<([f64; 2], f64)> {
    let d = 2. * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
    if d.abs() < 1e-9 {
        return None;
    }
    let sq = |p: [f64; 2]| p[0] * p[0] + p[1] * p[1];
    let ux = (sq(a) * (b[1] - c[1]) + sq(b) * (c[1] - a[1]) + sq(c) * (a[1] - b[1])) / d;
    let uy = (sq(a) * (c[0] - b[0]) + sq(b) * (a[0] - c[0]) + sq(c) * (b[0] - a[0])) / d;
    Some(([ux, uy], d2([ux, uy], a)))
}

// ---------------------------------------------------------------- operações de modelo

/// Ponto para um snap: existente, origem (cria/acha o ponto fixo da origem) ou novo.
fn point_for(sk: &mut SketchData, al: &mut impl FnMut() -> Id, s: Snap) -> Id {
    if let Some(p) = s.point {
        return p;
    }
    if s.origin {
        if let Some(p) = sk.points.iter().find(|p| p.fixed && p.x.abs() < 1e-9 && p.y.abs() < 1e-9) {
            return p.id;
        }
        return fenkra_solidos::origin_point(sk, al);
    }
    let p = sk.add_point(al, s.uv[0], s.uv[1]);
    if s.vincula {
        crate::sketch_snap::vincula(sk, al, p, s.tipo, s.apoio);
    }
    p
}

/// Fim do arraste de um ponto: cumpre o que o glifo prometeu, juntando ou guardando o apoio. Se o
/// sketch estava resolvido e deixaria de estar, desfaz: um arraste não pode criar conflito sozinho.
/// Devolve `false` nesse caso.
fn soltar_ponto(sk: &mut SketchData, al: &mut impl FnMut() -> Id, vars: &HashMap<String, f64>, p: Id, s: Snap, juntar: bool) -> bool {
    let antes = sk.clone();
    let alvo = match (juntar, s.origin) {
        (false, _) => None,
        (true, true) => Some(point_for(sk, al, s)),
        (true, false) => s.point,
    };
    // B19: a junção apaga a cota entre os dois pontos (viraria a distância de um ponto a ele mesmo);
    // para a pessoa é um conflito, e nada muda
    let cotados = |q: Id| sk.constraints.iter().any(|k| matches!(k.kind, Kind::Distance(a, b, _) | Kind::DistanceX(a, b, _) | Kind::DistanceY(a, b, _) if (a, b) == (p, q) || (a, b) == (q, p)));
    if alvo.is_some_and(cotados) {
        *sk = antes;
        return false;
    }
    match alvo {
        Some(q) => sk.juntar(al, p, q),
        None if s.vincula && s.point.is_none() => crate::sketch_snap::vincula(sk, al, p, s.tipo, s.apoio),
        None => return true,
    }
    let estava_bem = antes.clone().solve(vars, &[]).converged;
    if estava_bem && !sk.clone().solve(vars, &[]).converged {
        *sk = antes;
        return false;
    }
    true
}

pub(crate) fn is_line(sk: &SketchData, id: Id) -> bool {
    matches!(sk.curve(id).map(|c| &c.geom), Some(Curve::Line { .. }))
}
pub(crate) fn is_round(sk: &SketchData, id: Id) -> bool {
    matches!(sk.curve(id).map(|c| &c.geom), Some(Curve::Circle { .. } | Curve::Arc { .. }))
}

/// Aplica uma restrição à seleção. Devolve Err com a explicação quando a seleção não serve.
pub fn apply_constraint(sk: &mut SketchData, al: &mut impl FnMut() -> Id, k: CKind, sel: &[Ent]) -> Result<(), &'static str> {
    crate::sketch_restringe::aplicar(sk, al, k, sel)
}

pub(crate) fn line_ends(sk: &SketchData, l: Id) -> Option<(Id, Id)> {
    match sk.curve(l).map(|c| &c.geom) {
        Some(Curve::Line { a, b }) => Some((*a, *b)),
        _ => None,
    }
}

/// Centro e raio de círculo/arco.
fn center_of(sk: &SketchData, c: Id) -> Option<(Id, f64)> {
    match sk.curve(c).map(|c| &c.geom) {
        Some(Curve::Circle { c, r }) => Some((*c, *r)),
        Some(Curve::Arc { c, s, .. }) => Some((*c, d2(sk.pos(*s), sk.pos(*c)))),
        _ => None,
    }
}

fn foot(sk: &SketchData, p: Id, l: Id) -> Option<[f64; 2]> {
    let (a, b) = line_ends(sk, l)?;
    let (pa, pb, pp) = (sk.pos(a), sk.pos(b), sk.pos(p));
    let d = [pb[0] - pa[0], pb[1] - pa[1]];
    let t = ((pp[0] - pa[0]) * d[0] + (pp[1] - pa[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-12);
    Some([pa[0] + d[0] * t, pa[1] + d[1] * t])
}

/// Vértice do ângulo entre duas linhas (extremo comum ou interseção) e o extremo mais distante de cada uma.
pub(crate) fn angle_vertex(sk: &SketchData, l1: Id, l2: Id) -> Option<([f64; 2], [f64; 2], [f64; 2])> {
    let (a, b) = line_ends(sk, l1)?;
    let (c, d) = line_ends(sk, l2)?;
    let (pa, pb, pc, pd) = (sk.pos(a), sk.pos(b), sk.pos(c), sk.pos(d));
    let r = [pb[0] - pa[0], pb[1] - pa[1]];
    let q = [pd[0] - pc[0], pd[1] - pc[1]];
    let den = r[0] * q[1] - r[1] * q[0];
    let vtx = if let Some(sh) = [a, b].into_iter().find(|p| *p == c || *p == d) {
        sk.pos(sh)
    } else if den.abs() > 1e-9 {
        let t = ((pc[0] - pa[0]) * q[1] - (pc[1] - pa[1]) * q[0]) / den;
        [pa[0] + r[0] * t, pa[1] + r[1] * t]
    } else {
        [(pa[0] + pc[0]) / 2., (pa[1] + pc[1]) / 2.]
    };
    let far = |x: [f64; 2], y: [f64; 2]| if d2(x, vtx) > d2(y, vtx) { x } else { y };
    Some((vtx, far(pa, pb), far(pc, pd)))
}

/// Cotas possíveis para a seleção: (ícone, nome, cota). A primeira é a sugestão.
fn dim_options(sk: &SketchData, sel: &[Ent]) -> Vec<(&'static str, &'static str, Kind)> {
    let e = String::new;
    let mut o = vec![];
    match sel {
        // o eixo não tem comprimento: só serve de base para outra cota
        [Ent::Cv(c)] if sk.e_eixo(*c) => {}
        [Ent::Cv(c)] => match sk.curve(*c).map(|x| x.geom.clone()) {
            Some(Curve::Line { a, b }) => {
                o.push(("sk_cota", "Comprimento", Kind::Length(*c, e())));
                o.push(("cota_horizontal", "Horizontal", Kind::DistanceX(a, b, e())));
                o.push(("cota_vertical", "Vertical", Kind::DistanceY(a, b, e())));
            }
            Some(Curve::Circle { .. }) => {
                o.push(("cota_diametro", "Diâmetro", Kind::Diameter(*c, e())));
                o.push(("cota_raio", "Raio", Kind::Radius(*c, e())));
            }
            Some(Curve::Arc { .. }) => {
                o.push(("cota_raio", "Raio", Kind::Radius(*c, e())));
                o.push(("cota_diametro", "Diâmetro", Kind::Diameter(*c, e())));
            }
            // a elipse se cota pelos eixos
            Some(Curve::Ellipse { .. }) => {
                if let Some(x) = sk.elipse_de(*c) {
                    o.push(("sk_cota", "Eixo maior", Kind::Length(x.maior, e())));
                    o.push(("sk_cota", "Eixo menor", Kind::Length(x.menor, e())));
                }
            }
            _ => {}
        },
        [Ent::Pt(a), Ent::Pt(b)] => {
            o.push(("sk_cota", "Distância", Kind::Distance(*a, *b, e())));
            o.push(("cota_horizontal", "Horizontal", Kind::DistanceX(*a, *b, e())));
            o.push(("cota_vertical", "Vertical", Kind::DistanceY(*a, *b, e())));
        }
        [Ent::Cv(x), Ent::Cv(y)] => match (is_line(sk, *x), is_line(sk, *y)) {
            (true, true) => {
                // com um eixo, a distância é medida até ele, a partir da linha de verdade
                let (x, y) = if sk.e_eixo(*y) { (y, x) } else { (x, y) };
                let ((a, b), (c, d)) = (line_ends(sk, *x).unwrap(), line_ends(sk, *y).unwrap());
                let (pa, pb, pc, pd) = (sk.pos(a), sk.pos(b), sk.pos(c), sk.pos(d));
                let (r, q) = ([pb[0] - pa[0], pb[1] - pa[1]], [pd[0] - pc[0], pd[1] - pc[1]]);
                let sin = (r[0] * q[1] - r[1] * q[0]).abs() / (r[0].hypot(r[1]) * q[0].hypot(q[1])).max(1e-12);
                let ang = ("cota_angulo", "Ângulo", Kind::Angle(*x, *y, e()));
                let dist = ("sk_cota", "Distância entre linhas", Kind::PointLineDistance(c, *x, e()));
                if sin < 0.02 {
                    o.push(dist);
                    o.push(ang);
                } else {
                    o.push(ang);
                    o.push(dist);
                }
            }
            (true, false) | (false, true) => {
                let (l, r) = if is_line(sk, *x) { (*x, *y) } else { (*y, *x) };
                if let Some((ctr, _)) = center_of(sk, r) {
                    o.push(("sk_cota", "Centro à linha", Kind::PointLineDistance(ctr, l, e())));
                }
            }
            (false, false) => {
                if let (Some((c1, _)), Some((c2, _))) = (center_of(sk, *x), center_of(sk, *y)) {
                    o.push(("sk_cota", "Centro a centro", Kind::Distance(c1, c2, e())));
                    o.push(("cota_horizontal", "Horizontal", Kind::DistanceX(c1, c2, e())));
                    o.push(("cota_vertical", "Vertical", Kind::DistanceY(c1, c2, e())));
                }
            }
        },
        [Ent::Pt(p), Ent::Cv(c)] | [Ent::Cv(c), Ent::Pt(p)] => {
            if is_line(sk, *c) {
                o.push(("sk_cota", "Distância à linha", Kind::PointLineDistance(*p, *c, e())));
            } else if let Some((ctr, _)) = center_of(sk, *c) {
                o.push(("sk_cota", "Distância ao centro", Kind::Distance(*p, ctr, e())));
                o.push(("cota_horizontal", "Horizontal", Kind::DistanceX(*p, ctr, e())));
                o.push(("cota_vertical", "Vertical", Kind::DistanceY(*p, ctr, e())));
            }
        }
        _ => {}
    }
    o
}

/// As ferramentas de cota específicas só aceitam o seu tipo.
fn tool_accepts(tool: Tool, k: &Kind) -> bool {
    match tool {
        Tool::DimH => matches!(k, Kind::DistanceX(..)),
        Tool::DimV => matches!(k, Kind::DistanceY(..)),
        Tool::DimAngle => matches!(k, Kind::Angle(..) | Kind::AngleSupp(..)),
        Tool::DimRadius => matches!(k, Kind::Radius(..)),
        Tool::DimDiameter => matches!(k, Kind::Diameter(..)),
        _ => true,
    }
}

/// Escolhe a cota pela posição do mouse: acima/abaixo dos pontos → horizontal, ao lado → vertical,
/// na diagonal ou entre eles → a sugestão (alinhada). `mods` (Ctrl, Alt) forçam horizontal/vertical.
fn choose_dim(sk: &SketchData, opts: &[(&str, &str, Kind)], cur: Option<[f64; 2]>, mods: (bool, bool)) -> Option<Kind> {
    let first = opts.first()?.2.clone();
    // círculo e arco: dentro é raio, fora é diâmetro; duas linhas: o quadrante escolhe o ângulo.
    // Com a ferramenta de raio ou de diâmetro só há uma opção, e ela não troca.
    let tem = |f: fn(&Kind) -> bool| opts.iter().any(|o| f(&o.2));
    let raio_e_diametro = tem(|k| matches!(k, Kind::Radius(..))) && tem(|k| matches!(k, Kind::Diameter(..)));
    if let (true, Some(c)) = (raio_e_diametro || matches!(first, Kind::Angle(..)), cur) {
        return Some(crate::sketch_cota::pelo_cursor(sk, &first, c).unwrap_or(first));
    }
    let x = opts.iter().find(|o| matches!(o.2, Kind::DistanceX(..))).map(|o| o.2.clone());
    let y = opts.iter().find(|o| matches!(o.2, Kind::DistanceY(..))).map(|o| o.2.clone());
    match mods {
        (true, _) if x.is_some() => return x,
        (_, true) if y.is_some() => return y,
        _ => {}
    }
    if let (Some(Kind::DistanceX(a, b, s)), Some(yk), Some(c)) = (&x, &y, cur) {
        let (pa, pb) = (sk.pos(*a), sk.pos(*b));
        let in_x = c[0] > pa[0].min(pb[0]) && c[0] < pa[0].max(pb[0]);
        let in_y = c[1] > pa[1].min(pb[1]) && c[1] < pa[1].max(pb[1]);
        if in_x && !in_y {
            return Some(Kind::DistanceX(*a, *b, s.clone()));
        }
        if in_y && !in_x {
            return Some(yk.clone());
        }
    }
    Some(first)
}

/// Âncora da cota no plano: meio dos pontos medidos, centro do círculo ou vértice do ângulo.
fn dim_anchor(sk: &SketchData, k: &Kind) -> Option<[f64; 2]> {
    let mid = |a: [f64; 2], b: [f64; 2]| [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
    match k {
        Kind::Length(l, _) => line_ends(sk, *l).map(|(a, b)| mid(sk.pos(a), sk.pos(b))),
        Kind::Distance(a, b, _) | Kind::DistanceX(a, b, _) | Kind::DistanceY(a, b, _) => Some(mid(sk.pos(*a), sk.pos(*b))),
        Kind::PointLineDistance(p, l, _) => Some(mid(sk.pos(*p), foot(sk, *p, *l)?)),
        Kind::Radius(c, _) | Kind::Diameter(c, _) => center_of(sk, *c).map(|(c, _)| sk.pos(c)),
        Kind::Angle(a, b, _) | Kind::AngleSupp(a, b, _) => angle_vertex(sk, *a, *b).map(|v| v.0),
        Kind::LineAngle(l, _) => line_ends(sk, *l).map(|(a, _)| sk.pos(a)),
        _ => None,
    }
}

/// Texto da cota: valor medido, com a expressão quando não for número puro.
pub(crate) fn dim_text(sk: &SketchData, k: &Kind, reference: bool) -> String {
    let val = sk.measure(k).unwrap_or(0.);
    let expr = k.clone().value_mut().cloned().unwrap_or_default();
    let base = match k {
        Kind::Radius(..) => format!("R{}", fmt(val)),
        Kind::Diameter(..) => format!("Ø{}", fmt(val)),
        Kind::Angle(..) | Kind::AngleSupp(..) | Kind::LineAngle(..) => format!("{}°", fmt(val)),
        _ => fmt(val),
    };
    // cota de referência entre parênteses, como nos desenhos: só informa
    if reference {
        return format!("({base})");
    }
    let e = expr.trim();
    if e.is_empty() || e.replace(',', ".").parse::<f64>().is_ok() {
        base
    } else {
        format!("{e} = {base}")
    }
}

/// Desenha uma cota (linhas, setas e texto). `label`: posição do texto relativa à âncora.
/// Devolve o retângulo do texto (para clique e arraste).
fn draw_dim(painter: &egui::Painter, v: &View, sk: &SketchData, k: &Kind, label: Option<[f64; 2]>, col: Color32, dark: bool, reference: bool, ocupados: &mut Vec<Rect>) -> Option<Rect> {
    let anchor = dim_anchor(sk, k)?;
    let lpos = label.map(|o| v.to_screen([anchor[0] + o[0], anchor[1] + o[1]]));
    let st = Stroke::new(1., col);
    let arrow = |a: Pos2, b: Pos2| {
        let d = (b - a).normalized();
        let n = egui::vec2(-d.y, d.x);
        painter.add(egui::Shape::convex_polygon(vec![b, b - d * 8. + n * 3., b - d * 8. - n * 3.], col, Stroke::NONE));
    };
    let linear = |a: [f64; 2], b: [f64; 2], dir: Option<egui::Vec2>| -> Pos2 {
        let (sa, sb) = (v.to_screen(a), v.to_screen(b));
        let n = match dir {
            Some(d) => egui::vec2(-d.y, d.x),
            None => {
                let d = (sb - sa).normalized();
                egui::vec2(-d.y, d.x)
            }
        };
        // linha de cota paralela à direção medida
        let base = match (dir, lpos) {
            (Some(_), None) if (sb - Pos2::ZERO).dot(n) > (sa - Pos2::ZERO).dot(n) => sb,
            _ => sa,
        };
        let pa = sa + n * (base - sa).dot(n);
        let pb = sb + n * (base - sb).dot(n);
        let off = lpos.map(|l| (l - pa).dot(n)).unwrap_or(26.);
        let (qa, qb) = (pa + n * off, pb + n * off);
        let ext = n * 4. * off.signum();
        painter.line_segment([sa, qa + ext], Stroke::new(0.8, col));
        painter.line_segment([sb, qb + ext], Stroke::new(0.8, col));
        painter.line_segment([qa, qb], st);
        arrow(qb, qa);
        arrow(qa, qb);
        match lpos {
            Some(l) => {
                let len = (qb - qa).length().max(1e-3);
                let u = (qb - qa) / len;
                let t = (l - qa).dot(u);
                let p = qa + u * t;
                // texto fora das linhas de chamada: prolonga a linha de cota até ele
                if t < 0. {
                    painter.line_segment([qa, p], st);
                } else if t > len {
                    painter.line_segment([qb, p], st);
                }
                p
            }
            None => qa + (qb - qa) / 2. + n * 2.,
        }
    };
    let ux = (v.to_screen([1., 0.]) - v.to_screen([0., 0.])).normalized();
    let uy = (v.to_screen([0., 1.]) - v.to_screen([0., 0.])).normalized();
    let tpos = match k {
        Kind::Length(l, _) => {
            let (a, b) = line_ends(sk, *l)?;
            linear(sk.pos(a), sk.pos(b), None)
        }
        Kind::Distance(a, b, _) => linear(sk.pos(*a), sk.pos(*b), None),
        Kind::DistanceX(a, b, _) => linear(sk.pos(*a), sk.pos(*b), Some(ux)),
        Kind::DistanceY(a, b, _) => linear(sk.pos(*a), sk.pos(*b), Some(uy)),
        Kind::PointLineDistance(p, l, _) => linear(sk.pos(*p), foot(sk, *p, *l)?, None),
        Kind::Radius(cv, _) | Kind::Diameter(cv, _) => {
            let (cid, r) = center_of(sk, *cv)?;
            let ctr = sk.pos(cid);
            let dir = label.filter(|o| o[0].hypot(o[1]) > 1e-9).map(|o| {
                let l = o[0].hypot(o[1]);
                [o[0] / l, o[1] / l]
            });
            let dir = dir.unwrap_or([0.7071, 0.7071]);
            let (sc, se) = (v.to_screen(ctr), v.to_screen([ctr[0] + r * dir[0], ctr[1] + r * dir[1]]));
            let d = (se - sc).normalized();
            let out = match lpos {
                Some(l) if (l - sc).length() > (se - sc).length() + 10. => l - d * 4.,
                Some(_) => se + d * 12.,
                None => se + d * 30.,
            };
            if matches!(k, Kind::Diameter(..)) {
                let opp = v.to_screen([ctr[0] - r * dir[0], ctr[1] - r * dir[1]]);
                painter.line_segment([opp, out], st);
                arrow(sc, opp);
            } else {
                painter.line_segment([sc, out], st);
            }
            arrow(sc, se);
            lpos.unwrap_or(out + d * 4.)
        }
        Kind::Angle(l1, l2, _) | Kind::AngleSupp(l1, l2, _) => {
            let (vtx, e1, e2) = angle_vertex(sk, *l1, *l2)?;
            let sv = v.to_screen(vtx);
            let (mut a1, a2) = ((v.to_screen(e1) - sv).angle(), (v.to_screen(e2) - sv).angle());
            let mut da = a2 - a1;
            while da > std::f32::consts::PI {
                da -= std::f32::consts::TAU;
            }
            while da < -std::f32::consts::PI {
                da += std::f32::consts::TAU;
            }
            // com o texto posicionado, o arco fica no quadrante dele
            if let Some(l) = lpos {
                (a1, da) = crate::sketch_cota::setor(a1, a2, (l - sv).angle());
            }
            let ar = lpos.map(|l| (l - sv).length()).unwrap_or(34.).max(14.);
            let pts: Vec<Pos2> = (0..=24).map(|i| sv + egui::Vec2::angled(a1 + da * i as f32 / 24.) * ar).collect();
            painter.add(egui::Shape::line(pts, st));
            lpos.unwrap_or(sv + egui::Vec2::angled(a1 + da / 2.) * 46.)
        }
        Kind::LineAngle(l, _) => {
            let (a, b) = line_ends(sk, *l)?;
            let sv = v.to_screen(sk.pos(a));
            let (a1, a2) = (ux.angle(), (v.to_screen(sk.pos(b)) - sv).angle());
            let mut da = a2 - a1;
            while da > std::f32::consts::PI {
                da -= std::f32::consts::TAU;
            }
            while da < -std::f32::consts::PI {
                da += std::f32::consts::TAU;
            }
            let ar = lpos.map(|l| (l - sv).length()).unwrap_or(34.).max(14.);
            painter.line_segment([sv, sv + ux * (ar + 6.)], Stroke::new(0.8, col));
            let pts: Vec<Pos2> = (0..=24).map(|i| sv + egui::Vec2::angled(a1 + da * i as f32 / 24.) * ar).collect();
            painter.add(egui::Shape::line(pts, st));
            lpos.unwrap_or(sv + egui::Vec2::angled(a1 + da / 2.) * 46.)
        }
        _ => return None,
    };
    let galley = painter.layout_no_wrap(dim_text(sk, k, reference), egui::FontId::proportional(crate::acessibilidade::fonte_3d(12.)), col);
    // cota que cairia sobre outra desce (ou sobe) e ganha uma chamada até o lugar dela
    let pedido = Rect::from_center_size(tpos, galley.size() + egui::vec2(8., 4.));
    let r = crate::chapa_manip_ui::afasta_rotulo(pedido, ocupados, painter.clip_rect());
    ocupados.push(r);
    if r != pedido {
        painter.line_segment([tpos, r.center()], Stroke::new(0.8, col));
    }
    painter.rect_filled(r, 3., if dark { Color32::from_black_alpha(170) } else { Color32::from_white_alpha(220) });
    painter.galley(r.min + egui::vec2(4., 2.), galley, col);
    Some(r)
}

const ALL_CK: [CKind; 12] = [
    CKind::Coincident,
    CKind::Horizontal,
    CKind::Vertical,
    CKind::Parallel,
    CKind::Collinear,
    CKind::Perpendicular,
    CKind::Tangent,
    CKind::Equal,
    CKind::Concentric,
    CKind::Midpoint,
    CKind::Symmetric,
    CKind::Fixed,
];

/// Restrições que se aplicam à seleção (testadas numa cópia do sketch).
pub(crate) fn applicable(sk: &SketchData, sel: &[Ent]) -> Vec<CKind> {
    if sel.iter().all(|e| matches!(e, Ent::Cs(_))) {
        return vec![];
    }
    ALL_CK
        .iter()
        .copied()
        .filter(|k| {
            let mut c = sk.clone();
            let mut n = 0u64;
            let mut al = || {
                n += 1;
                Id(u64::MAX - n)
            };
            apply_constraint(&mut c, &mut al, *k, sel).is_ok()
        })
        .collect()
}

/// Parâmetros (ao longo da linha a→b, 0..1 = dentro) onde a linha cruza as outras curvas.
/// Traz referências (pontos, curvas, superfícies — inclusive links de outras peças) e curvas de
/// outros sketches para este sketch, associativas: a geometria acompanha a origem.
fn project_ui(app: &mut App, ui: &mut egui::Ui) {
    let (Some(f), Some(r)) = (frame(app), app.result.as_ref()) else { return };
    let Some(me) = app.sketch.as_ref().map(|e| e.feature) else { return };
    let refs: Vec<(Id, String, bool)> = r
        .points
        .iter()
        .map(|p| (p.id, format!("• {}", p.name), false))
        .chain(r.curves.iter().map(|c| (c.id, format!("∿ {}", c.name), false)))
        .chain(r.surfaces.iter().map(|s| (s.id, format!("◫ {} (interseção)", s.name), true)))
        .collect();
    let others: Vec<(Id, String)> = app
        .open
        .doc
        .features
        .iter()
        .filter(|g| g.id != me && matches!(g.kind, FeatureKind::Sketch(_)))
        .map(|g| (g.id, g.name.clone()))
        .collect();
    let mut chosen: Option<(crate::sketch_ext::External, bool)> = None;
    let mut chosen_sketch: Option<Id> = None;
    let key = egui::Id::unique("proj_constr");
    let mut constr = ui.ctx().data(|m| m.get_temp::<bool>(key)).unwrap_or(true);
    egui::CollapsingHeader::new(tr("📐 Projetar no sketch (associativo)")).default_open(false).show(ui, |ui| {
        ui.label(RichText::new(tr("Também pelas ferramentas Converter e Interseção, clicando no 3D.")).weak().small());
        ui.checkbox(&mut constr, tr("como construção"));
        if !refs.is_empty() {
            ui.label(RichText::new(tr("Referências")).strong());
        }
        for (id, n, inter) in &refs {
            if ui.button(n).clicked() {
                chosen = crate::sketch_ext::world(&app.open.doc, r, &crate::picking::Pick::Geo(*id), *inter, &f, false).map(|x| (x, *inter));
            }
        }
        if !others.is_empty() {
            ui.label(RichText::new(tr("Outros sketches (todas as curvas)")).strong());
        }
        for (id, n) in &others {
            if ui.button(format!("✏ {n}")).clicked() {
                chosen_sketch = Some(*id);
            }
        }
        if refs.is_empty() && others.is_empty() {
            ui.label(RichText::new(tr("Crie pontos, curvas ou outros sketches para projetá-los aqui.")).weak().small());
        }
    });
    ui.ctx().data_mut(|m| m.insert_temp(key, constr));
    let mut items: Vec<(crate::sketch_ext::External, bool)> = chosen.into_iter().collect();
    if let Some(s) = chosen_sketch {
        for (cid, pts) in crate::sketch_ext::sketch_curves(&app.open.doc, r, s) {
            items.push((crate::sketch_ext::External::line(LinkSrc::SketchCurve { sketch: s, curve: cid }, pts), false));
        }
    }
    if items.is_empty() {
        return;
    }
    let base = app.open.doc.peek_id();
    let mut n = 0u64;
    let mut al = || {
        n += 1;
        Id(base + n - 1)
    };
    if let Some(FeatureKind::Sketch(s)) = app.open.doc.feature_mut(me).map(|g| &mut g.kind) {
        for (x, inter) in items {
            x.add_to(&mut s.data, &mut al, &f, inter, constr);
        }
    }
    app.open.doc.reserve_ids(n);
}

/// Remove a seleção do sketch.
pub fn delete_selection(sk: &mut SketchData, sel: &[Ent]) {
    delete_selection_raw(sk, sel);
    // geometria externa cujos pontos sumiram deixa de ser atualizada
    let ids: std::collections::HashSet<Id> = sk.points.iter().map(|p| p.id).collect();
    sk.links.retain(|l| match &l.shape {
        fenkra_core::sketch::LinkShape::Poly { points, .. } => points.iter().all(|p| ids.contains(p)),
        fenkra_core::sketch::LinkShape::Circle { center, .. } => ids.contains(center),
        fenkra_core::sketch::LinkShape::Line { a, b, .. } => ids.contains(a) && ids.contains(b),
        fenkra_core::sketch::LinkShape::Arc { center, s, e, .. } | fenkra_core::sketch::LinkShape::Ellipse { center, s, e, .. } => [center, s, e].iter().all(|p| ids.contains(p)),
    });
}

fn delete_selection_raw(sk: &mut SketchData, sel: &[Ent]) {
    for e in sel {
        // a origem e os eixos são do sketch: não se apagam
        if matches!(*e, Ent::Cv(x) | Ent::Pt(x) if sk.e_da_origem(x)) {
            continue;
        }
        match *e {
            Ent::Cs(c) => sk.constraints.retain(|x| x.id != c),
            Ent::Cv(c) => sk.remove_curve(c),
            Ent::Pt(p) => {
                let users: Vec<Id> = sk.curves.iter().filter(|c| SketchData::curve_points(&c.geom).contains(&p)).map(|c| c.id).collect();
                for u in users {
                    sk.remove_curve(u);
                }
                if !sk.point(p).is_some_and(|x| x.fixed) {
                    sk.points.retain(|x| x.id != p);
                }
                sk.prune_constraints();
            }
        }
    }
}

// ---------------------------------------------------------------- comandos de criação e edição
//
// Cada comando é uma função sobre o sketch. O clique a chama no sketch de verdade e a prévia chama a
// mesma função num clone e desenha a diferença: a prévia não tem geometria própria para mentir.

/// Opções que a forma precisa conhecer.
struct Build {
    construction: bool,
    auto_dims: bool,
    sides: usize,
    circunscrito: bool,
}

/// Meio-largura do rasgo: distância do cursor ao eixo entre os centros, na perpendicular.
fn slot_radius(c1: [f64; 2], c2: [f64; 2], m: [f64; 2]) -> f64 {
    let d = [c2[0] - c1[0], c2[1] - c1[1]];
    let l = d[0].hypot(d[1]);
    if l < 1e-9 {
        return d2(c1, m).max(0.1);
    }
    (((m[0] - c1[0]) * d[1] - (m[1] - c1[1]) * d[0]) / l).abs().max(0.1)
}

/// Cria a forma dos cliques `cl`, que devem estar completos para a ferramenta, e prende cada ponto ao
/// que o clique acertou. Se a forma não existe com esses cliques, o sketch fica como estava e volta o
/// motivo.
fn build_shape(sk: &mut SketchData, al: &mut impl FnMut() -> Id, tool: Tool, cl: &[Snap], o: &Build) -> Option<&'static str> {
    let antes = sk.clone();
    let pontos: HashSet<Id> = antes.points.iter().map(|p| p.id).collect();
    let curvas: HashSet<Id> = antes.curves.iter().map(|c| c.id).collect();
    forma_dos_cliques(sk, al, tool, cl, o);
    let novas: Vec<Id> = sk.curves.iter().map(|c| c.id).filter(|c| !curvas.contains(c)).collect();
    if novas.is_empty() {
        *sk = antes;
        return Some(prende::motivo(tool));
    }
    if o.construction {
        for c in sk.curves.iter_mut().filter(|c| novas.contains(&c.id)) {
            c.construction = true;
        }
    }
    prende::cliques(sk, al, &pontos, &novas, cl);
    None
}

fn forma_dos_cliques(sk: &mut SketchData, al: &mut impl FnMut() -> Id, tool: Tool, cl: &[Snap], o: &Build) {
    let c = cl.iter().map(|x| x.uv).collect::<Vec<_>>();
    let cons = o.construction;
    match tool {
        Tool::Point => {
            let p = point_for(sk, al, cl[0]);
            sk.add_curve(al, Curve::Point { p }, cons);
        }
        Tool::Rect | Tool::RectCenter => {
            let (a, b) = if tool == Tool::Rect { (c[0], c[1]) } else { ([2. * c[0][0] - c[1][0], 2. * c[0][1] - c[1][1]], c[1]) };
            if (a[0] - b[0]).abs() > 1e-6 && (a[1] - b[1]).abs() > 1e-6 {
                let (p, l) = sk.add_rect(al, a, b, cons);
                if tool == Tool::RectCenter {
                    let ctr = point_for(sk, al, cl[0]);
                    if cl[0].point.is_none() && !cl[0].origin {
                        sk.add_curve(al, Curve::Point { p: ctr }, true);
                    }
                    let diag = sk.add_curve(al, Curve::Line { a: p[0], b: p[2] }, true);
                    sk.add_constraint(al, Kind::Midpoint(ctr, diag));
                    if let Some(q) = cl[1].point {
                        sk.merge_points(p[2], q);
                    }
                } else {
                    if let Some(q) = cl[0].point {
                        sk.merge_points(p[0], q);
                    } else if cl[0].origin {
                        let o = point_for(sk, al, cl[0]);
                        sk.merge_points(p[0], o);
                    }
                    if let Some(q) = cl[1].point {
                        sk.merge_points(p[2], q);
                    }
                }
                if o.auto_dims {
                    sk.add_constraint(al, Kind::Length(l[0], fmt((a[0] - b[0]).abs())));
                    sk.add_constraint(al, Kind::Length(l[1], fmt((a[1] - b[1]).abs())));
                }
            }
        }
        Tool::Circle => {
            let r = d2(c[0], c[1]);
            if r < 1e-6 {
                return;
            }
            let ctr = point_for(sk, al, cl[0]);
            let cv = sk.add_curve(al, Curve::Circle { c: ctr, r }, cons);
            if o.auto_dims {
                sk.add_constraint(al, Kind::Diameter(cv, fmt(2. * r)));
            }
        }
        Tool::Circle3 => {
            if let Some((ctr, r)) = circum(c[0], c[1], c[2]) {
                let pc = sk.add_point(al, ctr[0], ctr[1]);
                let cv = sk.add_curve(al, Curve::Circle { c: pc, r }, cons);
                // B550: o ponto existente clicado continua sobre o círculo
                for s in cl.iter().filter(|s| s.point.is_some() || s.origin) {
                    let q = point_for(sk, al, *s);
                    sk.add_constraint(al, Kind::PointOnCurve(q, cv));
                }
            }
        }
        Tool::Rect3 | Tool::Parallelogram => {
            let feito = if tool == Tool::Rect3 { sk.add_rect3(al, c[0], c[1], c[2], cons) } else { sk.add_paralelogramo(al, c[0], c[1], c[2], cons) };
            if let Some((p, l)) = feito {
                if o.auto_dims {
                    for k in [0, 1] {
                        let (a, b) = (sk.pos(p[k]), sk.pos(p[k + 1]));
                        sk.add_constraint(al, Kind::Length(l[k], fmt(d2(a, b))));
                    }
                }
                junta_canto(sk, al, p[0], cl[0]);
                junta_canto(sk, al, p[1], cl[1]);
                if tool == Tool::Parallelogram {
                    junta_canto(sk, al, p[2], cl[2]);
                } else if cl[2].point.is_some() || cl[2].origin {
                    // o ponto clicado para a altura fica sobre o lado oposto
                    let q = point_for(sk, al, cl[2]);
                    sk.add_constraint(al, Kind::PointOnCurve(q, l[2]));
                }
            }
        }
        Tool::CircleTan3 => {
            let mut curvas: Vec<Id> = vec![];
            for q in &c {
                match sk.apoio_perto(*q, &curvas) {
                    Some(k) => curvas.push(k),
                    None => return,
                }
            }
            sk.add_circulo_tangente(al, [curvas[0], curvas[1], curvas[2]], [c[0], c[1], c[2]], cons);
        }
        Tool::Ellipse => {
            let semi = semi_da_elipse(c[0], c[1], c[2]);
            if d2(c[0], c[1]) < 1e-6 || semi < 1e-6 {
                return;
            }
            let x = sk.add_elipse(al, c[0], c[1], semi, cons);
            if o.auto_dims {
                sk.add_constraint(al, Kind::Length(x.maior, fmt(2. * d2(c[0], c[1]))));
                sk.add_constraint(al, Kind::Length(x.menor, fmt(2. * semi)));
            }
            if let Some(Curve::Ellipse { c: pc, .. }) = sk.curve(x.curva).map(|k| k.geom.clone()) {
                junta_canto(sk, al, pc, cl[0]);
            }
            if let Some((_, ponta)) = line_ends(sk, x.maior) {
                junta_canto(sk, al, ponta, cl[1]);
            }
        }
        Tool::Arc3 | Tool::ArcCenter => {
            let geom = if tool == Tool::Arc3 {
                circum(c[0], c[2], c[1]).map(|(ctr, _)| {
                    // o arco é anti-horário: de início a fim ele passa pelo ponto do arco (c[2]) se esse
                    // ponto vem antes do fim nesse sentido; senão, início e fim trocam de papel
                    let ang = |p: [f64; 2]| (p[1] - ctr[1]).atan2(p[0] - ctr[0]);
                    let norm = |x: f64| (x % std::f64::consts::TAU + std::f64::consts::TAU) % std::f64::consts::TAU;
                    let ccw = norm(ang(c[2]) - ang(c[0])) < norm(ang(c[1]) - ang(c[0]));
                    (ctr, if ccw { (0, 1) } else { (1, 0) })
                })
            } else {
                let e = c[2];
                Some((c[0], if ((c[1][0] - c[0][0]) * (e[1] - c[0][1]) - (c[1][1] - c[0][1]) * (e[0] - c[0][0])) >= 0. { (0, 1) } else { (1, 0) }))
            };
            // sem raio, ou com o fim na direção do início, não há arco
            let nulo = tool == Tool::ArcCenter && {
                let (u, w) = ([c[1][0] - c[0][0], c[1][1] - c[0][1]], [c[2][0] - c[0][0], c[2][1] - c[0][1]]);
                let (lu, lw) = (u[0].hypot(u[1]), w[0].hypot(w[1]));
                lu < 1e-6 || lw < 1e-6 || ((u[0] * w[1] - u[1] * w[0]).abs() < 1e-9 * lu * lw && u[0] * w[0] + u[1] * w[1] > 0.)
            };
            if let (Some((ctr, order)), false) = (geom, nulo) {
                let pc = if tool == Tool::ArcCenter { point_for(sk, al, cl[0]) } else { sk.add_point(al, ctr[0], ctr[1]) };
                let (i0, i1) = if tool == Tool::Arc3 { (0, 1) } else { (1, 2) };
                let mut ends = [cl[i0], cl[i1]];
                if tool == Tool::ArcCenter {
                    // projeta o fim no raio do início
                    let r = d2(c[0], c[1]);
                    let e = c[2];
                    let de = d2(e, c[0]).max(1e-9);
                    ends[1] = Snap::livre([c[0][0] + (e[0] - c[0][0]) * r / de, c[0][1] + (e[1] - c[0][1]) * r / de]);
                }
                let ps = point_for(sk, al, ends[0]);
                let pe = point_for(sk, al, ends[1]);
                let (s, e) = if order == (0, 1) { (ps, pe) } else { (pe, ps) };
                let arc = sk.add_curve(al, Curve::Arc { c: pc, s, e }, cons);
                if o.auto_dims {
                    let r = d2(sk.pos(s), sk.pos(pc));
                    sk.add_constraint(al, Kind::Radius(arc, fmt(r)));
                }
            }
        }
        Tool::Slot => {
            if d2(c[0], c[1]) < 1e-6 {
                return;
            }
            let r = slot_radius(c[0], c[1], c[2]);
            let (c1, c2, arc) = sk.add_slot(al, c[0], c[1], r);
            if o.auto_dims {
                sk.add_constraint(al, Kind::Distance(c1, c2, fmt(d2(c[0], c[1]))));
                // o diâmetro do arco é a largura total do rasgo: a cota mostra o que a pessoa pediu
                sk.add_constraint(al, Kind::Diameter(arc, fmt(2. * r)));
            }
        }
        Tool::Polygon => {
            let r = d2(c[0], c[1]);
            if r < 1e-6 {
                return;
            }
            let a0 = (c[1][1] - c[0][1]).atan2(c[1][0] - c[0][0]);
            if o.circunscrito {
                sk.add_polygon_circunscrito(al, c[0], r, o.sides, a0);
            } else {
                sk.add_polygon(al, c[0], r, o.sides, a0);
            }
        }
        _ => {}
    }
}

/// Semieixo que o cursor `m` abre: a distância dele ao eixo já feito.
fn semi_da_elipse(c: [f64; 2], ponta: [f64; 2], m: [f64; 2]) -> f64 {
    let (u, l) = ([ponta[0] - c[0], ponta[1] - c[1]], d2(c, ponta).max(1e-12));
    ((m[0] - c[0]) * u[1] - (m[1] - c[1]) * u[0]).abs() / l
}

/// B613: padrão das curvas com os cliques `cl` (o centro, ou o ponto base e a 2ª posição).
#[allow(clippy::too_many_arguments)]
fn faz_padrao(sk: &mut SketchData, al: &mut impl FnMut() -> Id, tool: Tool, curvas: &[Id], cl: &[Snap], est: &crate::sketch_padrao_ui::Estado, digitado: &[(&'static str, String, f64)], vars: &HashMap<String, f64>) -> Result<Id, String> {
    if fenkra_core::sketch_padrao::quantidade(est.n(tool), vars)? < 2 {
        return Err("o padrão precisa de pelo menos 2 instâncias".into());
    }
    let tipo = if tool == Tool::PatCircular {
        est.circular(point_for(sk, al, cl[0]))
    } else {
        if d2(cl[0].uv, cl[1].uv) < 1e-6 {
            return Err("a 2ª posição precisa ficar longe do ponto base".into());
        }
        est.linear(cl[0].uv, cl[1].uv, digitado)
    };
    sk.add_padrao(al, tipo, curvas, est.n(tool), vars)
}

/// Canto novo juntado ao ponto existente (ou à origem) em que o clique caiu.
fn junta_canto(sk: &mut SketchData, al: &mut impl FnMut() -> Id, canto: Id, s: Snap) {
    if let Some(q) = s.point {
        sk.merge_points(canto, q);
    } else if s.origin {
        let o = point_for(sk, al, s);
        sk.merge_points(canto, o);
    }
}

/// Pontos das curvas, sem repetição.
fn points_of(sk: &SketchData, curves: &[Id]) -> Vec<Id> {
    let mut v: Vec<Id> = curves.iter().filter_map(|c| sk.curve(*c)).flat_map(|c| SketchData::curve_points(&c.geom)).collect();
    v.sort();
    v.dedup();
    v
}

/// Mover (devolve os pontos a prender no solver) ou copiar as curvas pelo vetor `d`.
fn shift_curves(sk: &mut SketchData, al: &mut impl FnMut() -> Id, curves: &[Id], d: [f64; 2], copy: bool) -> Vec<Id> {
    if !copy {
        // a cópia de padrão dá lugar ao original, e a elipse leva os eixos
        let mut pts: Vec<Id> = sk.o_que_move(curves).1.into_iter().collect();
        pts.sort();
        // Fixar prende o ponto onde ele está: o solver não o move, e mover à mão o deixaria noutro lugar
        let presos: HashSet<Id> = sk.constraints.iter().filter_map(|k| if let Kind::Fixed(p) = k.kind { Some(p) } else { None }).collect();
        for p in pts.iter().filter(|p| !presos.contains(p)) {
            if let Some(pp) = sk.point_mut(*p) {
                if !pp.fixed {
                    pp.x += d[0];
                    pp.y += d[1];
                }
            }
        }
        return pts;
    }
    let curves = &sk.com_eixos_da_elipse(curves);
    let pts = points_of(sk, curves);
    let map: HashMap<Id, Id> = pts
        .iter()
        .map(|p| {
            let q = sk.pos(*p);
            (*p, sk.add_point(al, q[0] + d[0], q[1] + d[1]))
        })
        .collect();
    let mut map = map;
    map.extend(clone_curves(sk, al, curves, &map));
    sk.copiar_elipses(&map);
    crate::sketch_espelho::copia_alcas(sk, &map, &map, |d| d);
    sk.copiar_restricoes(al, &map);
    vec![]
}

/// Copia as curvas trocando os pontos por `map`, e devolve cada curva com a sua cópia.
fn clone_curves(sk: &mut SketchData, al: &mut impl FnMut() -> Id, curves: &[Id], map: &HashMap<Id, Id>) -> HashMap<Id, Id> {
    let m = |x: Id| map[&x];
    let mut copias = HashMap::new();
    for c in curves {
        if let Some(cv) = sk.curve(*c).cloned() {
            let g = match cv.geom {
                Curve::Line { a, b } => Curve::Line { a: m(a), b: m(b) },
                Curve::Circle { c, r } => Curve::Circle { c: m(c), r },
                Curve::Arc { c, s, e } => Curve::Arc { c: m(c), s: m(s), e: m(e) },
                Curve::Point { p } => Curve::Point { p: m(p) },
                Curve::Spline { ref pts } => Curve::Spline { pts: pts.iter().map(|x| m(*x)).collect() },
                Curve::Ellipse { c, s, e, major, minor, t0, t1 } => Curve::Ellipse { c: m(c), s: m(s), e: m(e), major, minor, t0, t1 },
            };
            copias.insert(*c, sk.add_curve(al, g, cv.construction));
        }
    }
    copias
}

const OFFSET_EIXO: &str = "o eixo do sketch não tem offset: escolha uma linha desenhada";
const OFFSET_ZERO: &str = "o cursor está sobre a curva: afaste para dar a distância";

/// Curva paralela passando por `uv`. Devolve a cota da distância.
fn offset_curve(sk: &mut SketchData, al: &mut impl FnMut() -> Id, c: Id, uv: [f64; 2], construction: bool) -> Result<Id, &'static str> {
    if sk.e_eixo(c) {
        return Err(OFFSET_EIXO);
    }
    match sk.curve(c).map(|x| x.geom.clone()) {
        Some(Curve::Line { a, b }) => {
            let (pa, pb) = (sk.pos(a), sk.pos(b));
            let dd = [pb[0] - pa[0], pb[1] - pa[1]];
            let len = (dd[0] * dd[0] + dd[1] * dd[1]).sqrt().max(1e-12);
            let n = [-dd[1] / len, dd[0] / len];
            let dist = (uv[0] - pa[0]) * n[0] + (uv[1] - pa[1]) * n[1];
            if dist.abs() < 1e-6 {
                return Err(OFFSET_ZERO);
            }
            let na = sk.add_point(al, pa[0] + n[0] * dist, pa[1] + n[1] * dist);
            let nb = sk.add_point(al, pb[0] + n[0] * dist, pb[1] + n[1] * dist);
            let l2 = sk.add_curve(al, Curve::Line { a: na, b: nb }, construction);
            sk.add_constraint(al, Kind::Parallel(c, l2));
            Ok(sk.add_constraint(al, Kind::PointLineDistance(na, c, fmt(dist.abs()))))
        }
        Some(Curve::Circle { c: ctr, r }) => {
            let r2 = d2(uv, sk.pos(ctr)).max(1e-3);
            if (r2 - r).abs() < 1e-6 {
                return Err(OFFSET_ZERO);
            }
            let cv = sk.add_curve(al, Curve::Circle { c: ctr, r: r2 }, construction);
            Ok(sk.add_constraint(al, Kind::Diameter(cv, fmt(2. * r2))))
        }
        Some(Curve::Arc { c: ctr, s: ps, e: pe }) => {
            let pc = sk.pos(ctr);
            let r2 = d2(uv, pc).max(1e-3);
            if (r2 - d2(sk.pos(ps), pc)).abs() < 1e-6 {
                return Err(OFFSET_ZERO);
            }
            let at = |q: [f64; 2]| {
                let r = d2(q, pc).max(1e-12);
                [pc[0] + (q[0] - pc[0]) * r2 / r, pc[1] + (q[1] - pc[1]) * r2 / r]
            };
            let (qs, qe) = (at(sk.pos(ps)), at(sk.pos(pe)));
            let ns = sk.add_point(al, qs[0], qs[1]);
            let ne = sk.add_point(al, qe[0], qe[1]);
            let cv = sk.add_curve(al, Curve::Arc { c: ctr, s: ns, e: ne }, construction);
            Ok(sk.add_constraint(al, Kind::Radius(cv, fmt(r2))))
        }
        _ => Err("offset funciona em linha, círculo e arco"),
    }
}

/// Linhas que chegam ao ponto: (linha, ponta oposta).
pub(crate) fn lines_at(sk: &SketchData, p: Id) -> Vec<(Id, Id)> {
    sk.curves
        .iter()
        .filter_map(|c| match c.geom {
            Curve::Line { a, b } if a == p => Some((c.id, b)),
            Curve::Line { a, b } if b == p => Some((c.id, a)),
            _ => None,
        })
        .collect()
}

/// Distância que o offset de `curve` vai ter, medida no resultado `after` com a cota `dim`.
fn offset_distance(before: &SketchData, after: &SketchData, curve: Id, dim: Id) -> Option<f64> {
    let k = &after.constraints.iter().find(|x| x.id == dim)?.kind;
    let m = after.measure(k)?;
    Some(match k {
        Kind::Diameter(..) => (m / 2. - before.radius_of(curve)?).abs(),
        Kind::Radius(..) => (m - before.radius_of(curve)?).abs(),
        _ => m,
    })
}

/// Ids de um clone de prévia: longe dos do documento, e nunca gravados.
pub(crate) fn ghost_ids() -> impl FnMut() -> Id {
    let mut n = u64::MAX / 2;
    move || {
        n += 1;
        Id(n)
    }
}

/// Sketch grande demais para resolver a cada movimento: a prévia fica sem o solver.
const PREVIEW_SOLVE_POINTS: usize = 200;

/// Medida que o comando mostra (e, no campo de valor, pede) enquanto se desenha.
struct Measure {
    label: &'static str,
    angle: bool,
    value: f64,
    at: [f64; 2],
}

/// Medidas do passo atual, com `c` já clicados e o cursor em `m`.
fn measures(tool: Tool, c: &[[f64; 2]], m: [f64; 2]) -> Vec<Measure> {
    let mid = |a: [f64; 2], b: [f64; 2]| [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
    let len = |label| Measure { label, angle: false, value: d2(c[0], m), at: mid(c[0], m) };
    let dir = || Measure { label: "ângulo", angle: true, value: (m[1] - c[0][1]).atan2(m[0] - c[0][0]).to_degrees(), at: c[0] };
    match (tool, c.len()) {
        (Tool::Line | Tool::Slot | Tool::Arc3, 1) => vec![len("comprimento"), dir()],
        (Tool::Move | Tool::Copy, 1) => vec![len("distância"), dir()],
        (Tool::PatLinear, 1) => vec![len("espaçamento"), dir()],
        (Tool::Rotate, 1) => vec![Measure { label: "giro", ..dir() }],
        (Tool::Ellipse, 1) => vec![Measure { label: "eixo maior", angle: false, value: 2. * d2(c[0], m), at: mid(c[0], m) }, dir()],
        (Tool::Ellipse, 2) => vec![Measure { label: "eixo menor", angle: false, value: 2. * semi_da_elipse(c[0], c[1], m), at: m }],
        (Tool::Rect, 1) => vec![
            Measure { label: "largura", angle: false, value: (m[0] - c[0][0]).abs(), at: [(m[0] + c[0][0]) / 2., m[1]] },
            Measure { label: "altura", angle: false, value: (m[1] - c[0][1]).abs(), at: [m[0], (m[1] + c[0][1]) / 2.] },
        ],
        (Tool::RectCenter, 1) => vec![
            Measure { label: "largura", angle: false, value: 2. * (m[0] - c[0][0]).abs(), at: [c[0][0], m[1]] },
            Measure { label: "altura", angle: false, value: 2. * (m[1] - c[0][1]).abs(), at: [m[0], c[0][1]] },
        ],
        (Tool::Circle | Tool::ArcCenter, 1) => vec![len("raio")],
        (Tool::Rect3 | Tool::Parallelogram, 1) => vec![len("comprimento"), dir()],
        (Tool::Rect3, 2) => {
            let h = fenkra_core::sketch_formas::cantos_rect3(c[0], c[1], m).map_or(0., |k| d2(k[1], k[2]));
            vec![Measure { label: "altura", angle: false, value: h, at: mid(c[1], m) }]
        }
        (Tool::Parallelogram, 2) => vec![
            Measure { label: "lado", angle: false, value: d2(c[1], m), at: mid(c[1], m) },
            Measure { label: "ângulo interno", angle: true, value: abertura(c[0], c[1], m), at: c[1] },
        ],
        (Tool::Polygon, 1) => vec![len("raio"), dir()],
        (Tool::ArcCenter, 2) => {
            let a = |p: [f64; 2]| (p[1] - c[0][1]).atan2(p[0] - c[0][0]);
            let sweep = (a(m) - a(c[1])).rem_euclid(std::f64::consts::TAU).to_degrees();
            vec![Measure { label: "ângulo", angle: true, value: if sweep > 180. { 360. - sweep } else { sweep }, at: c[0] }]
        }
        (Tool::Arc3 | Tool::Circle3, 2) => circum(c[0], c[1], m).map(|(ctr, r)| Measure { label: "raio", angle: false, value: r, at: ctr }).into_iter().collect(),
        (Tool::Slot, 2) => vec![Measure { label: "largura", angle: false, value: 2. * slot_radius(c[0], c[1], m), at: m }],
        _ => vec![],
    }
}

/// Ângulo interno no canto `b` entre os lados que vão para `a` e para `m`, em graus (0 a 180).
fn abertura(a: [f64; 2], b: [f64; 2], m: [f64; 2]) -> f64 {
    let (u, w) = ([a[0] - b[0], a[1] - b[1]], [m[0] - b[0], m[1] - b[1]]);
    (u[0] * w[1] - u[1] * w[0]).abs().atan2(u[0] * w[0] + u[1] * w[1]).to_degrees()
}

/// Aonde o cursor vai com os campos travados: o inverso de `measures`. O que não está travado segue o
/// mouse `m`. Valor negativo em comprimento ou largura aponta para o lado oposto.
fn lock_cursor(tool: Tool, c: &[[f64; 2]], m: [f64; 2], locks: &[Option<f64>]) -> [f64; 2] {
    let lock = |i: usize| locks.get(i).copied().flatten();
    let polar = |o: [f64; 2], len: Option<f64>, ang: Option<f64>| {
        let d = [m[0] - o[0], m[1] - o[1]];
        let a = ang.map_or(d[1].atan2(d[0]), f64::to_radians);
        let (cs, sn) = (a.cos(), a.sin());
        // só o ângulo travado: o comprimento é a sombra do mouse nessa direção
        let l = len.unwrap_or(if ang.is_some() { d[0] * cs + d[1] * sn } else { d[0].hypot(d[1]) });
        [o[0] + l * cs, o[1] + l * sn]
    };
    let side = |d: f64| if d < 0. { -1. } else { 1. };
    match (tool, c.len()) {
        (Tool::Rotate, 1) => {
            let Some(a) = lock(0) else { return m };
            // o raio só serve para a direção: longe de zero, para ela não se perder
            polar(c[0], Some(d2(c[0], m).max(1.)), Some(a))
        }
        (Tool::Ellipse, 1) => polar(c[0], lock(0).map(|a| a / 2.), lock(1)),
        (Tool::Ellipse, 2) => {
            let Some(b) = lock(0).map(f64::abs) else { return m };
            let (u, l) = ([c[1][0] - c[0][0], c[1][1] - c[0][1]], d2(c[0], c[1]).max(1e-9));
            let n = [-u[1] / l, u[0] / l];
            let h = side((m[0] - c[0][0]) * n[0] + (m[1] - c[0][1]) * n[1]) * b / 2.;
            [c[0][0] + n[0] * h, c[0][1] + n[1] * h]
        }
        (Tool::PatLinear | Tool::Line | Tool::Slot | Tool::Arc3 | Tool::Move | Tool::Copy | Tool::Polygon | Tool::Rect3 | Tool::Parallelogram, 1) => polar(c[0], lock(0), lock(1)),
        (Tool::Rect3, 2) => {
            let Some(h) = lock(0).map(f64::abs) else { return m };
            let (u, l) = ([c[1][0] - c[0][0], c[1][1] - c[0][1]], d2(c[0], c[1]).max(1e-9));
            let n = [-u[1] / l, u[0] / l];
            let h = side((m[0] - c[1][0]) * n[0] + (m[1] - c[1][1]) * n[1]) * h;
            [c[1][0] + n[0] * h, c[1][1] + n[1] * h]
        }
        (Tool::Parallelogram, 2) => {
            // a abertura gira a partir do lado já feito, para o lado do mouse
            let (u, w) = ([c[0][0] - c[1][0], c[0][1] - c[1][1]], [m[0] - c[1][0], m[1] - c[1][1]]);
            let ang = lock(1).map(|a| (u[1].atan2(u[0]) + side(u[0] * w[1] - u[1] * w[0]) * a.to_radians()).to_degrees());
            polar(c[1], lock(0), ang)
        }
        (Tool::Circle | Tool::ArcCenter, 1) => polar(c[0], lock(0).map(f64::abs), None),
        (Tool::Rect | Tool::RectCenter, 1) => {
            let k = if tool == Tool::Rect { 1. } else { 0.5 };
            let at = |i: usize, f: Option<f64>| f.map_or(m[i], |w| c[0][i] + side(m[i] - c[0][i]) * w * k);
            [at(0, lock(0)), at(1, lock(1))]
        }
        (Tool::ArcCenter, 2) => {
            let Some(sweep) = lock(0) else { return m };
            let (u, w) = ([c[1][0] - c[0][0], c[1][1] - c[0][1]], [m[0] - c[0][0], m[1] - c[0][1]]);
            let a = u[1].atan2(u[0]) + side(u[0] * w[1] - u[1] * w[0]) * sweep.to_radians();
            let r = d2(c[0], c[1]);
            [c[0][0] + r * a.cos(), c[0][1] + r * a.sin()]
        }
        (Tool::Arc3 | Tool::Circle3, 2) => {
            let Some(r) = lock(0).map(f64::abs) else { return m };
            // topo do arco menor de raio r sobre a corda, do lado do mouse
            let (u, l) = ([c[1][0] - c[0][0], c[1][1] - c[0][1]], d2(c[0], c[1]).max(1e-9));
            let n = [-u[1] / l, u[0] / l];
            let r = r.max(l / 2.);
            let mid = [(c[0][0] + c[1][0]) / 2., (c[0][1] + c[1][1]) / 2.];
            let h = side((m[0] - mid[0]) * n[0] + (m[1] - mid[1]) * n[1]) * (r - (r * r - l * l / 4.).sqrt());
            [mid[0] + n[0] * h, mid[1] + n[1] * h]
        }
        (Tool::Slot, 2) => {
            let Some(w) = lock(0).map(f64::abs) else { return m };
            let (u, l) = ([c[1][0] - c[0][0], c[1][1] - c[0][1]], d2(c[0], c[1]).max(1e-9));
            let n = [-u[1] / l, u[0] / l];
            let h = side((m[0] - c[1][0]) * n[0] + (m[1] - c[1][1]) * n[1]) * w / 2.;
            [c[1][0] + n[0] * h, c[1][1] + n[1] * h]
        }
        _ => m,
    }
}

/// Distância do offset de `curve` com o cursor em `m`.
fn offset_field(sk: &SketchData, curve: Id, m: [f64; 2]) -> Option<f64> {
    if let Some(r) = sk.radius_of(curve) {
        let (c, _) = center_of(sk, curve)?;
        return Some((d2(m, sk.pos(c)) - r).abs());
    }
    let (a, b) = line_ends(sk, curve)?;
    let (pa, pb) = (sk.pos(a), sk.pos(b));
    let d = [pb[0] - pa[0], pb[1] - pa[1]];
    Some(((m[0] - pa[0]) * d[1] - (m[1] - pa[1]) * d[0]).abs() / d[0].hypot(d[1]).max(1e-12))
}

/// Ponto a `dist` da curva, do lado do mouse: é por ele que a paralela passa.
fn offset_lock(sk: &SketchData, curve: Id, m: [f64; 2], dist: f64) -> [f64; 2] {
    let dist = dist.abs();
    if let (Some(r), Some((c, _))) = (sk.radius_of(curve), center_of(sk, curve)) {
        let pc = sk.pos(c);
        let l = d2(m, pc).max(1e-9);
        let r2 = if l >= r { r + dist } else { (r - dist).max(1e-3) };
        return [pc[0] + (m[0] - pc[0]) * r2 / l, pc[1] + (m[1] - pc[1]) * r2 / l];
    }
    let Some((a, b)) = line_ends(sk, curve) else { return m };
    let (pa, pb) = (sk.pos(a), sk.pos(b));
    let d = [pb[0] - pa[0], pb[1] - pa[1]];
    let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-18);
    let t = ((m[0] - pa[0]) * d[0] + (m[1] - pa[1]) * d[1]) / l2;
    let f = [pa[0] + d[0] * t, pa[1] + d[1] * t];
    let (n, l) = ([m[0] - f[0], m[1] - f[1]], d2(m, f));
    if l < 1e-9 {
        let k = dist / l2.sqrt();
        return [f[0] - d[1] * k, f[1] + d[0] * k];
    }
    [f[0] + n[0] * dist / l, f[1] + n[1] * dist / l]
}

/// Linha nova ligando dois pontos, com as restrições e a cota automáticas.
/// B548: a tecla do eixo liga o forçar; a mesma tecla de novo solta; a outra troca.
fn alterna_eixo(atual: Option<fenkra_core::sketch::EixoHv>, tecla: fenkra_core::sketch::EixoHv) -> Option<fenkra_core::sketch::EixoHv> {
    if atual == Some(tecla) { None } else { Some(tecla) }
}

fn add_segment(sk: &mut SketchData, al: &mut impl FnMut() -> Id, last: Id, p: Id, construction: bool, auto_constraints: bool, auto_dims: bool) -> Id {
    let l = sk.add_curve(al, Curve::Line { a: last, b: p }, construction);
    let (a, b) = (sk.pos(last), sk.pos(p));
    // B548: a mesma folga angular do encaixe do cursor, para a linha encaixada sair com a restrição
    if auto_constraints {
        use fenkra_core::sketch::{eixo_proximo, EixoHv, TOL_HV_GRAUS};
        match eixo_proximo(a, b, TOL_HV_GRAUS) {
            Some(EixoHv::H) => {
                sk.add_constraint(al, Kind::Horizontal(l));
            }
            Some(EixoHv::V) => {
                sk.add_constraint(al, Kind::Vertical(l));
            }
            None => {}
        }
    }
    if auto_dims {
        sk.add_constraint(al, Kind::Length(l, fmt(d2(a, b))));
    }
    l
}

/// Transforma os valores digitados em cotas das curvas recém-criadas, guardando a expressão. A cota
/// automática de mesma medida dá lugar à digitada, e a que sobre-restringir vira referência.
fn dims_from_fields(sk: &mut SketchData, al: &mut impl FnMut() -> Id, tool: Tool, made: &[Id], typed: &[(&'static str, String, f64)], vars: &HashMap<String, f64>) {
    let find = |l: &str| typed.iter().rev().find(|t| t.0 == l);
    // o módulo fica na cota: o lado já foi escolhido pelo próprio valor ao desenhar
    let text = |l: &str| find(l).map(|t| if t.2 < 0. { fmt(t.2.abs()) } else { t.1.clone() });
    let lines: Vec<Id> = made.iter().copied().filter(|c| is_line(sk, *c)).collect();
    let round = made.iter().copied().find(|c| is_round(sk, *c));
    let rounds: Vec<Id> = made.iter().copied().filter(|c| is_round(sk, *c)).collect();
    let mut wanted: Vec<Kind> = vec![];
    match tool {
        Tool::Line => {
            if let Some(&l) = lines.first() {
                wanted.extend(text("comprimento").map(|t| Kind::Length(l, t)));
                wanted.extend(find("ângulo").map(|t| Kind::LineAngle(l, t.1.clone())));
            }
        }
        Tool::Rect | Tool::RectCenter => {
            if let [w, h, ..] = lines[..] {
                wanted.extend(text("largura").map(|t| Kind::Length(w, t)));
                wanted.extend(text("altura").map(|t| Kind::Length(h, t)));
            }
        }
        // o primeiro lado guarda comprimento e ângulo; o segundo, altura ou lado
        Tool::Rect3 | Tool::Parallelogram => {
            if let [a, b, ..] = lines[..] {
                wanted.extend(text("comprimento").map(|t| Kind::Length(a, t)));
                wanted.extend(find("ângulo").map(|t| Kind::LineAngle(a, t.1.clone())));
                wanted.extend(text(if tool == Tool::Rect3 { "altura" } else { "lado" }).map(|t| Kind::Length(b, t)));
            }
        }
        Tool::Circle | Tool::ArcCenter | Tool::Arc3 => {
            if let Some(r) = round {
                wanted.extend(text("raio").map(|t| Kind::Radius(r, t)));
            }
        }
        Tool::Ellipse => {
            if let Some(x) = made.iter().find_map(|c| sk.elipse_de(*c)) {
                wanted.extend(text("eixo maior").map(|t| Kind::Length(x.maior, t)));
                wanted.extend(find("ângulo").map(|t| Kind::LineAngle(x.maior, t.1.clone())));
                wanted.extend(text("eixo menor").map(|t| Kind::Length(x.menor, t)));
            }
        }
        // o último círculo é o que comanda: no circunscrito há o dos vértices antes dele
        Tool::Polygon => {
            if let Some(&r) = rounds.last() {
                wanted.extend(text("raio").map(|t| Kind::Radius(r, t)));
            }
        }
        Tool::Slot => {
            if let Some(&axis) = lines.last() {
                wanted.extend(text("comprimento").map(|t| Kind::Length(axis, t)));
                wanted.extend(find("ângulo").map(|t| Kind::LineAngle(axis, t.1.clone())));
            }
            if let Some(&arc) = rounds.last() {
                wanted.extend(text("largura").map(|t| Kind::Diameter(arc, t)));
            }
        }
        _ => {}
    }
    for k in wanted {
        let same = |c: &fenkra_core::sketch::Constraint| match (&k, &c.kind) {
            (Kind::Length(a, _), Kind::Length(b, _)) => a == b,
            (Kind::Radius(_, _) | Kind::Diameter(_, _), Kind::Radius(b, _) | Kind::Diameter(b, _)) => rounds.contains(b),
            _ => false,
        };
        // o rasgo cotado pelo eixo não precisa mais da distância automática entre os centros
        let axis_ends = if let Kind::Length(a, _) = &k { line_ends(sk, *a) } else { None };
        sk.constraints.retain(|c| !same(c) && !matches!(c.kind, Kind::Distance(p, q, _) if Some((p, q)) == axis_ends));
        let id = sk.add_constraint(al, k);
        sk.settle_dimension(id, vars);
    }
}

/// Cadeado desenhado, sem depender de a fonte ter o símbolo.
fn draw_lock(painter: &egui::Painter, at: Pos2, col: Color32) {
    painter.rect_filled(Rect::from_center_size(at + egui::vec2(0., 2.), egui::vec2(9., 7.)), 1., col);
    painter.circle_stroke(at + egui::vec2(0., -2.), 3., Stroke::new(1.3, col));
}

/// Campos ao lado do cursor: rótulo, valor e cadeado de cada um, com o foco marcado.
fn draw_fields(painter: &egui::Painter, at: Pos2, entry: &ValueEntry, fields: &[Measure], vars: &HashMap<String, f64>, vis: &egui::Visuals) {
    let font = egui::FontId::proportional(crate::acessibilidade::fonte_3d(12.));
    let mut y = at.y;
    for (i, f) in fields.iter().enumerate() {
        let lock = entry.locks.iter().find(|l| l.0 == i);
        let focus = i == entry.focus;
        let writing = focus && !entry.text.is_empty();
        let valid = !writing || fenkra_core::expr::eval_str(&entry.text, vars).is_ok();
        let value = if writing {
            format!("{}|", entry.text)
        } else if let Some(l) = lock {
            l.1.clone()
        } else {
            format!("{}{}", fmt(f.value), if f.angle { "°" } else { "" })
        };
        let row = Rect::from_min_size(Pos2::new(at.x, y), egui::vec2(170., 20.));
        painter.rect_filled(row, 3., vis.extreme_bg_color);
        painter.rect_stroke(row, 3., if focus { vis.selection.stroke } else { vis.widgets.noninteractive.bg_stroke }, egui::StrokeKind::Inside);
        painter.text(row.left_center() + egui::vec2(6., 0.), egui::Align2::LEFT_CENTER, tr(f.label), egui::FontId::proportional(crate::acessibilidade::fonte_3d(11.)), vis.weak_text_color());
        painter.text(row.right_center() - egui::vec2(22., 0.), egui::Align2::RIGHT_CENTER, value, font.clone(), if valid { vis.text_color() } else { crate::theme::st_err() });
        if lock.is_some() {
            draw_lock(painter, row.right_center() - egui::vec2(11., 0.), vis.selection.stroke.color);
        }
        y += 22.;
    }
    painter.text(Pos2::new(at.x, y + 1.), egui::Align2::LEFT_TOP, tr("digite o valor · Tab trava e avança · Enter confirma"), egui::FontId::proportional(crate::acessibilidade::fonte_3d(10.)), vis.weak_text_color());
}

/// Com o campo vazio, + e - trocam os lados do polígono em vez de abrir a expressão.
fn lados_pelo_teclado(keys: Vec<EntryKey>, digitando: bool, lados: &mut usize) -> Vec<EntryKey> {
    use fenkra_core::sketch::{POLIGONO_LADOS_MAX, POLIGONO_LADOS_MIN};
    let (resto, d) = conta_pelo_teclado(keys, digitando);
    *lados = (*lados as i64 + d).clamp(POLIGONO_LADOS_MIN as i64, POLIGONO_LADOS_MAX as i64) as usize;
    resto
}

/// Separa as teclas + e - (enquanto nenhum campo está aberto) das que são do campo de valor.
fn conta_pelo_teclado(keys: Vec<EntryKey>, digitando: bool) -> (Vec<EntryKey>, i64) {
    if digitando {
        return (keys, 0);
    }
    let (mut resto, mut d) = (vec![], 0);
    for k in keys {
        match k {
            EntryKey::Char('+' | '=') if resto.is_empty() => d += 1,
            EntryKey::Char('-') if resto.is_empty() => d -= 1,
            _ => resto.push(k),
        }
    }
    (resto, d)
}

/// Dica junto ao cursor das ferramentas de forma.
pub(crate) fn shape_hint(tool: Tool, clicks: usize) -> &'static str {
    match (tool, clicks) {
        (Tool::Rect, 0) => "1º canto",
        (Tool::Rect, _) => "canto oposto",
        (Tool::RectCenter, 0) => "centro",
        (Tool::RectCenter, _) => "canto",
        (Tool::Circle, 0) | (Tool::Polygon, 0) | (Tool::ArcCenter, 0) => "centro",
        (Tool::Circle, _) => "raio",
        (Tool::Polygon, _) => "ponto do círculo",
        (Tool::ArcCenter, 1) => "início do arco",
        (Tool::ArcCenter, _) => "fim do arco",
        (Tool::Circle3, n) => ["1º ponto", "2º ponto", "3º ponto"][n.min(2)],
        (Tool::Rect3, n) => ["1ª ponta do lado", "2ª ponta do lado", "altura"][n.min(2)],
        (Tool::Parallelogram, n) => ["1º canto", "2º canto", "3º canto"][n.min(2)],
        (Tool::CircleTan3, n) => ["1º elemento", "2º elemento", "3º elemento"][n.min(2)],
        (Tool::Arc3, n) => ["início", "fim", "ponto do arco"][n.min(2)],
        (Tool::Slot, n) => ["1º centro", "2º centro", "borda: define a largura"][n.min(2)],
        (Tool::Ellipse, n) => ["centro", "ponta do 1º eixo", "abertura do 2º eixo"][n.min(2)],
        (Tool::Point, _) => "clique para criar o ponto",
        _ => "",
    }
}

/// Dica junto ao cursor das ferramentas de edição.
pub(crate) fn edit_hint(tool: Tool, no_curves: bool, nothing_selected: bool, clicks: usize) -> &'static str {
    match (tool, no_curves, clicks) {
        (Tool::Move, true, _) => "clique nas curvas a mover",
        (Tool::Copy, true, _) => "clique nas curvas a copiar",
        (Tool::Move | Tool::Copy, false, 0) => "ponto base",
        (Tool::Move, false, _) => "destino",
        (Tool::Copy, false, _) => "destino; cada clique faz uma cópia, Esc encerra",
        (Tool::Rotate, true, _) => "clique nas curvas a girar",
        (Tool::Rotate, false, 0) => "centro do giro",
        (Tool::Rotate, false, _) => "nova direção, ou digite o ângulo",
        (Tool::Scale, true, _) => "clique nas curvas a escalar",
        (Tool::Scale, false, 0) => "ponto que fica parado",
        (Tool::Scale, false, _) => "novo tamanho, ou digite o fator",
        (Tool::PatLinear | Tool::PatCircular, true, _) => "clique nas curvas a repetir",
        (Tool::PatLinear, false, 0) => "ponto base; + e - mudam a quantidade",
        (Tool::PatLinear, false, _) => "posição da 2ª instância; + e - mudam a quantidade",
        (Tool::PatCircular, false, _) => "centro do giro; + e - mudam a quantidade",
        (Tool::Mirror, true, _) => "selecione as curvas a espelhar",
        (Tool::Mirror, false, _) => "clique na linha de simetria",
        (Tool::Offset, _, _) if nothing_selected => "clique na curva; duplo clique pega a cadeia",
        (Tool::Offset, _, _) => "clique onde a paralela deve passar",
        (Tool::Fillet | Tool::Chamfer, _, _) => "clique no canto, ou numa linha perto dele; duplo clique faz a cadeia",
        _ => "",
    }
}

/// Pontos da curva no plano do sketch, para desenhar.
pub(crate) fn curve_uv(sk: &SketchData, c: &fenkra_core::sketch::SkCurve) -> Vec<[f64; 2]> {
    match c.geom {
        Curve::Spline { .. } => fenkra_core::sketch::spline_samples(&sk.spline_uv(c.id), 12),
        Curve::Ellipse { c: ctr, major, minor, t0, t1, .. } => fenkra_core::projecao::elipse_amostras(sk.pos(ctr), major, minor, t0, t1),
        Curve::Line { a, b } => vec![sk.pos(a), sk.pos(b)],
        Curve::Circle { c: ctr, r } => {
            let cc = sk.pos(ctr);
            (0..=72)
                .map(|i| {
                    let t = i as f64 / 72. * std::f64::consts::TAU;
                    [cc[0] + r * t.cos(), cc[1] + r * t.sin()]
                })
                .collect()
        }
        Curve::Arc { c: ctr, s, e } => {
            let (pc, ps, pe) = (sk.pos(ctr), sk.pos(s), sk.pos(e));
            let r = d2(ps, pc);
            let a0 = (ps[1] - pc[1]).atan2(ps[0] - pc[0]);
            let mut a1 = (pe[1] - pc[1]).atan2(pe[0] - pc[0]);
            while a1 <= a0 {
                a1 += std::f64::consts::TAU;
            }
            (0..=48)
                .map(|i| {
                    let t = a0 + (a1 - a0) * i as f64 / 48.;
                    [pc[0] + r * t.cos(), pc[1] + r * t.sin()]
                })
                .collect()
        }
        Curve::Point { p } => vec![sk.pos(p)],
    }
}

/// Curvas de `after` que não estão iguais em `before`: é o que o comando vai fazer.
pub(crate) fn changed_curves(before: &SketchData, after: &SketchData) -> Vec<(Vec<[f64; 2]>, bool)> {
    after
        .curves
        .iter()
        .filter_map(|c| {
            let uv = curve_uv(after, c);
            (before.curve(c.id).map(|b| curve_uv(before, b)).as_ref() != Some(&uv)).then_some((uv, c.construction))
        })
        .collect()
}

fn ghost_stroke() -> Stroke {
    let tinta = crate::sketch_cores::atuais();
    Stroke::new(1.5, tinta.livre.gamma_multiply(0.7))
}

/// Desenha uma polilinha da prévia; um ponto só vira uma marca.
fn draw_ghost_uv(painter: &egui::Painter, v: &View, uv: &[[f64; 2]], dashed: bool) {
    let p: Vec<Pos2> = uv.iter().map(|q| v.to_screen(*q)).collect();
    match p.as_slice() {
        [] => {}
        [one] => {
            painter.circle_stroke(*one, 4., ghost_stroke());
        }
        _ if dashed => {
            painter.extend(egui::Shape::dashed_line(&p, ghost_stroke(), 6., 4.));
        }
        _ => {
            painter.add(egui::Shape::line(p, ghost_stroke()));
        }
    }
}

/// Fantasma do que muda de `before` para `after`.
fn draw_ghost(painter: &egui::Painter, v: &View, before: &SketchData, after: &SketchData) {
    for (uv, construction) in changed_curves(before, after) {
        draw_ghost_uv(painter, v, &uv, construction);
    }
}

/// Traço forte sobre os elementos: o que a restrição vai mexer.
fn destaca(painter: &egui::Painter, v: &View, sk: &SketchData, sel: &[Ent], cor: Color32) {
    for e in sel {
        match e {
            Ent::Cv(c) => {
                if let Some(c) = sk.curve(*c) {
                    painter.add(egui::Shape::line(curve_uv(sk, c).into_iter().map(|q| v.to_screen(q)).collect(), Stroke::new(3.5, cor)));
                }
            }
            Ent::Pt(p) => {
                painter.circle_stroke(v.to_screen(sk.pos(*p)), 7., Stroke::new(2.2, cor));
            }
            Ent::Cs(_) => {}
        }
    }
}

/// Resultado da restrição antes de aplicar: fantasma resolvido, vermelho se conflitar; em sketch
/// grande, só o destaque dos elementos.
fn draw_previa(painter: &egui::Painter, v: &View, sk: &SketchData, sel: &[Ent], previa: &crate::sketch_barra::Previa, junto: Pos2, dark: bool) {
    let tinta = crate::sketch_cores::atuais();
    use crate::sketch_barra::Previa;
    match previa {
        Previa::Fantasma { depois, conflito } => {
            let cor = if *conflito { tinta.erro } else { tinta.livre };
            for (uv, _) in changed_curves(sk, depois) {
                painter.add(egui::Shape::line(uv.into_iter().map(|q| v.to_screen(q)).collect(), Stroke::new(2., cor.gamma_multiply(0.85))));
            }
            if *conflito {
                destaca(painter, v, sk, sel, tinta.erro);
                draw_tag(painter, junto, tr("conflita com as restrições do sketch").to_string(), dark);
            }
        }
        Previa::Destaque => {
            destaca(painter, v, sk, sel, tinta.escolhido);
            draw_tag(painter, junto, tr("sketch grande: a prévia só destaca").to_string(), dark);
        }
    }
}

/// Caixa da seleção na tela, para a barra abrir junto dela.
fn caixa_da_selecao(sk: &SketchData, v: &View, sel: &[Ent]) -> Option<Rect> {
    let mut pts: Vec<Pos2> = vec![];
    for e in sel {
        match e {
            Ent::Pt(p) => pts.push(v.to_screen(sk.pos(*p))),
            Ent::Cv(c) => pts.extend(sk.curve(*c).into_iter().flat_map(|c| curve_uv(sk, c)).map(|q| v.to_screen(q))),
            Ent::Cs(_) => {}
        }
    }
    let primeiro = *pts.first()?;
    Some(pts.iter().fold(Rect::from_min_max(primeiro, primeiro), |r, p| r.union(Rect::from_min_max(*p, *p))))
}

/// Rótulo de medida preso à prévia.
fn draw_tag(painter: &egui::Painter, pos: Pos2, text: String, dark: bool) {
    let tinta = crate::sketch_cores::atuais();
    let galley = painter.layout_no_wrap(text, egui::FontId::proportional(crate::acessibilidade::fonte_3d(11.)), tinta.livre);
    let r = Rect::from_center_size(pos, galley.size() + egui::vec2(6., 2.));
    painter.rect_filled(r, 3., if dark { Color32::from_black_alpha(170) } else { Color32::from_white_alpha(220) });
    painter.galley(r.min + egui::vec2(3., 1.), galley, tinta.livre);
}

/// Dica junto ao cursor. Tem fundo porque passa por cima da sombra do perfil, que é da cor dela.
fn dica_no_cursor(painter: &egui::Painter, pos: Pos2, text: String, cor: Color32) {
    let galley = painter.layout_no_wrap(text, egui::FontId::proportional(crate::acessibilidade::fonte_3d(11.)), cor);
    let r = Rect::from_min_size(pos, galley.size() + egui::vec2(6., 2.));
    painter.rect_filled(r, 3., painter.ctx().global_style().visuals.extreme_bg_color.gamma_multiply(0.85));
    painter.galley(r.min + egui::vec2(3., 1.), galley, cor);
}

fn measure_text(m: &Measure) -> String {
    format!("{} {}{}", tr(m.label), fmt(m.value), if m.angle { "°" } else { "" })
}

// ---------------------------------------------------------------- desenho e interação

fn glyph(k: &Kind) -> &'static str {
    match k {
        Kind::Coincident(..) => "●",
        Kind::Horizontal(_) | Kind::HorizontalPts(..) => "H",
        Kind::Vertical(_) | Kind::VerticalPts(..) => "V",
        Kind::Parallel(..) => "∥",
        Kind::Colinear(..) => "C",
        Kind::Perpendicular(..) => "⊥",
        Kind::Equal(..) => "=",
        Kind::Tangent(..) => "T",
        Kind::Concentric(..) => "◎",
        Kind::Midpoint(..) => "M",
        Kind::PointOnCurve(..) => "∈",
        Kind::Fixed(_) => "⚓",
        Kind::Symmetric(..) => "⇋",
        _ => "",
    }
}

/// Estado do solver em palavras, com a cor que o acompanha.
fn status_line(st: &SolveReport) -> (String, Color32) {
    let tinta = crate::sketch_cores::atuais();
    if !st.converged {
        (format!("⚠ {}: {}", tr("Conflito entre restrições"), st.failing.len()), crate::theme::st_err())
    } else if st.redundant > 0 {
        (format!("{}: {}", tr("Redundante"), st.redundant), crate::theme::st_warn())
    } else if st.dof == 0 {
        (format!("✔ {}", tr("Totalmente restrito")), crate::theme::st_ok())
    } else {
        (format!("{} · {} {}", tr("Sub-restrito"), st.dof, tr("grau(s) de liberdade")), tinta.livre)
    }
}

/// Desenha o sketch em edição e trata a interação. Chamado pela viewport.
/// Curva-ponto é o ponto dela.
fn norm_ponto(e: Ent, sk: &SketchData) -> Ent {
    match e {
        Ent::Cv(c) => match sk.curve(c).map(|c| &c.geom) {
            Some(Curve::Point { p }) => Ent::Pt(*p),
            _ => e,
        },
        _ => e,
    }
}

/// Janela de seleção em curso. Para a direita pega o que está dentro; para a esquerda, também o que
/// ela toca. Ao soltar, entra na seleção o que a tela mostra.
#[allow(clippy::too_many_arguments)]
fn janela_em_curso(edit: &mut SketchEdit, painter: &egui::Painter, resp: &egui::Response, sk: &SketchData, tela: &dyn Fn([f64; 2]) -> Pos2, ocultas: (&HashSet<Id>, &HashSet<Id>), fim: Option<Pos2>, shift: bool) {
    let tinta = crate::sketch_cores::atuais();
    let (Some(ini), Some(fim)) = (edit.janela, fim) else {
        if resp.drag_stopped() {
            edit.janela = None;
        }
        return;
    };
    let r = Rect::from_two_pos(ini, fim);
    let cruzada = crate::sketch_cadeia::e_cruzada(ini, fim);
    painter.rect_filled(r, 0., tinta.escolhido.gamma_multiply(0.08));
    let borda: Vec<Pos2> = vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    if cruzada {
        painter.extend(egui::Shape::dashed_line(&borda, Stroke::new(1., tinta.escolhido), 6., 4.));
    } else {
        painter.add(egui::Shape::line(borda, Stroke::new(1., tinta.escolhido)));
    }
    if resp.drag_stopped() {
        let achados = crate::sketch_cadeia::na_janela(sk, tela, r, cruzada);
        if !shift {
            edit.sel.clear();
        }
        for e in achados {
            let oculto = match e {
                Ent::Cv(c) => ocultas.0.contains(&c),
                Ent::Pt(p) => ocultas.1.contains(&p),
                Ent::Cs(_) => false,
            };
            if !oculto && !edit.sel.contains(&e) {
                edit.sel.push(e);
            }
        }
        edit.janela = None;
    }
}

/// As curvas da seleção.
pub(crate) fn curvas_de(sel: &[Ent]) -> Vec<Id> {
    sel.iter().filter_map(|e| if let Ent::Cv(c) = e { Some(*c) } else { None }).collect()
}

/// Clique que não pegou curva nem ponto. `uv` só vem quando há sombra visível para clicar: a curva que
/// a tela esconde continua fora da seleção, mesmo fazendo parte do contorno.
fn clique_fora_das_curvas(edit: &mut SketchEdit, sk: &SketchData, uv: Option<[f64; 2]>, ocultas: &HashSet<Id>, shift: bool, ctrl: bool) {
    let mut regiao = uv.map(|q| crate::sketch_sombra::regiao_em(sk, q)).unwrap_or_default();
    regiao.retain(|c| !ocultas.contains(c));
    if regiao.is_empty() && (shift || ctrl) {
        return;
    }
    crate::sketch_sombra::clique_na_regiao(&mut edit.sel, &regiao, shift, ctrl);
}

pub fn overlay(app: &mut App, ui: &mut egui::Ui, rect: Rect, resp: &egui::Response, cam: Camera) {
    let tinta = crate::sketch_cores::atuais();
    let Some(f) = frame(app) else { return };
    // B437: prévia e escolha da origem e dos eixos no 3D, antes de copiar o sketch (ela muda a posição)
    let escolheu = crate::sketch_posicao_ui::overlay(app, ui, &ui.painter_at(rect), &cam, rect, &f, resp);
    let Some(mut sk) = data(app).cloned() else {
        app.sketch = None;
        return;
    };
    let v = View { cam, rect, f };
    let vars = app.vars();
    let dark = !app.light_background();
    let defined = tinta.definido;
    let painter = ui.painter_at(rect);
    let ppm = v.ppm();
    let original = sk.clone();
    let settings = app.settings.clone();
    let mut toast: Option<(String, bool)> = None;

    // imagem de referência, atrás da grade e das curvas (ADR 0154)
    let escolheu = crate::sketch_imagem_ui::overlay(app, ui, &painter, &v, resp) || escolheu;

    // ---------- grade e eixos
    if settings.grid {
        let mut step = settings.grid_step.max(0.01) as f64;
        while (step as f32) * ppm < 14. {
            step *= if (step / settings.grid_step as f64).log10().fract().abs() < 0.01 { 5. } else { 2. };
        }
        let corners: Vec<[f64; 2]> = [rect.left_top(), rect.right_top(), rect.left_bottom(), rect.right_bottom()].iter().filter_map(|p| v.to_uv(*p)).collect();
        if corners.len() == 4 {
            let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
            for c in &corners {
                for i in 0..2 {
                    lo[i] = lo[i].min(c[i]);
                    hi[i] = hi[i].max(c[i]);
                }
            }
            let gc = if dark { Color32::from_white_alpha(14) } else { Color32::from_black_alpha(18) };
            let gc5 = if dark { Color32::from_white_alpha(30) } else { Color32::from_black_alpha(38) };
            let n0 = (lo[0] / step).floor() as i64;
            let n1 = (hi[0] / step).ceil() as i64;
            if n1 - n0 < 400 {
                for i in n0..=n1 {
                    let x = i as f64 * step;
                    let c = if i % 5 == 0 { gc5 } else { gc };
                    painter.line_segment([v.to_screen([x, lo[1]]), v.to_screen([x, hi[1]])], Stroke::new(1., c));
                }
            }
            let m0 = (lo[1] / step).floor() as i64;
            let m1 = (hi[1] / step).ceil() as i64;
            if m1 - m0 < 400 {
                for i in m0..=m1 {
                    let y = i as f64 * step;
                    let c = if i % 5 == 0 { gc5 } else { gc };
                    painter.line_segment([v.to_screen([lo[0], y]), v.to_screen([hi[0], y])], Stroke::new(1., c));
                }
            }
            // B437: os eixos agora são do sketch e se desenham com as curvas, sempre à mostra
        }
    }

    let Some(edit) = app.sketch.as_mut() else { return };
    let report = edit.report.clone();
    let failing: Vec<Id> = report.failing.clone();
    let selected = |e: Ent, ed: &SketchEdit| ed.sel.contains(&e);
    let (curvas_ocultas, pontos_ocultos) = crate::sketch_sombra::ocultos(&sk, &edit.exibir);
    let exibir = edit.exibir;

    // corte no plano: o renderizador lê daqui no próximo quadro
    let corte = edit.fatiar.then_some(v.f);
    if corte.is_some() != edit.corte.is_some() {
        ui.ctx().request_repaint();
    }
    edit.corte = corte;

    // ---------- perfil sombreado: sai direto dos dados do sketch, sem esperar o recálculo da peça
    let sombra_visivel = exibir.perfil && !settings.display.e_analise();
    if sombra_visivel {
        if edit.sombra.as_ref().is_none_or(|s| s.0 != sk) {
            edit.sombra = Some((sk.clone(), crate::sketch_sombra::faixas(&sk)));
        }
        if let Some((_, f)) = &edit.sombra {
            crate::sketch_sombra::desenha(&painter, &|q| v.to_screen(q), f, crate::theme::accent(ui.visuals()).gamma_multiply(0.2));
        }
    }

    // ---------- curvas
    let pt_color = |id: Id| if report.fixed_points.contains(&id) { defined } else { tinta.livre };
    // B437: eixos H e V do sketch, sempre à mostra e atravessando a vista
    for (eixo, eixo_v) in sk.eixos.map(|e| [(e.h, false), (e.v, true)]).into_iter().flatten() {
        if let Some((a, b)) = line_ends(&sk, eixo) {
            let (pa, pb) = crate::sketch_posicao_ui::perto_do_meio(sk.pos(a), sk.pos(b));
            let destaque = selected(Ent::Cv(eixo), edit).then_some(tinta.escolhido);
            crate::sketch_posicao_ui::desenha_eixo(&painter, rect, v.to_screen(pa), v.to_screen(pb), eixo_v, destaque);
        }
    }
    for c in sk.curves.iter().filter(|c| !curvas_ocultas.contains(&c.id) && !sk.e_eixo(c.id)) {
        let bad = failing.iter().any(|f| sk.constraints.iter().any(|k| k.id == *f && k.kind.refs().contains(&c.id)));
        let all_fixed = SketchData::curve_points(&c.geom).iter().all(|p| report.fixed_points.contains(p));
        let mut col = if c.construction { tinta.construcao } else if all_fixed { defined } else { tinta.livre };
        // B547: a cor própria do item (escolhida na barra, dentro do sketch) troca a do estado; erro e
        // seleção continuam por cima, para não sumirem
        if let Some(k) = app.open.doc.cor_sketch(c.id) {
            col = crate::theme::cor_do_dado(k);
        }
        if bad {
            col = tinta.erro;
        }
        if selected(Ent::Cv(c.id), edit) {
            col = tinta.escolhido;
        }
        // estilo próprio da curva (espessura e tipo de linha), se houver
        let own = app.open.doc.line_style(c.id);
        let w = own.map(|x| x.width).unwrap_or(if c.construction { 1.2 } else { 2.0 }) + if selected(Ent::Cv(c.id), edit) { 1. } else { 0. };
        let pts: Vec<Pos2> = if matches!(c.geom, Curve::Point { .. }) { vec![] } else { curve_uv(&sk, c).into_iter().map(|q| v.to_screen(q)).collect() };
        if c.construction || own.is_some_and(|x| x.dash > 0) {
            for w2 in pts.windows(2) {
                let shapes = egui::Shape::dashed_line(&[w2[0], w2[1]], Stroke::new(w, col), 6., 4.);
                painter.extend(shapes);
            }
        } else if pts.len() >= 2 {
            painter.add(egui::Shape::line(pts, Stroke::new(w, col)));
        }
    }
    for p in sk.points.iter().filter(|p| !pontos_ocultos.contains(&p.id) && !sk.e_ponta_de_eixo(p.id)) {
        let s = v.to_screen([p.x, p.y]);
        let mut col = pt_color(p.id);
        if let Some(k) = app.open.doc.cor_sketch(p.id) {
            col = crate::theme::cor_do_dado(k);
        }
        if selected(Ent::Pt(p.id), edit) {
            col = tinta.escolhido;
        }
        let is_hole = sk.curves.iter().any(|c| matches!(c.geom, Curve::Point { p: q } if q == p.id) && !c.construction);
        if is_hole {
            // centro de furo: marca escolhida nas configurações (asterisco, cruz, círculo com cruz)
            let h = 6.;
            let st = Stroke::new(1.8, col);
            match settings.hole_mark {
                1 => {
                    painter.line_segment([s - egui::vec2(h, 0.), s + egui::vec2(h, 0.)], st);
                    painter.line_segment([s - egui::vec2(0., h), s + egui::vec2(0., h)], st);
                }
                2 => {
                    painter.circle_stroke(s, h * 0.8, st);
                    painter.line_segment([s - egui::vec2(h * 1.3, 0.), s + egui::vec2(h * 1.3, 0.)], st);
                    painter.line_segment([s - egui::vec2(0., h * 1.3), s + egui::vec2(0., h * 1.3)], st);
                }
                _ => {
                    for k in 0..3 {
                        let a = k as f32 * std::f32::consts::PI / 3. + std::f32::consts::FRAC_PI_2;
                        let d = egui::vec2(a.cos(), -a.sin()) * h;
                        painter.line_segment([s - d, s + d], st);
                    }
                }
            }
        } else {
            painter.rect_filled(Rect::from_center_size(s, egui::vec2(6., 6.)), 1., col);
        }
        if p.fixed {
            painter.circle_stroke(s, 6., Stroke::new(1.2, col));
        }
    }

    // ---------- restrições (glifos) e cotas
    edit.hits.clear();
    let mut stack: HashMap<(i32, i32), i32> = HashMap::new();
    let mid = |a: [f64; 2], b: [f64; 2]| [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
    let anchor = |id: Id| -> [f64; 2] {
        if let Some(p) = sk.point(id) {
            return [p.x, p.y];
        }
        match sk.curve(id).map(|c| &c.geom) {
            Some(Curve::Line { a, b }) => mid(sk.pos(*a), sk.pos(*b)),
            Some(Curve::Circle { c, r }) => {
                let cc = sk.pos(*c);
                [cc[0] + r * 0.7, cc[1] + r * 0.7]
            }
            Some(Curve::Arc { c, s, e }) => SketchData::arc_mid(sk.pos(*c), sk.pos(*s), sk.pos(*e)),
            Some(Curve::Point { p }) => sk.pos(*p),
            Some(Curve::Spline { pts }) => pts.get(pts.len() / 2).map(|p| sk.pos(*p)).unwrap_or([0., 0.]),
            Some(Curve::Ellipse { c, major, minor, t0, t1, .. }) => fenkra_core::projecao::elipse_em(sk.pos(*c), *major, *minor, (t0 + t1) / 2.),
            None => [0., 0.],
        }
    };
    let mut cotas_postas: Vec<Rect> = Vec::new();
    for c in &sk.constraints {
        let bad = failing.contains(&c.id);
        let sel = edit.sel.contains(&Ent::Cs(c.id)) || edit.conflito.as_ref().is_some_and(|k| k.sob == Some(c.id));
        // oculto, não entra em `hits`: sem desenho e sem clique
        if !(if c.kind.is_dimension() { exibir.cotas } else { exibir.restricoes }) {
            continue;
        }
        if !c.kind.is_dimension() {
            let refs = c.kind.refs();
            let at = match &c.kind {
                Kind::HorizontalPts(a, b) | Kind::VerticalPts(a, b) => mid(anchor(*a), anchor(*b)),
                Kind::Symmetric(_, _, l) => anchor(*l),
                _ => anchor(refs[0]),
            };
            let s = v.to_screen(at);
            let key = ((s.x / 12.) as i32, (s.y / 12.) as i32);
            let n = stack.entry(key).or_default();
            let pos = s + egui::vec2(10. + *n as f32 * 15., 10.);
            *n += 1;
            let r = Rect::from_center_size(pos, egui::vec2(13., 13.));
            // símbolo discreto; destaca quando o elemento ou a restrição está selecionado
            let related = refs.iter().any(|x| edit.sel.contains(&Ent::Cv(*x)) || edit.sel.contains(&Ent::Pt(*x)));
            let col = if bad { tinta.erro } else if sel || related { tinta.escolhido } else if dark { Color32::from_white_alpha(120) } else { Color32::from_black_alpha(120) };
            if sel || related || bad {
                painter.circle_stroke(pos, 7., Stroke::new(1., col));
            }
            painter.text(pos, egui::Align2::CENTER_CENTER, glyph(&c.kind), egui::FontId::proportional(crate::acessibilidade::fonte_3d(10.)), col);
            edit.hits.push((r, Ent::Cs(c.id)));
            continue;
        }
        // ---- cotas
        let col = if bad {
            tinta.erro
        } else if sel {
            tinta.escolhido
        } else if c.reference {
            // referência em cinza: informa, não comanda
            if dark { Color32::from_white_alpha(120) } else { Color32::from_black_alpha(120) }
        } else {
            defined
        };
        if let Some(r) = draw_dim(&painter, &v, &sk, &c.kind, c.label, col, dark, c.reference, &mut cotas_postas) {
            edit.hits.push((r, Ent::Cs(c.id)));
        }
    }

    // ---------- checagem de contornos
    if edit.check {
        let pontas = sk.pontas_soltas();
        let sobrepostos = prende::sobrepostos(&sk);
        let (ruim, atencao) = (crate::theme::st_err(), crate::theme::st_warn());
        for q in &pontas.abertas {
            painter.circle_stroke(v.to_screen(*q), 9., Stroke::new(2.2, ruim));
        }
        for q in &pontas.encontros {
            painter.circle_stroke(v.to_screen(*q), 6., Stroke::new(1.6, atencao));
        }
        for q in &sobrepostos {
            painter.circle_stroke(v.to_screen(*q), 12., Stroke::new(1.6, atencao));
        }
        let (loops, _) = sk.loops();
        let msg = format!(
            "{} {} · {} {} · {} {} · {} {}",
            loops.len(),
            tr("contorno(s) fechado(s)"),
            pontas.abertas.len(),
            tr("ponta(s) aberta(s)"),
            pontas.encontros.len(),
            tr("encontro(s) de 3 ou mais curvas"),
            sobrepostos.len(),
            tr("ponto(s) sobreposto(s)")
        );
        let limpo = pontas.abertas.is_empty() && pontas.encontros.is_empty() && sobrepostos.is_empty();
        let col = if limpo { crate::theme::st_ok() } else { atencao };
        painter.text(rect.left_top() + egui::vec2(10., 62.), egui::Align2::LEFT_TOP, msg, egui::FontId::proportional(crate::acessibilidade::fonte_3d(12.)), col);
    }

    // ---------- entrada do mouse
    let (shift, ctrl, alt) = ui.input(|i| (i.modifiers.shift, i.modifiers.command, i.modifiers.alt));
    let (shift, ctrl) = (shift || edit.demo_shift, ctrl || edit.demo_ctrl);
    let hover = edit.demo_cursor.map(|q| v.to_screen(q)).or(resp.hover_pos());
    if let Some(q) = edit.demo_janela {
        edit.janela = Some(v.to_screen(q));
    }
    if let Some(mut g) = edit.gesto.take() {
        g.quadro(ui.input(|i| i.time), &|q| v.to_screen(q), &edit.sel);
        edit.gesto = Some(g);
    }
    let mut cursor_uv = hover.and_then(|p| v.to_uv(p));

    // curva mais perto do cursor, sem olhar os pontos: relimitar age na curva mesmo junto à ponta
    let pick_curve = |pos: Pos2, sk: &SketchData| -> Option<(f32, Id)> {
        let mut best: Option<(f32, Id)> = None;
        for c in sk.curves.iter().filter(|c| !curvas_ocultas.contains(&c.id) || sk.e_eixo(c.id)) {
            let d = match c.geom {
                // eixo: reta infinita, e uma curva de verdade no mesmo lugar ganha dele
                Curve::Line { a, b } if sk.e_eixo(c.id) => {
                    let (pa, pb) = crate::sketch_posicao_ui::perto_do_meio(sk.pos(a), sk.pos(b));
                    crate::sketch_posicao_ui::distancia_ao_eixo(pos, v.to_screen(pa), v.to_screen(pb)) + 2.
                }
                Curve::Line { a, b } => seg_dist(pos, v.to_screen(sk.pos(a)), v.to_screen(sk.pos(b))),
                Curve::Circle { c: ctr, r } => ((pos - v.to_screen(sk.pos(ctr))).length() - r as f32 * ppm).abs(),
                // só o trecho que existe: o resto do círculo do arco é vazio
                Curve::Arc { c: ctr, s, .. } => match v.to_uv(pos).zip(crate::sketch_relimita::traco(sk, c.id)) {
                    Some((q, t)) if t.param(q) <= 1. => ((pos - v.to_screen(sk.pos(ctr))).length() - d2(sk.pos(s), sk.pos(ctr)) as f32 * ppm).abs(),
                    _ => f32::MAX,
                },
                Curve::Point { .. } => f32::MAX,
                Curve::Spline { .. } | Curve::Ellipse { .. } => {
                    let s = curve_uv(sk, c);
                    s.windows(2).map(|w| seg_dist(pos, v.to_screen(w[0]), v.to_screen(w[1]))).fold(f32::MAX, f32::min)
                }
            };
            if d < 7. && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, c.id));
            }
        }
        best
    };

    // pick: pontos > rótulos > curvas
    let pick = |pos: Pos2, sk: &SketchData, hits: &[(Rect, Ent)]| -> Option<Ent> {
        let mut best: Option<(f32, Ent)> = None;
        for p in sk.points.iter().filter(|p| !pontos_ocultos.contains(&p.id) && !sk.e_ponta_de_eixo(p.id)) {
            let d = (v.to_screen([p.x, p.y]) - pos).length();
            if d < 9. && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, Ent::Pt(p.id)));
            }
        }
        if best.is_some() {
            return best.map(|b| b.1);
        }
        if let Some((_, e)) = hits.iter().rev().find(|(r, _)| r.contains(pos)) {
            return Some(*e);
        }
        pick_curve(pos, sk).map(|(_, c)| Ent::Cv(c))
    };

    let snap_at = |pos: Pos2, sk: &SketchData, exclude: &[Id], sem_curvas: &[Id]| -> Option<Snap> {
        let uv = v.to_uv(pos)?;
        let achado = crate::sketch_snap::achar(sk, pos, uv, &|q| v.to_screen(q), exclude, sem_curvas, settings.snaps);
        let de = |a: crate::sketch_snap::Achado| Snap { uv: a.uv, point: a.ponto, origin: false, tipo: a.tipo, apoio: a.curvas, vincula: settings.auto_constraints && settings.snap_restringe };
        // ponto que já existe vence; a origem vence o que seria um ponto novo
        if let Some(a) = achado.filter(|a| a.ponto.is_some()) {
            return Some(de(a));
        }
        if settings.snaps && (v.to_screen([0., 0.]) - pos).length() < 10. {
            return Some(Snap { origin: true, tipo: TipoSnap::Origem, ..Snap::livre([0., 0.]) });
        }
        if let Some(a) = achado {
            return Some(de(a));
        }
        if settings.snaps && settings.grid {
            let step = {
                let mut s = settings.grid_step.max(0.01) as f64;
                while (s as f32) * ppm < 14. {
                    s *= if (s / settings.grid_step as f64).log10().fract().abs() < 0.01 { 5. } else { 2. };
                }
                s
            };
            let g = [(uv[0] / step).round() * step, (uv[1] / step).round() * step];
            if (v.to_screen(g) - pos).length() < 7. {
                return Some(Snap { tipo: TipoSnap::Grade, ..Snap::livre(g) });
            }
        }
        Some(Snap::livre(uv))
    };

    let mut al_ids: Vec<Id> = vec![];
    // ids alocados aqui vêm do documento depois (para não emprestar o documento duas vezes)
    let mut next_tmp = 0u64;
    let base_id = app.open.doc.peek_id();
    let mut al = || {
        let id = Id(base_id + next_tmp);
        next_tmp += 1;
        id
    };

    let tool = edit.tool;
    // o que se arrasta não se apoia em si mesmo: nem nas suas curvas, nem nas outras pontas delas
    let (sem_pontos, sem_curvas) = edit.drag.as_ref().map_or((vec![], vec![]), |d| {
        let movidos: Vec<Id> = d.pts.iter().map(|x| x.0).collect();
        let curvas: Vec<&fenkra_core::sketch::SkCurve> = sk.curves.iter().filter(|c| d.circle == Some(c.id) || d.corpo.is_some_and(|k| k.curva() == c.id) || SketchData::curve_points(&c.geom).iter().any(|p| movidos.contains(p))).collect();
        (curvas.iter().flat_map(|c| SketchData::curve_points(&c.geom)).chain(movidos.iter().copied()).collect(), curvas.iter().map(|c| c.id).collect())
    });
    // o que está oculto também não atrai o cursor
    let sem_pontos: Vec<Id> = sem_pontos.into_iter().chain(pontos_ocultos.iter().copied()).collect();
    let sem_curvas: Vec<Id> = sem_curvas.into_iter().chain(curvas_ocultas.iter().copied()).collect();
    let mut cur_snap = hover.and_then(|p| snap_at(p, &sk, &sem_pontos, &sem_curvas));
    // Ctrl durante o arraste: o ponto vai aonde o cursor for, sem apoio nenhum
    if let (true, true, Some(uv)) = (ctrl, edit.drag.is_some(), hover.and_then(|p| v.to_uv(p))) {
        cur_snap = Some(Snap::livre(uv));
    }

    // ---------- inferência: enquanto se desenha, sem apoio mais forte, o cursor procura alinhamentos
    let desenha = matches!(tool, Tool::Line | Tool::Rect | Tool::RectCenter | Tool::Rect3 | Tool::Parallelogram | Tool::Circle | Tool::Circle3 | Tool::CircleTan3 | Tool::Ellipse | Tool::Arc3 | Tool::ArcCenter | Tool::Slot | Tool::Polygon | Tool::Point | Tool::Spline);
    let mut direcao_inferida = None;
    // B548: H ou V apertado no meio da linha: o cursor vai para o eixo que passa pela última ponta,
    // mesmo sobre outro elemento ou com Ctrl (o pedido explícito vence o encaixe)
    let forcado = match (tool, edit.forca_hv, edit.chain_last, hover.and_then(|p| v.to_uv(p))) {
        (Tool::Line, Some(e), Some(last), Some(uv)) => {
            let a = sk.pos(last);
            let q = fenkra_core::sketch::no_eixo(a, uv, e);
            cur_snap = Some(Snap::livre(q));
            cursor_uv = Some(q);
            let motivo = if e == fenkra_core::sketch::EixoHv::H { crate::sketch_snap::Motivo::Horizontal } else { crate::sketch_snap::Motivo::Vertical };
            let inf = crate::sketch_snap::Inferencia { uv: q, linhas: vec![crate::sketch_snap::Linha { de: a, ate: q, motivo }], direcao: None };
            crate::sketch_snap::desenha_inferencia(&painter, &|x| v.to_screen(x), &inf, tinta.escolhido);
            true
        }
        _ => false,
    };
    if let (true, false, true, false, Some(uv)) = (desenha, ctrl, settings.snaps, forcado, hover.and_then(|p| v.to_uv(p))) {
        if cur_snap.is_some_and(|s| matches!(s.tipo, TipoSnap::Livre | TipoSnap::Grade)) {
            let ancora = if tool == Tool::Line { edit.chain_last.map(|p| sk.pos(p)) } else { edit.clicks.last().map(|c| c.uv) };
            let anterior = edit.chain_last.filter(|_| tool == Tool::Line).and_then(|p| if let [l] = lines_at(&sk, p)[..] { Some(l.0) } else { None });
            let inf = crate::sketch_snap::inferir(&sk, uv, ancora, anterior, 6. / ppm as f64, &[]);
            if !inf.linhas.is_empty() {
                crate::sketch_snap::desenha_inferencia(&painter, &|q| v.to_screen(q), &inf, tinta.livre);
                cur_snap = Some(Snap::livre(inf.uv));
                cursor_uv = Some(inf.uv);
                direcao_inferida = inf.direcao;
            }
        }
    }

    // glifo do snap, antes do clique e também ao arrastar com Selecionar; corpo de curva não usa snap
    if let (Some(s), true) = (cur_snap, desenha || matches!(tool, Tool::Move | Tool::Copy | Tool::Rotate | Tool::Scale | Tool::PatLinear | Tool::PatCircular) || edit.drag.as_ref().is_some_and(|d| d.corpo.is_none())) {
        crate::sketch_snap::desenha_glifo(&painter, v.to_screen(s.uv), s.tipo, tinta.escolhido);
    }

    // ---------- spline: pontos de inflexão e alças de tangência (Bézier)
    if edit.inflex {
        for c in sk.curves.iter().filter(|c| matches!(c.geom, Curve::Spline { .. })) {
            let s = fenkra_core::sketch::spline_samples(&sk.spline_uv(c.id), 16);
            for q in fenkra_core::sketch::inflections(&s) {
                let p = v.to_screen(q);
                let dia = vec![p + egui::vec2(0., -6.), p + egui::vec2(6., 0.), p + egui::vec2(0., 6.), p + egui::vec2(-6., 0.)];
                painter.add(egui::Shape::convex_polygon(dia, tinta.escolhido, Stroke::new(1., defined)));
            }
        }
    }
    let mut handle_busy = false;
    if let Some(cid) = edit.handles {
        if let Some(Curve::Spline { pts }) = sk.curve(cid).map(|c| c.geom.clone()) {
            let p: Vec<[f64; 2]> = pts.iter().map(|q| sk.pos(*q)).collect();
            let own = sk.own_tangents(cid);
            let m = fenkra_core::sketch::spline_tangents(&p, &own);
            for (i, pid) in pts.iter().enumerate() {
                for side in [1f64, -1.] {
                    let h = [p[i][0] + side * m[i][0] / 3., p[i][1] + side * m[i][1] / 3.];
                    let (hs, ps) = (v.to_screen(h), v.to_screen(p[i]));
                    let own_col = if own.get(i).is_some_and(|x| x.is_some()) { defined } else { tinta.livre };
                    painter.line_segment([ps, hs], Stroke::new(1.2, own_col.gamma_multiply(0.8)));
                    let r = ui.interact(Rect::from_center_size(hs, egui::vec2(14., 14.)), egui::Id::unique(("alca_spline", cid.0, i, side > 0.)), egui::Sense::drag());
                    let hot = r.hovered() || r.dragged();
                    painter.rect_filled(Rect::from_center_size(hs, egui::vec2(8., 8.)), 1.5, if hot { tinta.escolhido } else { own_col });
                    if r.dragged() {
                        if let Some(mp) = r.interact_pointer_pos().and_then(|x| v.to_uv(x)) {
                            let d = [3. * (mp[0] - p[i][0]) * side, 3. * (mp[1] - p[i][1]) * side];
                            sk.set_spline_tangent(cid, *pid, Some(d));
                            handle_busy = true;
                        }
                    }
                    if r.hovered() {
                        painter.text(hs + egui::vec2(10., -10.), egui::Align2::LEFT_BOTTOM, tr("arraste: tangente e intensidade neste ponto"), egui::FontId::proportional(crate::acessibilidade::fonte_3d(11.)), tinta.escolhido);
                    }
                }
            }
        }
    }

    // ---------- B549: polígono de controle da spline, com os vértices arrastáveis
    if let Some(cid) = edit.controle {
        let quadro = crate::sketch_controle_ui::poligono(ui, &painter, &mut sk, cid, &|q| v.to_screen(q), &|p| v.to_uv(p), &vars);
        handle_busy |= quadro.ocupado;
        if let Some(rep) = quadro.relatorio {
            edit.report = rep;
        }
    }

    // ---------- pega do filete ou do offset selecionado: arrastar muda o valor da cota
    if let (Tool::Select, Some(pega)) = (tool, crate::sketch_arraste::pega_da_selecao(&sk, &edit.sel)) {
        let at = v.to_screen(pega.at);
        let r = ui.interact(Rect::from_center_size(at, egui::vec2(18., 18.)), egui::Id::unique(("pega_cota", pega.cota.0)), if pega.trancada { egui::Sense::hover() } else { egui::Sense::drag() });
        let quente = r.hovered() || r.dragged();
        if pega.trancada {
            draw_lock(&painter, at, tinta.livre);
        } else {
            painter.circle_filled(at, if quente { 7. } else { 5.5 }, if quente { tinta.escolhido } else { tinta.livre });
            painter.circle_stroke(at, 8., Stroke::new(1., tinta.livre));
        }
        if r.dragged() {
            if let Some(q) = r.interact_pointer_pos().and_then(|x| v.to_uv(x)) {
                let valor = crate::sketch_arraste::valor_da_pega(&pega, q);
                let antes = sk.clone();
                for (id, x) in crate::sketch_arraste::cotas_da_pega(&pega, valor) {
                    if let Some(t) = sk.constraints.iter_mut().find(|c| c.id == id).and_then(|c| c.kind.value_mut()) {
                        *t = fmt(x);
                    }
                }
                for (id, q) in crate::sketch_arraste::posicoes_da_pega(&pega, valor) {
                    if let Some(p) = sk.point_mut(id) {
                        (p.x, p.y) = (q[0], q[1]);
                    }
                }
                let mut rep = sk.solve(&vars, &pega.apoios);
                if !rep.converged {
                    rep = sk.solve(&vars, &[]);
                }
                if rep.converged {
                    edit.report = rep;
                } else {
                    sk = antes;
                }
                handle_busy = true;
            }
        }
        if r.drag_stopped() {
            edit.report = sk.solve(&vars, &[]);
        }
        if quente {
            let medida = sk.constraints.iter().find(|c| c.id == pega.cota).and_then(|c| sk.measure(&c.kind)).unwrap_or(0.);
            let nome = if pega.trancada { format!("{} ({})", tr(pega.rotulo), tr("a cota usa expressão")) } else { tr(pega.rotulo).to_string() };
            draw_tag(&painter, at + egui::vec2(0., -18.), format!("{nome} {}", fmt(medida)), dark);
        }
    }

    // ---------- setas de grau de liberdade: o que o elemento sob o cursor ainda pode fazer
    if tool == Tool::Select && edit.drag.is_none() && edit.janela.is_none() {
        if let Some(e) = hover.and_then(|p| pick(p, &sk, &edit.hits)).map(|e| norm_ponto(e, &sk)) {
            for s in crate::sketch_arraste::setas(&sk, &report.liberdade, e, cursor_uv) {
                crate::sketch_arraste::desenha_seta(&painter, &|q| v.to_screen(q), s, tinta.livre);
            }
        }
    }

    // ---------- B613: quantidade dos padrões, clicável sobre o desenho
    if !sk.padroes.is_empty() {
        handle_busy |= crate::sketch_padrao_ui::etiquetas(ui, &painter, &|q| v.to_screen(q), &mut sk, &mut edit.padrao, &mut edit.sel, &vars);
    }

    let mut primary_click = resp.clicked_by(egui::PointerButton::Primary) && !handle_busy && !escolheu;
    let secondary_click = resp.clicked_by(egui::PointerButton::Secondary);
    // clique fora do menu rápido só o fecha
    if primary_click && edit.menu.take().is_some() {
        primary_click = false;
    }
    let norm = norm_ponto;
    let double = resp.double_clicked();

    // ---------- campos de valor: o digitado trava o cursor, e prévia e clique usam o cursor travado
    let stage: Vec<[f64; 2]> = match tool {
        Tool::Line => edit.chain_last.map(|p| vec![sk.pos(p)]).unwrap_or_default(),
        _ => edit.clicks.iter().map(|c| c.uv).collect(),
    };
    if let Some(s) = cur_snap {
        edit.last_uv = Some(s.uv);
    }
    let raw = cur_snap.map(|s| s.uv).or(edit.last_uv);
    // na cadeia, o campo mede a distância até a curva mais perto do cursor
    let offset_of = match edit.sel.as_slice() {
        [Ent::Cv(c)] if tool == Tool::Offset => Some(*c),
        s if tool == Tool::Offset && s.len() > 1 => {
            let curvas: Vec<Id> = s.iter().filter_map(|e| if let Ent::Cv(c) = e { Some(*c) } else { None }).collect();
            raw.and_then(|m| crate::sketch_cadeia::mais_perto(&sk, &curvas, m))
        }
        _ => None,
    };
    // o fator 1 é o cursor à distância do ponto mais afastado do centro
    let raio_da_escala = match (tool, stage.as_slice()) {
        (Tool::Scale, [c]) => Some((*c, sk.raio_da_selecao(&edit.sel.iter().filter_map(|e| if let Ent::Cv(c) = e { Some(*c) } else { None }).collect::<Vec<_>>(), *c))).filter(|x| x.1 > 1e-9),
        _ => None,
    };
    let fields_at = |uv: [f64; 2], sk: &SketchData| -> Vec<Measure> {
        if let Some((c, raio)) = raio_da_escala {
            return vec![Measure { label: "fator", angle: false, value: d2(c, uv) / raio, at: uv }];
        }
        match offset_of {
            Some(c) => offset_field(sk, c, uv).map(|value| Measure { label: "distância", angle: false, value, at: uv }).into_iter().collect(),
            None => measures(tool, &stage, uv),
        }
    };
    let n_fields = raw.map_or(0, |m| fields_at(m, &sk).len());
    let mut confirm = false;
    if n_fields == 0 {
        edit.entry = ValueEntry::default();
        // sem campo de valor à espera, + e - são da quantidade
        if crate::sketch_padrao_ui::e_padrao(tool) && !edit.keyboard_busy && edit.padrao.aberto.is_none() {
            edit.padrao.teclas(ui, tool);
        }
    } else if edit.dim_edit.is_none() && !edit.keyboard_busy {
        let keys: Vec<EntryKey> = ui.input(|i| {
            i.events
                .iter()
                .flat_map(|e| match e {
                    egui::Event::Text(t) => t.chars().filter(|c| !c.is_whitespace()).map(EntryKey::Char).collect(),
                    egui::Event::Key { key: egui::Key::Tab, pressed: true, modifiers, .. } => vec![EntryKey::Tab { back: modifiers.shift }],
                    egui::Event::Key { key: egui::Key::Enter, pressed: true, .. } => vec![EntryKey::Enter],
                    egui::Event::Key { key: egui::Key::Backspace, pressed: true, .. } => vec![EntryKey::Back],
                    _ => vec![],
                })
                .collect()
        });
        let keys = match tool {
            Tool::Polygon => lados_pelo_teclado(keys, edit.entry.typing(), &mut edit.polygon_sides),
            Tool::PatLinear => {
                let (resto, d) = conta_pelo_teclado(keys, edit.entry.typing());
                edit.padrao.soma(tool, d);
                resto
            }
            _ => keys,
        };
        for k in keys {
            confirm |= edit.entry.key(k, n_fields, &vars).1;
            if matches!(k, EntryKey::Tab { .. }) {
                edit.tab_guard = 2;
            }
        }
    }
    // o Tab também passa o foco da interface para o primeiro campo que o aceite: devolve
    if edit.tab_guard > 0 {
        edit.tab_guard -= 1;
        ui.ctx().memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
    }
    if let (Some(m), true) = (raw, n_fields > 0) {
        let locks = edit.entry.values(n_fields, &vars);
        let mut at = m;
        if locks.iter().any(Option::is_some) {
            at = match (offset_of, locks[0]) {
                (Some(c), Some(d)) => offset_lock(&sk, c, m, d),
                (_, Some(k)) if raio_da_escala.is_some() => {
                    let (c, raio) = raio_da_escala.unwrap_or_default();
                    let l = d2(c, m);
                    let dir = if l > 1e-9 { [(m[0] - c[0]) / l, (m[1] - c[1]) / l] } else { [1., 0.] };
                    [c[0] + dir[0] * raio * k.abs(), c[1] + dir[1] * raio * k.abs()]
                }
                _ => lock_cursor(tool, &stage, m, &locks),
            };
            cur_snap = Some(Snap::livre(at));
            cursor_uv = Some(at);
            direcao_inferida = None;
        }
        let pos = hover.unwrap_or(v.to_screen(at)) + egui::vec2(14., 30.);
        let campos = fields_at(at, &sk);
        draw_fields(&painter, pos, &edit.entry, &campos, &vars, ui.visuals());
        edit.campos = campos.iter().map(|m| CampoVivo { label: m.label, angle: m.angle, value: m.value }).collect();
    } else {
        edit.campos.clear();
    }
    // Enter num campo do painel: mesmo efeito do Enter no campo do cursor
    if std::mem::take(&mut edit.confirmar_campo) && edit.entry.active() {
        confirm = true;
    }
    if confirm {
        primary_click = true;
    }
    if primary_click && n_fields > 0 && edit.entry.commit(&vars) {
        let shown = raw.map(|m| fields_at(m, &sk)).unwrap_or_default();
        edit.typed.extend(edit.entry.locks.iter().filter_map(|(i, t, val)| Some((shown.get(*i)?.label, t.clone(), *val))));
    }
    let steps_before = (edit.clicks.len(), edit.chain_last);
    let curves_before: std::collections::HashSet<Id> = sk.curves.iter().map(|c| c.id).collect();
    let restricoes_antes = sk.constraints.len();

    match tool {
        Tool::Select => {
            // arrastar (as alças da imagem de referência têm o seu)
            if resp.drag_started_by(egui::PointerButton::Primary) && !escolheu {
                let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or_default();
                let start = v.to_uv(origin).unwrap_or([0., 0.]);
                match pick(origin, &sk, &edit.hits) {
                    Some(Ent::Pt(p)) if !sk.point(p).is_some_and(|x| x.fixed) => edit.drag = Some(Drag { pts: vec![(p, sk.pos(p))], start, circle: None, corpo: None }),
                    Some(Ent::Cs(c)) if sk.constraints.iter().any(|x| x.id == c && x.kind.is_dimension()) => edit.drag_label = Some(c),
                    Some(Ent::Cv(c)) => match sk.curve(c).map(|c| c.geom.clone()) {
                        Some(Curve::Line { a, b }) => edit.drag = Some(Drag { pts: vec![(a, sk.pos(a)), (b, sk.pos(b))], start, circle: None, corpo: None }),
                        Some(Curve::Circle { .. }) => edit.drag = Some(Drag { pts: vec![], start, circle: Some(c), corpo: None }),
                        // a elipse anda inteira: o tamanho é das pontas dos eixos
                        Some(Curve::Ellipse { .. }) if sk.e_elipse_propria(sk.original_de(c)) => {
                            let pts = sk.o_que_move(&[c]).1.into_iter().map(|p| (p, sk.pos(p))).collect();
                            edit.drag = Some(Drag { pts, start, circle: None, corpo: None });
                        }
                        Some(Curve::Arc { .. }) => edit.drag = Some(Drag { pts: vec![], start, circle: None, corpo: Some(Corpo::Arco(c)) }),
                        Some(Curve::Spline { .. }) => edit.drag = Some(Drag { pts: vec![], start, circle: None, corpo: Some(Corpo::Spline(c, sk.spline_param(c, start))) }),
                        _ => {}
                    },
                    None => edit.janela = Some(origin),
                    _ => {}
                }
            }
            let fim = hover.or(ui.input(|i| i.pointer.latest_pos()));
            janela_em_curso(edit, &painter, resp, &sk, &|q| v.to_screen(q), (&curvas_ocultas, &pontos_ocultos), fim, shift);
            if let (Some(Drag { corpo: Some(k), .. }), true, Some(uv)) = (&edit.drag, resp.dragged_by(egui::PointerButton::Primary), cursor_uv) {
                // sem solução a curva para onde estava: quebrar a restrição seria pior que não seguir
                let rep = match *k {
                    Corpo::Arco(c) => sk.arrastar_arco(c, uv, &vars),
                    Corpo::Spline(c, u) => sk.arrastar_spline(c, u, uv, &vars),
                };
                if let Some(rep) = rep {
                    edit.report = rep;
                }
            } else if let (Some(d), true, Some(uv)) = (&edit.drag, resp.dragged_by(egui::PointerButton::Primary), cursor_uv) {
                let delta = [uv[0] - d.start[0], uv[1] - d.start[1]];
                let mut pins = vec![];
                if d.pts.len() == 1 {
                    let target = cur_snap.map(|s| s.uv).unwrap_or(uv);
                    if let Some(p) = sk.point_mut(d.pts[0].0) {
                        p.x = target[0];
                        p.y = target[1];
                    }
                    pins.push(d.pts[0].0);
                } else {
                    for (id, o) in &d.pts {
                        if let Some(p) = sk.point_mut(*id) {
                            if !p.fixed {
                                p.x = o[0] + delta[0];
                                p.y = o[1] + delta[1];
                            }
                        }
                        pins.push(*id);
                    }
                }
                if let Some(cid) = d.circle {
                    // puxar a borda de uma cópia muda o raio do original, e com ele o de todas
                    let dono = sk.original_de(cid);
                    let ctr = match sk.curve(cid).map(|c| &c.geom) {
                        Some(Curve::Circle { c, .. }) => sk.pos(*c),
                        _ => [0., 0.],
                    };
                    if let Some(fenkra_core::sketch::SkCurve { geom: Curve::Circle { r, .. }, .. }) = sk.curves.iter_mut().find(|c| c.id == dono) {
                        *r = d2(uv, ctr).max(1e-3);
                    }
                }
                edit.report = sk.solve(&vars, &pins);
            }
            // B549: no modo de pontos de controle a spline continua C2 enquanto as passagens andam
            if let (Some(c), true, true) = (edit.controle, edit.drag.is_some(), resp.dragged_by(egui::PointerButton::Primary)) {
                sk.spline_c2(c);
            }
            if let (Some(cid), true, Some(uv)) = (edit.drag_label, resp.dragged_by(egui::PointerButton::Primary), cursor_uv) {
                let anchor = sk.constraints.iter().find(|x| x.id == cid).and_then(|x| dim_anchor(&sk, &x.kind));
                // arrastar para outro lado troca o que a cota mede: raio e diâmetro, ângulo e suplemento
                let outra = sk.constraints.iter().find(|x| x.id == cid).and_then(|x| crate::sketch_cota::pelo_cursor(&sk, &x.kind, uv));
                if let (Some(a), Some(c)) = (anchor, sk.constraints.iter_mut().find(|x| x.id == cid)) {
                    c.label = Some([uv[0] - a[0], uv[1] - a[1]]);
                    if let Some(k) = outra {
                        c.kind = k;
                    }
                }
            }
            if resp.drag_stopped() {
                edit.drag_label = None;
                if let Some(d) = edit.drag.take() {
                    if let ([(p, _)], Some(s)) = (d.pts.as_slice(), cur_snap) {
                        if !soltar_ponto(&mut sk, &mut al, &vars, *p, s, settings.juntar_ao_soltar) {
                            toast = Some((crate::sketch_snap::NAO_JUNTOU.to_string(), true));
                        }
                    }
                    edit.report = sk.solve(&vars, &[]);
                }
            }
            if secondary_click {
                if let Some(e) = hover.and_then(|p| pick(p, &sk, &edit.hits)).map(|e| norm(e, &sk)) {
                    if !edit.sel.contains(&e) {
                        edit.sel = vec![e];
                    }
                }
                if let Some(h) = hover {
                    edit.menu = Some(QuickMenu { pos: h, sel: edit.sel.clone() });
                }
            }
            if primary_click {
                match hover.and_then(|p| pick(p, &sk, &edit.hits)) {
                    Some(e) => {
                        if shift {
                            if let Some(i) = edit.sel.iter().position(|x| *x == e) {
                                edit.sel.remove(i);
                            } else {
                                edit.sel.push(e);
                            }
                        } else {
                            edit.sel = vec![e];
                        }
                        if let (true, Ent::Cv(c)) = (double, e) {
                            // duplo clique: a cadeia inteira; com Shift, soma à seleção
                            if !shift {
                                edit.sel.clear();
                            }
                            for k in crate::sketch_cadeia::cadeia(&sk, c).curvas() {
                                if !edit.sel.contains(&Ent::Cv(k)) {
                                    edit.sel.push(Ent::Cv(k));
                                }
                            }
                        }
                        if double {
                            if let Ent::Cs(c) = e {
                                // cota de referência não tem valor a editar: ela só mede
                                if sk.constraints.iter().any(|x| x.id == c && x.kind.is_dimension() && !x.reference) {
                                    edit.dim_edit = Some((c, String::new(), false));
                                }
                            }
                        }
                    }
                    None => clique_fora_das_curvas(edit, &sk, hover.and_then(|p| v.to_uv(p)).filter(|_| sombra_visivel), &curvas_ocultas, shift, ctrl),
                }
            }
        }

        Tool::Line => {
            // prévia
            if let (Some(last), Some(s)) = (edit.chain_last, cur_snap) {
                let a = v.to_screen(sk.pos(last));
                painter.line_segment([a, v.to_screen(s.uv)], ghost_stroke());
                for m in measures(tool, &[sk.pos(last)], s.uv) {
                    draw_tag(&painter, v.to_screen(m.at) + egui::vec2(0., 14.), measure_text(&m), dark);
                }
            }
            if primary_click {
                if let Some(s) = cur_snap {
                    let p = point_for(&mut sk, &mut al, s);
                    match edit.chain_last {
                        None => {
                            edit.chain_first = Some(p);
                            edit.chain_last = Some(p);
                        }
                        Some(last) if last != p => {
                            // B548: Ctrl segurado desliga o encaixe e também a restrição H/V automática
                            let nova = add_segment(&mut sk, &mut al, last, p, edit.construction, settings.auto_constraints && !ctrl, settings.auto_dims);
                            // o eixo forçado vira restrição mesmo com as restrições automáticas desligadas
                            if let Some(e) = edit.forca_hv.take() {
                                let k = if e == fenkra_core::sketch::EixoHv::H { Kind::Horizontal(nova) } else { Kind::Vertical(nova) };
                                if !sk.constraints.iter().any(|c| c.kind == k) {
                                    sk.add_constraint(&mut al, k);
                                }
                            }
                            // a inferência escolhida vira restrição, se a linha não ficou horizontal ou vertical
                            let reta = sk.constraints.iter().any(|k| matches!(k.kind, Kind::Horizontal(l) | Kind::Vertical(l) if l == nova));
                            if let (true, false, Some((base, m))) = (settings.auto_constraints, reta, direcao_inferida) {
                                let k = if m == crate::sketch_snap::Motivo::Perpendicular { Kind::Perpendicular(base, nova) } else { Kind::Parallel(base, nova) };
                                sk.add_constraint(&mut al, k);
                            }
                            if Some(p) == edit.chain_first {
                                edit.chain_last = None;
                                edit.chain_first = None;
                            } else {
                                edit.chain_last = Some(p);
                            }
                            edit.report = sk.solve(&vars, &[]);
                        }
                        _ => {}
                    }
                }
            }
            if secondary_click || double {
                edit.chain_last = None;
                edit.chain_first = None;
            }
        }

        Tool::Spline => {
            if primary_click && !double {
                if let Some(s) = cur_snap {
                    edit.clicks.push(s);
                }
            }
            let mut uv: Vec<[f64; 2]> = edit.clicks.iter().map(|c| c.uv).collect();
            if let Some(s) = cur_snap {
                uv.push(s.uv);
            }
            if uv.len() >= 2 {
                let pv: Vec<Pos2> = fenkra_core::sketch::spline_samples(&uv, 12).into_iter().map(|q| v.to_screen(q)).collect();
                painter.add(egui::Shape::line(pv, ghost_stroke()));
            }
            for c in &edit.clicks {
                painter.circle_filled(v.to_screen(c.uv), 3., tinta.livre);
            }
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            if secondary_click || double || enter {
                let cl = std::mem::take(&mut edit.clicks);
                if cl.len() >= 2 {
                    let pts: Vec<Id> = cl.into_iter().map(|s| point_for(&mut sk, &mut al, s)).collect();
                    let mut pts2: Vec<Id> = vec![];
                    for p in pts {
                        if pts2.last() != Some(&p) {
                            pts2.push(p);
                        }
                    }
                    if pts2.len() >= 2 {
                        sk.add_curve(&mut al, Curve::Spline { pts: pts2 }, edit.construction);
                        edit.report = sk.solve(&vars, &[]);
                    }
                }
            }
            if let Some(h) = hover {
                let hint = if edit.clicks.len() < 2 { tr("clique nos pontos da spline") } else { tr("Enter / duplo clique / botão direito termina") };
                dica_no_cursor(&painter, h + egui::vec2(14., 14.), hint.to_string(), tinta.livre);
            }
        }

        Tool::Rect | Tool::RectCenter | Tool::Rect3 | Tool::Parallelogram | Tool::Circle | Tool::Circle3 | Tool::CircleTan3 | Tool::Ellipse | Tool::Arc3 | Tool::ArcCenter | Tool::Slot | Tool::Polygon | Tool::Point => {
            if primary_click {
                if let Some(s) = cur_snap {
                    edit.clicks.push(s);
                }
            }
            if secondary_click {
                edit.clicks.clear();
            }
            let cl = edit.clicks.clone();
            let opts = Build { construction: edit.construction, auto_dims: settings.auto_dims, sides: edit.polygon_sides, circunscrito: edit.polygon_circunscrito };
            let done = !cl.is_empty() && cl.len() >= tool.clicks_needed();
            // prévia: a forma real, criada num clone com o cursor no lugar do próximo clique
            if let (Some(s), false, false) = (cur_snap, cl.is_empty(), done) {
                let mut with = cl.clone();
                with.push(s);
                if with.len() >= tool.clicks_needed() {
                    let mut g = sk.clone();
                    if build_shape(&mut g, &mut ghost_ids(), tool, &with, &opts).is_none() {
                        draw_ghost(&painter, &v, &sk, &g);
                    }
                } else {
                    // ainda falta um clique: só o trecho já definido
                    draw_ghost_uv(&painter, &v, &[cl[cl.len() - 1].uv, s.uv], false);
                }
                let c = cl.iter().map(|x| x.uv).collect::<Vec<_>>();
                for m in measures(tool, &c, s.uv) {
                    draw_tag(&painter, v.to_screen(m.at) + egui::vec2(0., 14.), measure_text(&m), dark);
                }
            }
            if done {
                edit.clicks.clear();
                let ja: HashSet<Id> = sk.constraints.iter().map(|c| c.id).collect();
                if let Some(m) = build_shape(&mut sk, &mut al, tool, &cl, &opts) {
                    toast = Some((m.to_string(), true));
                }
                edit.report = sk.solve(&vars, &[]);
                // a cota automática que os pontos clicados já decidem vira referência: ela informa sem
                // deixar o sketch redundante
                if edit.report.redundant > 0 || !edit.report.converged {
                    let cotas: Vec<Id> = sk.constraints.iter().filter(|c| c.kind.is_dimension() && !ja.contains(&c.id)).map(|c| c.id).collect();
                    for id in cotas {
                        sk.settle_dimension(id, &vars);
                    }
                    edit.report = sk.solve(&vars, &[]);
                }
            }
            if let Some(h) = hover {
                painter.text(h + egui::vec2(14., 14.), egui::Align2::LEFT_TOP, edit.dica_passo(), egui::FontId::proportional(crate::acessibilidade::fonte_3d(11.)), tinta.livre);
            }
        }

        Tool::Convert | Tool::Intersect => {
            let intersect = tool == Tool::Intersect;
            if let (Some(r), Some(h)) = (app.result.as_ref(), hover) {
                let filt = crate::picking::Filter { faces: true, edges: true, vertices: !intersect, planes: true, hidden_env: false, exclude_sketch: Some(edit.feature), fantasma: None, planos_origem: app.settings.filter.planos_origem, planos_ref: app.settings.filter.planos_ref };
                if let Some(p) = crate::picking::pick(r, &app.open.doc, &v.cam, rect, h, &filt) {
                    crate::picking::draw(&painter, r, &v.cam, rect, &p, false);
                    let made = match p {
                        crate::picking::Pick::Face { body, face, .. } if !intersect => crate::sketch_face::bordas(r, &sk, body, face, &v.f),
                        _ => crate::sketch_ext::world(&app.open.doc, r, &p, intersect, &v.f, edit.secao_corpo).map(|x| vec![x]).ok_or(if intersect { "Isso não corta o plano do sketch" } else { "Nada para converter aqui" }),
                    };
                    // a dica diz a forma exata que vai nascer; na face, quantas bordas
                    let forma = match made.as_deref() {
                        Ok([x]) => x.forma(&v.f).map_or(String::new(), |n| format!(" → {}", tr(n))),
                        Ok(v) => format!(" → {} {}", v.len(), tr("bordas")),
                        Err(_) => String::new(),
                    };
                    painter.text(h + egui::vec2(14., 14.), egui::Align2::LEFT_TOP, format!("{}{forma}", p.label(&app.open.doc)), egui::FontId::proportional(crate::acessibilidade::fonte_3d(11.)), tinta.livre);
                    // fantasma do que vai nascer no plano, não só da origem
                    for x in made.iter().flatten() {
                        let uv = crate::sketch_ext::to_uv(&v.f, &x.pts);
                        if x.isolated {
                            uv.iter().for_each(|q| draw_ghost_uv(&painter, &v, &[*q], false));
                        } else {
                            draw_ghost_uv(&painter, &v, &uv, false);
                        }
                    }
                    if primary_click {
                        match made {
                            Ok(xs) => {
                                for x in xs {
                                    x.add_to(&mut sk, &mut al, &v.f, intersect, edit.construction);
                                }
                                edit.report = sk.solve(&vars, &[]);
                            }
                            Err(m) => toast = Some((m.to_string(), true)),
                        }
                    }
                }
            }
        }
        Tool::Trim | Tool::Extend => {
            use crate::sketch_relimita as rl;
            // Shift segurado troca aparar e estender; a curva vale até junto da ponta
            let modo = rl::efetiva(tool, shift);
            // os eixos (B437) limitam o corte, mas não se aparam nem se estendem
            let mut over = hover.and_then(|p| pick_curve(p, &sk)).map(|x| x.1).filter(|c| !sk.e_eixo(*c));
            // seleção prévia: só as curvas escolhidas antes valem; o resto é recusado com o motivo
            let previa: Vec<Id> = edit.sel.iter().filter_map(|e| if let Ent::Cv(c) = e { Some(*c) } else { None }).collect();
            let mut fora = false;
            if let (Some(c), false) = (over, previa.is_empty()) {
                if !previa.contains(&c) {
                    over = None;
                    fora = true;
                }
            }
            let mut recusa: Option<&'static str> = None;
            if over.is_some_and(|c| sk.e_copia(c)) {
                // cortar uma cópia a deixaria diferente do original que ela segue
                recusa = Some(fenkra_core::sketch_transforma::COPIA);
                over = None;
                if primary_click {
                    toast = Some((fenkra_core::sketch_transforma::COPIA.to_string(), true));
                    primary_click = false;
                }
            }
            if let (Some(c), Some(uv)) = (over, cursor_uv) {
                if modo == Tool::Trim {
                    if let Some(plano) = rl::plano_aparar(&sk, c, uv) {
                        // o que sai, tracejado em vermelho; os cortes da curva, e cheios os que limitam
                        let linha: Vec<Pos2> = plano.sai.iter().map(|q| v.to_screen(*q)).collect();
                        painter.extend(egui::Shape::dashed_line(&linha, Stroke::new(2.5, tinta.erro), 6., 4.));
                        for q in &plano.cortes {
                            painter.circle_stroke(v.to_screen(*q), 5., Stroke::new(1.5, tinta.erro));
                        }
                        for k in &plano.limites {
                            painter.circle_filled(v.to_screen(k.p), 3.5, tinta.erro);
                        }
                    } else {
                        recusa = Some("esse elemento não tem trecho para aparar");
                    }
                } else {
                    match rl::plano_estender(&sk, c, uv) {
                        Ok(plano) => {
                            // tracejada: da mesma cor, cheia ela se confundiria com a curva que já existe
                            draw_ghost_uv(&painter, &v, &plano.novo, true);
                            painter.circle_stroke(v.to_screen(plano.destino), 5., Stroke::new(1.5, tinta.livre));
                            painter.circle_filled(v.to_screen(sk.pos(plano.ponta)), 3.5, tinta.livre);
                        }
                        Err(m) => recusa = Some(m),
                    }
                }
            }
            // B551: corte rápido. Arrastar com o botão esquerdo marca cada trecho por onde o cursor
            // passa (o rastro entre dois quadros é varrido, para um arraste rápido não pular trecho);
            // ao soltar, todos saem juntos, numa mudança só (um passo de desfazer)
            if modo == Tool::Trim {
                let tol = 6. / ppm as f64;
                if resp.dragged_by(egui::PointerButton::Primary) {
                    let agora = hover;
                    let de = edit.pincel_ultimo.or_else(|| ui.input(|i| i.pointer.press_origin())).or(agora);
                    if let (Some(a), Some(b)) = (de, agora) {
                        let n = ((b - a).length() / 3.).ceil().clamp(1., 200.) as usize;
                        for k in 0..=n {
                            let q = a + (b - a) * (k as f32 / n as f32);
                            let alvo = pick_curve(q, &sk).filter(|(d, c)| *d < 8. && !sk.e_eixo(*c) && (previa.is_empty() || previa.contains(c)));
                            if let (Some((_, c)), Some(uv)) = (alvo, v.to_uv(q)) {
                                rl::marcar(&mut edit.pincel, &sk, c, uv, tol);
                            }
                        }
                    }
                    edit.pincel_ultimo = agora;
                }
                for m in &edit.pincel {
                    let linha: Vec<Pos2> = m.sai.iter().map(|q| v.to_screen(*q)).collect();
                    painter.extend(egui::Shape::dashed_line(&linha, Stroke::new(3., tinta.erro), 6., 4.));
                }
                if resp.drag_stopped() {
                    edit.pincel_ultimo = None;
                    let marcados = std::mem::take(&mut edit.pincel);
                    if !marcados.is_empty() && rl::aparar_marcados(&mut sk, &mut al, &marcados, tol) > 0 {
                        edit.report = sk.solve(&vars, &[]);
                    }
                }
            } else {
                edit.pincel.clear();
                edit.pincel_ultimo = None;
            }
            if fora || recusa.is_some() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::NotAllowed);
            }
            match rl::gesto(over.is_some(), fora, primary_click, secondary_click) {
                rl::Gesto::Encerrar => edit.set_tool(Tool::Select),
                rl::Gesto::Agir => {
                    if let (Some(c), Some(uv)) = (over, cursor_uv) {
                        let r = if modo == Tool::Trim { rl::aparar(&mut sk, &mut al, c, uv) } else { rl::estender(&mut sk, &mut al, c, uv) };
                        match r {
                            Ok(()) => edit.report = sk.solve(&vars, &[]),
                            Err(m) => toast = Some((m.to_string(), true)),
                        }
                    }
                }
                rl::Gesto::Nada => {}
            }
            if fora && primary_click {
                toast = Some((crate::sketch_fluxo::FORA_DA_SELECAO.to_string(), true));
            }
            if let Some(h) = hover {
                let (hint, col) = match (fora, recusa) {
                    (true, _) => (tr(crate::sketch_fluxo::FORA_DA_SELECAO).to_string(), tinta.erro),
                    (_, Some(m)) => (crate::i18n::tr_msg(&m).to_string(), tinta.erro),
                    _ => (crate::sketch_fluxo::dica(modo, 0, None, false, !edit.sel.is_empty()), tinta.livre),
                };
                dica_no_cursor(&painter, h + egui::vec2(14., 14.), hint, col);
            }
        }

        Tool::Split => {
            use crate::{sketch_divide as dv, sketch_relimita as rl};
            // a curva marcada pode ter saído por um desfazer
            edit.divide = edit.divide.filter(|(c, _)| sk.sem_pontas(*c));
            let mut over = hover.and_then(|p| pick_curve(p, &sk)).map(|x| x.1);
            let previa: Vec<Id> = edit.sel.iter().filter_map(|e| if let Ent::Cv(c) = e { Some(*c) } else { None }).collect();
            let fora = !previa.is_empty() && over.is_some_and(|c| !previa.contains(&c));
            if fora {
                over = None;
            }
            let marcado = edit.divide.map(|d| d.1);
            let mut recusa: Option<&'static str> = None;
            let mut corte = None;
            if let (Some(c), Some(uv)) = (over, cursor_uv) {
                match edit.divide {
                    Some((d, _)) if d != c => recusa = Some(dv::OUTRA),
                    _ => match dv::corte(&sk, c, uv, 8. / ppm as f64) {
                        Ok(k) => corte = Some((c, k)),
                        Err(m) => recusa = Some(m),
                    },
                }
            }
            let cortes: Vec<_> = marcado.into_iter().chain(corte.map(|c| c.1)).collect();
            if let Some((c, _)) = corte {
                // um pedaço cheio e o outro tracejado: a curva não muda, só passa a ser duas
                for (i, p) in dv::pedacos(&sk, c, &cortes).iter().enumerate() {
                    draw_ghost_uv(&painter, &v, p, i == 1);
                }
            }
            for k in &cortes {
                painter.circle_filled(v.to_screen(k.p), 3.5, tinta.livre);
                if k.preso != fenkra_core::sketch_divide::Preso::Livre {
                    painter.circle_stroke(v.to_screen(k.p), 6., Stroke::new(1.5, tinta.livre));
                }
            }
            if fora || recusa.is_some() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::NotAllowed);
            }
            match rl::gesto(over.is_some(), fora, primary_click, secondary_click) {
                rl::Gesto::Encerrar => edit.set_tool(Tool::Select),
                rl::Gesto::Agir => match corte {
                    Some((c, k)) if marcado.is_none() && sk.sem_pontas(c) => edit.divide = Some((c, k)),
                    Some((c, _)) => match sk.dividir(&mut al, c, &cortes) {
                        Ok(d) => {
                            edit.divide = None;
                            // com seleção prévia, o pedaço novo continua valendo para o próximo corte
                            if !previa.is_empty() {
                                edit.sel.push(Ent::Cv(d.nova));
                            }
                            edit.report = sk.solve(&vars, &[]);
                            if d.sairam > 0 {
                                toast = Some((format!("{} {}", d.sairam, tr(dv::SAIRAM)), false));
                            }
                        }
                        Err(m) => toast = Some((m.to_string(), true)),
                    },
                    None => toast = recusa.map(|m| (m.to_string(), true)),
                },
                rl::Gesto::Nada => {}
            }
            if fora && primary_click {
                toast = Some((crate::sketch_fluxo::FORA_DA_SELECAO.to_string(), true));
            }
            // o passo já está no painel; junto do cursor, por cima da curva a cortar, só a recusa
            let porque = if fora { Some(crate::sketch_fluxo::FORA_DA_SELECAO) } else { recusa };
            if let (Some(h), Some(m)) = (hover, porque) {
                dica_no_cursor(&painter, h + egui::vec2(14., 14.), crate::i18n::tr_msg(&m).to_string(), tinta.erro);
            }
        }

        Tool::Move | Tool::Copy | Tool::Mirror | Tool::Offset | Tool::Fillet | Tool::Chamfer => {
            let over = hover.and_then(|p| pick(p, &sk, &edit.hits));
            let picked = if primary_click { over } else { None };
            let sel_curves: Vec<Id> = edit.sel.iter().filter_map(|e| if let Ent::Cv(c) = e { Some(*c) } else { None }).collect();
            // recusa explicada junto ao cursor, antes do clique
            let mut refusal: Option<&'static str> = None;
            match tool {
                Tool::Move | Tool::Copy => {
                    let copy = tool == Tool::Copy;
                    if sel_curves.is_empty() {
                        if let Some(Ent::Cv(c)) = picked {
                            edit.sel.push(Ent::Cv(c));
                        }
                    } else if primary_click {
                        if let Some(sn) = cur_snap {
                            edit.clicks.push(sn);
                        }
                    }
                    let cl = edit.clicks.clone();
                    if let (1, Some(sn)) = (cl.len(), cur_snap) {
                        let d = [sn.uv[0] - cl[0].uv[0], sn.uv[1] - cl[0].uv[1]];
                        let mut g = sk.clone();
                        let pins = shift_curves(&mut g, &mut ghost_ids(), &sel_curves, d, copy);
                        if !copy && g.points.len() <= PREVIEW_SOLVE_POINTS {
                            refusal = prende::resolve_movido(&mut g, &sk, &vars, &pins, d, report.converged).err();
                        }
                        draw_ghost(&painter, &v, &sk, &g);
                        for m in measures(tool, &[cl[0].uv], sn.uv) {
                            draw_tag(&painter, v.to_screen(m.at) + egui::vec2(0., 14.), measure_text(&m), dark);
                        }
                    }
                    if cl.len() >= 2 {
                        edit.destino_feito(copy);
                        let d = [cl[1].uv[0] - cl[0].uv[0], cl[1].uv[1] - cl[0].uv[1]];
                        let antes = sk.clone();
                        let pins = shift_curves(&mut sk, &mut al, &sel_curves, d, copy);
                        if copy {
                            edit.report = sk.solve(&vars, &pins);
                        } else {
                            match prende::resolve_movido(&mut sk, &antes, &vars, &pins, d, report.converged) {
                                Ok(rep) => edit.report = rep,
                                Err(m) => {
                                    toast = Some((m.to_string(), true));
                                    edit.report = sk.solve(&vars, &[]);
                                }
                            }
                        }
                    }
                }
                Tool::Mirror => {
                    let axis = |e: Option<Ent>, sk: &SketchData| match e {
                        Some(Ent::Cv(c)) if !sel_curves.is_empty() && is_line(sk, c) && !sel_curves.contains(&c) => Some(c),
                        _ => None,
                    };
                    if let Some(c) = axis(over, &sk) {
                        let mut g = sk.clone();
                        match crate::sketch_espelho::espelhar(&mut g, &mut ghost_ids(), &sel_curves, c, None) {
                            Ok(_) => draw_ghost(&painter, &v, &sk, &g),
                            Err(m) => refusal = Some(m),
                        }
                    }
                    if let Some(c) = axis(picked, &sk) {
                        // recusado, a seleção fica: a pessoa escolhe outra linha sem recomeçar
                        if let Ok(feito) = crate::sketch_espelho::espelhar(&mut sk, &mut al, &sel_curves, c, Some(&vars)) {
                            if feito.sem_copia > 0 {
                                toast = Some((crate::sketch_espelho::SO_DE_FORA.to_string(), true));
                            }
                            edit.sel.clear();
                            edit.report = sk.solve(&vars, &[]);
                        }
                    } else if let Some(e @ Ent::Cv(_)) = picked {
                        if !edit.sel.contains(&e) {
                            edit.sel.push(e);
                        }
                    }
                }
                Tool::Offset => {
                    if let (true, Some(Ent::Cv(c))) = (double, over) {
                        // duplo clique: a cadeia inteira vira o alvo do offset
                        edit.sel = crate::sketch_cadeia::cadeia(&sk, c).curvas().into_iter().map(Ent::Cv).collect();
                    } else if edit.sel.is_empty() {
                        if let Some(Ent::Cv(c)) = picked {
                            edit.sel = vec![Ent::Cv(c)];
                        }
                    } else if let (Some(uv), true) = (cursor_uv, sel_curves.len() > 1) {
                        use crate::sketch_cadeia as ca;
                        match ca::caminho_das(&sk, &sel_curves) {
                            None => refusal = Some("a seleção não forma uma cadeia"),
                            Some(cam) => {
                                let d = ca::lado_e_distancia(&sk, &cam, uv).unwrap_or(0.);
                                let mut g = sk.clone();
                                match ca::offset_caminho(&mut g, &mut ghost_ids(), &cam, d, edit.construction) {
                                    Ok(_) => {
                                        draw_ghost(&painter, &v, &sk, &g);
                                        if let Some(h) = hover {
                                            draw_tag(&painter, h + egui::vec2(0., -14.), format!("{} {}", tr("distância"), fmt(d.abs())), dark);
                                        }
                                        if primary_click && ca::offset_caminho(&mut sk, &mut al, &cam, d, edit.construction).is_ok() {
                                            edit.sel.clear();
                                            edit.report = sk.solve(&vars, &[]);
                                        }
                                    }
                                    Err(m) => refusal = Some(m),
                                }
                            }
                        }
                    } else if let (Some(uv), [Ent::Cv(c)]) = (cursor_uv, edit.sel.clone().as_slice()) {
                        let mut g = sk.clone();
                        match offset_curve(&mut g, &mut ghost_ids(), *c, uv, edit.construction) {
                            Ok(id) => {
                                draw_ghost(&painter, &v, &sk, &g);
                                if let (Some(d), Some(h)) = (offset_distance(&sk, &g, *c, id), hover) {
                                    draw_tag(&painter, h + egui::vec2(0., -14.), format!("{} {}", tr("distância"), fmt(d)), dark);
                                }
                            }
                            Err(m) => refusal = Some(m),
                        }
                        if primary_click {
                            match offset_curve(&mut sk, &mut al, *c, uv, edit.construction) {
                                Ok(id) => edit.dim_edit = Some((id, String::new(), true)),
                                Err(m) => toast = Some((m.to_string(), true)),
                            }
                            edit.sel.clear();
                            edit.report = sk.solve(&vars, &[]);
                        }
                    }
                }
                Tool::Fillet | Tool::Chamfer => {
                    use crate::sketch_canto as ca;
                    let chamfer = tool == Tool::Chamfer;
                    let pedido = edit.pedido_canto(chamfer);
                    const NAO_CABE: &str = "alguns cantos não comportam esse valor e ficaram como estavam";
                    // seleção prévia: duas linhas que formam um canto viram o filete/chanfro de uma vez
                    // e a cadeia selecionada, todos os seus cantos de uma vez, com o mesmo valor
                    let lote = match ca::corner_da_selecao(&sk, &edit.sel) {
                        Some(p) => vec![p],
                        None => crate::sketch_cadeia::cantos(&sk, &sel_curves),
                    };
                    if !lote.is_empty() {
                        edit.sel.clear();
                        let mestre = edit.mestre_canto(&sk, chamfer);
                        match ca::em_lote(&mut sk, &mut al, &lote, &pedido, mestre) {
                            Ok((c, sobra)) => {
                                edit.canto_feito(c, chamfer, mestre.is_some());
                                edit.report = sk.solve(&vars, &[]);
                                if sobra > 0 {
                                    toast = Some((NAO_CABE.to_string(), true));
                                }
                            }
                            Err(m) => toast = Some((m.to_string(), true)),
                        }
                    }
                    // duplo clique: o 1º clique fez um canto; o 2º leva o mesmo valor ao resto da cadeia
                    if let (true, Some(Ent::Cv(c))) = (double, over) {
                        let resto = crate::sketch_cadeia::cantos(&sk, &crate::sketch_cadeia::cadeia(&sk, c).curvas());
                        if !resto.is_empty() {
                            let mestre = edit.mestre_canto(&sk, chamfer);
                            match ca::em_lote(&mut sk, &mut al, &resto, &pedido, mestre) {
                                Ok((c, sobra)) => {
                                    edit.canto_feito(c, chamfer, mestre.is_some());
                                    edit.report = sk.solve(&vars, &[]);
                                    if sobra > 0 {
                                        toast = Some((NAO_CABE.to_string(), true));
                                    }
                                }
                                Err(m) => toast = Some((m.to_string(), true)),
                            }
                        }
                    }
                    let mestre = edit.mestre_canto(&sk, chamfer);
                    match over.zip(cursor_uv).and_then(|(e, uv)| Some((e, uv, ca::corner_of(&sk, e, uv)?))) {
                        Some((_, _, Ok(p))) if ca::lados_do_canto(&sk, p).iter().any(|l| sk.e_copia(l.0)) => refusal = Some(fenkra_core::sketch_transforma::COPIA),
                        Some((e, uv, Ok(p))) => {
                            let pedido = ca::Pedido { primeira: ca::primeira_linha(&sk, e, p, uv), ..pedido };
                            let mut g = sk.clone();
                            match ca::canto_seguinte(&mut g, &mut ghost_ids(), p, &pedido, mestre) {
                                Ok(c) => {
                                    draw_ghost(&painter, &v, &sk, &g);
                                    if let (Some(d), Some(h)) = (ca::medida(&g, c.cota), hover) {
                                        draw_tag(&painter, h + egui::vec2(0., -14.), format!("{} {}", tr(if chamfer { "distância" } else { "raio" }), fmt(d)), dark);
                                    }
                                    if primary_click && !double {
                                        if let Ok(c) = ca::canto_seguinte(&mut sk, &mut al, p, &pedido, mestre) {
                                            edit.canto_feito(c, chamfer, mestre.is_some());
                                            edit.report = sk.solve(&vars, &[]);
                                        }
                                    }
                                }
                                Err(m) => refusal = Some(m),
                            }
                        }
                        Some((_, _, Err(m))) => refusal = Some(m),
                        None => {}
                    }
                }
                _ => {}
            }
            if secondary_click {
                edit.clicks.clear();
                edit.sel.clear();
            }
            if let (Some(m), true) = (refusal, primary_click) {
                toast = Some((m.to_string(), true));
            }
            if let Some(h) = hover {
                let (hint, col) = match refusal {
                    Some(m) => (m, tinta.erro),
                    None => (edit_hint(tool, sel_curves.is_empty(), edit.sel.is_empty(), edit.clicks.len()), tinta.livre),
                };
                let texto = if refusal.is_some() { tr(hint).to_string() } else { crate::sketch_fluxo::dica(tool, edit.indice_passo(), Some(hint), edit.em_passo(), !edit.sel.is_empty()) };
                painter.text(h + egui::vec2(14., 14.), egui::Align2::LEFT_TOP, texto, egui::FontId::proportional(crate::acessibilidade::fonte_3d(11.)), col);
            }
        }

        // B613: girar, escalar e padrões partem da seleção, como mover e copiar
        Tool::Rotate | Tool::Scale | Tool::PatLinear | Tool::PatCircular => {
            let sel_curves: Vec<Id> = edit.sel.iter().filter_map(|e| if let Ent::Cv(c) = e { Some(*c) } else { None }).collect();
            if sel_curves.is_empty() {
                if let (true, Some(Ent::Cv(c))) = (primary_click, hover.and_then(|p| pick(p, &sk, &edit.hits))) {
                    edit.sel.push(Ent::Cv(c));
                }
            } else {
                if let (true, Some(sn)) = (primary_click, cur_snap) {
                    edit.clicks.push(sn);
                }
                let pronto = edit.clicks.len() >= tool.clicks_needed();
                let mut cl = edit.clicks.clone();
                if !pronto {
                    cl.extend(cur_snap);
                }
                if cl.len() >= tool.clicks_needed() {
                    let digitado = !edit.typed.is_empty() || edit.entry.active();
                    let transforma = |sk: &mut SketchData| -> Result<usize, String> {
                        let (c, m) = (cl[0].uv, cl[1].uv);
                        // pelo mouse, valor redondo; digitado, o valor exato
                        let redondo = |v: f64, casas: f64| if digitado { v } else { (v * casas).round() / casas };
                        let r = if tool == Tool::Rotate {
                            sk.girar(&sel_curves, c, redondo((m[1] - c[1]).atan2(m[0] - c[0]).to_degrees(), 100.), &vars)
                        } else {
                            let raio = sk.raio_da_selecao(&sel_curves, c);
                            sk.escalar(&sel_curves, c, redondo(d2(c, m) / raio.max(1e-9), 1000.), &vars)
                        };
                        r.map(|t| t.retiradas).map_err(str::to_string)
                    };
                    if pronto {
                        edit.clicks.clear();
                        if crate::sketch_padrao_ui::e_padrao(tool) {
                            match faz_padrao(&mut sk, &mut al, tool, &sel_curves, &cl, &edit.padrao, &edit.typed, &vars) {
                                Ok(id) => {
                                    // a quantidade abre para digitar, como a cota de um filete novo
                                    edit.padrao.aberto = Some((id, edit.padrao.n(tool).to_string()));
                                    edit.report = sk.solve(&vars, &[]);
                                }
                                Err(m) => toast = Some((m, true)),
                            }
                        } else {
                            let mut g = sk.clone();
                            match transforma(&mut g) {
                                Ok(fora) => {
                                    sk = g;
                                    edit.report = sk.solve(&vars, &[]);
                                    if fora > 0 {
                                        toast = Some((format!("{fora} {}", tr("restrição(ões) com o resto do desenho deixaram de valer e saíram")), false));
                                    }
                                }
                                Err(m) => toast = Some((m, true)),
                            }
                        }
                    } else {
                        let mut g = sk.clone();
                        let feito = if crate::sketch_padrao_ui::e_padrao(tool) {
                            let previo: Vec<(&'static str, String, f64)> = vec![];
                            faz_padrao(&mut g, &mut ghost_ids(), tool, &sel_curves, &cl, &edit.padrao, &previo, &vars).is_ok()
                        } else {
                            transforma(&mut g).is_ok()
                        };
                        if feito {
                            draw_ghost(&painter, &v, &sk, &g);
                        }
                        if crate::sketch_padrao_ui::e_padrao(tool) {
                            draw_tag(&painter, v.to_screen(cl[0].uv) + egui::vec2(0., -18.), format!("{}×", edit.padrao.n(tool)), dark);
                        }
                    }
                }
            }
            if secondary_click {
                edit.clicks.clear();
                edit.sel.clear();
            }
            if let Some(h) = hover {
                let texto = edit_hint(tool, sel_curves.is_empty(), edit.sel.is_empty(), edit.clicks.len());
                dica_no_cursor(&painter, h + egui::vec2(14., 14.), crate::sketch_fluxo::dica(tool, edit.indice_passo(), Some(texto), edit.em_passo(), !edit.sel.is_empty()), tinta.livre);
            }
        }

        Tool::Dimension | Tool::DimH | Tool::DimV | Tool::DimAngle | Tool::DimRadius | Tool::DimDiameter => {
            let picked = hover.and_then(|p| pick(p, &sk, &edit.hits)).filter(|e| !matches!(e, Ent::Cs(_))).map(|e| norm(e, &sk));
            let cur_sel = edit.pending.as_ref().map(|p| p.sel.clone()).unwrap_or_default();
            let opts_of = |sk: &SketchData, s: &[Ent]| dim_options(sk, s).into_iter().filter(|o| tool_accepts(tool, &o.2)).collect::<Vec<_>>();
            // seleção que ainda espera outro elemento (um ponto; uma linha para o ângulo)
            let waits = |sk: &SketchData, s: &[Ent]| matches!(s, [Ent::Pt(_)]) || (matches!(s, [Ent::Cv(c)] if is_line(sk, *c)) && opts_of(sk, s).is_empty());
            let opts = opts_of(&sk, &cur_sel);
            let chosen = edit.pending.as_ref().and_then(|p| p.forced.clone()).or_else(|| choose_dim(&sk, &opts, cursor_uv, (ctrl, alt)));
            // prévia seguindo o mouse
            if let (Some(k), Some(uv)) = (&chosen, cursor_uv) {
                if let Some(a) = dim_anchor(&sk, k) {
                    draw_dim(&painter, &v, &sk, k, Some([uv[0] - a[0], uv[1] - a[1]]), tinta.livre, dark, false, &mut Vec::new());
                }
            }
            if primary_click {
                match picked {
                    Some(e) if !cur_sel.contains(&e) => {
                        let mut ns = cur_sel.clone();
                        ns.push(e);
                        if opts_of(&sk, &ns).is_empty() && !waits(&sk, &ns) {
                            ns = vec![e];
                        }
                        if !opts_of(&sk, &ns).is_empty() || waits(&sk, &ns) {
                            edit.sel = ns.clone();
                            edit.pending = Some(Pending { sel: ns, forced: None });
                        } else {
                            edit.pending = None;
                            edit.sel.clear();
                            toast = Some(("esse elemento não tem cota com esta ferramenta".into(), true));
                        }
                    }
                    Some(_) => {}
                    None => {
                        if let (Some(mut k), Some(uv)) = (chosen.clone(), cursor_uv) {
                            let m = sk.measure(&k).unwrap_or(0.);
                            if let Some(val) = k.value_mut() {
                                *val = fmt(m);
                            }
                            let anchor = dim_anchor(&sk, &k);
                            let id = sk.add_constraint(&mut al, k);
                            if let (Some(a), Some(c)) = (anchor, sk.constraints.iter_mut().find(|c| c.id == id)) {
                                c.label = Some([uv[0] - a[0], uv[1] - a[1]]);
                            }
                            // a que sobra vira referência, e o cartão de conflito diz por quê (B617)
                            if !sk.settle_dimension(id, &vars) {
                                edit.dim_edit = Some((id, String::new(), true));
                            }
                            edit.report = sk.solve(&vars, &[]);
                        }
                        edit.pending = None;
                        edit.sel.clear();
                    }
                }
            }
            if secondary_click {
                let mut target = cur_sel.clone();
                if let Some(e) = picked {
                    if !target.contains(&e) {
                        target.push(e);
                        if opts_of(&sk, &target).is_empty() && applicable(&sk, &target).is_empty() {
                            target = vec![e];
                        }
                    }
                }
                if let Some(h) = hover {
                    edit.sel = target.clone();
                    edit.menu = Some(QuickMenu { pos: h, sel: target });
                }
            }
            if let Some(h) = hover {
                let hint = if chosen.is_some() {
                    tr("clique no vazio para posicionar · outro elemento: cota entre os dois · botão direito: opções")
                } else if !cur_sel.is_empty() {
                    tr("clique no 2º elemento")
                } else {
                    tr("clique numa linha, círculo, arco ou ponto")
                };
                dica_no_cursor(&painter, h + egui::vec2(14., 14.), hint.to_string(), tinta.livre);
            }
        }

        Tool::Constr(k) => {
            // no último elemento, o fantasma mostra o resultado antes do clique
            let sob = hover.and_then(|p| pick(p, &sk, &edit.hits)).filter(|e| !matches!(e, Ent::Cs(_))).map(|e| norm(e, &sk));
            if let (Some(e), Some(h)) = (sob, hover) {
                let mut alvo = edit.sel.clone();
                if !alvo.contains(&e) {
                    alvo.push(e);
                }
                if alvo.len() >= k.needs() {
                    if let Some(p) = edit.barra.previa(&sk, k, &alvo, &vars, report.redundant, crate::sketch_barra::ORCAMENTO) {
                        draw_previa(&painter, &v, &sk, &alvo, p, h + egui::vec2(0., -18.), dark);
                    }
                }
            }
            if primary_click {
                match sob {
                    Some(e) => {
                        if !edit.sel.contains(&e) {
                            edit.sel.push(e);
                        }
                    }
                    None => toast = Some((crate::sketch_fluxo::recusa_vazio(tool).to_string(), true)),
                }
                if edit.sel.len() >= k.needs() || (k == CKind::Fixed && !edit.sel.is_empty()) {
                    match apply_constraint(&mut sk, &mut al, k, &edit.sel) {
                        Ok(()) => edit.report = sk.solve(&vars, &[]),
                        Err(m) => toast = Some((m.to_string(), true)),
                    }
                    edit.sel.clear();
                }
            }
            if secondary_click {
                edit.sel.clear();
            }
            if let Some(h) = hover {
                painter.text(h + egui::vec2(14., 14.), egui::Align2::LEFT_TOP, edit.dica_passo(), egui::FontId::proportional(crate::acessibilidade::fonte_3d(11.)), tinta.livre);
            }
        }
    }

    // ---------- o passo terminou: os campos recomeçam, e o que foi digitado vira cota da forma nova
    let made: Vec<Id> = sk.curves.iter().map(|c| c.id).filter(|c| !curves_before.contains(c)).collect();
    if (edit.clicks.len(), edit.chain_last) != steps_before || !made.is_empty() {
        edit.entry = ValueEntry::default();
    }
    if !made.is_empty() {
        if !edit.typed.is_empty() {
            if tool == Tool::Offset {
                // a distância já veio digitada: não há o que perguntar de novo
                edit.dim_edit = None;
            }
            if settings.dim_on_type {
                dims_from_fields(&mut sk, &mut al, tool, &made, &edit.typed, &vars);
                edit.report = sk.solve(&vars, &[]);
            }
        }
        edit.typed.clear();
    } else if edit.clicks.is_empty() && edit.chain_last.is_none() {
        edit.typed.clear();
    }

    // ---------- B552: clique único no ícone faz um elemento e volta à seleção; preso, repete
    // B572: o ponto do 1º clique (e o vínculo dele à curva clicada) não é o elemento
    let novas: Vec<&Curve> = sk.curves.iter().filter(|c| made.contains(&c.id)).map(|c| &c.geom).collect();
    edit.fim_do_elemento(tool, crate::preso::criou_elemento(tool, &novas, sk.constraints.len() > restricoes_antes));

    // ---------- barra de restrições: abre ao selecionar e continua aberta depois de aplicar
    if tool == Tool::Select && edit.menu.is_none() && edit.drag.is_none() && edit.janela.is_none() && edit.dim_edit.is_none() {
        let sel = edit.sel.clone();
        let opcoes = edit.barra.opcoes(&sk, &sel);
        if let (Some(caixa), false) = (caixa_da_selecao(&sk, &v, &sel), opcoes.is_empty()) {
            let lugar = crate::sketch_barra::lugar(caixa, rect, opcoes.len());
            let (sobre, clicada) = crate::sketch_barra::mostrar(ui.ctx(), lugar, &opcoes);
            if let Some(k) = sobre.or(edit.demo_opcao) {
                if let Some(p) = edit.barra.previa(&sk, k, &sel, &vars, report.redundant, crate::sketch_barra::ORCAMENTO) {
                    draw_previa(&painter, &v, &sk, &sel, p, lugar + egui::vec2(60., 52.), dark);
                }
            }
            if let Some(k) = clicada {
                match crate::sketch_barra::aplicar(&mut sk, &mut al, k, &sel) {
                    Ok(resta) => {
                        edit.sel = resta;
                        edit.report = sk.solve(&vars, &[]);
                    }
                    Err(m) => toast = Some((m.to_string(), true)),
                }
            }
        }
    }

    // ---------- menu rápido (botão direito): cotas e restrições possíveis para a seleção
    let mut menu_act: Option<(MenuAct, Vec<Ent>)> = None;
    if let Some(m) = &edit.menu {
        let dims = dim_options(&sk, &m.sel);
        let cons = applicable(&sk, &m.sel);
        let has_cv = m.sel.iter().any(|e| matches!(e, Ent::Cv(_)));
        let msel = m.sel.clone();
        let (inflex_on, handles_on, controle_on) = (edit.inflex, edit.handles, edit.controle);
        let menu_uv = v.to_uv(m.pos);
        egui::Area::new(egui::Id::unique("sk_menu_rapido")).fixed_pos(m.pos + egui::vec2(4., 4.)).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
            egui::Frame::menu(ui.style()).show(ui, |ui| {
                ui.set_min_width(180.);
                let item = |ui: &mut egui::Ui, icon: &str, name: &str| {
                    ui.add(egui::Button::image_and_text(egui::Image::new(crate::icons::get(icon)).fit_to_exact_size(egui::vec2(18., 18.)), tr(name)).frame(false)).clicked()
                };
                let mut act = None;
                if msel.is_empty() {
                    ui.label(RichText::new(tr("Ferramentas")).weak().small());
                    for t in [Tool::Select, Tool::Line, Tool::Rect, Tool::Circle, Tool::Arc3, Tool::Point, Tool::Dimension] {
                        let (i, n, ..) = t.info();
                        if item(ui, i, n) {
                            act = Some(MenuAct::Tool(t));
                        }
                    }
                }
                if !dims.is_empty() {
                    ui.label(RichText::new(tr("Cotas")).weak().small());
                    for (i, n, k) in &dims {
                        if item(ui, i, n) {
                            act = Some(MenuAct::Dim(k.clone()));
                        }
                    }
                }
                if !cons.is_empty() {
                    ui.separator();
                    ui.label(RichText::new(tr("Restrições")).weak().small());
                    for k in &cons {
                        let (i, n, ..) = Tool::Constr(*k).info();
                        if item(ui, i, n) {
                            act = Some(MenuAct::Constr(*k));
                        }
                    }
                }
                // spline: inflexões, alças Bézier, pontos e tangentes
                let spl = msel.iter().find_map(|e| match e {
                    Ent::Cv(c) if matches!(sk.curve(*c).map(|x| &x.geom), Some(Curve::Spline { .. })) => Some(*c),
                    _ => None,
                });
                let spt = msel.iter().find_map(|e| match e {
                    Ent::Pt(p) => sk.curves.iter().find(|c| matches!(&c.geom, Curve::Spline { pts } if pts.contains(p))).map(|c| (c.id, *p)),
                    _ => None,
                });
                if spl.is_some() || spt.is_some() {
                    ui.separator();
                    ui.label(RichText::new(tr("Spline")).weak().small());
                    let txt = |on: bool, t: &str| format!("{} {}", if on { "☑" } else { "☐" }, tr(t));
                    if ui.add(egui::Button::new(txt(inflex_on, "Mostrar pontos de inflexão")).frame(false)).clicked() {
                        act = Some(MenuAct::SplInflex);
                    }
                    let cid = spl.or(spt.map(|x| x.0)).unwrap();
                    if ui.add(egui::Button::new(txt(handles_on == Some(cid), "Alças de tangência (Bézier)")).frame(false)).clicked() {
                        act = Some(MenuAct::SplHandles(cid));
                    }
                    let r = ui.add(egui::Button::new(txt(controle_on == Some(cid), "Pontos de controle (polígono)")).frame(false));
                    if r.on_hover_text(tr("Edita a curva pelos vértices do polígono de controle, que ela não atravessa. Ao ligar, a spline fica contínua em curvatura; desligue para voltar aos pontos de passagem.")).clicked() {
                        act = Some(MenuAct::SplControle(cid));
                    }
                    if let (Some(c), Some(uv)) = (spl, menu_uv) {
                        if ui.add(egui::Button::new(tr("＋ Adicionar ponto aqui")).frame(false)).clicked() {
                            act = Some(MenuAct::SplAdd(c, uv));
                        }
                    }
                    if let Some((c, p)) = spt {
                        for (k, n) in [(1u8, "⟷ Tangente horizontal no ponto"), (2, "↕ Tangente vertical no ponto"), (0, "↺ Tangente automática no ponto")] {
                            if ui.add(egui::Button::new(tr(n)).frame(false)).clicked() {
                                act = Some(MenuAct::SplTan(c, p, k));
                            }
                        }
                        if ui.add(egui::Button::new(tr("－ Remover ponto da spline")).frame(false)).clicked() {
                            act = Some(MenuAct::SplRemove(c, p));
                        }
                    }
                    if ui.add(egui::Button::new(tr("↺ Todas as tangentes automáticas")).frame(false)).clicked() {
                        act = Some(MenuAct::SplAuto(cid));
                    }
                }
                if !msel.is_empty() {
                    ui.separator();
                    if has_cv && item(ui, "sk_construcao", "Construção ⇄ normal") {
                        act = Some(MenuAct::Construction);
                    }
                    // cota selecionada: alterna entre comandar a geometria e só medir
                    if let [Ent::Cs(c)] = msel.as_slice() {
                        if let Some(k) = sk.constraints.iter().find(|x| x.id == *c && x.kind.is_dimension()) {
                            let txt = if k.reference { "Comandar a geometria" } else { "Tornar referência" };
                            if ui.add(egui::Button::new(tr(txt)).frame(false)).clicked() {
                                act = Some(MenuAct::DimRef(*c));
                            }
                            if !k.reference && ui.add(egui::Button::new(tr(crate::cota_config::ABRE)).frame(false)).clicked() {
                                act = Some(MenuAct::DimConfig(*c));
                            }
                        }
                    }
                    if has_cv && item(ui, "sk_dominio", tr("Agrupar como domínio")) {
                        act = Some(MenuAct::Dominio);
                    }
                    if ui.add(egui::Button::new(tr("✖  Excluir")).frame(false)).clicked() {
                        act = Some(MenuAct::Delete);
                    }
                }
                if let Some(a) = act {
                    menu_act = Some((a, msel.clone()));
                }
            });
        });
    }
    if let Some((act, msel)) = menu_act {
        edit.menu = None;
        match act {
            MenuAct::Dim(k) => {
                // a cota escolhida segue o mouse até o clique que a posiciona
                if !matches!(edit.tool, Tool::Dimension | Tool::DimH | Tool::DimV | Tool::DimAngle | Tool::DimRadius | Tool::DimDiameter) {
                    edit.tool = Tool::Dimension;
                }
                edit.tool = if tool_accepts(edit.tool, &k) { edit.tool } else { Tool::Dimension };
                edit.sel = msel.clone();
                edit.pending = Some(Pending { sel: msel, forced: Some(k) });
            }
            MenuAct::DimRef(c) => {
                if !sk.toggle_reference(c, &vars) {
                    toast = Some(("essa cota sobre-restringe o sketch e continua como referência".into(), true));
                }
                edit.report = sk.solve(&vars, &[]);
            }
            MenuAct::DimConfig(c) => {
                edit.dim_edit = Some((c, String::new(), false));
                edit.dim_config = Some(crate::cota_config::ConfigDaCota::nova(c));
            }
            MenuAct::Constr(k) => {
                match apply_constraint(&mut sk, &mut al, k, &msel) {
                    Ok(()) => edit.report = sk.solve(&vars, &[]),
                    Err(m) => toast = Some((m.to_string(), true)),
                }
                edit.pending = None;
                edit.sel.clear();
            }
            MenuAct::Construction => {
                sk.alterna_construcao(&curvas_de(&msel));
            }
            MenuAct::Delete => {
                delete_selection(&mut sk, &msel);
                edit.pending = None;
                edit.sel.clear();
                edit.report = sk.solve(&vars, &[]);
            }
            MenuAct::Dominio => {
                let curvas: Vec<Id> = msel.iter().filter_map(|e| if let Ent::Cv(c) = e { Some(*c) } else { None }).collect();
                if let Some(nome) = sk.add_dominio(&mut al, &curvas).and_then(|d| sk.dominio(d)).map(|d| d.nome.clone()) {
                    toast = Some((format!("{nome}: {}", tr("domínio criado; ele está na árvore, dentro do sketch")), false));
                }
            }
            MenuAct::Tool(t) => edit.set_tool(t),
            MenuAct::SplInflex => edit.inflex = !edit.inflex,
            MenuAct::SplHandles(c) => {
                edit.handles = if edit.handles == Some(c) { None } else { Some(c) };
                edit.controle = None;
            }
            // B549: ligar o polígono deixa a curva C2, a forma que ele descreve sem perda
            MenuAct::SplControle(c) => {
                if edit.controle == Some(c) {
                    edit.controle = None;
                } else {
                    sk.spline_c2(c);
                    edit.controle = Some(c);
                    edit.handles = None;
                }
            }
            MenuAct::SplAdd(c, uv) => {
                sk.spline_insert(&mut al, c, uv);
                if edit.controle == Some(c) {
                    sk.spline_c2(c);
                } else {
                    edit.handles = Some(c);
                }
                edit.report = sk.solve(&vars, &[]);
            }
            MenuAct::SplAuto(c) => {
                sk.spline_tan.retain(|t| t.curve != c);
                if edit.controle == Some(c) {
                    edit.controle = None;
                }
            }
            MenuAct::SplTan(c, p, k) => {
                // tamanho da alça: a distância média aos vizinhos
                let pts = match sk.curve(c).map(|x| x.geom.clone()) {
                    Some(Curve::Spline { pts }) => pts,
                    _ => vec![],
                };
                let i = pts.iter().position(|q| *q == p).unwrap_or(0);
                let pp: Vec<[f64; 2]> = pts.iter().map(|q| sk.pos(*q)).collect();
                let m = fenkra_core::sketch::spline_tangents(&pp, &sk.own_tangents(c));
                let len = (m[i][0].powi(2) + m[i][1].powi(2)).sqrt().max(1.);
                let dir = match k {
                    1 => Some([if m[i][0] < 0. { -len } else { len }, 0.]),
                    2 => Some([0., if m[i][1] < 0. { -len } else { len }]),
                    _ => None,
                };
                sk.set_spline_tangent(c, p, dir);
                edit.handles = Some(c);
                edit.controle = None;
            }
            MenuAct::SplRemove(c, p) => {
                if !sk.spline_remove(c, p) {
                    toast = Some((tr("a spline precisa de pelo menos dois pontos").to_string(), true));
                } else if edit.controle == Some(c) {
                    sk.spline_c2(c);
                }
                edit.sel.clear();
                edit.report = sk.solve(&vars, &[]);
            }
        }
    }

    // ---------- edição do valor da cota
    let mut close_dim = false;
    let mut cota_editada: Option<Id> = None;
    // B102: valor que vai para uma configuração (cota, valor, nome), gravado depois do esboço
    let mut na_config: Option<(Id, String, String)> = None;
    let nomes_config = if edit.dim_edit.is_some() { app.open.doc.tabela.nomes() } else { vec![] };
    if let Some((cid, text, _new)) = &mut edit.dim_edit {
        let pos = edit.hits.iter().find(|(_, e)| *e == Ent::Cs(*cid)).map(|(r, _)| r.center_bottom()).or(hover).unwrap_or(rect.center());
        egui::Area::new(egui::Id::unique("cota_edit")).fixed_pos(pos + egui::vec2(-60., 4.)).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                // o campo abre vazio (digitar já substitui); o valor atual aparece de fundo
                let current = sk.constraints.iter_mut().find(|x| x.id == *cid).and_then(|x| x.kind.value_mut()).map(|v| v.clone()).unwrap_or_default();
                ui.label(RichText::new(format!("{}  ({}: {current})", tr("Novo valor (aceita expressão)"), tr("atual"))).small());
                let r = ui.add(egui::TextEdit::singleline(text).hint_text(current.clone()).desired_width(120.));
                let com_config = edit.dim_config.as_ref().is_some_and(|c| c.cota == *cid);
                if !com_config {
                    r.request_focus();
                }
                let ok = text.trim().is_empty() || fenkra_core::expr::eval_str(text, &vars).is_ok();
                if !ok {
                    ui.label(RichText::new(tr("expressão inválida")).small().color(tinta.erro));
                }
                let (enter, esc) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
                let comanda = sk.constraints.iter().any(|x| x.id == *cid && !x.reference);
                if let Some(nome) = comanda.then(|| crate::cota_config::campo(ui, &mut edit.dim_config, *cid, &nomes_config, ok, enter)).flatten() {
                    na_config = Some((*cid, text.trim().to_string(), nome));
                    close_dim = true;
                }
                if enter && ok && !com_config {
                    // Enter com o campo vazio mantém o valor atual
                    if !text.trim().is_empty() {
                        if let Some(v) = sk.constraints.iter_mut().find(|x| x.id == *cid).and_then(|x| x.kind.value_mut()) {
                            *v = text.trim().to_string();
                            cota_editada = Some(*cid);
                        }
                    }
                    close_dim = true;
                }
                if esc {
                    close_dim = true;
                }
            });
        });
    }
    if close_dim {
        edit.dim_edit = None;
        edit.dim_config = None;
        edit.report = sk.solve(&vars, &[]);
        // o valor confirmado é o que o próximo canto repete
        if let Some((id, chamfer)) = edit.round_dim.take() {
            let m = sk.constraints.iter().find(|x| x.id == id).and_then(|x| sk.measure(&x.kind));
            if chamfer {
                edit.last_chamfer = m.or(edit.last_chamfer);
                // a segunda medida do canto que acabou de nascer é a que os próximos repetem
                let segunda = edit.canto_mestre.filter(|x| x.0.cota == id).and_then(|x| x.0.segunda).and_then(|s| crate::sketch_canto::medida(&sk, s));
                match (edit.chanfro_modo, segunda) {
                    (crate::sketch_canto::ModoChanfro::DuasDistancias, Some(d)) => edit.chanfro_segundo = Some(d),
                    (crate::sketch_canto::ModoChanfro::DistanciaAngulo, Some(a)) => edit.chanfro_angulo = a,
                    _ => {}
                }
            } else {
                edit.last_fillet = m.or(edit.last_fillet);
            }
        }
    }

    // ---------- padrões: a quantidade sobre o desenho, e as cópias de acordo com ela
    if !sk.padroes.is_empty() {
        if let Err(m) = sk.sincronizar_padroes(&mut al, &vars) {
            crate::faixa_instrucao::propor(ui.ctx(), crate::faixa_instrucao::Prioridade::Instrucao, crate::i18n::tr_msg(&m).to_string(), Some(tinta.erro));
        } else if sk.curves.len() != original.curves.len() {
            edit.report = sk.solve(&vars, &[]);
        }
    }

    // ---------- B617: a restrição nova não coube
    let nasceu = sk.constraints.iter().rev().find(|c| !original.constraints.iter().any(|o| o.id == c.id)).map(|c| c.id);
    let suspeita = match cota_editada {
        Some(c) if !edit.report.converged => {
            let antigo = original.constraints.iter().find(|x| x.id == c).and_then(|x| x.kind.clone().value_mut().cloned());
            Some((c, antigo))
        }
        // forma nova, cópia e giro cuidam das próprias restrições
        _ if sk.curves.len() == original.curves.len() && !matches!(tool, Tool::Rotate | Tool::Scale) && edit.drag.is_none() => nasceu.map(|c| (c, None)),
        _ => None,
    };
    let pedido = std::mem::take(&mut edit.ver_conflito).then(|| edit.report.failing.iter().max().map(|c| (*c, None))).flatten();
    if let Some((nova, antigo)) = suspeita.or(pedido) {
        let pos = hover.unwrap_or(rect.center());
        if let Some(c) = crate::sketch_conflito_ui::Conflito::de(&sk, nova, antigo, &vars, pos) {
            edit.conflito = Some(c);
        }
    }
    if let Some(mut c) = edit.conflito.take().filter(|c| sk.constraints.iter().any(|k| k.id == c.nova)) {
        match c.mostrar(ui.ctx(), rect, &sk) {
            Some(a) => {
                c.aplicar(&mut sk, a);
                edit.report = sk.solve(&vars, &[]);
            }
            None => edit.conflito = Some(c),
        }
    }

    // ---------- status
    let (txt, col) = status_line(&edit.report);
    let tool_name = tr(tool.info().2);
    let dica = format!("✏ {} · {txt} · {}: {tool_name} · {}", tr("Editando sketch"), tr("Ferramenta"), tr("Esc cancela o passo atual"));
    crate::faixa_instrucao::propor(ui.ctx(), crate::faixa_instrucao::Prioridade::Instrucao, dica, Some(col));

    edit.keyboard_busy = ui.ctx().egui_wants_keyboard_input();

    // ---------- grava no documento (ids alocados aqui são reservados no documento)
    let _ = &mut al_ids;
    app.open.doc.reserve_ids(next_tmp);
    if sk != original {
        if let Some(FeatureKind::Sketch(s)) = app.open.doc.feature_mut(app.sketch.as_ref().unwrap().feature).map(|f| &mut f.kind) {
            s.data = sk;
        }
    }
    if let (Some((cota, valor, nome)), Some(f)) = (na_config, app.sketch.as_ref().map(|e| e.feature)) {
        crate::cota_config::aplicar(app, f, cota, &valor, &nome);
    }
    if let Some((m, e)) = toast {
        app.toast(crate::i18n::tr_msg(&m).to_string(), e);
    }
}

/// Teclas do modo sketch. Devolve true se o sketch deve ser fechado.
pub fn keys(app: &mut App, ctx: &egui::Context) -> bool {
    if ctx.egui_wants_keyboard_input() {
        return false;
    }
    use crate::keymap::KeyAction as K;
    let km = app.settings.keys.clone();
    let Some(edit) = app.sketch.as_mut() else { return false };
    if ctx.input(|i| i.key_pressed(egui::Key::Escape) && !i.modifiers.command) && !edit.cancel() {
        return true;
    }
    // com o campo de valor aberto, as letras são da expressão
    if edit.entry.typing() {
        return false;
    }
    // B548: no meio de uma linha, H e V forçam o eixo do próximo segmento (de novo solta). A tecla é
    // consumida aqui, antes dos atalhos de vista que usam H ou V em alguns perfis
    if edit.tool == Tool::Line && edit.chain_last.is_some() {
        use fenkra_core::sketch::EixoHv;
        for (k, e) in [(egui::Key::H, EixoHv::H), (egui::Key::V, EixoHv::V)] {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k)) {
                edit.forca_hv = alterna_eixo(edit.forca_hv, e);
            }
        }
    }
    for (a, t) in [(K::SkLine, Tool::Line), (K::SkRect, Tool::Rect), (K::SkCircle, Tool::Circle), (K::SkArc, Tool::Arc3), (K::SkPoint, Tool::Point), (K::SkDim, Tool::Dimension), (K::SkSelect, Tool::Select), (K::SkTrim, Tool::Trim), (K::SkOffset, Tool::Offset), (K::SkFillet, Tool::Fillet), (K::SkMirror, Tool::Mirror), (K::SkSpline, Tool::Spline)] {
        if km.pressed(ctx, a) {
            edit.set_tool(t);
        }
    }
    if km.pressed(ctx, K::SkModo) {
        edit.percorrer_modo();
    }
    if km.pressed(ctx, K::SkConstruction) {
        edit.construction = !edit.construction;
    }
    if km.pressed(ctx, K::SkGrid) {
        app.settings.grid = !app.settings.grid;
    }
    if km.pressed(ctx, K::Delete) {
        let sel = std::mem::take(&mut app.sketch.as_mut().unwrap().sel);
        let id = app.sketch.as_ref().unwrap().feature;
        let vars = app.vars();
        if let Some(FeatureKind::Sketch(s)) = app.open.doc.feature_mut(id).map(|f| &mut f.kind) {
            delete_selection(&mut s.data, &sel);
            let rep = s.data.solve(&vars, &[]);
            app.sketch.as_mut().unwrap().report = rep;
        }
    }
    false
}

/// Painel lateral do sketch em edição: limpo, mostra só o necessário para o passo atual.
pub fn panel(app: &mut App, ui: &mut egui::Ui) {
    let vars = app.vars();
    if let Some(id) = app.sketch.as_ref().map(|e| e.feature) {
        crate::sketch_vinculos::sincroniza(app, id);
    }
    let Some(edit) = app.sketch.as_mut() else { return };
    let id = edit.feature;
    let name = app.open.doc.feature(id).map(|f| f.name.clone()).unwrap_or_default();
    crate::theme::titulo_de_painel(ui, &format!("✏ {name}"), egui::TextStyle::Heading);
    crate::sketch_painel::comando(app, ui);
    let Some(edit) = app.sketch.as_mut() else { return };
    ui.separator();
    // estado do sketch: abaixo do comando, porque vale para o desenho todo
    let (txt, col) = status_line(&edit.report);
    ui.label(RichText::new(txt).color(col).strong());
    if !edit.report.converged && edit.conflito.is_none() && ui.button(tr("Ver o que sobra")).on_hover_text(tr("Mostra quais restrições se contrariam e deixa remover uma delas.")).clicked() {
        edit.ver_conflito = true;
    }
    crate::sketch_sombra::painel(ui, &mut edit.exibir, &mut edit.fatiar);
    ui.add_space(4.);
    let mut finish = false;
    let mut remove = false;
    ui.horizontal(|ui| {
        if ui.add(egui::Button::new(RichText::new(tr("✔ Concluir sketch")).strong()).min_size(egui::vec2(150., 30.))).clicked() {
            finish = true;
        }
        if ui.add(egui::Button::new(tr("🗑 Excluir")).min_size(egui::vec2(80., 30.))).on_hover_text(tr("apaga o sketch (pergunta se outros comandos usam)")).clicked() {
            remove = true;
        }
    });
    if remove {
        let id = edit.feature;
        app.finish_sketch();
        app.ask_delete(id);
        return;
    }
    project_ui(app, ui);
    crate::sketch_vinculos::painel(app, ui);
    crate::sketch_posicao_ui::painel(app, ui);
    crate::sketch_imagem_ui::painel(app, ui);
    let Some(edit) = app.sketch.as_mut() else { return };
    ui.separator();
    let sel = edit.sel.clone();
    // uma curva selecionada: estilo próprio (espessura, tipo de linha) dela
    if let [Ent::Cv(c)] = sel.as_slice() {
        let c = *c;
        if ui.button(tr("🎨 Estilo da curva (espessura, tipo de linha)…")).clicked() {
            app.props_target = Some(crate::app::AppTarget::Elem(c));
        }
    }
    let Some(edit) = app.sketch.as_mut() else { return };
    let mut del: Option<Id> = None;
    let mut flip_ref: Option<Id> = None;
    let mut stays_reference = false;
    let mut new_sel: Option<Vec<Ent>> = None;
    let failing = edit.report.failing.clone();
    if let Some(FeatureKind::Sketch(s)) = app.open.doc.feature_mut(id).map(|f| &mut f.kind) {
        let d = &mut s.data;
        if sel.is_empty() {
            ui.label(RichText::new(tr("Clique num elemento para ver suas restrições e cotas.")).weak());
        }
        // elementos selecionados e as restrições ligadas a eles
        let sel_ids: Vec<Id> = sel.iter().map(|e| match e {
            Ent::Pt(x) | Ent::Cv(x) | Ent::Cs(x) => *x,
        }).collect();
        for e in &sel {
            match e {
                Ent::Pt(p) => {
                    if let Some(pt) = d.point_mut(*p) {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr("Ponto")).strong());
                            { let __r = ui.add(crate::ui_ext::dv(&mut pt.x).speed(0.5).prefix("x ")); crate::ui_ext::wheel(ui, &__r, &mut pt.x); __r };
                            { let __r = ui.add(crate::ui_ext::dv(&mut pt.y).speed(0.5).prefix("y ")); crate::ui_ext::wheel(ui, &__r, &mut pt.y); __r };
                            ui.checkbox(&mut pt.fixed, tr("fixo"));
                        });
                    }
                }
                Ent::Cv(c) => {
                    let kind = crate::sketch_arvore::nome(d, *c);
                    if let Some(cv) = d.curves.iter_mut().find(|x| x.id == *c) {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(kind).strong());
                            ui.checkbox(&mut cv.construction, tr("construção"));
                        });
                    }
                }
                Ent::Cs(_) => {}
            }
        }
        // a elipse se cota pelos eixos: as cotas deles também são dela
        let eixos: Vec<Id> = sel_ids.iter().filter_map(|c| d.elipse_de(*c)).flat_map(|x| [x.maior, x.menor]).collect();
        let sel_ids: Vec<Id> = sel_ids.into_iter().chain(eixos).collect();
        crate::sketch_padrao_ui::painel(ui, d, &sel, &vars);
        let related: Vec<usize> = (0..d.constraints.len())
            .filter(|i| {
                let c = &d.constraints[*i];
                sel_ids.contains(&c.id) || c.kind.refs().iter().any(|r| sel_ids.contains(r))
            })
            .collect();
        if !related.is_empty() {
            ui.add_space(4.);
            ui.label(RichText::new(format!("{} ({})", tr("Restrições deste elemento"), related.len())).weak());
        }
        for i in related {
            let c = &mut d.constraints[i];
            let bad = failing.contains(&c.id);
            ui.horizontal(|ui| {
                let g = glyph(&c.kind);
                let label = format!("{} {}", if g.is_empty() { "↔" } else { g }, c.kind.label());
                ui.label(if bad { RichText::new(label).color(crate::theme::st_err()) } else { RichText::new(label) });
                let driving = !c.reference;
                if let Some(v) = c.kind.value_mut() {
                    let ok = !driving || fenkra_core::expr::eval_str(v, &vars).is_ok();
                    let mut te = egui::TextEdit::singleline(v).desired_width(80.);
                    if !ok {
                        te = te.text_color(crate::theme::st_err());
                    }
                    let rv = ui.add_enabled(driving, te);
                    if driving {
                        crate::ui_ext::wheel_text(ui, &rv, v);
                    }
                    if ui.selectable_label(!driving, "( )").on_hover_text(tr("Cota de referência: só mede e não comanda a geometria")).clicked() {
                        flip_ref = Some(c.id);
                    }
                }
                if ui.small_button(tr("✖")).on_hover_text(tr("remover restrição")).clicked() {
                    del = Some(c.id);
                }
            });
        }
        // avançado: tudo, recolhido
        ui.add_space(8.);
        egui::CollapsingHeader::new(format!("Avançado · todas as restrições ({})", d.constraints.len())).default_open(false).show(ui, |ui| {
            for c in &mut d.constraints {
                let bad = failing.contains(&c.id);
                ui.horizontal(|ui| {
                    let label = if bad { RichText::new(c.kind.label()).color(crate::theme::st_err()) } else { RichText::new(c.kind.label()) };
                    if ui.selectable_label(sel.contains(&Ent::Cs(c.id)), label).clicked() {
                        new_sel = Some(vec![Ent::Cs(c.id)]);
                    }
                    let driving = !c.reference;
                    if let Some(v) = c.kind.value_mut() {
                        ui.add_enabled(driving, egui::TextEdit::singleline(v).desired_width(80.));
                    }
                    if ui.small_button(tr("✖")).clicked() {
                        del = Some(c.id);
                    }
                });
            }
        });
        if let Some(x) = del {
            d.constraints.retain(|c| c.id != x);
        }
        if let Some(x) = flip_ref {
            stays_reference = !d.toggle_reference(x, &vars);
        }
        let rep = d.solve(&vars, &[]);
        edit_report_set(app, rep);
    }
    if stays_reference {
        app.toast(tr("essa cota sobre-restringe o sketch e continua como referência").to_string(), true);
    }
    if let Some(ns) = new_sel {
        if let Some(e) = app.sketch.as_mut() {
            e.sel = ns;
        }
    }
    if finish {
        app.finish_sketch();
    }
}

fn edit_report_set(app: &mut App, rep: SolveReport) {
    if let Some(e) = app.sketch.as_mut() {
        e.report = rep;
    }
}

/// B437: todo sketch tem origem e eixos H e V. Arquivo antigo os ganha aqui, sem mudar a geometria:
/// são um ponto e duas linhas de construção fixos, e só se grava se faltava algo.
fn garantir_eixos(app: &mut App, id: Id) {
    let Some(FeatureKind::Sketch(s)) = app.open.doc.feature(id).map(|f| &f.kind) else { return };
    let mut d = s.data.clone();
    {
        let doc = &mut app.open.doc;
        let mut al = || doc.alloc();
        d.garantir_eixos(&mut al);
    }
    if let Some(FeatureKind::Sketch(s)) = app.open.doc.feature_mut(id).map(|f| &mut f.kind) {
        if s.data != d {
            s.data = d;
        }
    }
}

/// Entra no modo sketch.
pub fn begin(app: &mut App, id: Id) {
    let prev = app.settings.ortho;
    let mut e = SketchEdit::new(id, prev);
    let vars = app.vars();
    // a geometria externa vem na posição atual do 3D
    crate::sketch_vinculos::sincroniza(app, id);
    garantir_eixos(app, id);
    if let Some(FeatureKind::Sketch(s)) = app.open.doc.feature(id).map(|f| &f.kind) {
        e.report = s.data.clone().solve(&vars, &[]);
        crate::sketch_demo::aplicar(&mut e, &s.data);
    }
    app.sketch = Some(e);
    app.sel = Sel::Feature(id);
}

/// Filete de raio dado no canto `p`: devolve a cota.
pub(crate) fn filete_com_raio(sk: &mut SketchData, al: &mut impl FnMut() -> Id, p: Id, r: f64) -> Id {
    crate::sketch_canto::um_canto(sk, al, p, &crate::sketch_canto::Pedido::filete(Some(r))).expect("canto entre duas linhas").cota
}

#[cfg(test)]
pub(crate) fn offset_ate(sk: &mut SketchData, al: &mut impl FnMut() -> Id, c: Id, uv: [f64; 2]) -> Id {
    offset_curve(sk, al, c, uv, false).expect("curva com offset")
}

#[cfg(test)]
pub(crate) fn measures_labels(t: Tool, cliques: usize) -> Vec<&'static str> {
    let c: Vec<[f64; 2]> = (0..cliques).map(|i| [i as f64 * 10., 0.]).collect();
    measures(t, &c, [5., 7.]).iter().map(|m| m.label).collect()
}

#[cfg(test)]
impl SketchEdit {
    pub(crate) fn clique_de_teste(&mut self, uv: [f64; 2]) {
        self.clicks.push(Snap::livre(uv));
    }
}

#[cfg(test)]
impl ValueEntry {
    pub(crate) fn valor_de_teste(&self, n: usize, vars: &HashMap<String, f64>) -> Vec<Option<f64>> {
        self.values(n, vars)
    }
}

#[cfg(test)]
#[path = "sketch_primeiro_clique_testes.rs"]
mod primeiro_clique_testes;

#[cfg(test)]
#[path = "sketch_onda1_testes.rs"]
mod onda1_testes;

#[cfg(test)]
#[path = "sketch_edicao_testes.rs"]
mod edicao_testes;

#[cfg(test)]
mod tests {
    use super::*;

    /// Viewport de mentira com a tela igual ao plano do sketch, recebendo os eventos crus do egui como
    /// a de verdade: mesmo sentido do retângulo, mesma regra de início da janela.
    struct Vista {
        ctx: egui::Context,
        edit: SketchEdit,
        sk: SketchData,
        teclas: egui::Modifiers,
    }

    impl Vista {
        fn nova(sk: SketchData) -> Self {
            let mut v = Vista { ctx: egui::Context::default(), edit: SketchEdit::new(Id(1), false), sk, teclas: egui::Modifiers::NONE };
            v.quadro(vec![]);
            v
        }

        fn quadro(&mut self, evs: Vec<egui::Event>) {
            let tela = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 700.));
            let mut eventos = vec![egui::Event::ModifiersChanged(self.teclas)];
            eventos.extend(evs);
            let raw = egui::RawInput { screen_rect: Some(tela), events: eventos, ..Default::default() };
            let (edit, sk, teclas) = (&mut self.edit, &self.sk, self.teclas);
            let vazio = HashSet::new();
            let mut saida = self.ctx.run_ui(raw, |ui| {
                let resp = ui.allocate_rect(tela, egui::Sense::click_and_drag());
                if resp.drag_started_by(egui::PointerButton::Primary) {
                    edit.janela = ui.input(|i| i.pointer.press_origin());
                }
                let fim = resp.hover_pos().or(ui.input(|i| i.pointer.latest_pos()));
                janela_em_curso(edit, ui.painter(), &resp, sk, &|q| Pos2::new(q[0] as f32, q[1] as f32), (&vazio, &vazio), fim, teclas.shift);
                if resp.clicked_by(egui::PointerButton::Primary) {
                    let uv = resp.hover_pos().map(|p| [p.x as f64, p.y as f64]);
                    clique_fora_das_curvas(edit, sk, uv, &vazio, teclas.shift, teclas.command);
                }
            });
            saida.textures_delta.clear();
        }

        fn botao(&self, p: Pos2, pressed: bool) -> egui::Event {
            egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: self.teclas }
        }

        fn clique(&mut self, p: [f32; 2], teclas: egui::Modifiers) {
            self.teclas = teclas;
            let q = Pos2::new(p[0], p[1]);
            self.quadro(vec![egui::Event::PointerMoved(q)]);
            self.quadro(vec![self.botao(q, true)]);
            self.quadro(vec![self.botao(q, false)]);
            self.quadro(vec![]);
            self.teclas = egui::Modifiers::NONE;
        }

        fn arrasto(&mut self, de: [f32; 2], ate: [f32; 2], teclas: egui::Modifiers) {
            self.teclas = teclas;
            let (a, b) = (Pos2::new(de[0], de[1]), Pos2::new(ate[0], ate[1]));
            self.quadro(vec![egui::Event::PointerMoved(a)]);
            self.quadro(vec![self.botao(a, true)]);
            self.quadro(vec![egui::Event::PointerMoved(a.lerp(b, 0.5))]);
            assert!(self.edit.janela.is_some(), "arrasto no vazio abre a janela");
            self.quadro(vec![egui::Event::PointerMoved(b)]);
            self.quadro(vec![self.botao(b, false)]);
            self.quadro(vec![]);
            self.teclas = egui::Modifiers::NONE;
        }

        fn curvas(&self) -> Vec<Id> {
            let mut v: Vec<Id> = self.edit.sel.iter().filter_map(|e| if let Ent::Cv(c) = e { Some(*c) } else { None }).collect();
            v.sort();
            v
        }
    }

    /// Quadrado 100..300 com outro 150..250 dentro e um vizinho 400..500.
    fn encaixados() -> (SketchData, Vec<Id>, Vec<Id>, Vec<Id>) {
        let mut n = 500u64;
        let mut al = move || {
            n += 1;
            Id(n)
        };
        let mut sk = SketchData::default();
        let fora = sk.add_rect(&mut al, [100., 100.], [300., 300.], false).1.to_vec();
        let dentro = sk.add_rect(&mut al, [150., 150.], [250., 250.], false).1.to_vec();
        let vizinho = sk.add_rect(&mut al, [400., 100.], [500., 200.], false).1.to_vec();
        (sk, fora, dentro, vizinho)
    }

    fn juntas(v: &[&[Id]]) -> Vec<Id> {
        let mut e = v.concat();
        e.sort();
        e
    }

    #[test]
    fn janela_para_a_direita_pega_o_que_esta_inteiro_dentro() {
        let (sk, fora, dentro, vizinho) = encaixados();
        let mut v = Vista::nova(sk);
        v.arrasto([90., 90.], [310., 310.], egui::Modifiers::NONE);
        assert_eq!(v.curvas(), juntas(&[&fora, &dentro]));
        assert!(v.edit.janela.is_none(), "soltar fecha a janela");
        // cobre a metade do vizinho: só o lado esquerdo está inteiro dentro
        v.arrasto([390., 90.], [450., 210.], egui::Modifiers::NONE);
        assert_eq!(v.curvas(), juntas(&[&vizinho[3..]]));
    }

    #[test]
    fn janela_para_a_esquerda_pega_tambem_o_que_toca() {
        let (sk, fora, dentro, _) = encaixados();
        let mut v = Vista::nova(sk);
        // faixa x 240..450, y 210..240: corta o lado direito dos dois quadrados e passa por cima do
        // vizinho, que termina em y = 200
        v.arrasto([450., 240.], [240., 210.], egui::Modifiers::NONE);
        assert_eq!(v.curvas(), juntas(&[&fora[1..2], &dentro[1..2]]));
    }

    #[test]
    fn janela_com_shift_soma_e_sem_shift_troca() {
        let (sk, fora, dentro, vizinho) = encaixados();
        let mut v = Vista::nova(sk);
        v.arrasto([90., 90.], [310., 310.], egui::Modifiers::NONE);
        v.arrasto([390., 90.], [510., 210.], egui::Modifiers::SHIFT);
        assert_eq!(v.curvas(), juntas(&[&fora, &dentro, &vizinho]));
        v.arrasto([390., 90.], [510., 210.], egui::Modifiers::NONE);
        assert_eq!(v.curvas(), juntas(&[&vizinho]));
    }

    #[test]
    fn clique_curto_nao_abre_janela_e_pega_a_regiao() {
        let (sk, fora, dentro, vizinho) = encaixados();
        let mut v = Vista::nova(sk);
        v.clique([120., 200.], egui::Modifiers::NONE);
        assert!(v.edit.janela.is_none());
        assert_eq!(v.curvas(), juntas(&[&fora, &dentro]), "quadrado dentro de quadrado seleciona os dois");

        v.clique([450., 150.], egui::Modifiers::SHIFT);
        assert_eq!(v.curvas(), juntas(&[&fora, &dentro, &vizinho]), "Shift soma");

        v.clique([120., 200.], egui::Modifiers::COMMAND);
        assert_eq!(v.curvas(), juntas(&[&vizinho]), "Ctrl tira");

        v.clique([200., 200.], egui::Modifiers::SHIFT);
        assert_eq!(v.curvas(), juntas(&[&vizinho]), "no furo não há sombra: Shift não muda nada");
        v.clique([700., 500.], egui::Modifiers::NONE);
        assert!(v.curvas().is_empty(), "clique limpo no vazio esvazia");
    }

    #[test]
    fn sem_sombra_visivel_clicar_no_perfil_nao_seleciona() {
        let (sk, ..) = encaixados();
        let mut edit = SketchEdit::new(Id(1), false);
        clique_fora_das_curvas(&mut edit, &sk, None, &HashSet::new(), false, false);
        assert!(edit.sel.is_empty());
    }

    #[test]
    fn curva_oculta_nao_entra_pela_regiao() {
        let (sk, fora, dentro, _) = encaixados();
        let mut edit = SketchEdit::new(Id(1), false);
        let ocultas: HashSet<Id> = dentro.iter().copied().collect();
        clique_fora_das_curvas(&mut edit, &sk, Some([120., 200.]), &ocultas, false, false);
        assert_eq!(edit.sel.len(), fora.len());
    }

    /// Duas linhas soltas: o ponto `b` da primeira é arrastado até `c`, ponta da segunda.
    fn duas_linhas() -> (SketchData, impl FnMut() -> Id, Id, Id) {
        let mut n = 800u64;
        let mut al = move || {
            n += 1;
            Id(n)
        };
        let mut sk = SketchData::default();
        let (a, b) = (sk.add_point(&mut al, 0., 0.), sk.add_point(&mut al, 10., 0.));
        let (c, d) = (sk.add_point(&mut al, 20., 0.), sk.add_point(&mut al, 20., 10.));
        sk.add_curve(&mut al, Curve::Line { a, b }, false);
        sk.add_curve(&mut al, Curve::Line { a: c, b: d }, false);
        (sk, al, b, c)
    }

    fn sobre_ponto(q: Id, uv: [f64; 2]) -> Snap {
        Snap { point: Some(q), tipo: TipoSnap::Ponta, ..Snap::livre(uv) }
    }

    #[test]
    fn soltar_sobre_ponto_junta_so_com_a_opcao_ligada() {
        let vars = HashMap::new();
        let (mut sk, mut al, b, c) = duas_linhas();
        assert!(soltar_ponto(&mut sk, &mut al, &vars, b, sobre_ponto(c, [20., 0.]), true));
        assert!(sk.point(b).is_none());
        assert!(sk.curves.iter().all(|k| !SketchData::curve_points(&k.geom).contains(&b)));

        let (mut sk, mut al, b, c) = duas_linhas();
        let antes = sk.clone();
        assert!(soltar_ponto(&mut sk, &mut al, &vars, b, sobre_ponto(c, [20., 0.]), false));
        assert_eq!(sk, antes);
    }

    #[test]
    fn juntar_que_cria_conflito_e_desfeito() {
        let vars = HashMap::new();
        let (mut sk, mut al, b, c) = duas_linhas();
        // uma cota manda as duas pontas ficarem a 10 uma da outra: não dá para serem o mesmo ponto
        sk.add_constraint(&mut al, Kind::Distance(b, c, "10".into()));
        let antes = sk.clone();
        assert!(!soltar_ponto(&mut sk, &mut al, &vars, b, sobre_ponto(c, [20., 0.]), true));
        assert_eq!(sk, antes);
    }

    #[test]
    fn soltar_na_origem_prende_a_ponta_nela() {
        let vars = HashMap::new();
        let (mut sk, mut al, b, _) = duas_linhas();
        let s = Snap { origin: true, tipo: TipoSnap::Origem, ..Snap::livre([0., 0.]) };
        assert!(soltar_ponto(&mut sk, &mut al, &vars, b, s, true));
        let o = sk.points.iter().find(|p| p.fixed).expect("ponto da origem");
        assert_eq!(sk.pos(o.id), [0., 0.]);
        assert!(sk.curves.iter().any(|k| SketchData::curve_points(&k.geom).contains(&o.id)));
    }

    #[test]
    fn apoio_do_snap_so_vira_restricao_com_a_opcao_ligada() {
        let vars = HashMap::new();
        let (mut sk, mut al, b, _) = duas_linhas();
        let curva = sk.curves[1].id;
        let s = Snap { tipo: TipoSnap::SobreCurva, apoio: [Some(curva), None], ..Snap::livre([20., 5.]) };
        soltar_ponto(&mut sk, &mut al, &vars, b, s, true);
        assert!(sk.constraints.is_empty(), "sem `vincula` o snap só posiciona");
        soltar_ponto(&mut sk, &mut al, &vars, b, Snap { vincula: true, ..s }, true);
        assert_eq!(sk.constraints.len(), 1);
    }

    fn line_sketch(a: [f64; 2], b: [f64; 2]) -> (SketchData, Id) {
        let mut sk = SketchData::default();
        let mut n = 0u64;
        let mut al = || {
            n += 1;
            Id(n)
        };
        let pa = sk.add_point(&mut al, a[0], a[1]);
        let pb = sk.add_point(&mut al, b[0], b[1]);
        let l = sk.add_curve(&mut al, Curve::Line { a: pa, b: pb }, false);
        (sk, l)
    }

    #[test]
    fn aparar_e_estender() {
        // cruz: horizontal de -10 a 10 e vertical de -10 a 10; outra vertical em x = 20
        let (mut sk, h) = line_sketch([-10., 0.], [10., 0.]);
        let mut n = 500u64;
        let mut al = || {
            n += 1;
            Id(n)
        };
        let a = sk.add_point(&mut al, 0., -10.);
        let b = sk.add_point(&mut al, 0., 10.);
        sk.add_curve(&mut al, Curve::Line { a, b }, false);
        let c = sk.add_point(&mut al, 20., -10.);
        let d = sk.add_point(&mut al, 20., 10.);
        sk.add_curve(&mut al, Curve::Line { a: c, b: d }, false);
        // tira o trecho da direita (x > 0) da horizontal
        crate::sketch_relimita::aparar(&mut sk, &mut al, h, [5., 0.]).unwrap();
        let Some(Curve::Line { a: ha, b: hb }) = sk.curve(h).map(|c| c.geom.clone()) else { panic!() };
        assert!((sk.pos(hb)[0] - 0.).abs() < 1e-9 && (sk.pos(ha)[0] + 10.).abs() < 1e-9);
        // estende de volta até a vertical em x = 20 (passa pela de x = 0? não: a ponta está em 0, vai até 20)
        crate::sketch_relimita::estender(&mut sk, &mut al, h, [0., 0.]).unwrap();
        let Some(Curve::Line { b: hb, .. }) = sk.curve(h).map(|c| c.geom.clone()) else { panic!() };
        assert!((sk.pos(hb)[0] - 20.).abs() < 1e-9);
    }

    /// Ids do sketch de teste, longe dos usados pelo clone da prévia.
    fn ids() -> impl FnMut() -> Id {
        let mut n = 1000u64;
        move || {
            n += 1;
            Id(n)
        }
    }

    fn snap(uv: [f64; 2]) -> Snap {
        Snap::livre(uv)
    }

    fn opts() -> Build {
        Build { construction: false, auto_dims: true, sides: 6, circunscrito: false }
    }

    fn shape(tool: Tool, c: &[[f64; 2]]) -> SketchData {
        let mut sk = SketchData::default();
        let cl: Vec<Snap> = c.iter().map(|q| snap(*q)).collect();
        build_shape(&mut sk, &mut ghost_ids(), tool, &cl, &opts());
        sk
    }

    #[test]
    fn rasgo_mede_largura_na_perpendicular_e_cota_a_largura() {
        // cursor a 4 mm do eixo, além do segundo centro: largura 8, e não a distância ao centro
        let mut sk = shape(Tool::Slot, &[[0., 0.], [30., 0.], [33., 4.]]);
        assert!((slot_radius([0., 0.], [30., 0.], [33., 4.]) - 4.).abs() < 1e-9);
        let r = sk.solve(&HashMap::new(), &[]);
        assert!(r.converged, "{r:?}");
        let (loops, open) = sk.loops();
        assert_eq!((loops.len(), loops[0].len(), open), (1, 4, 0));
        assert!(sk.constraints.iter().any(|c| matches!(&c.kind, Kind::Diameter(_, v) if v.parse::<f64>().unwrap() == 8.)));
        let m = measures(Tool::Slot, &[[0., 0.], [30., 0.]], [33., 4.]);
        assert_eq!((m[0].label, m[0].value), ("largura", 8.));
    }

    #[test]
    fn prevista_do_poligono_tem_os_lados_e_passa_no_vertice_clicado() {
        let sk = shape(Tool::Polygon, &[[0., 0.], [10., 0.]]);
        let g = changed_curves(&SketchData::default(), &sk);
        assert_eq!(g.iter().filter(|(uv, c)| uv.len() == 2 && !*c).count(), 6, "seis lados");
        assert!(sk.points.iter().any(|p| (p.x - 10.).abs() < 1e-9 && p.y.abs() < 1e-9), "vértice sob o cursor");
    }

    #[test]
    fn prevista_do_arco_e_so_o_arco() {
        for (tool, c) in [(Tool::ArcCenter, [[0., 0.], [10., 0.], [0., 10.]]), (Tool::Arc3, [[10., 0.], [0., 10.], [7.0710678, 7.0710678]])] {
            let sk = shape(tool, &c);
            let g = changed_curves(&SketchData::default(), &sk);
            let arc = g.iter().find(|(uv, _)| uv.len() > 2).expect("arco");
            // um quarto de círculo: nenhum ponto no lado de baixo nem à esquerda
            assert!(arc.0.iter().all(|q| q[0] > -1e-6 && q[1] > -1e-6), "{tool:?}");
        }
        let m = measures(Tool::ArcCenter, &[[0., 0.], [10., 0.]], [0., 10.]);
        assert!((m[0].value - 90.).abs() < 1e-9 && m[0].angle);
    }

    #[test]
    fn poligono_circunscrito_mede_o_apotema_e_vira_solido() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let mut sk = SketchData::default();
        let cl = [snap([0., 0.]), snap([10., 0.])];
        build_shape(&mut sk, &mut ghost_ids(), Tool::Polygon, &cl, &Build { circunscrito: true, ..opts() });
        // o clique cai no meio de um lado, e os vértices ficam mais longe que ele
        let raio = 10. / (std::f64::consts::PI / 6.).cos();
        assert!(sk.points.iter().filter(|p| p.x.hypot(p.y) > 1.).all(|p| (p.x.hypot(p.y) - raio).abs() < 1e-9));
        assert!(!sk.points.iter().any(|p| (p.x - 10.).abs() < 1e-9 && p.y.abs() < 1e-9), "nenhum vértice sob o cursor");
        // o raio digitado vai para o círculo interno, o que o campo mediu
        let made: Vec<Id> = sk.curves.iter().map(|c| c.id).collect();
        dims_from_fields(&mut sk, &mut ghost_ids(), Tool::Polygon, &made, &[("raio", "12".into(), 12.)], &HashMap::new());
        let dentro = made.iter().copied().filter(|c| is_round(&sk, *c)).last().unwrap();
        assert!(sk.constraints.iter().any(|k| matches!(k.kind, Kind::Radius(c, _) if c == dentro)));
        assert!(sk.solve(&HashMap::new(), &[]).converged);
        assert!((sk.radius_of(dentro).unwrap() - 12.).abs() < 1e-6);
        // seis lados com apótema 12: área 6 r2 tan(30°)
        let (ok, volume, caixa) = crate::sketch_canto::tests::extruda(sk, 10.);
        assert!(ok);
        assert!((volume - 10. * 6. * 144. * (std::f64::consts::PI / 6.).tan()).abs() < 1e-3, "{volume}");
        assert!((caixa[0] - 24.).abs() < 1e-3 && (caixa[1] - 2. * 12. / (std::f64::consts::PI / 6.).cos()).abs() < 1e-3, "{caixa:?}");
    }

    #[test]
    fn mais_e_menos_trocam_os_lados_sem_abrir_o_campo() {
        let mut n = 6;
        let k = |c| EntryKey::Char(c);
        assert!(lados_pelo_teclado(vec![k('+'), k('+'), k('-')], false, &mut n).is_empty());
        assert_eq!(n, 7);
        n = 40;
        lados_pelo_teclado(vec![k('+')], false, &mut n);
        assert_eq!(n, 40);
        n = 3;
        lados_pelo_teclado(vec![k('-')], false, &mut n);
        assert_eq!(n, 3);
        // com o campo aberto, ou depois de um dígito, o sinal é da expressão
        assert_eq!(lados_pelo_teclado(vec![k('-')], true, &mut n), vec![k('-')]);
        assert_eq!(lados_pelo_teclado(vec![k('2'), k('-')], false, &mut n), vec![k('2'), k('-')]);
        assert_eq!(n, 3);
    }

    #[test]
    fn tecla_do_modo_alterna_inscrito_e_circunscrito_sem_perder_o_centro() {
        let mut e = SketchEdit::new(Id(1), false);
        e.set_tool(Tool::Polygon);
        e.clique_de_teste([1., 2.]);
        e.percorrer_modo();
        assert!(e.polygon_circunscrito);
        assert_eq!(e.indice_passo(), 1);
        e.percorrer_modo();
        assert!(!e.polygon_circunscrito);
    }

    #[test]
    fn copiar_leva_as_restricoes_internas_e_cada_copia_vira_solido() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let mut al = ids();
        let mut sk = SketchData::default();
        let (p, l) = sk.add_rect(&mut al, [0., 0.], [20., 10.], false);
        sk.add_constraint(&mut al, Kind::Length(l[0], "20".into()));
        sk.add_constraint(&mut al, Kind::Length(l[1], "10".into()));
        sk.add_constraint(&mut al, Kind::Fixed(p[0]));
        assert_eq!(sk.solve(&HashMap::new(), &[]).dof, 0);
        let antes = sk.constraints.len();
        for x in [30., 60.] {
            shift_curves(&mut sk, &mut al, &l, [x, 0.], true);
        }
        // a cópia leva tudo menos a fixa, que prende um lugar do plano: sobra só a posição dela
        assert_eq!(sk.constraints.len(), antes + 2 * (antes - 1));
        let r = sk.solve(&HashMap::new(), &[]);
        assert!(r.converged && r.failing.is_empty(), "{r:?}");
        assert_eq!(r.dof, 4, "cada cópia só anda em x e y");
        let (ok, volume, caixa) = crate::sketch_canto::tests::extruda(sk, 5.);
        assert!(ok);
        assert!((volume - 3. * 200. * 5.).abs() < 1e-3, "{volume}");
        assert!((caixa[0] - 80.).abs() < 1e-3 && (caixa[1] - 10.).abs() < 1e-3, "{caixa:?}");
    }

    #[test]
    fn copiar_repete_do_mesmo_ponto_base_e_mover_termina() {
        let mut e = SketchEdit::new(Id(1), false);
        e.set_tool(Tool::Copy);
        e.sel = vec![Ent::Cv(Id(9))];
        e.clique_de_teste([0., 0.]);
        e.clique_de_teste([5., 0.]);
        e.destino_feito(true);
        assert_eq!(e.indice_passo(), 2, "espera o próximo destino");
        assert!(e.cancel(), "o Esc encerra a repetição");
        assert_eq!((e.indice_passo(), e.tool), (1, Tool::Copy));
        e.set_tool(Tool::Move);
        e.sel = vec![Ent::Cv(Id(9))];
        e.clique_de_teste([0., 0.]);
        e.clique_de_teste([5., 0.]);
        e.destino_feito(false);
        assert_eq!(e.indice_passo(), 1);
    }

    /// O próximo canto só segue o mestre enquanto o painel pedir o que ele mede.
    #[test]
    fn canto_mestre_vale_para_o_mesmo_valor_e_modo() {
        let mut al = ids();
        let mut sk = SketchData::default();
        let (p, _) = sk.add_rect(&mut al, [0., 0.], [40., 30.], false);
        let mut e = SketchEdit::new(Id(1), false);
        e.set_tool(Tool::Fillet);
        let c = crate::sketch_canto::um_canto(&mut sk, &mut al, p[2], &e.pedido_canto(false)).unwrap();
        e.canto_feito(c, false, false);
        assert_eq!(e.mestre_canto(&sk, false), Some(c), "com a cota aberta, vale o que está nela");
        assert_eq!(e.mestre_canto(&sk, true), None, "filete não comanda chanfro");
        e.dim_edit = None;
        e.round_dim = None;
        assert_eq!(e.mestre_canto(&sk, false), None, "cota fechada sem valor no painel");
        let m = crate::sketch_canto::medida(&sk, c.cota);
        e.definir_canto(false, m);
        assert_eq!(e.mestre_canto(&sk, false), Some(c));
        e.definir_canto(false, Some(m.unwrap() + 1.));
        assert_eq!(e.mestre_canto(&sk, false), None, "outro raio no painel começa outra cota");
        e.definir_canto(false, m);
        e.set_tool(Tool::Select);
        e.set_tool(Tool::Fillet);
        assert_eq!(e.mestre_canto(&sk, false), None, "sair do comando encerra a sequência");
        // no chanfro, o modo e a segunda medida também contam
        e.set_tool(Tool::Chamfer);
        e.chanfro_modo = ModoChanfro::DuasDistancias;
        e.definir_canto(true, Some(4.));
        e.chanfro_segundo = Some(2.);
        let c = crate::sketch_canto::um_canto(&mut sk, &mut al, p[3], &e.pedido_canto(true)).unwrap();
        e.canto_feito(c, true, false);
        e.dim_edit = None;
        e.round_dim = None;
        assert_eq!(e.mestre_canto(&sk, true), Some(c));
        e.chanfro_segundo = Some(3.);
        assert_eq!(e.mestre_canto(&sk, true), None);
        e.chanfro_segundo = Some(2.);
        e.chanfro_modo = ModoChanfro::Iguais;
        assert_eq!(e.mestre_canto(&sk, true), None);
    }

    #[test]
    fn mover_copiar_e_espelhar_alcancam_todas_as_curvas() {
        let mut sk = SketchData::default();
        let mut al = ids();
        let c = sk.add_point(&mut al, 0., 0.);
        let circ = sk.add_curve(&mut al, Curve::Circle { c, r: 5. }, false);
        let (s, e, ac) = (sk.add_point(&mut al, 20., 0.), sk.add_point(&mut al, 10., 10.), sk.add_point(&mut al, 10., 0.));
        let arc = sk.add_curve(&mut al, Curve::Arc { c: ac, s, e }, false);
        let (a, b, d) = (sk.add_point(&mut al, 0., 20.), sk.add_point(&mut al, 5., 25.), sk.add_point(&mut al, 10., 20.));
        let sp = sk.add_curve(&mut al, Curve::Spline { pts: vec![a, b, d] }, false);
        let all = [circ, arc, sp];
        // cópia: as três curvas aparecem no fantasma, deslocadas
        let mut g = sk.clone();
        shift_curves(&mut g, &mut ghost_ids(), &all, [100., 0.], true);
        let new = changed_curves(&sk, &g);
        assert_eq!(new.len(), 3);
        assert!(new.iter().all(|(uv, _)| uv.iter().all(|q| q[0] > 90.)));
        // mover: as mesmas curvas mudam de lugar
        let mut g = sk.clone();
        let pins = shift_curves(&mut g, &mut ghost_ids(), &all, [0., 7.], false);
        assert_eq!(pins.len(), 7);
        assert_eq!(changed_curves(&sk, &g).len(), 3);
        // espelho: nasce do outro lado da linha
        let (p, q) = (sk.add_point(&mut al, -50., -6.), sk.add_point(&mut al, 50., -6.));
        let axis = sk.add_curve(&mut al, Curve::Line { a: p, b: q }, false);
        let mut g = sk.clone();
        crate::sketch_espelho::espelhar(&mut g, &mut ghost_ids(), &all, axis, None).unwrap();
        let new = changed_curves(&sk, &g);
        assert_eq!(new.len(), 3);
        assert!(new.iter().all(|(uv, _)| uv.iter().all(|q| q[1] < -6.)), "{new:?}");
    }

    #[test]
    fn offset_mostra_a_paralela_antes_de_criar() {
        let (sk, l) = line_sketch([0., 0.], [40., 0.]);
        let mut g = sk.clone();
        let id = offset_curve(&mut g, &mut ghost_ids(), l, [10., 6.], false).unwrap();
        assert_eq!(changed_curves(&sk, &g), vec![(vec![[0., 6.], [40., 6.]], false)]);
        assert!((offset_distance(&sk, &g, l, id).unwrap() - 6.).abs() < 1e-9);
        let mut sk = SketchData::default();
        let mut al = ids();
        let c = sk.add_point(&mut al, 0., 0.);
        let ci = sk.add_curve(&mut al, Curve::Circle { c, r: 5. }, false);
        let mut g = sk.clone();
        let id = offset_curve(&mut g, &mut ghost_ids(), ci, [8., 0.], false).unwrap();
        assert!((offset_distance(&sk, &g, ci, id).unwrap() - 3.).abs() < 1e-9);
        let (a, b) = (sk.add_point(&mut al, 0., 0.), sk.add_point(&mut al, 5., 5.));
        let sp = sk.add_curve(&mut al, Curve::Spline { pts: vec![a, b] }, false);
        assert!(offset_curve(&mut sk, &mut al, sp, [1., 1.], false).is_err(), "spline recusa com explicação");
    }

    #[test]
    fn aparar_mostra_o_trecho_que_sai() {
        let (mut sk, h) = line_sketch([-10., 0.], [10., 0.]);
        let mut al = ghost_ids();
        let (a, b) = (sk.add_point(&mut al, 0., -10.), sk.add_point(&mut al, 0., 10.));
        sk.add_curve(&mut al, Curve::Line { a, b }, false);
        let p = crate::sketch_relimita::plano_aparar(&sk, h, [5., 0.]).unwrap();
        assert_eq!((p.lo, p.hi), (0.5, 1.));
    }

    fn digita(e: &mut ValueEntry, texto: &str, n: usize, vars: &HashMap<String, f64>) -> bool {
        let mut confirma = false;
        for c in texto.chars() {
            let k = match c {
                '\t' => EntryKey::Tab { back: false },
                '\n' => EntryKey::Enter,
                c => EntryKey::Char(c),
            };
            confirma |= e.key(k, n, vars).1;
        }
        confirma
    }

    /// Fecha o passo como o overlay faz: guarda os valores com os rótulos dos campos.
    fn guarda(e: &ValueEntry, f: &[Measure]) -> Vec<(&'static str, String, f64)> {
        e.locks.iter().map(|(i, t, v)| (f[*i].label, t.clone(), *v)).collect()
    }

    /// B548 (aceite): linha desenhada a 1° do eixo ganha a restrição H (e a 1° da vertical, V), mesmo
    /// longa e num plano fora da origem (coordenadas do sketch); a 10°, nenhuma. O encaixe do cursor
    /// usa a mesma folga, então o que encaixou sai restrito e fica no eixo depois do solver.
    #[test]
    fn linha_a_um_grau_do_eixo_ganha_h_ou_v() {
        let vars = HashMap::new();
        for (graus, esperado) in [(1., Some(true)), (179.2, Some(true)), (89., Some(false)), (-91., Some(false)), (10., None)] {
            let mut al = ids();
            let mut sk = SketchData::default();
            let a = sk.add_point(&mut al, 120., -35.);
            sk.point_mut(a).unwrap().fixed = true;
            let g: f64 = graus;
            let b = sk.add_point(&mut al, 120. + 800. * g.to_radians().cos(), -35. + 800. * g.to_radians().sin());
            let l = add_segment(&mut sk, &mut al, a, b, false, true, false);
            let h = sk.constraints.iter().any(|k| k.kind == Kind::Horizontal(l));
            let v = sk.constraints.iter().any(|k| k.kind == Kind::Vertical(l));
            assert_eq!(if h { Some(true) } else if v { Some(false) } else { None }, esperado, "{graus}°");
            assert!(sk.solve(&vars, &[]).converged);
            if esperado == Some(true) {
                assert!((sk.pos(b)[1] + 35.).abs() < 1e-6, "{graus}°: ficou na horizontal da partida");
            }
        }
        // restrições automáticas desligadas (ou Ctrl segurado): a linha sai sem H/V
        let mut al = ids();
        let mut sk = SketchData::default();
        let (a, b) = (sk.add_point(&mut al, 0., 0.), sk.add_point(&mut al, 500., 8.));
        let l = add_segment(&mut sk, &mut al, a, b, false, false, false);
        assert!(!sk.constraints.iter().any(|k| matches!(k.kind, Kind::Horizontal(x) | Kind::Vertical(x) if x == l)));
    }

    /// B548: H liga o forçar horizontal, H de novo solta, V troca para vertical.
    #[test]
    fn teclas_h_e_v_alternam_o_eixo_forcado() {
        use fenkra_core::sketch::EixoHv;
        assert_eq!(alterna_eixo(None, EixoHv::H), Some(EixoHv::H));
        assert_eq!(alterna_eixo(Some(EixoHv::H), EixoHv::H), None);
        assert_eq!(alterna_eixo(Some(EixoHv::H), EixoHv::V), Some(EixoHv::V));
        let mut e = SketchEdit::new(Id(1), false);
        e.set_tool(Tool::Line);
        e.forca_hv = Some(EixoHv::V);
        e.set_tool(Tool::Line);
        assert_eq!(e.forca_hv, None, "trocar de ferramenta solta o eixo");
    }

    #[test]
    fn linha_de_40_a_30_graus_so_com_teclado() {
        let vars = HashMap::new();
        let mut al = ids();
        let mut sk = SketchData::default();
        let a = sk.add_point(&mut al, 0., 0.);
        sk.point_mut(a).unwrap().fixed = true;
        let mouse = [7., 2.];
        let f = measures(Tool::Line, &[[0., 0.]], mouse);
        let mut e = ValueEntry::default();
        assert!(digita(&mut e, "40\t30\n", f.len(), &vars), "Enter confirma");
        let q = lock_cursor(Tool::Line, &[[0., 0.]], mouse, &e.values(2, &vars));
        assert!((q[0] - 34.641016).abs() < 1e-5 && (q[1] - 20.).abs() < 1e-9, "{q:?}");
        let b = sk.add_point(&mut al, q[0], q[1]);
        let l = add_segment(&mut sk, &mut al, a, b, false, true, false);
        dims_from_fields(&mut sk, &mut al, Tool::Line, &[l], &guarda(&e, &f), &vars);
        assert!(sk.constraints.iter().any(|c| matches!(&c.kind, Kind::Length(x, t) if *x == l && t == "40")));
        assert!(sk.constraints.iter().any(|c| matches!(&c.kind, Kind::LineAngle(x, t) if *x == l && t == "30")));
        let r = sk.solve(&vars, &[]);
        assert!(r.converged && r.dof == 0 && r.redundant == 0, "{r:?}");
    }

    #[test]
    fn campo_trava_aceita_expressao_e_respeita_atalhos() {
        let mut vars = HashMap::new();
        vars.insert("L".to_string(), 80.);
        let mut e = ValueEntry::default();
        // letra sem campo aberto é atalho; dígito abre o campo
        assert_eq!(e.key(EntryKey::Char('L'), 2, &vars), (false, false));
        assert!(!e.active());
        assert_eq!(e.key(EntryKey::Enter, 2, &vars), (false, false), "Enter à toa não confirma");
        // Tab abre o campo seguinte para letras: pula o comprimento e digita o ângulo
        digita(&mut e, "\tL/2\t", 2, &vars);
        assert_eq!(e.values(2, &vars), [None, Some(40.)]);
        assert_eq!(e.focus, 0);
        // só o ângulo travado: o comprimento continua vindo do mouse, na direção travada
        let q = lock_cursor(Tool::Line, &[[0., 0.]], [10., 0.], &e.values(2, &vars));
        assert!((q[1] / q[0] - 40f64.to_radians().tan()).abs() < 1e-9);
        // expressão inválida não trava nem confirma, e Backspace conserta
        e.key(EntryKey::Tab { back: true }, 2, &vars);
        digita(&mut e, "zz", 2, &vars);
        assert!(!digita(&mut e, "\n", 2, &vars));
        e.key(EntryKey::Back, 2, &vars);
        e.key(EntryKey::Back, 2, &vars);
        assert_eq!(e.values(2, &vars), [None, Some(40.)]);
        // Backspace no campo vazio solta o cadeado
        assert_eq!(e.key(EntryKey::Back, 2, &vars), (true, false));
        assert_eq!(e.values(2, &vars), [None, None]);
    }

    #[test]
    fn campos_de_cada_forma_levam_ao_valor_digitado() {
        let n = |t: Tool, c: &[[f64; 2]], m: [f64; 2], l: &[Option<f64>]| {
            let q = lock_cursor(t, c, m, l);
            measures(t, c, q).iter().map(|x| x.value).collect::<Vec<f64>>()
        };
        let near = |a: &[f64], b: &[f64]| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6);
        assert!(near(&n(Tool::Rect, &[[1., 1.]], [-9., 9.], &[Some(60.), Some(30.)]), &[60., 30.]));
        assert_eq!(lock_cursor(Tool::Rect, &[[1., 1.]], [-9., 9.], &[Some(60.), None]), [-59., 9.], "lado do mouse");
        assert!(near(&n(Tool::RectCenter, &[[0., 0.]], [3., 3.], &[Some(60.), Some(30.)]), &[60., 30.]));
        assert!(near(&n(Tool::Circle, &[[2., 2.]], [3., 9.], &[Some(12.)]), &[12.]));
        assert!(near(&n(Tool::Polygon, &[[0., 0.]], [3., 9.], &[Some(10.), Some(45.)]), &[10., 45.]));
        assert!(near(&n(Tool::ArcCenter, &[[0., 0.], [10., 0.]], [1., 5.], &[Some(60.)]), &[60.]));
        assert!(near(&n(Tool::Arc3, &[[0., 0.], [10., 0.]], [5., 2.], &[Some(13.)]), &[13.]));
        assert!(near(&n(Tool::Slot, &[[0., 0.], [30., 0.]], [5., -3.], &[Some(16.)]), &[16.]));
        assert!(near(&n(Tool::Move, &[[0., 0.]], [5., 5.], &[Some(25.), Some(90.)]), &[25., 90.]));
    }

    #[test]
    fn offset_digitado_fica_na_distancia_e_do_lado_do_mouse() {
        let (sk, l) = line_sketch([0., 0.], [40., 0.]);
        let q = offset_lock(&sk, l, [10., -3.], 8.);
        assert_eq!(q, [10., -8.]);
        assert!((offset_field(&sk, l, q).unwrap() - 8.).abs() < 1e-9);
        let mut sk = SketchData::default();
        let mut al = ids();
        let c = sk.add_point(&mut al, 0., 0.);
        let ci = sk.add_curve(&mut al, Curve::Circle { c, r: 10. }, false);
        assert_eq!(offset_lock(&sk, ci, [20., 0.], 5.), [15., 0.]);
        assert_eq!(offset_lock(&sk, ci, [2., 0.], 5.), [5., 0.]);
    }

    #[test]
    fn forma_digitada_nasce_cotada_e_opcao_desliga() {
        let vars = HashMap::new();
        let run = |tool: Tool, c: &[[f64; 2]], typed: &[(&'static str, String, f64)], o: &Build| {
            let mut sk = SketchData::default();
            let mut al = ids();
            let cl: Vec<Snap> = c.iter().map(|q| snap(*q)).collect();
            build_shape(&mut sk, &mut al, tool, &cl, o);
            let made: Vec<Id> = sk.curves.iter().map(|c| c.id).collect();
            dims_from_fields(&mut sk, &mut al, tool, &made, typed, &HashMap::new());
            sk
        };
        let t = |l: &'static str, v: f64| (l, v.to_string(), v);
        // retângulo: largura e altura; com cotas automáticas ligadas, a digitada toma o lugar
        let mut sk = run(Tool::Rect, &[[0., 0.], [60., 30.]], &[t("largura", 60.), t("altura", 30.)], &opts());
        assert_eq!(sk.constraints.iter().filter(|c| matches!(c.kind, Kind::Length(..))).count(), 2);
        assert!(sk.solve(&vars, &[]).converged);
        // círculo: o raio digitado substitui o diâmetro automático
        let sk = run(Tool::Circle, &[[0., 0.], [12., 0.]], &[t("raio", 12.)], &opts());
        assert_eq!(sk.constraints.iter().filter(|c| matches!(c.kind, Kind::Radius(..) | Kind::Diameter(..))).count(), 1);
        // rasgo: largura e comprimento, sem cota dobrada
        let mut sk = run(Tool::Slot, &[[0., 0.], [30., 0.], [30., 4.]], &[t("comprimento", 30.), t("ângulo", 0.), t("largura", 8.)], &opts());
        let r = sk.solve(&vars, &[]);
        assert!(r.converged && r.redundant == 0, "{r:?}");
        assert!(sk.constraints.iter().filter(|c| c.kind.is_dimension()).all(|c| !c.reference));
        // comprimento negativo aponta para o outro lado ao desenhar; a cota guarda o módulo
        let mut al = ids();
        let (mut sk, l) = line_sketch([0., 0.], [-40., 0.]);
        dims_from_fields(&mut sk, &mut al, Tool::Line, &[l], &[("comprimento", "-40".to_string(), -40.)], &vars);
        assert!(sk.constraints.iter().any(|c| matches!(&c.kind, Kind::Length(_, v) if v == "40")));
    }

    /// B550: cada forma nova nasce com as restrições que a definem.
    #[test]
    fn formas_b550_nascem_com_as_restricoes_certas() {
        let vars = HashMap::new();
        let conta = |sk: &SketchData, f: fn(&Kind) -> bool| sk.constraints.iter().filter(|c| f(&c.kind)).count();
        // retângulo por 3 pontos, inclinado: perpendicular, duas paralelas e as duas cotas automáticas
        let mut sk = shape(Tool::Rect3, &[[0., 0.], [30., 40.], [-20., 30.]]);
        assert_eq!(sk.curves.len(), 4);
        assert_eq!(conta(&sk, |k| matches!(k, Kind::Perpendicular(..))), 1);
        assert_eq!(conta(&sk, |k| matches!(k, Kind::Parallel(..))), 2);
        assert_eq!(conta(&sk, |k| matches!(k, Kind::Horizontal(..) | Kind::Vertical(..))), 0, "inclinado: sem H/V");
        assert!(sk.constraints.iter().any(|c| matches!(&c.kind, Kind::Length(_, v) if v == "50")), "lado de 50");
        let r = sk.solve(&vars, &[]);
        assert!(r.converged && r.redundant == 0 && r.dof == 3, "{r:?}");
        // paralelogramo: só as paralelas, e o quarto canto fecha a figura
        let sk = shape(Tool::Parallelogram, &[[0., 0.], [40., 0.], [50., 20.]]);
        assert_eq!(conta(&sk, |k| matches!(k, Kind::Parallel(..))), 2);
        assert!(sk.points.iter().any(|p| (p.x, p.y) == (10., 20.)));
        // canto clicado num ponto existente é o próprio ponto
        let mut sk = SketchData::default();
        let mut al = ids();
        let p0 = sk.add_point(&mut al, 0., 0.);
        let cl = [Snap { point: Some(p0), ..snap([0., 0.]) }, snap([40., 0.]), snap([40., 20.])];
        build_shape(&mut sk, &mut al, Tool::Rect3, &cl, &opts());
        assert!(sk.curves.iter().any(|c| matches!(c.geom, Curve::Line { a, .. } if a == p0)), "o canto virou o ponto clicado");
        assert_eq!(sk.points.len(), 4);
        // círculo por 3 pontos: o ponto existente clicado fica preso a ele
        let mut sk = SketchData::default();
        let mut al = ids();
        let p0 = sk.add_point(&mut al, 10., 0.);
        let cl = [Snap { point: Some(p0), ..snap([10., 0.]) }, snap([0., 10.]), snap([-10., 0.])];
        build_shape(&mut sk, &mut al, Tool::Circle3, &cl, &opts());
        assert_eq!(conta(&sk, |k| matches!(k, Kind::PointOnCurve(..))), 1);
        assert!(sk.solve(&vars, &[]).converged);
        // tangente a 3: triângulo 30-40-50 fixo, cliques nos lados, círculo inscrito de raio 10
        let mut sk = SketchData::default();
        let mut al = ids();
        let p = [[0., 0.], [40., 0.], [0., 30.]].map(|q| sk.add_point(&mut al, q[0], q[1]));
        for i in 0..3 {
            sk.add_curve(&mut al, Curve::Line { a: p[i], b: p[(i + 1) % 3] }, false);
            sk.add_constraint(&mut al, Kind::Fixed(p[i]));
        }
        let cl = [[20., 1.], [21., 14.], [1., 15.]].map(snap);
        build_shape(&mut sk, &mut al, Tool::CircleTan3, &cl, &opts());
        assert_eq!(conta(&sk, |k| matches!(k, Kind::Tangent(..))), 3);
        let circ = sk.curves.iter().find(|c| matches!(c.geom, Curve::Circle { .. })).map(|c| c.id).unwrap();
        let r = sk.solve(&vars, &[]);
        assert!(r.converged && r.dof == 0, "{r:?}");
        assert!((sk.radius_of(circ).unwrap() - 10.).abs() < 1e-6);
        // só duas linhas no sketch: sem o terceiro elemento, nada nasce
        let mut sk = SketchData::default();
        let mut al = ids();
        let p = [[0., 0.], [40., 0.], [0., 30.]].map(|q| sk.add_point(&mut al, q[0], q[1]));
        sk.add_curve(&mut al, Curve::Line { a: p[0], b: p[1] }, false);
        sk.add_curve(&mut al, Curve::Line { a: p[0], b: p[2] }, false);
        build_shape(&mut sk, &mut al, Tool::CircleTan3, &[[20., 1.], [1., 15.], [10., 10.]].map(snap), &opts());
        assert_eq!(sk.curves.len(), 2);
    }

    #[test]
    fn formas_b550_digitadas_viram_cota_e_o_cursor_obedece() {
        let vars = HashMap::new();
        let t = |l: &'static str, v: f64| (l, v.to_string(), v);
        // altura digitada: o cursor vai à perpendicular do lado, do lado do mouse
        let q = lock_cursor(Tool::Rect3, &[[0., 0.], [40., 0.]], [30., -5.], &[Some(20.)]);
        assert!((q[0] - 40.).abs() < 1e-9 && (q[1] + 20.).abs() < 1e-9, "{q:?}");
        // ângulo interno do paralelogramo: 60° a partir do lado feito
        let q = lock_cursor(Tool::Parallelogram, &[[0., 0.], [40., 0.]], [45., 10.], &[Some(20.), Some(60.)]);
        assert!((abertura([0., 0.], [40., 0.], q) - 60.).abs() < 1e-9 && (d2([40., 0.], q) - 20.).abs() < 1e-9, "{q:?}");
        // valores digitados viram as cotas do 1º e do 2º lado, no lugar das automáticas
        let mut sk = SketchData::default();
        let mut al = ids();
        let cl = [[0., 0.], [50., 0.], [50., 20.]].map(snap);
        build_shape(&mut sk, &mut al, Tool::Rect3, &cl, &opts());
        let made: Vec<Id> = sk.curves.iter().map(|c| c.id).collect();
        dims_from_fields(&mut sk, &mut al, Tool::Rect3, &made, &[t("comprimento", 50.), t("altura", 20.)], &vars);
        assert_eq!(sk.constraints.iter().filter(|c| matches!(c.kind, Kind::Length(..))).count(), 2);
        let r = sk.solve(&vars, &[]);
        assert!(r.converged && r.redundant == 0, "{r:?}");
        assert!(sk.constraints.iter().any(|c| matches!(&c.kind, Kind::Length(_, v) if v == "20")));
    }

    #[test]
    fn dicas_tem_traducao() {
        use crate::i18n::tem_traducao;
        let shapes = [Tool::Rect, Tool::RectCenter, Tool::Rect3, Tool::Parallelogram, Tool::Circle, Tool::Circle3, Tool::CircleTan3, Tool::Arc3, Tool::ArcCenter, Tool::Slot, Tool::Polygon, Tool::Point];
        let mut t: Vec<&str> = shapes.iter().flat_map(|k| (0..3).map(|n| shape_hint(*k, n))).collect();
        for k in [Tool::Move, Tool::Copy, Tool::Mirror, Tool::Offset, Tool::Fillet, Tool::Chamfer] {
            for (a, b, n) in [(true, true, 0), (false, false, 0), (false, false, 1)] {
                t.push(edit_hint(k, a, b, n));
            }
        }
        t.extend(["comprimento", "ângulo", "distância", "largura", "altura", "raio", "digite o valor · Tab trava e avança · Enter confirma"]);
        t.extend(["filete e chanfro funcionam entre linhas e arcos", crate::sketch_canto::NAO_E_CANTO, crate::sketch_canto_arco::JA_TANGENTES, "não há canto entre linhas ou arcos na seleção", "as linhas são colineares", "offset funciona em linha, círculo e arco"]);
        let faltam: Vec<&&str> = t.iter().filter(|x| !x.is_empty() && !tem_traducao(x)).collect();
        assert!(faltam.is_empty(), "{faltam:?}");
    }

    #[test]
    fn selecao_previa_sobrevive_a_troca_de_ferramenta() {
        let mut e = SketchEdit::new(Id(1), false);
        for t in crate::sketch_fluxo::todas() {
            e.sel = vec![Ent::Cv(Id(5))];
            e.set_tool(t);
            assert_eq!(!e.sel.is_empty(), crate::sketch_fluxo::usa_selecao(t), "{t:?}");
            assert_eq!(e.pending.is_some(), crate::sketch_fluxo::cota(t), "{t:?}: a cota começa com a seleção prévia");
        }
    }

    #[test]
    fn cota_de_circulo_e_de_angulo_seguem_o_cursor() {
        let mut al = ids();
        let mut sk = SketchData::default();
        let c = sk.add_point(&mut al, 0., 0.);
        let k = sk.add_curve(&mut al, Curve::Circle { c, r: 10. }, false);
        let opts = dim_options(&sk, &[Ent::Cv(k)]);
        assert!(matches!(choose_dim(&sk, &opts, Some([2., 0.]), (false, false)), Some(Kind::Radius(..))));
        assert!(matches!(choose_dim(&sk, &opts, Some([20., 0.]), (false, false)), Some(Kind::Diameter(..))));
        // a ferramenta de raio só tem o raio: fora do círculo ele continua raio
        let so_raio: Vec<_> = opts.iter().filter(|o| tool_accepts(Tool::DimRadius, &o.2)).cloned().collect();
        assert!(matches!(choose_dim(&sk, &so_raio, Some([20., 0.]), (false, false)), Some(Kind::Radius(..))));
        let o = sk.add_point(&mut al, 0., 0.);
        let (p, q) = (sk.add_point(&mut al, 10., 0.), sk.add_point(&mut al, 5., 8.));
        let l1 = sk.add_curve(&mut al, Curve::Line { a: o, b: p }, false);
        let l2 = sk.add_curve(&mut al, Curve::Line { a: o, b: q }, false);
        let opts = dim_options(&sk, &[Ent::Cv(l1), Ent::Cv(l2)]);
        assert!(matches!(choose_dim(&sk, &opts, Some([3., 1.5]), (false, false)), Some(Kind::Angle(..))));
        assert!(matches!(choose_dim(&sk, &opts, Some([-3., 3.]), (false, false)), Some(Kind::AngleSupp(..))));
    }

    #[test]
    fn dica_de_restricao_conta_os_passos() {
        let mut e = SketchEdit::new(Id(1), false);
        e.set_tool(Tool::Constr(CKind::Symmetric));
        assert!(e.dica_passo().starts_with("Simétrica: 1 de 3"), "{}", e.dica_passo());
        e.sel = vec![Ent::Pt(Id(2)), Ent::Pt(Id(3))];
        assert!(e.dica_passo().starts_with("Simétrica: 3 de 3"), "{}", e.dica_passo());
    }

    #[test]
    fn cota_segue_a_posicao_do_mouse() {
        let (sk, l) = line_sketch([0., 0.], [40., 30.]);
        let opts = dim_options(&sk, &[Ent::Cv(l)]);
        assert_eq!(opts.len(), 3);
        // acima da linha, dentro do vão em x → horizontal
        assert!(matches!(choose_dim(&sk, &opts, Some([20., 60.]), (false, false)), Some(Kind::DistanceX(..))));
        // ao lado, dentro do vão em y → vertical
        assert!(matches!(choose_dim(&sk, &opts, Some([70., 15.]), (false, false)), Some(Kind::DistanceY(..))));
        // na diagonal → alinhada (comprimento)
        assert!(matches!(choose_dim(&sk, &opts, Some([10., 25.]), (false, false)), Some(Kind::Length(..))));
        // Ctrl força horizontal
        assert!(matches!(choose_dim(&sk, &opts, Some([10., 25.]), (true, false)), Some(Kind::DistanceX(..))));
    }

    #[test]
    fn duas_linhas_dao_angulo_e_menu_tem_restricoes() {
        let (mut sk, l1) = line_sketch([0., 0.], [40., 0.]);
        let mut n = 100u64;
        let mut al = || {
            n += 1;
            Id(n)
        };
        let p = sk.add_point(&mut al, 0., 10.);
        let q = sk.add_point(&mut al, 30., 40.);
        let l2 = sk.add_curve(&mut al, Curve::Line { a: p, b: q }, false);
        let opts = dim_options(&sk, &[Ent::Cv(l1), Ent::Cv(l2)]);
        assert!(matches!(opts[0].2, Kind::Angle(..)));
        let cons = applicable(&sk, &[Ent::Cv(l1), Ent::Cv(l2)]);
        assert!(cons.contains(&CKind::Parallel) && cons.contains(&CKind::Perpendicular) && cons.contains(&CKind::Equal));
        assert!(!cons.contains(&CKind::Concentric));
        // o texto da cota fica onde foi posicionado
        let k = Kind::Angle(l1, l2, String::new());
        assert!(dim_anchor(&sk, &k).is_some());
    }
}
