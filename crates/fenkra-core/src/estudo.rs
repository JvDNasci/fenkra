// SPDX-License-Identifier: LGPL-2.1-or-later
//! Estudo de simulação guardado na peça (B159): fixações, cargas, material e tamanho do elemento.
//!
//! Só dados: o cálculo é do crate `fenkra-simulacao`. As faces usam a referência estável do projeto
//! (ADR 0010): a chave, com o ponto clicado ao lado. O resultado não vai no arquivo.

use crate::{FaceKey, Id};
use serde::{Deserialize, Serialize};

/// Face de uma condição.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaceEstudo {
    pub ponto: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chave: Option<FaceKey>,
}

/// Direção de uma carga; `inverter` da condição troca o sentido.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DirecaoCarga {
    /// contra a face, pela normal média
    #[default]
    Normal,
    X,
    Y,
    Z,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum TipoCondicao {
    /// faces presas em todas as direções
    Fixacao,
    /// força total em N, espalhada pela área das faces
    Forca { valor: f64, direcao: DirecaoCarga },
    /// pressão em MPa contra as faces
    Pressao { valor: f64 },
    /// peso da própria peça, em múltiplos da gravidade
    Peso { g: f64, direcao: DirecaoCarga },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Condicao {
    pub nome: String,
    pub tipo: TipoCondicao,
    #[serde(default)]
    pub inverter: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<FaceEstudo>,
}

/// Propriedades digitadas no lugar das da tabela.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MaterialProprio {
    /// MPa
    pub e: f64,
    pub nu: f64,
    /// MPa
    pub escoamento: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
pub enum TamanhoElemento {
    Grosso,
    #[default]
    Medio,
    Fino,
    /// lado máximo em mm
    Valor(f64),
}

/// Um estudo estático linear de um corpo da peça.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Estudo {
    pub nome: String,
    /// corpo analisado; `None` = o único da peça
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corpo: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<MaterialProprio>,
    #[serde(default)]
    pub tamanho: TamanhoElemento,
    #[serde(default)]
    pub condicoes: Vec<Condicao>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Document;

    #[test]
    fn arquivo_antigo_abre_sem_estudo_e_o_estudo_volta_igual() {
        let mut d = Document::new("p");
        let antigo = serde_json::to_value(&d).unwrap();
        assert!(antigo.get("estudos").is_none(), "peça sem estudo grava igual a antes");
        let lido: Document = serde_json::from_value(antigo).unwrap();
        assert!(lido.estudos.is_empty());
        let face = FaceEstudo { ponto: [1., 2., 3.], chave: Some(FaceKey { owner: Id(4), role: 1, kind: 0, normal_or_axis: [0., 0., 1.], area: 12.5 }) };
        d.estudos.push(Estudo {
            nome: "Estudo 1".into(),
            tamanho: TamanhoElemento::Valor(2.5),
            condicoes: vec![
                Condicao { nome: "Fixação 1".into(), tipo: TipoCondicao::Fixacao, inverter: false, faces: vec![face] },
                Condicao { nome: "Peso".into(), tipo: TipoCondicao::Peso { g: 1., direcao: DirecaoCarga::Z }, inverter: true, faces: vec![] },
            ],
            ..Default::default()
        });
        let volta: Document = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(volta.estudos, d.estudos);
    }
}
