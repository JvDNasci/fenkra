// SPDX-License-Identifier: LGPL-2.1-or-later
//! Partes do estudo guardado na peça que vieram depois do cálculo estático: calor (B194) e metas do
//! escoamento (B196). Só dados, como em `estudo.rs`.

use crate::estudo::FaceEstudo;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum TipoTermico {
    /// °C
    Temperatura { valor: f64 },
    /// calor total que entra pelas faces, em W; negativo sai
    Calor { watts: f64 },
    /// troca com um fluido: W/(m²·K) e °C
    Conveccao { h: f64, ambiente: f64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CondicaoTermica {
    pub nome: String,
    pub tipo: TipoTermico,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<FaceEstudo>,
}

/// Calor em regime parado. As propriedades ficam no estudo: zero quer dizer "não informado".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EstudoTermico {
    /// W/(m·K)
    #[serde(default)]
    pub condutividade: f64,
    /// dilatação linear em µm/(m·K)
    #[serde(default)]
    pub dilatacao: f64,
    /// temperatura em que a peça não tem tensão (°C)
    #[serde(default = "ambiente")]
    pub referencia: f64,
    #[serde(default)]
    pub condicoes: Vec<CondicaoTermica>,
}

fn ambiente() -> f64 {
    20.
}

impl Default for EstudoTermico {
    fn default() -> Self {
        EstudoTermico { condutividade: 0., dilatacao: 0., referencia: ambiente(), condicoes: vec![] }
    }
}

/// O que uma meta do escoamento mede.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GrandezaMeta {
    /// Pa, por dentro
    Queda,
    /// L/min, por dentro
    Vazao,
    /// N, por fora
    Forca,
    /// m/s
    Velocidade,
}

/// Valor que o escoamento não pode passar, ou precisa alcançar.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MetaEscoamento {
    pub grandeza: GrandezaMeta,
    pub limite: f64,
    /// verdadeiro: no máximo; falso: no mínimo
    #[serde(default)]
    pub maximo: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::estudo::Estudo;

    /// Estudo gravado antes do B194 abre igual e grava igual; com calor e modos, eles voltam.
    #[test]
    fn estudo_antigo_abre_e_o_calor_volta_igual() {
        let antigo = r#"{"nome":"Estudo 1","tamanho":"Fino","condicoes":[]}"#;
        let mut e: Estudo = serde_json::from_str(antigo).unwrap();
        assert!(e.termico.is_none() && e.modos.is_none());
        let v = serde_json::to_value(&e).unwrap();
        assert!(v.get("termico").is_none() && v.get("modos").is_none());
        e.modos = Some(6);
        e.termico = Some(EstudoTermico {
            condutividade: 52.,
            dilatacao: 12.,
            condicoes: vec![CondicaoTermica { nome: "Ar".into(), tipo: TipoTermico::Conveccao { h: 10., ambiente: 25. }, faces: vec![FaceEstudo { ponto: [1., 2., 3.], chave: None }] }],
            ..Default::default()
        });
        assert_eq!(serde_json::from_str::<Estudo>(&serde_json::to_string(&e).unwrap()).unwrap(), e);
        assert_eq!(serde_json::from_str::<EstudoTermico>("{}").unwrap(), EstudoTermico::default());
    }
}
