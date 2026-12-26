// SPDX-License-Identifier: LGPL-2.1-or-later
//! Detalhamento 2D (módulo separado): o desenho referencia peças e montagens por arquivo e gera
//! as vistas por projeção com linhas ocultas — mudou o 3D, o desenho acompanha.
//!
//! - [`Drawing`]: folhas, vistas (padrão, projetada, corte, detalhe, planificada), cotas com
//!   âncoras 3D (associativas), notas/símbolos, tabelas (BOM, furos, dobras, corte) e legenda.
//! - [`layout`]: tudo vira primitivas na folha (mm) — a tela e as exportações usam as mesmas.
//! - [`export`]: PDF, SVG e DXF.

pub mod alcas;
pub mod arranjo;
pub mod arrumar;
pub mod automatico;
pub mod baloes;
pub mod camadas;
pub mod conjunto_linhas;
pub mod camadas_desenho;
pub mod carimbo;
pub mod centros;
pub mod conjunto;
pub mod corte;
pub mod cotas;
pub mod detalhar;
pub mod pontos;
pub mod roscas;
pub mod soltas;
pub mod geometria;
mod visivel;

/// Medida curta para nomes ("80" ou "4,5").
pub(crate) fn medida_curta(v: f64) -> String {
    fenkra_solidos::st_solda::num_curto(v)
}
pub mod explosao;
pub mod esboco;
pub mod esboco_editar;
pub mod export;
pub mod importar;
pub mod inspecao;
pub mod layout;
pub mod logo;
pub mod modelo_folha;
pub mod novo;
pub mod nuvem;
pub mod marca_dagua;
pub mod saidas;
pub mod ocupacao;
pub mod opcoes;
pub mod fundo;
pub mod hlr_processos;
pub mod instrucoes;
pub mod hlr_rapida;
pub(crate) mod hlr_disco;
pub mod setas_nota;
pub mod simbolos;
pub mod solda_cordao;
pub mod tabela;
pub mod lote;
pub mod vistas;
pub mod source;

use fenkra_core::Id;
use serde::{Deserialize, Serialize};

pub type V2 = [f64; 2];
pub type V3 = [f64; 3];

/// Formato da folha (ISO 216 e ANSI Y14.1).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Format {
    A4,
    A3,
    A2,
    A1,
    A0,
    AnsiA,
    AnsiB,
    AnsiC,
    AnsiD,
    AnsiE,
    A5,
    /// alongados (ISO 5457): o lado curto de um A3 ou A4 e várias vezes o outro
    A3x3,
    A3x4,
    A4x3,
    A4x4,
    A4x5,
    B0,
    B1,
    B2,
    B3,
    B4,
    ArchA,
    ArchB,
    ArchC,
    ArchD,
    ArchE1,
    ArchE,
    /// tamanho próprio, em décimos de milímetro
    Personalizado(u32, u32),
}

impl Format {
    pub const ALL: [Format; 27] = [
        Format::A5, Format::A4, Format::A3, Format::A2, Format::A1, Format::A0,
        Format::A4x3, Format::A4x4, Format::A4x5, Format::A3x3, Format::A3x4,
        Format::B4, Format::B3, Format::B2, Format::B1, Format::B0,
        Format::AnsiA, Format::AnsiB, Format::AnsiC, Format::AnsiD, Format::AnsiE,
        Format::ArchA, Format::ArchB, Format::ArchC, Format::ArchD, Format::ArchE1, Format::ArchE,
    ];
    /// Tamanho próprio a partir dos dois lados em mm (de 50 mm a 10 m).
    pub fn personalizado(a: f64, b: f64) -> Format {
        let d = |v: f64| (v.clamp(50., 10_000.) * 10.).round() as u32;
        Format::Personalizado(d(a.max(b)), d(a.min(b)))
    }
    /// (largura, altura) em paisagem, mm.
    pub fn size(self) -> V2 {
        match self {
            Format::A4 => [297., 210.],
            Format::A3 => [420., 297.],
            Format::A2 => [594., 420.],
            Format::A1 => [841., 594.],
            Format::A0 => [1189., 841.],
            Format::AnsiA => [279.4, 215.9],
            Format::AnsiB => [431.8, 279.4],
            Format::AnsiC => [558.8, 431.8],
            Format::AnsiD => [863.6, 558.8],
            Format::AnsiE => [1117.6, 863.6],
            Format::A5 => [210., 148.],
            Format::A3x3 => [891., 420.],
            Format::A3x4 => [1189., 420.],
            Format::A4x3 => [630., 297.],
            Format::A4x4 => [841., 297.],
            Format::A4x5 => [1051., 297.],
            Format::B0 => [1414., 1000.],
            Format::B1 => [1000., 707.],
            Format::B2 => [707., 500.],
            Format::B3 => [500., 353.],
            Format::B4 => [353., 250.],
            Format::ArchA => [304.8, 228.6],
            Format::ArchB => [457.2, 304.8],
            Format::ArchC => [609.6, 457.2],
            Format::ArchD => [914.4, 609.6],
            Format::ArchE1 => [1066.8, 762.],
            Format::ArchE => [1219.2, 914.4],
            Format::Personalizado(a, b) => [a as f64 / 10., b as f64 / 10.],
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Format::A4 => "A4",
            Format::A3 => "A3",
            Format::A2 => "A2",
            Format::A1 => "A1",
            Format::A0 => "A0",
            Format::AnsiA => "ANSI A (Carta)",
            Format::AnsiB => "ANSI B",
            Format::AnsiC => "ANSI C",
            Format::AnsiD => "ANSI D",
            Format::AnsiE => "ANSI E",
            Format::A5 => "A5",
            Format::A3x3 => "A3x3",
            Format::A3x4 => "A3x4",
            Format::A4x3 => "A4x3",
            Format::A4x4 => "A4x4",
            Format::A4x5 => "A4x5",
            Format::B0 => "B0",
            Format::B1 => "B1",
            Format::B2 => "B2",
            Format::B3 => "B3",
            Format::B4 => "B4",
            Format::ArchA => "ARCH A",
            Format::ArchB => "ARCH B",
            Format::ArchC => "ARCH C",
            Format::ArchD => "ARCH D",
            Format::ArchE1 => "ARCH E1",
            Format::ArchE => "ARCH E",
            Format::Personalizado(..) => "Próprio",
        }
    }
}

/// Modelo da legenda (carimbo).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum TitleStyle {
    /// ISO 7200: 180 mm, campos de identificação e responsabilidade
    #[default]
    Iso7200,
    /// ABNT NBR 10068/10582: 175 mm, desenhista/verificado/aprovado, unidade e símbolo do diedro
    Abnt,
    /// ANSI Y14.1: bloco de título com SIZE/DWG NO/REV e quadro de tolerâncias gerais
    Ansi,
    /// compacta (A4 e croquis)
    Simples,
}

impl TitleStyle {
    pub const ALL: [TitleStyle; 4] = [TitleStyle::Iso7200, TitleStyle::Abnt, TitleStyle::Ansi, TitleStyle::Simples];
    pub fn label(self) -> &'static str {
        match self {
            TitleStyle::Iso7200 => "ISO 7200",
            TitleStyle::Abnt => "ABNT NBR 10068",
            TitleStyle::Ansi => "ANSI Y14.1",
            TitleStyle::Simples => "Simples",
        }
    }
}

/// Modelos de folha prontos: formato, orientação e legenda.
pub const TEMPLATES: [(&str, Format, bool, TitleStyle); 9] = [
    ("A4 retrato — ABNT", Format::A4, true, TitleStyle::Abnt),
    ("A4 paisagem — simples", Format::A4, false, TitleStyle::Simples),
    ("A3 paisagem — ABNT", Format::A3, false, TitleStyle::Abnt),
    ("A3 paisagem — ISO 7200", Format::A3, false, TitleStyle::Iso7200),
    ("A2 paisagem — ISO 7200", Format::A2, false, TitleStyle::Iso7200),
    ("A1 paisagem — ABNT", Format::A1, false, TitleStyle::Abnt),
    ("A0 paisagem — ISO 7200", Format::A0, false, TitleStyle::Iso7200),
    ("ANSI A retrato — ANSI", Format::AnsiA, true, TitleStyle::Ansi),
    ("ANSI B paisagem — ANSI", Format::AnsiB, false, TitleStyle::Ansi),
];

/// Campos automáticos aceitos nos textos da legenda e das notas.
pub const FIELDS: [(&str, &str); 21] = [
    ("{codigo}", "código (PN) da peça/montagem"),
    ("{descricao}", "descrição (ou nome)"),
    ("{material}", "material"),
    ("{massa}", "massa (kg, pelo material)"),
    ("{volume}", "volume (cm³)"),
    ("{escala}", "escala da primeira vista"),
    ("{folha}", "número da folha"),
    ("{folhas}", "total de folhas"),
    ("{formato}", "formato da folha"),
    ("{data}", "data de hoje"),
    ("{autor}", "usuário do computador"),
    ("{arquivo}", "nome do arquivo de origem"),
    ("{revisao}", "revisão da legenda"),
    ("{titulo}", "título do desenho"),
    ("{nome}", "nome da peça/montagem"),
    ("{empresa}", "empresa (legenda do desenho)"),
    ("{desenhista}", "quem desenhou (legenda do desenho)"),
    ("{verificado}", "quem verificou (legenda do desenho)"),
    ("{aprovado}", "quem aprovou (legenda do desenho)"),
    ("{observacoes}", "observações (legenda do desenho)"),
    ("{data_revisao}", "data da última revisão"),
];

/// Troca os campos `{chave}` pelos valores.
pub fn resolve(text: &str, fields: &std::collections::HashMap<String, String>) -> String {
    let mut out = text.to_string();
    if out.contains('{') {
        for (k, v) in fields {
            out = out.replace(&format!("{{{k}}}"), v);
        }
    }
    out
}

/// Data de hoje (dd/mm/aaaa).
pub fn today() -> String {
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

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Sheet {
    pub id: Id,
    pub name: String,
    pub format: Format,
    /// retrato (A4 em pé)
    #[serde(default)]
    pub portrait: bool,
    /// zoneamento da margem (números e letras, ISO 5457)
    #[serde(default = "yes")]
    pub zones: bool,
    /// modelo de folha (B512) que dá margens e bloco de título; `None` = legenda pronta do desenho
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modelo: Option<String>,
}

impl Sheet {
    pub fn size(&self) -> V2 {
        let s = self.format.size();
        if self.portrait { [s[1], s[0]] } else { s }
    }
}

/// Origem da geometria da vista: arquivo de peça ou montagem (relativo ao desenho ou absoluto).
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Source {
    pub path: String,
    /// estado de exibição da montagem (coletor de exibição) — vazio = como está
    #[serde(default)]
    pub display_state: String,
    /// componentes da montagem escondidos nesta vista (ids dos nós)
    #[serde(default)]
    pub hidden: Vec<u64>,
}

/// Direção padrão (1º diedro, como na ABNT/ISO E).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Dir {
    Frente,
    Tras,
    Topo,
    Base,
    Esquerda,
    Direita,
    Iso,
}

impl Dir {
    pub const ALL: [Dir; 7] = [Dir::Frente, Dir::Tras, Dir::Topo, Dir::Base, Dir::Esquerda, Dir::Direita, Dir::Iso];
    /// (direção para o observador, eixo x da folha)
    pub fn axes(self) -> (V3, V3) {
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let k = 1. / 3f64.sqrt();
        match self {
            Dir::Frente => ([0., -1., 0.], [1., 0., 0.]),
            Dir::Tras => ([0., 1., 0.], [-1., 0., 0.]),
            Dir::Topo => ([0., 0., 1.], [1., 0., 0.]),
            Dir::Base => ([0., 0., -1.], [1., 0., 0.]),
            Dir::Esquerda => ([-1., 0., 0.], [0., -1., 0.]),
            Dir::Direita => ([1., 0., 0.], [0., 1., 0.]),
            Dir::Iso => ([k, -k, k], [s, s, 0.]),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Dir::Frente => "Frente",
            Dir::Tras => "Trás",
            Dir::Topo => "Superior",
            Dir::Base => "Inferior",
            Dir::Esquerda => "Lateral esquerda",
            Dir::Direita => "Lateral direita",
            Dir::Iso => "Isométrica",
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum ViewKind {
    Standard(Dir),
    /// vista projetada de outra (alinhada a ela; a direção vem da posição: acima, ao lado…)
    Projected { parent: Id, dir: Dir },
    /// corte pela linha a–b da vista mãe (coordenadas da vista mãe, mm do modelo)
    Section { parent: Id, a: V2, b: V2, label: String },
    /// detalhe ampliado de um círculo da vista mãe
    Detail { parent: Id, center: V2, radius: f64, label: String },
    /// chapa planificada vista de cima
    Flat,
    /// esquema cinemático da montagem: juntas (símbolos), barras entre as juntas de cada peça e
    /// terra nas peças fixas
    Schematic(Dir),
    /// direção livre (ex.: a câmera do 3D): para o observador e eixo x da folha
    Camera { toward: V3, x: V3 },
}

/// Estilo de renderização da vista.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Render {
    /// só arestas (com ou sem ocultas)
    #[default]
    Arestas,
    /// faces sombreadas em cinza, sem arestas
    Sombreado,
    /// faces sombreadas e arestas visíveis por cima
    SombreadoArestas,
}

impl Render {
    pub const ALL: [Render; 3] = [Render::Arestas, Render::Sombreado, Render::SombreadoArestas];
    pub fn label(self) -> &'static str {
        match self {
            Render::Arestas => "Arestas",
            Render::Sombreado => "Sombreado",
            Render::SombreadoArestas => "Sombreado com arestas",
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct View {
    pub id: Id,
    pub sheet: Id,
    pub name: String,
    pub source: Source,
    pub kind: ViewKind,
    /// centro da vista na folha (mm)
    pub pos: V2,
    /// escala (1 = 1:1; 0,5 = 1:2)
    pub scale: f64,
    #[serde(default)]
    pub hidden_lines: bool,
    #[serde(default = "yes")]
    pub tangent_edges: bool,
    #[serde(default = "yes")]
    pub label: bool,
    #[serde(default)]
    pub render: Render,
    /// cor e espessura (mm) das arestas visíveis — None/0 = padrão
    #[serde(default)]
    pub color: Option<[u8; 3]>,
    #[serde(default)]
    pub line_width: f64,
    /// estilo herdado pelas cotas e anotações desta vista
    #[serde(default)]
    pub ann: fenkra_core::pmi::PmiStyle,
    /// hachura da face cortada (campos vazios herdam o padrão do estilo)
    #[serde(default)]
    pub hatch: HatchStyle,
    /// opções do corte (B106): vértices extras da linha, profundidade, fatia, peças sem corte, borda
    #[serde(default)]
    pub corte: corte::CorteOpcoes,
    /// contorno livre do detalhe (B106)
    #[serde(default)]
    pub detalhe: corte::DetalheOpcoes,
    /// aparência por vista e por peça (B607)
    #[serde(default, skip_serializing_if = "camadas_desenho::AparenciaVista::vazia")]
    pub aparencia: camadas_desenho::AparenciaVista,
    /// vista interrompida: faixas tiradas (B614)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quebras: Vec<vistas::Quebra>,
    /// cortes locais por contorno (B614)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locais: Vec<vistas::CorteLocal>,
    /// vista auxiliar: de que aresta veio (B614)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aux: Option<vistas::Auxiliar>,
    /// representa a rosca dos furos; vista já gravada continua sem
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub roscas: bool,
}

/// Padrão da hachura da face cortada.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum HatchPattern {
    /// linhas paralelas (uso geral)
    Linhas,
    /// duas famílias de linhas perpendiculares
    Cruzada,
    /// face cortada preenchida (peças muito finas)
    Solida,
}

impl HatchPattern {
    pub const ALL: [HatchPattern; 3] = [HatchPattern::Linhas, HatchPattern::Cruzada, HatchPattern::Solida];
    pub fn label(self) -> &'static str {
        match self {
            HatchPattern::Linhas => "Linhas",
            HatchPattern::Cruzada => "Cruzada",
            HatchPattern::Solida => "Sólida",
        }
    }
}

/// Valores padrão do estilo de desenho para a hachura.
pub const HATCH_ANGLE: f64 = 45.;
pub const HATCH_STEP: f64 = 2.5;
pub const HATCH_PATTERN: HatchPattern = HatchPattern::Linhas;

/// Hachura editável por vista. `None` = usa o padrão do estilo (mostrado em cinza no painel).
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct HatchStyle {
    #[serde(default)]
    pub pattern: Option<HatchPattern>,
    /// ângulo das linhas (graus, anti-horário na folha)
    #[serde(default)]
    pub angle: Option<f64>,
    /// distância entre linhas (mm na folha)
    #[serde(default)]
    pub step: Option<f64>,
    /// num corte de montagem, peças vizinhas alternam o ângulo (e a densidade)
    #[serde(default = "yes")]
    pub alternate: bool,
}

impl Default for HatchStyle {
    fn default() -> Self {
        HatchStyle { pattern: None, angle: None, step: None, alternate: true }
    }
}

impl HatchStyle {
    pub fn pattern(&self) -> HatchPattern {
        self.pattern.unwrap_or(HATCH_PATTERN)
    }
    pub fn angle(&self) -> f64 {
        self.angle.unwrap_or(HATCH_ANGLE)
    }
    pub fn step(&self) -> f64 {
        self.step.filter(|s| *s >= 0.3).unwrap_or(HATCH_STEP)
    }
    /// Alguma coisa foi alterada em relação ao padrão do estilo?
    pub fn custom(&self) -> bool {
        self.pattern.is_some() || self.angle.is_some() || self.step.is_some() || !self.alternate
    }
    /// Volta tudo ao padrão do estilo.
    pub fn reset(&mut self) {
        *self = HatchStyle::default();
    }
    /// Ângulo e passo da peça número `group` do corte (0, 1, 2…): vizinhas alternam 90° e a
    /// terceira em diante afina o passo, para nunca duas peças em contato terem a mesma textura.
    pub fn for_group(&self, group: usize) -> (f64, f64) {
        if !self.alternate {
            return (self.angle(), self.step());
        }
        let ang = self.angle() + if group % 2 == 1 { 90. } else { 0. };
        let step = if (group / 2) % 2 == 1 { self.step() * 0.6 } else { self.step() };
        (ang, step)
    }
}

/// Estado de atualização de uma vista em relação ao arquivo de origem.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ViewState {
    /// a projeção reflete o arquivo no disco
    Atualizada,
    /// o arquivo de origem (ou a vista mãe) mudou e a projeção ainda não foi refeita
    Desatualizada,
    /// a projeção falhou (origem ausente, corte sem corpo, falha do kernel)
    Erro,
}

impl ViewState {
    pub fn label(self) -> &'static str {
        match self {
            ViewState::Atualizada => "Atualizada",
            ViewState::Desatualizada => "Desatualizada",
            ViewState::Erro => "Erro",
        }
    }
}

fn yes() -> bool {
    true
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum DimKind {
    Horizontal,
    Vertical,
    Aligned,
    Radius,
    Diameter,
    Angle,
}

impl DimKind {
    pub fn label(self) -> &'static str {
        match self {
            DimKind::Horizontal => "Horizontal",
            DimKind::Vertical => "Vertical",
            DimKind::Aligned => "Alinhada",
            DimKind::Radius => "Raio",
            DimKind::Diameter => "Diâmetro",
            DimKind::Angle => "Ângulo",
        }
    }
}

/// Cota numa vista. Âncoras em 3D (modelo): a cota acompanha a peça quando ela muda.
/// Raio/diâmetro: âncoras = centro e um ponto do arco. Ângulo: vértice e um ponto de cada lado.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Dim {
    pub id: Id,
    pub view: Id,
    pub kind: DimKind,
    pub anchors: Vec<V3>,
    /// afastamento da linha de cota (mm na folha)
    pub offset: f64,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub tol: String,
    /// estilo próprio (cor, espessura, ponta das setas, texto…) — padrão herda da vista
    #[serde(default)]
    pub style: fenkra_core::pmi::PmiStyle,
    /// deslocamento do texto em relação ao lugar automático (mm na folha)
    #[serde(default)]
    pub text_pos: Option<V2>,
    /// setas: 0 automático, 1 por dentro, 2 por fora, 3 só a primeira, 4 só a segunda, 5 nenhuma
    #[serde(default)]
    pub arrows: u8,
    /// alguma âncora foi clicada fora das arestas (sem snap): não há o que conferir nela
    #[serde(default)]
    pub loose: bool,
    /// casas decimais só desta cota (None = as do desenho)
    #[serde(default)]
    pub precision: Option<u8>,
    /// tolerância tipada (valores em mm); `Livre` usa o texto de `tol`
    #[serde(default)]
    pub tol_mode: TolMode,
    #[serde(default)]
    pub tol_a: f64,
    #[serde(default)]
    pub tol_b: f64,
    /// diâmetro, entre parênteses, inspeção e precisão da tolerância (B107)
    #[serde(default)]
    pub opcoes: cotas::DimOpcoes,
    /// anotação 3D (PMI) de onde veio, quando importada (B371); `atualizar` refaz a partir dela
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pmi: Option<Id>,
    /// B614: pontos escolhidos por objeto; com eles, `anchors` vem do modelo a cada desenho
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alvos: Vec<pontos::RefPonto>,
    /// chamada de furo ligada ao recurso: o texto é lido da peça a cada desenho (`<>` em `text` é a
    /// chamada, para prefixo e sufixo)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub furo: Option<Id>,
}

/// Como a tolerância da cota é escrita.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum TolMode {
    /// texto livre (ex.: H7, +0,1/0)
    #[default]
    Livre,
    /// ±a
    Simetrica,
    /// +a/-b
    Bilateral,
}

impl TolMode {
    pub const ALL: [TolMode; 3] = [TolMode::Livre, TolMode::Simetrica, TolMode::Bilateral];
    pub fn label(self) -> &'static str {
        match self {
            TolMode::Livre => "Texto livre",
            TolMode::Simetrica => "Simétrica ±",
            TolMode::Bilateral => "Bilateral +/-",
        }
    }
}

impl Dim {
    /// Texto da tolerância (vazio = sem tolerância).
    pub fn tol_text(&self, d: &Drawing) -> String {
        let n = |v: f64| d.num_p(v, self.opcoes.precisao_tol.or(self.precision));
        match self.tol_mode {
            TolMode::Livre => self.tol.clone(),
            TolMode::Simetrica if self.tol_a > 0. => format!("±{}", n(self.tol_a)),
            TolMode::Bilateral if self.tol_a > 0. || self.tol_b > 0. => format!("+{}/-{}", n(self.tol_a), n(self.tol_b)),
            _ => String::new(),
        }
    }
}

impl Default for Dim {
    fn default() -> Self {
        Dim { id: Id(0), view: Id(0), kind: DimKind::Horizontal, anchors: vec![], offset: 8., text: String::new(), tol: String::new(), style: Default::default(), text_pos: None, arrows: 0, loose: false, precision: None, tol_mode: TolMode::Livre, tol_a: 0., tol_b: 0., opcoes: Default::default(), pmi: None, alvos: vec![], furo: None }
    }
}

/// Setas da cota.
pub const DIM_ARROWS: [&str; 6] = ["automático", "por dentro", "por fora", "só a primeira", "só a segunda", "sem setas"];

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum NoteKind {
    Text,
    /// balão com número de item
    Balloon,
    Roughness,
    Weld,
    /// marca de centro / linha de centro
    CenterMark,
    /// quadro de controle geométrico (ISO 1101) — dados em `Note::gdt`
    Gdt,
    /// símbolo de referência (datum): o texto é a letra
    Datum,
}

/// Quadro de controle geométrico de uma nota.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct DwgGdt {
    pub ch: fenkra_core::pmi::GdtChar,
    pub tol: String,
    pub datums: String,
    #[serde(default)]
    pub extra: fenkra_core::pmi::GdtExtra,
}

impl Default for DwgGdt {
    fn default() -> Self {
        DwgGdt { ch: fenkra_core::pmi::GdtChar::Planeza, tol: "0,05".into(), datums: String::new(), extra: Default::default() }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Note {
    pub id: Id,
    pub sheet: Id,
    pub kind: NoteKind,
    pub pos: V2,
    #[serde(default)]
    pub leader: Option<V2>,
    /// outras pontas da nota (B370), na folha; a primeira ponta é `leader`. Lado e seta de cada uma
    /// ficam em `style.leader_side` / `style.leader_arrow`, como no PMI
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub leaders_extra: Vec<V2>,
    /// ponto do modelo onde cada ponta extra encosta (B370), na ordem de `leaders_extra`; `None`
    /// = ponta solta na folha. Mais curto que `leaders_extra` = as que faltam estão soltas
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub anchors_extra: Vec<Option<V3>>,
    pub text: String,
    #[serde(default = "size35")]
    pub size: f64,
    /// símbolo de solda completo (ISO 2553); `None` = filete com a medida do texto
    #[serde(default)]
    pub weld: Option<DwgWeld>,
    /// campos extras da rugosidade (método, sobremedida, direção…); `None` = só o valor do texto
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rough: Option<simbolos::DwgRough>,
    #[serde(default)]
    pub gdt: Option<DwgGdt>,
    /// estilo (moldura, cor, negrito, justificação, ancoragem, chamada…)
    #[serde(default)]
    pub style: fenkra_core::pmi::PmiStyle,
    /// vista a que pertence e ponto do modelo onde a chamada encosta (associativo: acompanha
    /// a peça e a vista)
    #[serde(default)]
    pub view: Option<Id>,
    #[serde(default)]
    pub anchor3: Option<V3>,
    /// `anchor3` foi tomado de um vértice da vista: dá para conferir se ele ainda existe
    #[serde(default)]
    pub snapped: bool,
    /// anotação 3D (PMI) de onde veio, quando importada (B371)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pmi: Option<Id>,
    /// balão: texto de baixo, quantidade, nós das chamadas e peça (B149)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub balao: Option<baloes::DwgBalao>,
}

impl Default for Note {
    fn default() -> Self {
        Note { id: Id(0), sheet: Id(0), kind: NoteKind::Text, pos: [0., 0.], leader: None, leaders_extra: vec![], anchors_extra: vec![], text: String::new(), size: 3.5, weld: None, rough: None, gdt: None, style: Default::default(), view: None, anchor3: None, snapped: false, pmi: None, balao: None }
    }
}

/// Símbolo de solda de uma nota (o texto da nota é a medida da seção).
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct DwgWeld {
    pub kind: fenkra_core::pmi::WeldKind,
    pub all_around: bool,
    #[serde(default)]
    pub extra: fenkra_core::pmi::WeldExtra,
}

fn size35() -> f64 {
    3.5
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum TableKind {
    /// lista de materiais da montagem
    Bom,
    Holes,
    Bends,
    CutList,
    /// cordões de solda do modelo
    Welds,
    /// características do plano de inspeção (B117): vêm do próprio desenho
    Caracteristicas,
    /// lista das soldas anotadas no desenho (B602)
    Solda,
    /// revisões do desenho (B602)
    Revisoes,
}

impl TableKind {
    pub fn label(&self) -> &'static str {
        match self {
            TableKind::Bom => "Lista de materiais",
            TableKind::Holes => "Tabela de furos",
            TableKind::Bends => "Tabela de dobras",
            TableKind::CutList => "Lista de corte",
            TableKind::Welds => "Lista de solda",
            TableKind::Caracteristicas => "Características de inspeção",
            TableKind::Solda => "Tabela de solda",
            TableKind::Revisoes => "Tabela de revisões",
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Table {
    pub id: Id,
    pub sheet: Id,
    pub kind: TableKind,
    pub source: Source,
    /// canto superior esquerdo (mm)
    pub pos: V2,
    /// nível da lista de peças/corte de montagem
    #[serde(default)]
    pub level: fenkra_montagem::bom::BomLevel,
    /// colunas, ordem, divisão e etiquetas (B295)
    #[serde(default)]
    pub cfg: tabela::ConfigTabela,
}

/// Legenda (carimbo).
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct TitleBlock {
    pub company: String,
    pub title: String,
    pub pn: String,
    pub material: String,
    pub drawn_by: String,
    pub date: String,
    pub revision: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub style: TitleStyle,
    #[serde(default)]
    pub checked_by: String,
    #[serde(default)]
    pub approved_by: String,
    /// massa específica para {massa} (g/cm³)
    #[serde(default = "steel")]
    pub density: f64,
}

fn steel() -> f64 {
    7.85
}

impl Default for TitleBlock {
    fn default() -> Self {
        // campos automáticos: vêm das propriedades da peça/montagem da primeira vista
        TitleBlock {
            company: "Fenkra".into(),
            title: "{descricao}".into(),
            pn: "{codigo}".into(),
            material: "{material}".into(),
            drawn_by: "{autor}".into(),
            date: "{data}".into(),
            revision: "A".into(),
            notes: String::new(),
            style: TitleStyle::Iso7200,
            checked_by: String::new(),
            approved_by: String::new(),
            density: 7.85,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Drawing {
    pub format_version: u32,
    /// identidade estável do desenho (B66)
    #[serde(default)]
    pub uid: fenkra_core::formato::UidDoc,
    pub name: String,
    next_id: u64,
    pub sheets: Vec<Sheet>,
    pub views: Vec<View>,
    #[serde(default)]
    pub dims: Vec<Dim>,
    #[serde(default)]
    pub notes: Vec<Note>,
    #[serde(default)]
    pub tables: Vec<Table>,
    /// marcas de centro associativas (B294)
    #[serde(default)]
    pub centers: Vec<centros::MarcaCentro>,
    /// vistas que escondem todas as suas marcas de centro
    #[serde(default)]
    pub centros_ocultos: Vec<Id>,
    #[serde(default)]
    pub title: TitleBlock,
    /// altura do texto das cotas (mm) e casas decimais
    #[serde(default = "size35")]
    pub text_height: f64,
    /// B599: espessura das linhas sem estilo próprio; desenho antigo abre como médio
    #[serde(default)]
    pub conjunto_linhas: conjunto_linhas::ConjuntoLinhas,
    #[serde(default = "one")]
    pub decimals: u8,
    /// método de projeção das vistas (1º ou 3º diedro)
    #[serde(default)]
    pub projection: novo::Projecao,
    /// sketches na folha ou dentro das vistas (B352)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub esbocos: Vec<esboco::EsbocoDesenho>,
    /// plano de inspeção (B117): balões numerados das características
    #[serde(default, skip_serializing_if = "is_default_inspecao")]
    pub inspecao: inspecao::OpcoesInspecao,
    /// modelos de folha usados pelas folhas (B512): editar um atualiza todas as folhas que o usam
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modelos: Vec<modelo_folha::ModeloFolha>,
    /// tabela de revisões do desenho (B512), da mais antiga para a mais nova
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub revisoes: Vec<modelo_folha::Revisao>,
    /// propriedades do próprio desenho (B512): completam os campos `{chave}` que a peça não tem
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub propriedades: Vec<(String, String)>,
    /// camadas do desenho (B607); vazio = desenho sem camadas, como antes
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub camadas: Vec<camadas::Camada>,
    /// objetos levados para outra camada
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub camada_do_item: Vec<(Id, String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub estados_camadas: Vec<camadas_desenho::EstadoCamadas>,
    /// nuvens de revisão
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nuvens: Vec<nuvem::Nuvem>,
    /// esconde as nuvens de revisões anteriores
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub nuvens_so_correntes: bool,
    /// marca d'água enquanto o desenho não está liberado no projeto
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub marca_dagua: bool,
    /// conjuntos de saída salvos
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub saidas: Vec<saidas::ConjuntoSaida>,
}

fn is_default_inspecao(o: &inspecao::OpcoesInspecao) -> bool {
    *o == Default::default()
}

fn one() -> u8 {
    1
}

impl Drawing {
    pub fn new(name: &str, format: Format) -> Self {
        let mut d = Drawing {
            format_version: 1,
            uid: fenkra_core::formato::UidDoc::novo(),
            name: name.into(),
            next_id: 1,
            sheets: vec![],
            views: vec![],
            dims: vec![],
            notes: vec![],
            tables: vec![],
            centers: vec![],
            centros_ocultos: vec![],
            title: TitleBlock::default(),
            text_height: 3.5,
            conjunto_linhas: conjunto_linhas::ConjuntoLinhas::Fino,
            decimals: 1,
            projection: novo::Projecao::Primeiro,
            esbocos: vec![],
            inspecao: Default::default(),
            modelos: vec![],
            revisoes: vec![],
            propriedades: vec![],
            camadas: vec![],
            camada_do_item: vec![],
            estados_camadas: vec![],
            nuvens: vec![],
            nuvens_so_correntes: false,
            marca_dagua: false,
            saidas: vec![],
        };
        d.add_sheet(format);
        d
    }

    /// Os próximos ids partem de `from`: desenho de rascunho das prévias, que nunca colide com ids
    /// do desenho real (o cache de projeções é por id).
    pub fn reserve_ids(&mut self, from: u64) {
        self.next_id = self.next_id.max(from);
    }

    pub fn alloc(&mut self) -> Id {
        let id = Id(self.next_id);
        self.next_id += 1;
        id
    }

    pub fn add_sheet(&mut self, format: Format) -> Id {
        let id = self.alloc();
        let n = self.sheets.len() + 1;
        self.sheets.push(Sheet { id, name: format!("Folha {n}"), format, portrait: false, zones: true, modelo: None });
        id
    }

    pub fn sheet(&self, id: Id) -> Option<&Sheet> {
        self.sheets.iter().find(|s| s.id == id)
    }

    /// Folha nova igual à `de`: mesmo formato, orientação, zoneamento e modelo de folha (B512).
    pub fn add_sheet_como(&mut self, de: Id) -> Id {
        let base = self.sheet(de).cloned();
        let id = self.add_sheet(base.as_ref().map_or(Format::A3, |s| s.format));
        if let (Some(b), Some(sh)) = (base, self.sheets.iter_mut().find(|s| s.id == id)) {
            sh.portrait = b.portrait;
            sh.zones = b.zones;
            sh.modelo = b.modelo;
        }
        id
    }

    /// Modelo de folha da folha (B512), se ela usa um.
    pub fn modelo_da_folha(&self, sh: &Sheet) -> Option<&modelo_folha::ModeloFolha> {
        let uid = sh.modelo.as_ref()?;
        self.modelos.iter().find(|m| &m.uid == uid)
    }

    pub fn modelo(&self, uid: &str) -> Option<&modelo_folha::ModeloFolha> {
        self.modelos.iter().find(|m| m.uid == uid)
    }

    pub fn modelo_mut(&mut self, uid: &str) -> Option<&mut modelo_folha::ModeloFolha> {
        self.modelos.iter_mut().find(|m| m.uid == uid)
    }

    /// Aplica o modelo à folha: o modelo entra no desenho (ou substitui o de mesmo `uid`) e a folha
    /// passa a usar o formato, a orientação, as margens e o bloco dele.
    pub fn aplicar_modelo(&mut self, folha: Id, m: modelo_folha::ModeloFolha) {
        let uid = m.uid.clone();
        if let Some(sh) = self.sheets.iter_mut().find(|s| s.id == folha) {
            sh.modelo = Some(uid);
        }
        self.atualizar_modelo(m);
        // o modelo que nenhuma folha usa mais sai do desenho
        let usados: Vec<String> = self.sheets.iter().filter_map(|s| s.modelo.clone()).collect();
        self.modelos.retain(|m| usados.contains(&m.uid));
    }

    /// Grava a versão nova do modelo no desenho e atualiza as folhas que o usam. Devolve quantas são.
    pub fn atualizar_modelo(&mut self, m: modelo_folha::ModeloFolha) -> usize {
        let uid = m.uid.clone();
        match self.modelos.iter_mut().find(|x| x.uid == uid) {
            Some(x) => *x = m,
            None => self.modelos.push(m),
        }
        self.sincronizar_folhas();
        self.sheets.iter().filter(|s| s.modelo.as_deref() == Some(uid.as_str())).count()
    }

    /// Folha volta à legenda pronta do desenho. O modelo sem nenhuma folha sai do desenho.
    pub fn tirar_modelo(&mut self, folha: Id) {
        if let Some(sh) = self.sheets.iter_mut().find(|s| s.id == folha) {
            sh.modelo = None;
        }
        let usados: Vec<String> = self.sheets.iter().filter_map(|s| s.modelo.clone()).collect();
        self.modelos.retain(|m| usados.contains(&m.uid));
    }

    /// Formato, orientação e zoneamento de cada folha seguem o modelo dela.
    pub fn sincronizar_folhas(&mut self) {
        for i in 0..self.sheets.len() {
            let Some(m) = self.sheets[i].modelo.as_ref().and_then(|u| self.modelos.iter().find(|m| &m.uid == u)) else { continue };
            let (f, r, z) = (m.formato, m.retrato, m.zonas);
            let sh = &mut self.sheets[i];
            sh.format = f;
            sh.portrait = r;
            sh.zones = z;
        }
    }

    /// Esboço novo, vazio, preso à folha ou à vista (B352).
    pub fn add_esboco(&mut self, dono: esboco::DonoEsboco) -> Id {
        let id = self.alloc();
        let n = self.esbocos.len() + 1;
        self.esbocos.push(esboco::EsbocoDesenho { id, nome: format!("Esboço {n}"), dono, dados: Default::default(), tipos: vec![], cotas: true });
        id
    }

    pub fn esboco_mut(&mut self, id: Id) -> Option<&mut esboco::EsbocoDesenho> {
        self.esbocos.iter_mut().find(|e| e.id == id)
    }

    pub fn view(&self, id: Id) -> Option<&View> {
        self.views.iter().find(|v| v.id == id)
    }

    pub fn add_view(&mut self, sheet: Id, source: Source, kind: ViewKind, pos: V2, scale: f64) -> Id {
        let id = self.alloc();
        let name = match &kind {
            ViewKind::Standard(d) | ViewKind::Projected { dir: d, .. } => d.label().to_string(),
            ViewKind::Section { label, .. } => format!("Corte {label}-{label}"),
            ViewKind::Detail { label, .. } => format!("Detalhe {label}"),
            ViewKind::Flat => "Planificada".into(),
            ViewKind::Schematic(_) => "Esquema cinemático".into(),
            ViewKind::Camera { .. } => "Vista da câmera".into(),
        };
        self.views.push(View { id, sheet, name, source, kind, pos, scale, hidden_lines: false, tangent_edges: true, label: true, render: Render::Arestas, color: None, line_width: 0., ann: Default::default(), hatch: HatchStyle::default(), corte: Default::default(), detalhe: Default::default(), aparencia: Default::default(), quebras: vec![], locais: vec![], aux: None, roscas: true });
        id
    }

    /// Três vistas (frente, superior, lateral esquerda — 1º diedro: a superior fica abaixo da
    /// frente e a lateral esquerda à direita) e a isométrica à direita da lateral. Folha com y
    /// para cima.
    pub fn add_standard_set(&mut self, sheet: Id, source: Source, center: V2, scale: f64, gap: f64) -> Vec<Id> {
        let f = self.add_view(sheet, source.clone(), ViewKind::Standard(Dir::Frente), center, scale);
        let (dir_sup, dir_lat) = self.projection.vistas_da_frente();
        let (ps, pl) = self.projection.posicoes();
        let t = self.add_view(sheet, source.clone(), ViewKind::Projected { parent: f, dir: dir_sup }, [center[0] + ps[0] * gap, center[1] + ps[1] * gap], scale);
        let l = self.add_view(sheet, source.clone(), ViewKind::Projected { parent: f, dir: dir_lat }, [center[0] + pl[0] * gap, center[1] + pl[1] * gap], scale);
        let i = self.add_view(sheet, source, ViewKind::Standard(Dir::Iso), [center[0] + 2. * gap, center[1]], scale);
        vec![f, t, l, i]
    }

    /// Apaga uma vista (com as filhas e as cotas), cota, nota ou tabela.
    pub fn delete(&mut self, id: Id) {
        let mut kill = vec![id];
        loop {
            let more: Vec<Id> = self
                .views
                .iter()
                .filter(|v| !kill.contains(&v.id))
                .filter(|v| match &v.kind {
                    ViewKind::Projected { parent, .. } | ViewKind::Section { parent, .. } | ViewKind::Detail { parent, .. } => kill.contains(parent),
                    _ => v.aux.as_ref().is_some_and(|a| kill.contains(&a.mae)),
                })
                .map(|v| v.id)
                .collect();
            if more.is_empty() {
                break;
            }
            kill.extend(more);
        }
        self.views.retain(|v| !kill.contains(&v.id));
        self.dims.retain(|d| !kill.contains(&d.id) && !kill.contains(&d.view));
        self.notes.retain(|n| n.id != id && !n.view.is_some_and(|v| kill.contains(&v)));
        self.tables.retain(|t| t.id != id);
        self.nuvens.retain(|n| n.id != id && n.sheet != id);
        self.centers.retain(|c| c.id != id && !kill.contains(&c.view));
        // o esboço da vista vai com ela
        self.esbocos.retain(|e| e.id != id && !matches!(e.dono, esboco::DonoEsboco::Vista(v) if kill.contains(&v)));
        if self.sheets.len() > 1 && self.sheets.iter().any(|s| s.id == id) {
            self.sheets.retain(|s| s.id != id);
            let first = self.sheets[0].id;
            for e in &mut self.esbocos {
                if e.dono == esboco::DonoEsboco::Folha(id) {
                    e.dono = esboco::DonoEsboco::Folha(first);
                }
            }
            for v in &mut self.views {
                if v.sheet == id {
                    v.sheet = first;
                }
            }
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Abre qualquer versão antiga pela cadeia de migração (B64).
    pub fn from_json(s: &str) -> Result<Self, String> {
        let p = fenkra_core::formato::preparar(fenkra_core::formato::Tipo::Desenho, s).map_err(|e| e.to_string())?;
        serde_json::from_value(p.valor).map_err(|e| e.to_string())
    }
    /// Gravado por um Fenkra mais novo: abrir somente para leitura.
    pub fn formato_futuro(&self) -> bool {
        self.format_version > fenkra_core::formato::Tipo::Desenho.versao_atual()
    }

    /// Texto de um número com as casas decimais do desenho (vírgula decimal).
    pub fn num(&self, v: f64) -> String {
        self.num_p(v, None)
    }

    /// Como `num`, com as casas da cota quando ela define as suas.
    pub fn num_p(&self, v: f64, precision: Option<u8>) -> String {
        let s = format!("{:.*}", precision.unwrap_or(self.decimals) as usize, v);
        let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
        s.replace('.', ",")
    }
}

/// Escala em texto (1:2, 2:1…).
pub fn scale_text(s: f64) -> String {
    if s >= 1. {
        format!("{}:1", trim(s))
    } else {
        format!("1:{}", trim(1. / s))
    }
}

fn trim(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').replace('.', ",")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::Models;

    #[test]
    fn desenho_ida_e_volta_json() {
        let mut d = Drawing::new("Teste", Format::A3);
        let s = d.sheets[0].id;
        let ids = d.add_standard_set(s, Source { path: "p.fkp".into(), display_state: String::new(), hidden: vec![] }, [120., 180.], 1., 90.);
        assert_eq!(ids.len(), 4);
        let d2 = Drawing::from_json(&d.to_json()).unwrap();
        assert_eq!(d, d2);
        // esquema cinemático de uma manivela (revolução na base fixa)
        use fenkra_montagem::kin::{JFrame, JRef, JointKind};
        use fenkra_montagem::{Assembly, NodeKind, Placement};
        let dir = std::env::temp_dir().join("fenkra_desenho_esquema");
        std::fs::create_dir_all(&dir).unwrap();
        let mut a = Assembly::new("Manivela");
        let b = a.add_component("Base", NodeKind::Part { path: "b.fkp".into() }, Placement::default(), None);
        a.node_mut(b).unwrap().fixed = true;
        let c = a.add_component("Braço", NodeKind::Part { path: "c.fkp".into() }, Placement::default(), None);
        let f = JFrame::from_axis([0.; 3], [0., -1., 0.]);
        a.add_joint(JointKind::Revolute, JRef { comp: b, frame: f }, JRef { comp: c, frame: f });
        std::fs::write(dir.join("m.fka"), a.to_json()).unwrap();
        let mut e = Drawing::new("Esquema", Format::A4);
        let sh = e.sheets[0].id;
        let v = e.add_view(sh, Source { path: "m.fka".into(), display_state: String::new(), hidden: vec![] }, ViewKind::Schematic(Dir::Frente), [100., 100.], 1.);
        let mut m = source::Models::new(Some(dir));
        let p = m.proj(&e, v);
        assert!(p.error.is_none(), "{:?}", p.error);
        assert!(p.lines.len() >= 3, "símbolo da junta + terra: {}", p.lines.len());
        // apagar a frente leva as projetadas junto
        d.delete(ids[0]);
        assert_eq!(d.views.len(), 1);
        assert_eq!(d.num(12.50), "12,5");
        assert_eq!(scale_text(0.5), "1:2");
        assert_eq!(scale_text(2.), "2:1");
    }

    #[test]
    fn hachura_de_um_quadrado() {
        let sq = vec![[0., 0.], [10., 0.], [10., 10.], [0., 10.]];
        let h = layout::hatch(&[sq], 2.);
        assert!(h.len() >= 6, "{}", h.len());
        for (a, b) in h {
            for p in [a, b] {
                assert!(p[0] > -1e-6 && p[0] < 10. + 1e-6 && p[1] > -1e-6 && p[1] < 10. + 1e-6);
            }
        }
        let c = source::clip_circle(&[[-10., 0.], [10., 0.]], [0., 0.], 5.);
        assert_eq!(c.len(), 1);
        assert!((c[0][0][0] + 5.).abs() < 1e-9 && (c[0][1][0] - 5.).abs() < 1e-9);
    }

    #[test]
    fn vistas_corte_detalhe_cotas_tabelas_e_exportacao() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let dir = std::env::temp_dir().join("fenkra_desenho_teste");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("placa.fkp"), fenkra_solidos::example_document().to_json()).unwrap();
        let src = Source { path: "placa.fkp".into(), display_state: String::new(), hidden: vec![] };
        let mut d = Drawing::new("Placa", Format::A3);
        let s = d.sheets[0].id;
        let ids = d.add_standard_set(s, src.clone(), [130., 190.], 1., 100.);
        let mut m = Models::new(Some(dir.clone()));
        let front = m.proj(&d, ids[0]);
        assert!(front.error.is_none(), "{:?}", front.error);
        assert!(front.lines.len() > 4, "frente com arestas");
        let top = m.proj(&d, ids[1]);
        assert!(!top.lines.is_empty());
        // frente e superior têm o mesmo centro em x (alinhadas)
        assert!((front.center[0] - top.center[0]).abs() < 1e-6);
        // corte horizontal no meio da frente: tem hachura
        let (lo, hi) = (front.lo, front.hi);
        let ym = (lo[1] + hi[1]) / 2.;
        let sec = d.add_view(s, src.clone(), ViewKind::Section { parent: ids[0], a: [lo[0] - 5., ym], b: [hi[0] + 5., ym], label: "A".into() }, [330., 100.], 1.);
        let ps = m.proj(&d, sec);
        assert!(ps.error.is_none(), "{:?}", ps.error);
        assert!(!ps.hatch.is_empty(), "corte sem hachura");
        let det = d.add_view(s, src.clone(), ViewKind::Detail { parent: ids[0], center: [lo[0], lo[1]], radius: 10., label: "B".into() }, [330., 240.], 2.);
        let pd = m.proj(&d, det);
        assert!(pd.lines.len() >= 2);
        // cota horizontal entre os cantos da frente = largura da placa
        let ax = front.axes.unwrap();
        let a1 = ax.unproject([lo[0], lo[1]]);
        let a2 = ax.unproject([hi[0], lo[1]]);
        let id = d.alloc();
        d.dims.push(Dim { id, view: ids[0], kind: DimKind::Horizontal, anchors: vec![a1, a2], offset: -8., text: String::new(), tol: String::new(), ..Default::default() });
        let v = d.view(ids[0]).unwrap().clone();
        let (val, _) = layout::dim_value(&d.dims[0], &v, &front).unwrap();
        assert!((val - (hi[0] - lo[0])).abs() < 1e-6);
        let nid = d.alloc();
        d.notes.push(Note { id: nid, sheet: s, kind: NoteKind::Balloon, pos: [250., 260.], leader: Some([200., 220.]), text: "1".into(), size: 3.5, weld: None, ..Default::default() });
        let tid = d.alloc();
        d.tables.push(Table { id: tid, sheet: s, kind: TableKind::Holes, source: src.clone(), pos: [25., 120.], level: Default::default(), cfg: Default::default() });
        let tid2 = d.alloc();
        d.tables.push(Table { id: tid2, sheet: s, kind: TableKind::Bom, source: src, pos: [25., 60.], level: Default::default(), cfg: Default::default() });
        let t = m.table(&d.tables[1], &d);
        assert_eq!(t.rows.len(), 1);
        // GD&T presa à vista, referência, nota com moldura e cota com texto solto
        let a3 = ax.unproject([hi[0] - 5., hi[1]]);
        let gid = d.alloc();
        d.notes.push(Note { id: gid, sheet: s, kind: NoteKind::Gdt, pos: [200., 280.], leader: None, gdt: Some(DwgGdt::default()), view: Some(ids[0]), anchor3: Some(a3), ..Default::default() });
        let fid = d.alloc();
        let style = fenkra_core::pmi::PmiStyle { frame: fenkra_core::pmi::PmiFrame::Losango, frame_dash: 1, angle: 30., bold: true, color: Some([200, 0, 0]), ..Default::default() };
        d.notes.push(Note { id: fid, sheet: s, kind: NoteKind::Text, pos: [60., 40.], text: "NOTA".into(), style, ..Default::default() });
        d.dims[0].text_pos = Some([0., 12.]);
        d.dims[0].arrows = 2;
        let items = layout::sheet(&d, s, &mut m);
        assert!(items.len() > 50);
        // planificada de chapa com uma aba: linha de dobra (centro) e o rótulo
        {
            let mut cd = fenkra_core::Document::new("chapa");
            cd.sheet = Some(fenkra_core::SheetParams::default());
            let mut data = fenkra_core::SketchData::default();
            let mut n = 9_000_000u64;
            let mut al = || {
                n += 1;
                Id(n)
            };
            data.add_rect(&mut al, [0., 0.], [100., 50.], false);
            let sk = cd.add_feature(fenkra_core::FeatureKind::Sketch(fenkra_core::Sketch { plane: fenkra_core::PlaneRef::Origin(fenkra_core::OriginPlane::XY), data }));
            cd.add_feature(fenkra_core::FeatureKind::SmWall(fenkra_core::SmWall { sketch: sk, reverse: false, offset: String::new(), mid: false, surface: None }));
            cd.add_feature(fenkra_core::FeatureKind::SmFlange(fenkra_core::SmFlange { edge: [100., 25., 2.], length: "20".into(), angle: "90".into(), radius: None, off1: "0".into(), off2: "0".into(), flip: false, relief: None, relief_kind: 0, side: 0, miter: false, min_gap: true, edge_key: None }));
            std::fs::write(dir.join("chapa.fkp"), cd.to_json()).unwrap();
            let fv = d.add_view(s, Source { path: "chapa.fkp".into(), display_state: String::new(), hidden: vec![] }, ViewKind::Flat, [200., 60.], 1.);
            let pf = m.proj(&d, fv);
            assert!(pf.error.is_none(), "{:?}", pf.error);
            assert!(pf.lines.iter().any(|l| l.1 == 5), "linha de dobra na planificada");
            assert_eq!(pf.labels.len(), 1);
            assert!(pf.labels[0].1.contains("90°"), "{}", pf.labels[0].1);
        }
        // a chamada da GD&T termina na aresta projetada
        let tip = layout::to_sheet(d.view(ids[0]).unwrap(), &front, ax.project(a3));
        assert!(items.iter().any(|i| i.owner == Some(gid) && matches!(&i.prim, layout::Prim::Fill { pts } if pts.iter().any(|p| (p[0] - tip[0]).abs() < 1e-6 && (p[1] - tip[1]).abs() < 1e-6))), "ponta da GD&T fora da aresta");
        // nota: moldura tracejada (vários traços), texto girado em negrito e vermelho
        let nf: Vec<&layout::Item> = items.iter().filter(|i| i.owner == Some(fid)).collect();
        assert!(nf.iter().filter(|i| matches!(i.prim, layout::Prim::Line { .. })).count() > 4);
        assert!(nf.iter().any(|i| i.bold && i.color == Some([200, 0, 0]) && matches!(&i.prim, layout::Prim::Text { angle, .. } if (angle - 30.).abs() < 1e-9)));
        // vista sombreada tem triângulos cinza
        let iso = ids[3];
        d.views.iter_mut().find(|v| v.id == iso).unwrap().render = Render::SombreadoArestas;
        let items2 = layout::sheet(&d, s, &mut m);
        assert!(items2.iter().filter(|i| i.owner == Some(iso) && matches!(i.prim, layout::Prim::Fill { .. }) && i.color.is_some()).count() > 10);
        assert!(items.iter().any(|i| matches!(&i.prim, layout::Prim::Text { text, .. } if text.starts_with("CORTE A-A"))));
        let p = dir.join("placa.pdf");
        export::save(&d, s, &mut m, p.to_str().unwrap()).unwrap();
        let bytes = std::fs::read(&p).unwrap();
        assert!(bytes.starts_with(b"%PDF-1.4") && bytes.ends_with(b"%%EOF\n"));
        let sv = dir.join("placa.svg");
        export::save(&d, s, &mut m, sv.to_str().unwrap()).unwrap();
        assert!(std::fs::read_to_string(&sv).unwrap().contains("<polyline"));
        let dx = dir.join("placa.dxf");
        export::save(&d, s, &mut m, dx.to_str().unwrap()).unwrap();
        let txt = std::fs::read_to_string(&dx).unwrap();
        assert!(txt.contains("LINE") && txt.trim_end().ends_with("EOF"));
        // R2000 com entidades de verdade: o furo volta a ser círculo, a seta é hachura, o texto é MTEXT
        let lido = fenkra_dxf::ler(txt.as_bytes()).unwrap();
        assert_eq!((lido.versao.as_str(), lido.unidade), ("AC1015", fenkra_dxf::Unidade::Milimetro));
        assert!(lido.ignorados.is_empty(), "{:?}", lido.ignorados);
        let conta = |f: &dyn Fn(&fenkra_dxf::Entidade) -> bool| lido.itens.iter().filter(|i| f(&i.entidade)).count();
        use fenkra_dxf::Entidade as E;
        assert!(conta(&|e| matches!(e, E::Circulo { .. })) > 0, "nenhum CIRCLE");
        assert!(conta(&|e| matches!(e, E::Hachura { .. })) > 0, "nenhum HATCH");
        assert!(conta(&|e| matches!(e, E::Texto { .. })) > 0, "nenhum MTEXT");
        assert!(lido.itens.iter().any(|i| matches!(&i.entidade, E::Texto { texto, .. } if texto.starts_with("CORTE A-A"))));
        assert!(lido.camadas.iter().any(|c| c.nome == "OCULTA" && c.tipo_linha == "HIDDEN"));
    }

    #[test]
    fn tabela_de_dobras_do_tubo_traz_modo_raio_e_desenvolvido() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        use fenkra_core::{BendMode, CornerMode, CurveRef, FeatureKind, PointRef, RefKind, SectionKind, StructJoint, StructMember, TubeBend};
        let s = |x: &str| x.to_string();
        // L de tubo redondo 50 x 3, duas pernas de 300, raio de centro 100: barra reta de 557,08 mm
        let mut doc = fenkra_core::Document::new("Tubo");
        let mut paths = vec![];
        for (a, b) in [([0., 0., 0.], [300., 0., 0.]), ([300., 0., 0.], [300., 300., 0.])] {
            let l = doc.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(a), b: PointRef::Fixed(b), start: s("0"), end: s("0") });
            paths.push(CurveRef::Ref(l));
        }
        let f = doc.add_feature(FeatureKind::StructMember(StructMember {
            paths,
            family: s("Tubo redondo"),
            designation: s("50x3"),
            kind: SectionKind::TuboRedondo,
            dims: vec![s("50"), s("3")],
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
        if let Some(FeatureKind::StructMember(m)) = doc.feature_mut(f).map(|x| &mut x.kind) {
            m.joints.push(StructJoint { mine: 1, other: f, other_path: 0, mode: CornerMode::Dobra, first: false, gap: None, bend: Some(TubeBend { mode: BendMode::Dobradeira, radius: s("100"), ..Default::default() }) , fit: None });
        }
        let dir = std::env::temp_dir().join("fenkra_desenho_tubo_dobrado");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("tubo.fkp"), doc.to_json()).unwrap();
        let src = Source { path: "tubo.fkp".into(), display_state: String::new(), hidden: vec![] };
        let mut d = Drawing::new("Tubo", Format::A3);
        let sheet = d.sheets[0].id;
        let tid = d.alloc();
        d.tables.push(Table { id: tid, sheet, kind: TableKind::Bends, source: src.clone(), pos: [20., 100.], level: Default::default(), cfg: Default::default() });
        let mut m = Models::new(Some(dir.clone()));
        let t = m.table(&d.tables[0], &d);
        assert_eq!(t.headers[1], "Tubo");
        assert_eq!(t.rows.len(), 1, "{:?}", t.rows);
        let r = &t.rows[0];
        assert_eq!(r[2], "Dobradeira");
        // B575: avanço reto antes da dobra (300 - tangente 100) e rotação do plano (a primeira é a referência)
        assert_eq!(t.headers[3], "Avanço");
        assert_eq!(r[3], d.num(200.));
        assert_eq!(r[4], format!("{}°", d.num(0.)));
        assert_eq!(r[5], format!("{}°", d.num(90.)));
        assert_eq!(r[6], d.num(100.));
        assert_eq!(r[7], format!("{}; {}; {}", d.num(300.), d.num(0.), d.num(0.)), "ponto de dobra");
        // a dobra começa a 200 mm da ponta, termina em 357,08 e a barra reta tem 557,08 mm
        assert_eq!(r[8], d.num(200.));
        assert_eq!(r[9], d.num(357.08));
        assert_eq!(r[10], d.num(557.08));
        // a lista de corte da mesma peça traz a barra pelo desenvolvido
        d.tables.push(Table { id: tid, sheet, kind: TableKind::CutList, source: src, pos: [20., 100.], level: Default::default(), cfg: Default::default() });
        let c = m.table(&d.tables[1], &d);
        assert_eq!(c.rows.len(), 1);
        assert_eq!(c.rows[0][2], d.num(557.1));
    }

    #[test]
    fn lista_de_corte_usa_o_numero_do_item_da_estrutura() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        use fenkra_core::{CornerMode, CurveRef, FeatureKind, PointRef, RefKind, SectionKind, StructMember};
        let s = |x: &str| x.to_string();
        // retângulo 400 x 300 de tubo quadrado: dois grupos (300 e 400)
        let mut doc = fenkra_core::Document::new("Quadro");
        let pts = [[0., 0., 0.], [400., 0., 0.], [400., 300., 0.], [0., 300., 0.]];
        let mut paths = vec![];
        for i in 0..4 {
            let l = doc.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(pts[i]), b: PointRef::Fixed(pts[(i + 1) % 4]), start: s("0"), end: s("0") });
            paths.push(CurveRef::Ref(l));
        }
        doc.add_feature(FeatureKind::StructMember(StructMember {
            paths,
            family: s("Tubo quadrado"),
            designation: s("40x3"),
            kind: SectionKind::TuboQuadrado,
            dims: vec![s("40"), s("3")],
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
        let dir = std::env::temp_dir().join("fenkra_desenho_corte_item");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("quadro.fkp"), doc.to_json()).unwrap();
        let src = Source { path: "quadro.fkp".into(), display_state: String::new(), hidden: vec![] };
        let mut d = Drawing::new("Quadro", Format::A3);
        let sheet = d.sheets[0].id;
        let tid = d.alloc();
        d.tables.push(Table { id: tid, sheet, kind: TableKind::CutList, source: src, pos: [20., 100.], level: Default::default(), cfg: Default::default() });
        let mut m = Models::new(Some(dir));
        let t = m.table(&d.tables[0], &d);

        // cada linha leva o número do grupo (o mesmo de structural_groups) e o comprimento dele
        let grupos = fenkra_solidos::structural_groups(&doc);
        assert_eq!(grupos.len(), 2);
        assert_eq!(t.rows.len(), 2);
        for r in &t.rows {
            let item: usize = r[0].parse().unwrap();
            let g = grupos.iter().find(|g| g.item == item).unwrap_or_else(|| panic!("item {item} sem grupo"));
            assert_eq!(r[2], d.num(g.signature.length_mm()), "comprimento do item {item}");
        }

        // os balões ancoram no centro do primeiro membro de cada item
        let centros = fenkra_solidos::item_centers(&doc);
        assert_eq!(centros.iter().map(|c| c.0).collect::<Vec<_>>(), vec![1, 2]);
        let c1 = centros[0].1;
        assert!((c1[1] - 150.).abs() < 1., "item 1 (L=300) no meio do lado: {c1:?}");
    }
    #[test]
    fn hachura_com_angulo_passo_e_alternancia_por_peca() {
        let sq = vec![[0., 0.], [10., 0.], [10., 10.], [0., 10.]];
        // 0° = linhas horizontais (y constante); 90° = verticais; passo 2 mm cobre ~5 linhas
        let h0 = layout::hatch_at(&[sq.clone()], 2., 0.);
        assert!((4..=6).contains(&h0.len()), "{}", h0.len());
        assert!(h0.iter().all(|(a, b)| (a[1] - b[1]).abs() < 1e-9));
        let h90 = layout::hatch_at(&[sq.clone()], 2., 90.);
        assert!(h90.iter().all(|(a, b)| (a[0] - b[0]).abs() < 1e-9));
        // passo menor, mais linhas
        assert!(layout::hatch_at(&[sq.clone()], 1., 0.).len() > h0.len() * 3 / 2);
        // o padrão continua sendo 45° e 2,5 mm
        let st = HatchStyle::default();
        assert_eq!((st.angle(), st.step(), st.custom()), (45., 2.5, false));
        // peças vizinhas alternam 90°; a terceira afina o passo
        let (a0, s0) = st.for_group(0);
        let (a1, s1) = st.for_group(1);
        let (_, s2) = st.for_group(2);
        assert_eq!(a1 - a0, 90.);
        assert_eq!(s0, s1);
        assert!(s2 < s0);
        // sem alternância, todas iguais; voltar ao padrão limpa as edições
        let mut fixo = HatchStyle { angle: Some(30.), alternate: false, ..Default::default() };
        assert_eq!(fixo.for_group(1), (30., 2.5));
        assert!(fixo.custom());
        fixo.reset();
        assert!(!fixo.custom());
        // dois grupos numa vista: cada um com seu ângulo
        let mut d = Drawing::new("H", Format::A4);
        let s = d.sheets[0].id;
        let v = d.add_view(s, Source { path: "x.fkp".into(), display_state: String::new(), hidden: vec![] }, ViewKind::Standard(Dir::Frente), [0., 0.], 1.);
        let outro: Vec<V2> = sq.iter().map(|p| [p[0] + 20., p[1]]).collect();
        let segs = layout::view_hatch(d.view(v).unwrap(), &[sq, outro], &[0, 1]);
        let dir = |a: V2, b: V2| ((b[1] - a[1]).atan2(b[0] - a[0]).to_degrees().rem_euclid(180.)).round();
        let angs: std::collections::BTreeSet<i64> = segs.iter().map(|(a, b)| dir(*a, *b) as i64).collect();
        assert_eq!(angs, [45, 135].into_iter().collect(), "grupos 0 e 1 a 45° e 135°");
    }

    #[test]
    fn hachura_antiga_sem_campo_abre_com_o_padrao() {
        let mut d = Drawing::new("Velho", Format::A4);
        let s = d.sheets[0].id;
        d.add_view(s, Source { path: "x.fkp".into(), display_state: String::new(), hidden: vec![] }, ViewKind::Flat, [0., 0.], 1.);
        let mut j: serde_json::Value = serde_json::from_str(&d.to_json()).unwrap();
        j["views"][0].as_object_mut().unwrap().remove("hatch");
        let d2 = Drawing::from_json(&j.to_string()).unwrap();
        assert_eq!(d2.views[0].hatch, HatchStyle::default());
    }

    #[test]
    fn estado_da_vista_atualizada_desatualizada_e_erro() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let dir = std::env::temp_dir().join("fenkra_desenho_estado");
        std::fs::create_dir_all(&dir).unwrap();
        let arq = dir.join("peca.fkp");
        std::fs::write(&arq, fenkra_solidos::example_document().to_json()).unwrap();
        let src = Source { path: "peca.fkp".into(), display_state: String::new(), hidden: vec![] };
        let mut d = Drawing::new("Estado", Format::A3);
        let s = d.sheets[0].id;
        let ids = d.add_standard_set(s, src, [130., 190.], 1., 100.);
        let mut m = Models::new(Some(dir.clone()));
        assert_eq!(m.view_state(&d, ids[0]), ViewState::Atualizada);
        // a origem muda no disco: a vista e as projetadas dela ficam desatualizadas até recarregar
        let lido = std::fs::metadata(&arq).and_then(|x| x.modified()).unwrap();
        let f = std::fs::OpenOptions::new().write(true).open(&arq).unwrap();
        f.set_modified(lido + std::time::Duration::from_secs(5)).unwrap();
        drop(f);
        assert_eq!(m.view_state(&d, ids[0]), ViewState::Desatualizada);
        assert_eq!(m.view_state(&d, ids[1]), ViewState::Desatualizada, "a projetada herda da mãe");
        assert!(m.refresh());
        assert_eq!(m.view_state(&d, ids[0]), ViewState::Atualizada);
        // origem apagada: erro (e as projetadas, que dependem dela, também)
        std::fs::remove_file(&arq).unwrap();
        m.refresh();
        assert_eq!(m.view_state(&d, ids[0]), ViewState::Erro);
        assert_eq!(m.view_state(&d, ids[1]), ViewState::Erro);
    }
    #[test]
    fn ancora_quebrada_fica_em_alerta_e_a_reatribuicao_devolve_o_valor() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let dir = std::env::temp_dir().join("fenkra_desenho_ancora");
        std::fs::create_dir_all(&dir).unwrap();
        let arq = dir.join("placa.fkp");
        std::fs::write(&arq, fenkra_solidos::example_document().to_json()).unwrap();
        let src = Source { path: "placa.fkp".into(), display_state: String::new(), hidden: vec![] };
        let mut d = Drawing::new("Ancora", Format::A3);
        let s = d.sheets[0].id;
        let v = d.add_view(s, src, ViewKind::Standard(Dir::Frente), [150., 150.], 1.);
        let mut m = Models::new(Some(dir));
        let front = m.proj(&d, v);
        let ax = front.axes.unwrap();
        let (lo, hi) = (front.lo, front.hi);
        // a placa tem filete de 1 mm: os vértices da base ficam 1 mm para dentro das pontas
        let largura = hi[0] - lo[0] - 2.;
        let id = d.alloc();
        d.dims.push(Dim { id, view: v, kind: DimKind::Horizontal, anchors: vec![ax.unproject([lo[0] + 1., lo[1]]), ax.unproject([hi[0] - 1., lo[1]])], offset: -8., ..Default::default() });
        // com a peça como foi cotada, nada em alerta
        assert_eq!(layout::dim_anchors_ok(&d.dims[0], &front), vec![true, true]);
        assert!(layout::sheet(&d, s, &mut m).iter().filter(|i| i.owner == Some(id)).all(|i| !i.alert));
        let valor = |d: &Drawing, p: &source::Proj| layout::dim_value(&d.dims[0], d.view(v).unwrap(), p).unwrap().0;
        assert!((valor(&d, &front) - largura).abs() < 1e-6);

        // a peça cresce (parâmetro L 120 → 150): as duas pontas da cota deixam de existir
        let mut doc = fenkra_solidos::example_document();
        doc.params.iter_mut().find(|p| p.name == "L").unwrap().expr = "150".into();
        std::fs::write(&arq, doc.to_json()).unwrap();
        let lido = std::fs::metadata(&arq).and_then(|x| x.modified()).unwrap();
        let f = std::fs::OpenOptions::new().write(true).open(&arq).unwrap();
        f.set_modified(lido + std::time::Duration::from_secs(5)).unwrap();
        drop(f);
        assert!(m.refresh());
        let nova = m.proj(&d, v);
        let nova_largura = nova.hi[0] - nova.lo[0];
        assert!((nova_largura - 150.).abs() < 1e-6, "a peça tem 150 de largura: {nova_largura}");
        assert_eq!(layout::dim_anchors_ok(&d.dims[0], &nova), vec![false, false]);
        assert!(layout::sheet(&d, s, &mut m).iter().filter(|i| i.owner == Some(id)).any(|i| i.alert), "a cota quebrada vai em alerta");
        // a cota continua mostrando o valor antigo: 120
        assert!((valor(&d, &nova) - largura).abs() < 1e-6);

        // reatribuição por clique: a vista acende os vértices candidatos e o clique escolhe um
        let cands = layout::nearest_candidates(&nova, lo, 40);
        let esq = [nova.lo[0] + 1., nova.lo[1]];
        let dir_ = [nova.hi[0] - 1., nova.lo[1]];
        for alvo in [esq, dir_] {
            assert!(cands.iter().any(|c| (c[0] - alvo[0]).abs() < 1e-6 && (c[1] - alvo[1]).abs() < 1e-6), "o canto {alvo:?} é candidato");
        }
        assert!(layout::reassign_dim_anchor(&mut d, id, 0, esq, &nova));
        assert!(layout::reassign_dim_anchor(&mut d, id, 1, dir_, &nova));
        assert_eq!(layout::dim_anchors_ok(&d.dims[0], &nova), vec![true, true]);
        assert!((valor(&d, &nova) - 148.).abs() < 1e-6, "valor depois de reatribuir: {}", valor(&d, &nova));
        assert!(layout::sheet(&d, s, &mut m).iter().filter(|i| i.owner == Some(id)).all(|i| !i.alert));
        // anchor fora do alcance: índice inexistente não faz nada
        assert!(!layout::reassign_dim_anchor(&mut d, id, 5, esq, &nova));
    }

    #[test]
    fn cota_com_precisao_e_tolerancia_tipadas() {
        let d = Drawing::new("T", Format::A4);
        let mut dm = Dim { id: Id(1), view: Id(2), kind: DimKind::Horizontal, ..Default::default() };
        // texto com o marcador do valor medido e as casas do desenho (1)
        dm.text = "2x <> passante".into();
        assert_eq!(layout::dim_text(&d, &dm, 12.34), "2x 12,3 passante");
        // precisão própria da cota
        dm.precision = Some(3);
        assert_eq!(layout::dim_text(&d, &dm, 12.3456), "2x 12,346 passante");
        dm.text.clear();
        dm.precision = Some(2);
        dm.tol_mode = TolMode::Simetrica;
        dm.tol_a = 0.05;
        assert_eq!(layout::dim_text(&d, &dm, 10.), "10 ±0,05");
        dm.tol_mode = TolMode::Bilateral;
        dm.tol_a = 0.1;
        dm.tol_b = 0.;
        assert_eq!(layout::dim_text(&d, &dm, 10.), "10 +0,1/-0");
        // texto livre continua valendo (H7, +0,1/0…)
        dm.tol_mode = TolMode::Livre;
        dm.tol = "H7".into();
        assert_eq!(layout::dim_text(&d, &dm, 10.), "10 H7");
        // arquivo antigo (sem os campos novos) abre como texto livre
        let j = serde_json::to_value(&dm).unwrap();
        let mut j = j.as_object().unwrap().clone();
        for k in ["loose", "precision", "tol_mode", "tol_a", "tol_b"] {
            j.remove(k);
        }
        let velho: Dim = serde_json::from_value(serde_json::Value::Object(j)).unwrap();
        assert_eq!((velho.tol_mode, velho.precision, velho.loose), (TolMode::Livre, None, false));
    }
}
