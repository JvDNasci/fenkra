// SPDX-License-Identifier: LGPL-2.1-or-later
//! Esquema aberto de árvore paramétrica (B266): a receita da peça, e não o corpo, em JSON documentado.
//!
//! O formato é uma tradução, não uma cópia do `.fkp`. O `.fkp` muda junto com o programa e usa ids
//! internos; este é pequeno, com nomes próprios e ids em texto, para que um script de fora consiga
//! escrevê-lo só com a especificação em `docs/formatos/arvore.md`. Referência a face e aresta vai por
//! ponto no espaço: a numeração de faces de outro programa não significa nada aqui, e a leitura
//! reancora pela geometria (ADR 0010).
//!
//! A versão segue a cadeia do B64 ([`fenkra_core::formato::Tipo::Arvore`]). O esquema publicado é o
//! mesmo que a leitura usa para validar, então os dois não têm como divergir.

mod esquema;
mod exportar;
mod importar;
mod ler;
mod montagem;
mod reancorar;
mod recurso;

pub use esquema::{numeros_em_texto, validar, ErroEsquema};
pub use exportar::{exportar_peca, nome_da_secao, Exportado, Fora};
pub use ler::{ler_peca, ler_peca_com, ler_texto, seguir_mudanca, Remontada};
pub(crate) use montagem::nome_de_arquivo;
pub use montagem::{exportar_montagem, gravar_em_pasta, remontar, Conjunto};
pub use recurso::{DefinicaoRecurso, Entrada, PedidoEntrada, PublicadoRecurso, TipoEntrada, FORMATO_RECURSO, VERSAO_RECURSO};
pub use reancorar::{atualizar_pontos, reancorar, reancorar_com, seguir, Reancoragem};

pub(crate) use importar::importar;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Valor de `formato` no topo do arquivo.
pub const NOME_FORMATO: &str = "fenkra-arvore";
/// Esquema JSON da versão atual, o mesmo publicado na documentação.
pub const ESQUEMA: &str = include_str!("../../esquema/arvore-v1.schema.json");

fn falso(v: &bool) -> bool {
    !*v
}

fn centro_zero(c: &[f64; 3]) -> bool {
    *c == [0.; 3]
}

fn zero() -> String {
    "0".into()
}

/// Arquivo inteiro: uma ou mais peças e, se houver, a estrutura de montagem.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Arquivo {
    pub formato: String,
    pub format_version: u32,
    /// quem gravou (texto livre)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub gerador: String,
    pub unidades: String,
    pub pecas: Vec<Peca>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub montagem: Option<Montagem>,
    /// o que o gravador não conseguiu levar: a árvore do arquivo é incompleta
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fora: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Peca {
    pub id: String,
    pub nome: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parametros: Vec<Parametro>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corpos: Vec<Corpo>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub referencias: Vec<Referencia>,
    pub arvore: Vec<Item>,
    /// quantos itens da árvore estão ativos (marcador da linha do tempo); ausente = todos
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ativos: Option<usize>,
    /// parâmetros de chapa metálica: ausente, a peça não é de chapa (B420)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chapa: Option<Chapa>,
    /// recursos de usuário postos na peça (B496): o que cada um criou, para atualizar depois
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recursos: Vec<InstanciaRecurso>,
}

/// Uma inserção de um recurso de usuário. Os itens que ela criou são itens comuns da árvore; isto só
/// guarda de onde vieram e com que entradas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InstanciaRecurso {
    pub id: String,
    /// arquivo da definição, relativo à pasta do projeto
    pub recurso: String,
    /// impressão da definição usada: diferente da de agora, a inserção está desatualizada
    pub definicao: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub entradas: BTreeMap<String, serde_json::Value>,
    /// valores escolhidos; o que falta segue o padrão da definição
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub valores: BTreeMap<String, String>,
    /// expressão gravada em cada parâmetro publicado: quem a mudou na peça não perde a mudança
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub escritos: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub itens: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub referencias: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parametros: Vec<String>,
}

/// Compensação da dobra na planificação.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetodoDobra {
    #[default]
    FatorK,
    /// dedução de dobra a 90°
    Deducao,
    /// tolerância de dobra a 90°
    Tolerancia,
}

/// Forma do alívio de dobra.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormaAlivio {
    #[default]
    Retangular,
    Redondo,
    Rasgo,
}

fn e_padrao<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

fn um() -> String {
    "1".into()
}

fn e_um(s: &str) -> bool {
    s.trim() == "1"
}

fn e_zero(s: &str) -> bool {
    s.trim().is_empty() || s.trim() == "0"
}

/// Parâmetros globais da chapa. Os valores são os efetivos: estilo de chapa não vai para o arquivo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chapa {
    pub espessura: String,
    /// raio interno de dobra padrão
    pub raio: String,
    pub fator_k: String,
    #[serde(default, skip_serializing_if = "falso")]
    pub planificada: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub material: String,
    #[serde(default, skip_serializing_if = "e_padrao")]
    pub metodo: MetodoDobra,
    /// dedução ou tolerância a 90°, quando o método não é o fator K
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub compensacao: String,
    /// largura padrão do alívio de dobra
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub alivio: String,
    #[serde(default, skip_serializing_if = "e_padrao")]
    pub alivio_forma: FormaAlivio,
    /// tamanho padrão do alívio de canto
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub canto: String,
}

/// Lado do material na aba.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LadoAba {
    /// a dobra começa na aresta
    #[default]
    DobraFora,
    MaterialFora,
    MaterialDentro,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormaBainha {
    /// fechada, ou aberta pela folga
    #[default]
    Fechada,
    Gota,
    Enrolada,
}

/// Como as duas abas se encontram no canto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EncontroCanto {
    /// as duas pontas se encontram numa diagonal
    #[default]
    Topo,
    /// a primeira aba cobre a ponta da segunda
    Sobreposto,
    /// a segunda aba cobre a ponta da primeira
    Sob,
    /// nenhuma avança: só o alívio
    Aberto,
}

/// Alívio feito junto com o fechamento do canto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlivioDoCanto {
    #[default]
    Nenhum,
    Redondo,
    Quadrado,
    Rasgo,
}

/// Forma do alívio de canto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormaAlivioCanto {
    #[default]
    Redondo,
    Quadrado,
    Gota,
    Aeronautico,
    Rasgo,
}

/// O que a linha da dobra marca na zona dobrada.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PosicaoDobra {
    #[default]
    Centro,
    Inicio,
    Fim,
    VerticeExterno,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Secao {
    TuboQuadrado,
    TuboRetangular,
    TuboRedondo,
    PerfilI,
    PerfilU,
    Cantoneira,
    BarraChata,
    BarraRedonda,
    BarraQuadrada,
    PerfilT,
    PerfilUe,
    PerfilZe,
    PerfilRanhurado,
}

/// Canto entre membros. A dobra de tubo no nó depende de regras por canto e fica fora da versão 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Canto {
    Nenhum,
    #[default]
    MeiaEsquadria,
    Aparar,
    Encaixe,
}

/// Linha guia de um membro estrutural.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Curva {
    Origem(EixoOrigem),
    Referencia { referencia: String },
    DeEsboco { esboco: String, curva: String },
    /// polilinha fixa, sem seguir o modelo
    Pontos { pontos: Vec<[f64; 3]> },
}

/// Membro estrutural: um perfil ao longo de cada linha guia.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Membro {
    pub caminhos: Vec<Curva>,
    pub secao: Secao,
    /// cotas da seção, na ordem da tabela da especificação
    pub cotas: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub familia: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub designacao: String,
    /// 0 centro, 1 a 8 a caixa da seção, 9 centróide
    #[serde(default, skip_serializing_if = "e_padrao")]
    pub ancoragem: u8,
    #[serde(default = "zero", skip_serializing_if = "e_zero")]
    pub angulo: String,
    #[serde(default = "zero", skip_serializing_if = "e_zero")]
    pub deslocamento_x: String,
    #[serde(default = "zero", skip_serializing_if = "e_zero")]
    pub deslocamento_y: String,
    #[serde(default = "zero", skip_serializing_if = "e_zero")]
    pub prolongamento1: String,
    #[serde(default = "zero", skip_serializing_if = "e_zero")]
    pub prolongamento2: String,
    #[serde(default, skip_serializing_if = "e_padrao")]
    pub canto: Canto,
    #[serde(default = "zero", skip_serializing_if = "e_zero")]
    pub folga: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub material: String,
    #[serde(default, skip_serializing_if = "falso")]
    pub espelhar: bool,
    /// B574: opções do encaixe e ordem de montagem
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encaixe: Option<fenkra_core::FitOptions>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LadoPlaca {
    #[default]
    Externo,
    Interno,
}

/// Como a sobra da placa é dada: milímetros ou múltiplo da parede do perfil.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SobraEm {
    #[default]
    Mm,
    Parede,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FurosPlaca {
    pub diametro: String,
    /// do centro do furo à borda da placa
    pub borda: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormatoCordao {
    #[default]
    Plano,
    Convexo,
    Concavo,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LadoReforco {
    #[default]
    DoisLados,
    Interno,
    Externo,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PosicaoReforco {
    Inicio,
    #[default]
    Meio,
    Fim,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeticaoReforco {
    #[default]
    Nenhuma,
    Quantidade,
    Espacamento,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grandeza {
    Comprimento,
    Angulo,
    Numero,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Parametro {
    pub nome: String,
    pub expressao: String,
    pub grandeza: Grandeza,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comentario: String,
    /// outras peças e a montagem podem seguir este valor
    #[serde(default, skip_serializing_if = "falso")]
    pub publicado: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Corpo {
    pub id: String,
    pub nome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cor: Option<[u8; 3]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlanoOrigem {
    XY,
    XZ,
    YZ,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EixoOrigem {
    X,
    Y,
    Z,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Plano {
    Origem(PlanoOrigem),
    Referencia { referencia: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Eixo {
    Origem(EixoOrigem),
    Curva { esboco: String, curva: String },
    Referencia { referencia: String },
    Fixo { origem: [f64; 3], direcao: [f64; 3] },
    /// eixo da face cilíndrica ou cônica que passa por este ponto
    Face { face: [f64; 3] },
    /// aresta reta que passa por este ponto
    Aresta { aresta: [f64; 3] },
    Planos { planos: Box<[Plano; 2]> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Ponto {
    Coordenadas([f64; 3]),
    Referencia { referencia: String },
    DeEsboco { esboco: String, ponto: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Referencia {
    pub id: String,
    pub nome: String,
    pub definicao: Definicao,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Definicao {
    PlanoDeslocado {
        base: Plano,
        deslocamento: String,
    },
    PlanoFixo {
        origem: [f64; 3],
        x: [f64; 3],
        normal: [f64; 3],
    },
    /// plano sobre uma face plana, com a origem num ponto dela: anda com a face na direção da normal
    PlanoDeFace {
        origem: [f64; 3],
        x: [f64; 3],
        normal: [f64; 3],
    },
    /// plano que passa por um eixo, girado de outro plano: serve à aba inclinada
    PlanoAngulo {
        base: Plano,
        eixo: Eixo,
        angulo: String,
    },
    Ponto {
        x: String,
        y: String,
        z: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sistema: Option<Plano>,
    },
    Reta {
        ponto: Ponto,
        direcao: Eixo,
        inicio: String,
        fim: String,
    },
    /// reta de um ponto a outro, com prolongamento nas pontas
    RetaPontos {
        a: Ponto,
        b: Ponto,
        #[serde(default = "zero", skip_serializing_if = "e_zero")]
        inicio: String,
        #[serde(default = "zero", skip_serializing_if = "e_zero")]
        fim: String,
    },
}

/// Um passo da árvore, com o que todo comando tem em comum.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub nome: String,
    /// corpo de destino; ausente = o primeiro
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corpo: Option<String>,
    #[serde(default, skip_serializing_if = "falso")]
    pub suprimido: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub suprimir_se: String,
    #[serde(default, skip_serializing_if = "falso")]
    pub oculto: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cor: Option<[u8; 3]>,
    pub comando: Comando,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operacao {
    Unir,
    Cortar,
    Intersectar,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Termino {
    Cego { distancia: String },
    Simetrico { distancia: String },
    DoisLados { a: String, b: String },
    Atravessar,
    AtePlano { plano: Plano },
    AteProxima,
    AteUltima,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParedeFina {
    pub espessura: String,
    /// 0 um lado, 1 o outro, 2 simétrica
    #[serde(default)]
    pub lado: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum FormaFuro {
    Simples,
    Rebaixado { #[serde(default, skip_serializing_if = "String::is_empty")] diametro: String, #[serde(default, skip_serializing_if = "String::is_empty")] profundidade: String },
    Escareado { #[serde(default, skip_serializing_if = "String::is_empty")] diametro: String, #[serde(default, skip_serializing_if = "String::is_empty")] angulo: String },
    Contrafurado { #[serde(default, skip_serializing_if = "String::is_empty")] diametro: String, #[serde(default, skip_serializing_if = "String::is_empty")] profundidade: String, #[serde(default, skip_serializing_if = "String::is_empty")] angulo: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Forma {
    Caixa,
    Cilindro,
    Esfera,
    Cone,
    Toro,
    Cunha,
    Prisma,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Arestas {
    /// `"todas"` ou o id do comando que gerou as arestas, em [`Arestas::Geradas`]
    Todas(Todas),
    Geradas { geradas_por: String },
    /// um ponto sobre cada aresta; a leitura reancora em cada uma pela geometria
    Pontos(Vec<[f64; 3]>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Todas {
    Todas,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Padrao {
    pub forma: FormaPadrao,
    /// ids dos comandos repetidos; vazio = o corpo inteiro
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fontes: Vec<String>,
    /// posições puladas (i, j)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pular: Vec<[u32; 2]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum FormaPadrao {
    Linear {
        direcao: Eixo,
        quantidade: String,
        espacamento: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        direcao2: Option<Eixo>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        quantidade2: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        espacamento2: String,
        /// o espaçamento é o comprimento total
        #[serde(default, skip_serializing_if = "falso")]
        total: bool,
    },
    Circular {
        eixo: Eixo,
        quantidade: String,
        angulo: String,
    },
}

/// Condição de uma ponta da transição. Ausente, a ponta é livre.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PontaTransicao {
    pub condicao: CondicaoTransicao,
    /// de 0 a 3, fração da distância até a seção vizinha; ausente = 1
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub intensidade: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CondicaoTransicao {
    Livre,
    /// sai perpendicular ao plano da seção
    Normal,
}

/// Como o perfil gira ao longo do caminho.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModoVarredura {
    /// acompanha a curva sem torcer
    #[default]
    Corrigido,
    /// mantém a orientação do início
    Fixo,
    Frenet,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Comando {
    Esboco(Esboco),
    Extrusao {
        esboco: String,
        operacao: Operacao,
        termino: Termino,
        #[serde(default, skip_serializing_if = "falso")]
        inverter: bool,
        #[serde(default = "zero")]
        saida: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fina: Option<ParedeFina>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        direcao: Option<Eixo>,
        /// regiões do esboço: um ponto [u, v] dentro de cada uma, no plano dele; vazio = perfil inteiro
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        regioes: Vec<[f64; 2]>,
        /// texto no lugar do perfil (gravado ao remover, em relevo ao adicionar)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        texto: Option<fenkra_core::TextoPerfil>,
    },
    Revolucao {
        esboco: String,
        eixo: Eixo,
        angulo: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        angulo2: Option<String>,
        #[serde(default, skip_serializing_if = "falso")]
        simetrico: bool,
        operacao: Operacao,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fina: Option<ParedeFina>,
        /// como em extrusão: um ponto [u, v] dentro de cada região; vazio = perfil inteiro
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        regioes: Vec<[f64; 2]>,
    },
    Furo {
        esboco: String,
        forma: FormaFuro,
        /// pode faltar quando `tamanho` preenche as medidas pela norma
        #[serde(default, skip_serializing_if = "String::is_empty")]
        diametro: String,
        termino: Termino,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        norma: Option<String>,
        /// rosca de referência, ex.: `M6` ou `M6x1`
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tamanho: Option<String>,
        /// "fino", "normal" (padrão) ou "folgado"
        #[serde(default, skip_serializing_if = "Option::is_none")]
        folga: Option<String>,
        /// "allen" (padrão) ou "sextavada"
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cabeca: Option<String>,
        #[serde(default, skip_serializing_if = "falso")]
        inverter: bool,
        /// rosca cosmética, ex.: `M8x1.25`
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rosca: Option<String>,
        /// ângulo da ponta da broca; ausente = fundo plano
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ponta: Option<String>,
    },
    Filete {
        raio: String,
        arestas: Arestas,
        /// contorna ressaltos e furos no caminho
        #[serde(default, skip_serializing_if = "falso")]
        manter: bool,
    },
    Chanfro {
        distancia: String,
        arestas: Arestas,
    },
    Casca {
        /// um ponto sobre cada face aberta
        faces: Vec<[f64; 3]>,
        espessura: String,
        #[serde(default, skip_serializing_if = "falso")]
        para_fora: bool,
        #[serde(default, skip_serializing_if = "falso")]
        fechada: bool,
    },
    Primitiva {
        forma: Forma,
        plano: Plano,
        a: String,
        b: String,
        c: String,
        d: String,
        operacao: Operacao,
    },
    Padrao(Padrao),
    Espelho {
        plano: Plano,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        fontes: Vec<String>,
    },
    /// sólido que passa pelas seções, na ordem da lista
    Transicao {
        secoes: Vec<String>,
        operacao: Operacao,
        /// superfícies retas entre uma seção e a seguinte
        #[serde(default, skip_serializing_if = "falso")]
        regrada: bool,
        /// a última seção volta à primeira
        #[serde(default, skip_serializing_if = "falso")]
        fechada: bool,
        /// por seção, quantos vértices o ponto de partida avança
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        torcao: Vec<i32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        inicio: Option<PontaTransicao>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fim: Option<PontaTransicao>,
    },
    /// perfil fechado levado ao longo de uma curva
    Varredura {
        esboco: String,
        caminho: Curva,
        operacao: Operacao,
        #[serde(default, skip_serializing_if = "e_padrao")]
        modo: ModoVarredura,
        /// espessura da parede, quando a varredura é oca
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fina: Option<String>,
    },
    /// chapa: parede base a partir de um perfil fechado
    ParedeChapa {
        esboco: String,
        #[serde(default, skip_serializing_if = "falso")]
        inverter: bool,
        #[serde(default = "zero", skip_serializing_if = "e_zero")]
        deslocamento: String,
        /// espessura dividida pelos dois lados do plano
        #[serde(default, skip_serializing_if = "falso")]
        meio: bool,
    },
    /// chapa: aba numa aresta reta (dobra e parede reta)
    Aba {
        /// ponto sobre a aresta
        aresta: [f64; 3],
        comprimento: String,
        angulo: String,
        /// raio interno próprio; ausente, o da chapa
        #[serde(default, skip_serializing_if = "Option::is_none")]
        raio: Option<String>,
        #[serde(default = "zero", skip_serializing_if = "e_zero")]
        recuo1: String,
        #[serde(default = "zero", skip_serializing_if = "e_zero")]
        recuo2: String,
        #[serde(default, skip_serializing_if = "falso")]
        inverter: bool,
        /// largura do alívio nas pontas recuadas; ausente, sem alívio
        #[serde(default, skip_serializing_if = "Option::is_none")]
        alivio: Option<String>,
        #[serde(default, skip_serializing_if = "e_padrao")]
        alivio_forma: FormaAlivio,
        #[serde(default, skip_serializing_if = "e_padrao")]
        lado: LadoAba,
        #[serde(default, skip_serializing_if = "falso")]
        meia_esquadria: bool,
    },
    /// chapa: bainha (dobra de 180° na borda)
    Bainha {
        aresta: [f64; 3],
        comprimento: String,
        #[serde(default = "zero", skip_serializing_if = "e_zero")]
        folga: String,
        #[serde(default, skip_serializing_if = "falso")]
        inverter: bool,
        #[serde(default, skip_serializing_if = "e_padrao")]
        forma: FormaBainha,
    },
    /// chapa: dobra ao longo da linha a–b da face, ou de cada reta de um esboço
    Dobra {
        a: [f64; 3],
        b: [f64; 3],
        angulo: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        raio: Option<String>,
        /// o outro lado da linha é o que gira
        #[serde(default, skip_serializing_if = "falso")]
        inverter: bool,
        #[serde(default, skip_serializing_if = "falso")]
        para_baixo: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        esboco: Option<String>,
        #[serde(default, skip_serializing_if = "e_padrao")]
        posicao: PosicaoDobra,
    },
    /// chapa: dobra cônica, tronco de cone de eixo Z com a espessura da chapa (planificada em setor)
    DobraConica {
        r1: String,
        r2: String,
        altura: String,
        #[serde(default, skip_serializing_if = "centro_zero")]
        centro: [f64; 3],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        k: Option<String>,
    },
    /// chapa: fecha o canto entre duas abas de 90°
    CantoFechado {
        /// ponto no vértice da chapa
        em: [f64; 3],
        #[serde(default, skip_serializing_if = "e_padrao")]
        encontro: EncontroCanto,
        /// entre as faces que se encontram
        folga: String,
        /// quanto da espessura a aba de cima cobre, de 0 a 1
        #[serde(default = "um", skip_serializing_if = "e_um")]
        cobertura: String,
        /// a cobertura não passa de metade da espessura
        #[serde(default, skip_serializing_if = "falso")]
        estreito: bool,
        /// repete em todos os cantos entre abas de 90°
        #[serde(default, skip_serializing_if = "falso")]
        todos: bool,
        /// troca qual aba é a primeira
        #[serde(default, skip_serializing_if = "falso")]
        inverter: bool,
        #[serde(default, skip_serializing_if = "e_padrao")]
        alivio: AlivioDoCanto,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        alivio_tamanho: Option<String>,
    },
    /// chapa: corte no pé de duas abas
    AlivioCanto {
        em: [f64; 3],
        tamanho: String,
        #[serde(default, skip_serializing_if = "e_padrao")]
        forma: FormaAlivioCanto,
    },
    /// chapa: recorte por um esboço, que acompanha a chapa pelas dobras
    RecorteChapa {
        esboco: String,
        /// o contorno cresce (+) ou encolhe (-)
        #[serde(default = "zero", skip_serializing_if = "e_zero")]
        folga: String,
        #[serde(default, skip_serializing_if = "falso")]
        inverter: bool,
        /// corta reto do plano do esboço, sem seguir as dobras
        #[serde(default, skip_serializing_if = "falso")]
        reto: bool,
        /// o esboço foi feito sobre a chapa planificada
        #[serde(default, skip_serializing_if = "falso")]
        na_planificada: bool,
    },
    /// estrutural: perfis ao longo das linhas guia
    Membro(Box<Membro>),
    /// estrutural: placa na ponta de um membro
    PlacaExtremidade {
        /// ponto na face da ponta
        em: [f64; 3],
        espessura: String,
        sobra: String,
        #[serde(default, skip_serializing_if = "e_padrao")]
        lado: LadoPlaca,
        #[serde(default = "zero", skip_serializing_if = "e_zero")]
        recuo: String,
        #[serde(default, skip_serializing_if = "e_padrao")]
        sobra_em: SobraEm,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        furos: Option<FurosPlaca>,
    },
    /// estrutural: ligação pronta (placa, parafusos, solda, dobradiça) presa à ponta dos membros
    Ligacao {
        /// placa_de_base, emenda, placa_de_topo, cantoneira ou dobradica
        ligacao: String,
        /// id do item `membro` principal
        membro: String,
        #[serde(default, skip_serializing_if = "e_padrao")]
        trecho: u32,
        /// ponta final da linha do membro (falso = inicial)
        #[serde(default, skip_serializing_if = "falso")]
        fim: bool,
        /// id do segundo membro
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outro: Option<String>,
        #[serde(default, skip_serializing_if = "e_padrao")]
        trecho_outro: u32,
        #[serde(default, skip_serializing_if = "falso")]
        fim_outro: bool,
        #[serde(default, skip_serializing_if = "falso")]
        soldado: bool,
        /// os demais campos da ligação (espessura, parafuso, nervuras, n, v, m...); vazio = sugerido
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        opcoes: std::collections::BTreeMap<String, serde_json::Value>,
    },
    /// estrutural: cordão de solda entre dois conjuntos de faces
    Solda {
        /// um ponto sobre cada face do primeiro conjunto
        faces1: Vec<[f64; 3]>,
        /// um ponto sobre cada face do segundo conjunto, que encosta no primeiro
        faces2: Vec<[f64; 3]>,
        /// perna do filete (mm)
        perna: String,
        #[serde(default, skip_serializing_if = "e_padrao")]
        formato: FormatoCordao,
        /// gera o metal depositado como corpo separado; sem isto a solda é só símbolo e comprimento
        #[serde(default, skip_serializing_if = "falso")]
        solido: bool,
        /// comprimento de cada trecho: presente, o cordão é intermitente e pede `passo` ou `vao`
        #[serde(default, skip_serializing_if = "Option::is_none")]
        comprimento: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        passo: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        vao: Option<String>,
        #[serde(default, skip_serializing_if = "falso")]
        alternado: bool,
        #[serde(default, skip_serializing_if = "falso")]
        tangentes: bool,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        material: String,
        /// folga de montagem aceita entre os conjuntos (mm); ausente = 1
        #[serde(default, skip_serializing_if = "Option::is_none")]
        folga_max: Option<String>,
    },
    /// estrutural: reforço entre dois membros
    Reforco {
        /// ponto perto do encontro dos dois membros
        em: [f64; 3],
        aba: String,
        espessura: String,
        #[serde(default = "zero", skip_serializing_if = "e_zero")]
        chanfro: String,
        /// segunda aba; vazia, igual à primeira
        #[serde(default, skip_serializing_if = "String::is_empty")]
        aba2: String,
        #[serde(default, skip_serializing_if = "falso")]
        trocar: bool,
        #[serde(default, skip_serializing_if = "e_padrao")]
        lado: LadoReforco,
        #[serde(default, skip_serializing_if = "e_padrao")]
        posicao: PosicaoReforco,
        #[serde(default = "zero", skip_serializing_if = "e_zero")]
        afastamento: String,
        #[serde(default, skip_serializing_if = "e_padrao")]
        repeticao: RepeticaoReforco,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        quantidade: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        espacamento: String,
    },
}

/// Esboço: plano, geometria e restrições. Pontos são compartilhados por id entre as curvas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Esboco {
    pub plano: Plano,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub posicao: Option<Posicao>,
    pub pontos: Vec<PontoEsboco>,
    pub curvas: Vec<CurvaEsboco>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub restricoes: Vec<Restricao>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tangentes: Vec<Tangente>,
}

/// Origem e orientação próprias do esboço dentro do plano.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Posicao {
    pub origem: [f64; 2],
    #[serde(default, skip_serializing_if = "falso")]
    pub trocar: bool,
    #[serde(default, skip_serializing_if = "falso")]
    pub inverter_h: bool,
    #[serde(default, skip_serializing_if = "falso")]
    pub inverter_v: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PontoEsboco {
    pub id: String,
    pub x: f64,
    pub y: f64,
    #[serde(default, skip_serializing_if = "falso")]
    pub fixo: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CurvaEsboco {
    pub id: String,
    #[serde(default, skip_serializing_if = "falso")]
    pub construcao: bool,
    pub geometria: Geometria,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Geometria {
    Reta { a: String, b: String },
    Circulo { centro: String, raio: f64 },
    /// anti-horário, de `inicio` a `fim`, em torno de `centro`
    Arco { centro: String, inicio: String, fim: String },
    Ponto { ponto: String },
    Spline { pontos: Vec<String> },
    Elipse { centro: String, inicio: String, fim: String, maior: [f64; 2], menor: f64, t0: f64, t1: f64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tangente {
    pub curva: String,
    pub ponto: String,
    pub direcao: [f64; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoRestricao {
    Coincidente,
    Horizontal,
    Vertical,
    Paralela,
    Perpendicular,
    Igual,
    Tangente,
    Concentrica,
    PontoMedio,
    SobreCurva,
    Fixa,
    Simetrica,
    HorizontalPontos,
    VerticalPontos,
    Distancia,
    DistanciaX,
    DistanciaY,
    Comprimento,
    Raio,
    Diametro,
    Angulo,
    AnguloSuplementar,
    DistanciaPontoReta,
    AnguloReta,
}

/// Restrição geométrica ou cota. `entidades` traz os ids na ordem que a especificação dá para o tipo;
/// só as cotas têm `valor`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Restricao {
    pub tipo: TipoRestricao,
    pub entidades: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valor: Option<String>,
    /// cota de referência: mede, não comanda
    #[serde(default, skip_serializing_if = "falso")]
    pub referencia: bool,
    /// a expressão vale menos que zero e a geometria já está do outro lado
    #[serde(default, skip_serializing_if = "falso")]
    pub invertida: bool,
}

/// Estrutura de montagem: só a árvore e as posições. Restrições entre peças não entram na versão 1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Montagem {
    pub nome: String,
    pub componentes: Vec<Componente>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Componente {
    pub id: String,
    pub nome: String,
    /// peça deste arquivo; ausente = grupo
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peca: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pai: Option<String>,
    pub origem: [f64; 3],
    /// matriz de rotação, linha a linha
    pub rotacao: [[f64; 3]; 3],
    #[serde(default, skip_serializing_if = "falso")]
    pub fixo: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cor: Option<[u8; 3]>,
}
