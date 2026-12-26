// SPDX-License-Identifier: LGPL-2.1-or-later
//! Dados da bancada CAM 2.5D gravados na peça (B308, B171): preparação (bloco, zero e eixo da
//! ferramenta), máquina, pós-processador e operações.
//!
//! Aqui só há dados. O cálculo dos caminhos, a verificação e o G-code estão em `fenkra-cam`; as
//! referências às faces são resolvidas em `fenkra_solidos::cam_geo`. A operação guarda uma **cópia** da
//! ferramenta: mexer na biblioteca depois não muda em silêncio um programa já conferido.
//!
//! Unidades: mm, mm/min, rotações por minuto, graus e segundos.

use crate::{EdgeKey, FaceKey, Id};
use serde::{Deserialize, Serialize};

/// Versão do formato destes dados.
pub const VERSAO_CAM: u32 = 1;

/// O que corta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TipoFerramenta {
    /// fresa de topo reto
    #[default]
    Topo,
    Broca,
    /// laser ou plasma: `diametro` é a largura do corte (kerf)
    Feixe,
    /// fresa de ponta esférica (B588)
    Esferica,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ferramenta {
    /// número da ferramenta na máquina (T)
    pub numero: u32,
    pub nome: String,
    pub tipo: TipoFerramenta,
    pub diametro: f64,
    /// comprimento que corta (mm)
    pub corte_util: f64,
    pub cabo_diametro: f64,
    /// da ponta até a face do porta-ferramenta (mm)
    pub balanco: f64,
    /// diâmetro do porta-ferramenta (pinça e porca)
    pub suporte_diametro: f64,
    pub dentes: u32,
    /// a fresa corta no centro: pode descer reto
    pub corta_centro: bool,
    /// ângulo da ponta da broca (graus)
    pub angulo_ponta: f64,
    /// valores de partida; a operação copia e a pessoa ajusta
    pub corte: Corte,
}

impl Default for Ferramenta {
    fn default() -> Self {
        Ferramenta { numero: 1, nome: "Fresa 6".into(), tipo: TipoFerramenta::Topo, diametro: 6., corte_util: 20., cabo_diametro: 6., balanco: 35., suporte_diametro: 28., dentes: 2, corta_centro: true, angulo_ponta: 118., corte: Corte::default() }
    }
}

/// Condições de corte.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Corte {
    /// rotação (rpm) ou, no feixe, a potência no valor que a máquina espera em S
    pub rpm: f64,
    /// avanço no plano (mm/min)
    pub avanco: f64,
    /// avanço de descida (mm/min)
    pub avanco_z: f64,
    /// profundidade por passe (mm)
    pub passe_z: f64,
    /// passo lateral (fração do diâmetro, até 0,5)
    pub passo_lateral: f64,
}

impl Default for Corte {
    fn default() -> Self {
        Corte { rpm: 10000., avanco: 600., avanco_z: 150., passe_z: 1., passo_lateral: 0.4 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TipoMaquina {
    /// fresadora ou router de 3 eixos
    #[default]
    Fresadora,
    /// laser ou plasma
    CorteTermico,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Maquina {
    pub nome: String,
    pub tipo: TipoMaquina,
    /// curso útil em X, Y e Z (mm)
    pub curso: [f64; 3],
    pub rpm_min: f64,
    pub rpm_max: f64,
    /// avanço máximo no plano e em Z (mm/min)
    pub avanco_max: [f64; 2],
    /// velocidade do rápido no plano e em Z (mm/min), só para o tempo
    pub rapido: [f64; 2],
    /// onde o zero da peça fica no curso, medido do canto mínimo dos três eixos; sem ele, só o tamanho
    /// do movimento é conferido
    pub zero_na_maquina: Option<[f64; 3]>,
}

impl Default for Maquina {
    fn default() -> Self {
        Maquina { nome: "Router 3 eixos".into(), tipo: TipoMaquina::Fresadora, curso: [600., 400., 100.], rpm_min: 0., rpm_max: 24000., avanco_max: [3000., 1000.], rapido: [3000., 1000.], zero_na_maquina: None }
    }
}

/// Como o programa pede a troca de ferramenta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Troca {
    /// para a máquina (M0) e a pessoa troca
    #[default]
    Manual,
    /// `Tn M6` com compensação de comprimento `G43 Hn`
    Trocador,
}

/// Pós-processador: G-code comum em mm, com cabeçalho e rodapé em modelo editável. Campos aceitos nos
/// modelos: `{programa}`, `{maquina}`, `{aviso}`, `{bloco}`, `{ferramentas}` e `{z_seguro}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pos {
    pub nome: String,
    pub cabecalho: String,
    pub rodape: String,
    pub casas: usize,
    /// arcos em G2/G3; desligado, tudo sai em G1
    pub arcos: bool,
    /// comentário entre parênteses (senão, depois de ponto e vírgula)
    pub parenteses: bool,
    /// numera as linhas (N10, N20…)
    pub numerar: bool,
    /// a pausa G4 P desta máquina é em milissegundos (senão, em segundos)
    pub pausa_ms: bool,
    pub troca: Troca,
    /// espera depois de ligar o fuso (s)
    pub espera_fuso: f64,
    pub extensao: String,
}

impl Default for Pos {
    fn default() -> Self {
        Pos {
            nome: "G-code comum".into(),
            cabecalho: "({programa})\n({maquina})\n{aviso}\n{bloco}\n{ferramentas}\nG21\nG17\nG90\nG94".into(),
            rodape: "M30".into(),
            casas: 3,
            arcos: true,
            parenteses: true,
            numerar: false,
            pausa_ms: false,
            troca: Troca::Manual,
            espera_fuso: 3.,
            extensao: "nc".into(),
        }
    }
}

/// De que lado a ferramenta entra: o eixo do modelo que aponta para o fuso.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EixoFerramenta {
    #[default]
    ZMais,
    ZMenos,
    XMais,
    XMenos,
    YMais,
    YMenos,
}

impl EixoFerramenta {
    pub const TODOS: [EixoFerramenta; 6] = [Self::ZMais, Self::ZMenos, Self::XMais, Self::XMenos, Self::YMais, Self::YMenos];
    pub fn rotulo(self) -> &'static str {
        match self {
            Self::ZMais => "+Z",
            Self::ZMenos => "−Z",
            Self::XMais => "+X",
            Self::XMenos => "−X",
            Self::YMais => "+Y",
            Self::YMenos => "−Y",
        }
    }
    /// Eixos X, Y e Z da máquina escritos no modelo (triedro direto).
    pub fn eixos(self) -> [[f64; 3]; 3] {
        match self {
            Self::ZMais => [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            Self::ZMenos => [[1., 0., 0.], [0., -1., 0.], [0., 0., -1.]],
            Self::XMais => [[0., 1., 0.], [0., 0., 1.], [1., 0., 0.]],
            Self::XMenos => [[0., -1., 0.], [0., 0., 1.], [-1., 0., 0.]],
            Self::YMais => [[-1., 0., 0.], [0., 0., 1.], [0., 1., 0.]],
            Self::YMenos => [[1., 0., 0.], [0., 0., 1.], [0., -1., 0.]],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BaseZero {
    #[default]
    Bloco,
    Peca,
    /// origem do modelo
    Modelo,
}

/// Preparação: como a peça está presa e de onde a máquina mede.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preparo {
    /// corpo usinado; vazio = o primeiro visível
    pub coletor: Option<Id>,
    pub eixo: EixoFerramenta,
    /// sobra do bloco bruto além da peça: X−, X+, Y−, Y+, Z− (embaixo), Z+ (em cima)
    pub sobra: [f64; 6],
    pub zero_base: BaseZero,
    /// canto do zero em X e Y: −1 mínimo, 0 meio, 1 máximo
    pub zero_canto: [i8; 2],
    /// zero no topo (senão, na base)
    pub zero_topo: bool,
    /// ajuste somado ao zero (mm, nos eixos da máquina)
    pub zero_ajuste: [f64; 3],
    /// altura dos rápidos acima do topo do bloco (mm)
    pub altura_segura: f64,
    /// altura em que o rápido vira avanço, acima do material (mm)
    pub aproximacao: f64,
    /// quanto o caminho pode se afastar da peça exata (mm)
    pub tolerancia: f64,
}

impl Default for Preparo {
    fn default() -> Self {
        Preparo { coletor: None, eixo: EixoFerramenta::ZMais, sobra: [5., 5., 5., 5., 0., 1.], zero_base: BaseZero::Bloco, zero_canto: [-1, -1], zero_topo: true, zero_ajuste: [0.; 3], altura_segura: 10., aproximacao: 2., tolerancia: 0.01 }
    }
}

/// Entidade escolhida na peça: chave estável (ADR 0010) e o ponto clicado de reserva.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum AlvoCam {
    Face { coletor: Id, chave: Option<FaceKey>, ponto: [f64; 3] },
    Aresta { coletor: Id, chave: Option<EdgeKey>, ponto: [f64; 3] },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Lado {
    /// contorno externo por fora e furos por dentro
    #[default]
    Automatico,
    Fora,
    Dentro,
    /// centro da ferramenta sobre a linha
    Sobre,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Aneis {
    #[default]
    Todos,
    Externo,
    Internos,
}

/// Como a ferramenta entra no material.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Entrada {
    /// descida reta: só para ferramenta que corta no centro
    Mergulho,
    #[default]
    Rampa,
    /// hélice (no contorno vale a rampa, que já dá a volta no perfil)
    Espiral,
}

#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
pub enum Fundo {
    /// da geometria: face do bolsão, fundo do furo, base da peça no contorno, topo da peça no faceamento
    #[default]
    Automatico,
    /// abaixo do início da operação (mm)
    Profundidade(f64),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum TipoOp {
    Faceamento { ao_longo_de_y: bool },
    Contorno { lado: Lado, aneis: Aneis },
    Bolsao,
    Furacao {
        /// quebra de cavaco: profundidade de cada bicada (mm)
        bicada: Option<f64>,
        /// a ponta passa do fundo para o diâmetro cheio chegar nele
        ponta_alem: bool,
    },
    /// passes paralelos sobre superfície, com ponta esférica (B588); sem face escolhida, a peça inteira
    Superficie {
        /// altura de crista entre os passes (mm)
        crista: f64,
        ao_longo_de_y: bool,
        /// tira antes o material de cima em camadas que seguem a superfície
        camadas: bool,
    },
}

impl TipoOp {
    pub fn rotulo(&self) -> &'static str {
        match self {
            TipoOp::Faceamento { .. } => "Faceamento",
            TipoOp::Contorno { .. } => "Contorno",
            TipoOp::Bolsao => "Bolsão",
            TipoOp::Furacao { .. } => "Furação",
            TipoOp::Superficie { .. } => "Superfície 3D",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Operacao {
    pub id: u32,
    pub nome: String,
    #[serde(default = "sim")]
    pub ativa: bool,
    pub tipo: TipoOp,
    pub ferramenta: Ferramenta,
    pub corte: Corte,
    #[serde(default)]
    pub alvos: Vec<AlvoCam>,
    /// início abaixo do topo do bloco (mm); vazio = topo do bloco ou o plano já faceado
    #[serde(default)]
    pub inicio: Option<f64>,
    #[serde(default)]
    pub fundo: Fundo,
    /// quanto passa da base da peça no corte passante (mm)
    #[serde(default)]
    pub sobrepasse: f64,
    /// material deixado na parede (mm)
    #[serde(default)]
    pub sobremetal: f64,
    #[serde(default)]
    pub entrada: Entrada,
    /// ângulo da rampa ou da hélice (graus)
    #[serde(default = "rampa_padrao")]
    pub angulo_rampa: f64,
    /// corte concordante (senão, discordante)
    #[serde(default = "sim")]
    pub concordante: bool,
    /// feixe: comprimento da entrada fora do perfil (mm)
    #[serde(default = "entrada_feixe")]
    pub entrada_feixe: f64,
    /// feixe: tempo de perfuração (s)
    #[serde(default = "perfuracao")]
    pub perfuracao: f64,
    /// assinatura do que entrou no último cálculo: diferente da atual = desatualizada
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assinatura: Option<String>,
    /// contorno: quantas pontes de fixação por laço (0 = nenhuma)
    #[serde(default)]
    pub pontes: u32,
    /// material que sobra em cada ponte, ao longo do contorno (mm)
    #[serde(default = "ponte_largura")]
    pub ponte_largura: f64,
    /// altura da ponte a partir do fundo da peça (mm); o feixe ignora
    #[serde(default = "ponte_altura")]
    pub ponte_altura: f64,
}

fn ponte_largura() -> f64 {
    5.
}
fn ponte_altura() -> f64 {
    1.5
}

fn sim() -> bool {
    true
}
fn rampa_padrao() -> f64 {
    3.
}
fn entrada_feixe() -> f64 {
    3.
}
fn perfuracao() -> f64 {
    0.5
}

impl Operacao {
    pub fn nova(id: u32, nome: &str, tipo: TipoOp, ferramenta: Ferramenta) -> Self {
        let corte = ferramenta.corte;
        let sobrepasse = if ferramenta.tipo == TipoFerramenta::Feixe { 0. } else { 0.5 };
        Operacao { id, nome: nome.into(), ativa: true, tipo, ferramenta, corte, alvos: vec![], inicio: None, fundo: Fundo::Automatico, sobrepasse, sobremetal: 0., entrada: Entrada::Rampa, angulo_rampa: 3., concordante: true, entrada_feixe: 3., perfuracao: 0.5, assinatura: None, pontes: 0, ponte_largura: 5., ponte_altura: 1.5 }
    }
}

/// Tudo da bancada CAM numa peça.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cam {
    pub versao: u32,
    pub preparo: Preparo,
    pub maquina: Maquina,
    pub pos: Pos,
    pub operacoes: Vec<Operacao>,
    /// torneamento da mesma peça (B587)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub torno: Option<crate::torno::Torno>,
}

impl Default for Cam {
    fn default() -> Self {
        Cam { versao: VERSAO_CAM, preparo: Preparo::default(), maquina: Maquina::default(), pos: Pos::default(), operacoes: vec![], torno: None }
    }
}

impl Cam {
    pub fn proximo_id(&self) -> u32 {
        self.operacoes.iter().map(|o| o.id).max().unwrap_or(0) + 1
    }
}

/// Geometria de um alvo já resolvida na peça calculada, no espaço do modelo.
#[derive(Clone, Debug, PartialEq)]
pub enum AlvoGeo {
    /// face plana: normal e laços fechados (sem repetir o primeiro ponto)
    Face { normal: [f64; 3], aneis: Vec<Vec<[f64; 3]>> },
    /// cilindro completo: as pontas do eixo e o raio; `interno` = furo
    Cilindro { a: [f64; 3], b: [f64; 3], raio: f64, interno: bool },
    /// aresta como polilinha
    Aresta(Vec<[f64; 3]>),
    /// face de qualquer forma em triângulos, com a normal para fora do sólido
    Malha(Vec<[[f64; 3]; 3]>),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Document;

    #[test]
    fn peca_antiga_abre_sem_cam_e_nao_ganha_campo() {
        let d = Document::new("P");
        let mut v = serde_json::to_value(&d).unwrap();
        assert!(v.get("cam").is_none(), "peça sem CAM não muda o arquivo");
        v.as_object_mut().unwrap().remove("cam");
        let d2: Document = serde_json::from_value(v).unwrap();
        assert!(d2.cam.is_none());
        assert_eq!(d, d2);
    }

    #[test]
    fn cam_vai_e_volta_e_campo_ausente_vale_o_padrao() {
        let mut d = Document::new("P");
        let mut c = Cam::default();
        c.operacoes.push(Operacao::nova(1, "Bolsão 1", TipoOp::Bolsao, Ferramenta::default()));
        d.cam = Some(c);
        let t = serde_json::to_string(&d).unwrap();
        assert_eq!(serde_json::from_str::<Document>(&t).unwrap(), d);
        let c: Cam = serde_json::from_str("{}").unwrap();
        assert_eq!(c, Cam::default());
    }

    #[test]
    fn eixos_da_ferramenta_formam_triedro_direto() {
        for e in EixoFerramenta::TODOS {
            let [x, y, z] = e.eixos();
            let c = [x[1] * y[2] - x[2] * y[1], x[2] * y[0] - x[0] * y[2], x[0] * y[1] - x[1] * y[0]];
            assert_eq!(c, z, "{e:?}");
        }
    }
}
