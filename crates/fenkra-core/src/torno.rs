// SPDX-License-Identifier: LGPL-2.1-or-later
//! Dados do torneamento gravados na peça (B587): preso na castanha, bruto, máquina e operações externas.
//!
//! Como em [`crate::cam`], aqui só há dados: o perfil, os caminhos, o G-code e a simulação estão em
//! `fenkra_cam::torno`. A operação guarda uma **cópia** da ferramenta.
//!
//! Unidades: mm, mm por volta, rotações por minuto, graus e segundos. Raios e passes são no raio; só o
//! arquivo da máquina escreve X em diâmetro.

use crate::cam::{AlvoCam, EixoFerramenta};
use crate::Id;
use serde::{Deserialize, Serialize};

/// Forma da ponta que corta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TipoInserto {
    /// ponta redonda, corta para a castanha e para o centro
    #[default]
    Externa,
    /// lâmina reta: entra só no raio
    Canal,
    /// ponta em V de 60°
    Rosca,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FerramentaTorno {
    /// número da ferramenta na máquina (T)
    pub numero: u32,
    pub nome: String,
    pub tipo: TipoInserto,
    /// raio da ponta (mm), só na externa
    pub raio_ponta: f64,
    /// quanto a externa consegue descer andando para a castanha (graus em relação ao eixo)
    pub angulo_descida: f64,
    /// largura da lâmina de canal ou da pastilha de rosca (mm)
    pub largura: f64,
    /// quanto a lâmina entra no raio antes de o suporte encostar (mm)
    pub alcance: f64,
}

impl Default for FerramentaTorno {
    fn default() -> Self {
        FerramentaTorno { numero: 1, nome: "Externa, ponta 0,8".into(), tipo: TipoInserto::Externa, raio_ponta: 0.8, angulo_descida: 5., largura: 3., alcance: 15. }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TipoTorno {
    /// acerta a ponta livre da peça
    Facear,
    /// tira o grosso em passes ao longo do eixo e deixa sobremetal
    Desbaste,
    /// uma volta pelo perfil inteiro
    Acabamento,
    /// rebaixos que a ferramenta externa não alcança
    Canal,
    /// rosca externa numa face cilíndrica
    Rosca,
}

impl TipoTorno {
    pub const TODOS: [TipoTorno; 5] = [TipoTorno::Facear, TipoTorno::Desbaste, TipoTorno::Acabamento, TipoTorno::Canal, TipoTorno::Rosca];
    pub fn rotulo(self) -> &'static str {
        match self {
            TipoTorno::Facear => "Facear a ponta",
            TipoTorno::Desbaste => "Desbaste",
            TipoTorno::Acabamento => "Acabamento",
            TipoTorno::Canal => "Canal",
            TipoTorno::Rosca => "Rosca",
        }
    }
    pub fn inserto(self) -> TipoInserto {
        match self {
            TipoTorno::Canal => TipoInserto::Canal,
            TipoTorno::Rosca => TipoInserto::Rosca,
            _ => TipoInserto::Externa,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpTorno {
    pub id: u32,
    pub nome: String,
    pub ativa: bool,
    pub tipo: TipoTorno,
    pub ferramenta: FerramentaTorno,
    pub rpm: f64,
    /// avanço (mm por volta)
    pub avanco: f64,
    /// profundidade de cada passe no raio (mm)
    pub passe: f64,
    /// material deixado para a próxima operação (mm)
    pub sobremetal: f64,
    /// rosca: face cilíndrica que recebe os filetes
    pub alvo: Option<AlvoCam>,
    /// rosca: comprimento a partir da ponta livre da face; vazio = a face inteira
    pub comprimento: Option<f64>,
    /// rosca: passo (mm)
    pub passo: f64,
    /// rosca: altura do filete no raio (mm); vazio = calculada do passo
    pub profundidade: Option<f64>,
    /// rosca: número de passadas
    pub passadas: u32,
}

impl Default for OpTorno {
    fn default() -> Self {
        OpTorno::nova(1, "", TipoTorno::Desbaste, 1)
    }
}

impl OpTorno {
    /// Valores de partida conservadores; a pessoa ajusta para o material e a máquina.
    pub fn nova(id: u32, nome: &str, tipo: TipoTorno, numero: u32) -> Self {
        let base = FerramentaTorno { numero, ..Default::default() };
        let (ferramenta, avanco, passe, sobremetal) = match tipo {
            TipoTorno::Facear => (base, 0.1, 0.5, 0.),
            TipoTorno::Desbaste => (base, 0.2, 1., 0.3),
            TipoTorno::Acabamento => (FerramentaTorno { nome: "Externa fina, ponta 0,4".into(), raio_ponta: 0.4, angulo_descida: 30., ..base }, 0.08, 0.3, 0.),
            TipoTorno::Canal => (FerramentaTorno { nome: "Canal 3".into(), tipo: TipoInserto::Canal, raio_ponta: 0., ..base }, 0.05, 1., 0.),
            TipoTorno::Rosca => (FerramentaTorno { nome: "Rosca 60°".into(), tipo: TipoInserto::Rosca, raio_ponta: 0., ..base }, 0.1, 0.2, 0.),
        };
        let rpm = if tipo == TipoTorno::Rosca { 300. } else { 600. };
        OpTorno { id, nome: nome.into(), ativa: true, tipo, ferramenta, rpm, avanco, passe, sobremetal, alvo: None, comprimento: None, passo: 1.5, profundidade: None, passadas: 6 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MaquinaTorno {
    pub nome: String,
    pub rpm_min: f64,
    pub rpm_max: f64,
    /// maior avanço de corte (mm/min)
    pub avanco_max: f64,
    /// deslocamento rápido no raio e ao longo do eixo (mm/min)
    pub rapido: [f64; 2],
}

impl Default for MaquinaTorno {
    fn default() -> Self {
        MaquinaTorno { nome: "Torno CNC pequeno".into(), rpm_min: 50., rpm_max: 2500., avanco_max: 2000., rapido: [3000., 5000.] }
    }
}

/// Como a máquina pede a rosca.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PalavraRosca {
    /// `G33 Z… K passo`
    #[default]
    G33K,
    /// `G32 Z… F passo`
    G32F,
}

/// Como a máquina troca de ferramenta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PalavraTroca {
    /// `T1 M6`
    #[default]
    TM6,
    /// `T0101`
    Torre,
}

/// Como o programa é escrito.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PosTorno {
    /// X no arquivo é o diâmetro
    pub diametro: bool,
    pub rosca: PalavraRosca,
    pub troca: PalavraTroca,
    pub cabecalho: String,
    pub rodape: String,
    pub extensao: String,
}

impl Default for PosTorno {
    fn default() -> Self {
        PosTorno { diametro: true, rosca: PalavraRosca::G33K, troca: PalavraTroca::TM6, cabecalho: "G21 G18 G90 G94 G97 G40".into(), rodape: "M5\nM30".into(), extensao: "nc".into() }
    }
}

/// Tudo do torneamento numa peça.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Torno {
    /// corpo torneado; vazio = o primeiro
    pub coletor: Option<Id>,
    /// lado do modelo em que fica a ponta livre; a castanha fica do lado oposto
    pub eixo: EixoFerramenta,
    /// diâmetro do bruto; vazio = o da peça mais a sobra
    pub bruto: Option<f64>,
    /// sobra no raio quando o bruto é automático (mm)
    pub sobra_raio: f64,
    /// sobra na ponta livre (mm)
    pub sobra_face: f64,
    /// barra que passa do fim da peça para dentro da castanha (mm)
    pub sobra_tras: f64,
    /// quanto da barra a castanha segura (mm)
    pub preso: f64,
    /// diâmetro externo das castanhas (mm)
    pub castanha: f64,
    /// distância do material em que o rápido vira avanço (mm)
    pub folga: f64,
    pub tolerancia: f64,
    pub maquina: MaquinaTorno,
    pub pos: PosTorno,
    pub operacoes: Vec<OpTorno>,
}

impl Default for Torno {
    fn default() -> Self {
        Torno {
            coletor: None,
            eixo: EixoFerramenta::default(),
            bruto: None,
            sobra_raio: 1.,
            sobra_face: 1.,
            sobra_tras: 30.,
            preso: 25.,
            castanha: 125.,
            folga: 2.,
            tolerancia: 0.01,
            maquina: MaquinaTorno::default(),
            pos: PosTorno::default(),
            operacoes: vec![],
        }
    }
}

impl Torno {
    pub fn proximo_id(&self) -> u32 {
        self.operacoes.iter().map(|o| o.id).max().unwrap_or(0) + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cam::Cam;
    use crate::Document;

    #[test]
    fn torno_vai_e_volta_e_peca_antiga_abre_sem_ele() {
        // CAM gravado antes do torno: o campo não existe e não aparece ao gravar de novo
        let c: Cam = serde_json::from_str("{}").unwrap();
        assert!(c.torno.is_none());
        assert!(serde_json::to_value(&c).unwrap().get("torno").is_none());
        let mut d = Document::new("Eixo");
        let mut t = Torno::default();
        for (i, k) in TipoTorno::TODOS.into_iter().enumerate() {
            t.operacoes.push(OpTorno::nova(i as u32 + 1, k.rotulo(), k, i as u32 + 1));
        }
        assert_eq!(t.proximo_id(), 6);
        d.cam = Some(Cam { torno: Some(t), ..Cam::default() });
        let s = serde_json::to_string(&d).unwrap();
        assert_eq!(serde_json::from_str::<Document>(&s).unwrap(), d);
        // campo que faltar vale o padrão
        assert_eq!(serde_json::from_str::<Torno>("{}").unwrap(), Torno::default());
    }

    #[test]
    fn cada_operacao_nasce_com_a_ferramenta_dela() {
        for k in TipoTorno::TODOS {
            let o = OpTorno::nova(1, "", k, 3);
            assert_eq!((o.ferramenta.tipo, o.ferramenta.numero), (k.inserto(), 3));
        }
    }
}
