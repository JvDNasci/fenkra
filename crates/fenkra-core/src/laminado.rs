// SPDX-License-Identifier: LGPL-2.1-or-later
//! Laminado de compósito da peça (B622): o que a pessoa escolheu na bancada Compósitos. A conta fica em
//! `fenkra-laminado`; o resultado não é gravado.

use crate::doc::SurfRef;
use crate::Id;
use serde::{Deserialize, Serialize};

/// Eixo da peça que marca o 0° no molde.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum EixoZero {
    #[default]
    X,
    Y,
    Z,
}

impl EixoZero {
    pub const TODOS: [(EixoZero, &'static str); 3] = [(EixoZero::X, "X"), (EixoZero::Y, "Y"), (EixoZero::Z, "Z")];

    pub fn vetor(self) -> [f64; 3] {
        match self {
            EixoZero::X => [1., 0., 0.],
            EixoZero::Y => [0., 1., 0.],
            EixoZero::Z => [0., 0., 1.],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum SimetriaLam {
    /// a lista é a pilha inteira
    Nenhuma,
    /// a lista se repete espelhada
    #[default]
    Espelhada,
    /// espelhada, com a última camada uma vez só no meio
    MeioUnico,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum FamiliaLam {
    #[default]
    Unidirecional,
    Tecido,
    Nucleo,
}

/// Material de camada, em MPa, mm, g/cm³ e graus. Resistência zero é resistência sem dado.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct MaterialLam {
    pub nome: String,
    #[serde(default)]
    pub familia: FamiliaLam,
    pub e1: f64,
    pub e2: f64,
    pub g12: f64,
    pub nu12: f64,
    pub espessura: f64,
    pub densidade: f64,
    /// tração e compressão na fibra, tração e compressão atravessada e cisalhamento
    #[serde(default)]
    pub resistencia: [f64; 5],
    /// cisalhamento da fibra que avisa e que reprova, em graus
    pub cisalhamento: [f64; 2],
    /// valores de exemplo, sem fonte conferida
    #[serde(default)]
    pub exemplo: bool,
}

/// Até onde a camada vai.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum ContornoLam {
    #[default]
    Inteiro,
    /// dentro das curvas fechadas de um esboço, levadas ao molde pela normal dele
    Esboco(Id),
}

fn sim() -> bool {
    true
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct CamadaLam {
    pub nome: String,
    /// nome do material em `LaminadoDoc::materiais`
    pub material: String,
    /// graus a partir do 0°
    pub angulo: f64,
    #[serde(default)]
    pub contorno: ContornoLam,
    #[serde(default = "sim")]
    pub ativa: bool,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct LaminadoDoc {
    /// superfícies ou faces do molde, juntas
    #[serde(default)]
    pub molde: Vec<SurfRef>,
    /// as camadas crescem para o outro lado
    #[serde(default)]
    pub inverter: bool,
    #[serde(default)]
    pub eixo: EixoZero,
    /// giro do 0° em torno da normal, em graus
    #[serde(default)]
    pub giro: f64,
    /// onde a camada encosta primeiro; `None` = centro do molde
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub semente: Option<[f64; 3]>,
    #[serde(default)]
    pub materiais: Vec<MaterialLam>,
    /// a primeira encosta no molde
    #[serde(default)]
    pub camadas: Vec<CamadaLam>,
    #[serde(default)]
    pub simetria: SimetriaLam,
    /// passo da rede de fios em mm; `None` = pelo tamanho do molde
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passo: Option<f64>,
    /// engrosso gerado a partir daqui, para atualizar em vez de criar outro
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solido: Option<Id>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Document;

    /// B622: peça sem laminado grava igual a antes, arquivo antigo abre sem ele e o laminado volta igual.
    #[test]
    fn arquivo_antigo_abre_sem_laminado_e_ele_volta_igual() {
        let mut d = Document::new("p");
        let antigo = serde_json::to_value(&d).unwrap();
        assert!(antigo.get("laminado").is_none());
        assert_eq!(serde_json::from_value::<Document>(antigo).unwrap().laminado, None);
        d.laminado = Some(LaminadoDoc {
            molde: vec![SurfRef::Ref(Id(7))],
            inverter: true,
            eixo: EixoZero::Y,
            giro: 15.,
            semente: Some([1., 2., 3.]),
            materiais: vec![MaterialLam { nome: "M".into(), e1: 1., espessura: 0.2, resistencia: [1., 2., 3., 4., 5.], cisalhamento: [30., 40.], ..Default::default() }],
            camadas: vec![CamadaLam { nome: "C1".into(), material: "M".into(), angulo: -45., contorno: ContornoLam::Esboco(Id(9)), ativa: false }],
            simetria: SimetriaLam::MeioUnico,
            passo: Some(3.),
            solido: Some(Id(11)),
        });
        let volta: Document = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(volta.laminado, d.laminado);
        // só o essencial: o resto assume o padrão
        let l: LaminadoDoc = serde_json::from_str(r#"{"camadas":[{"nome":"a","material":"b","angulo":0.0}]}"#).unwrap();
        assert!(l.camadas[0].ativa && l.simetria == SimetriaLam::Espelhada && l.camadas[0].contorno == ContornoLam::Inteiro);
    }
}
