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
    /// só na fixação (B160): a face encosta numa base rígida e solta se for puxada
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub so_encosta: bool,
}

/// Trecho da vida em fadiga: a carga do estudo vai e volta entre dois múltiplos dela (B160).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BlocoFadiga {
    pub minimo: f64,
    pub maximo: f64,
    pub ciclos: f64,
}

/// Fadiga por curva S-N digitada (B160). O Fenkra não traz curva pronta.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FadigaEstudo {
    /// `[ciclos, amplitude em MPa]`
    #[serde(default)]
    pub curva: Vec<[f64; 2]>,
    /// abaixo do último ponto não há dano
    #[serde(default)]
    pub limite: bool,
    /// MPa; `None` = tensão média sem correção
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ruptura: Option<f64>,
    #[serde(default)]
    pub blocos: Vec<BlocoFadiga>,
    /// repetições da sequência que a peça precisa aguentar
    pub repeticoes: f64,
}

impl Default for FadigaEstudo {
    fn default() -> Self {
        FadigaEstudo { curva: vec![], limite: false, ruptura: None, blocos: vec![BlocoFadiga { minimo: 0., maximo: 1., ciclos: 1. }], repeticoes: 1. }
    }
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
    /// fator de segurança pedido, mínimo e máximo (B193); `None` = o sugerido pela tela
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alvo: Option<[f64; 2]>,
    /// B160
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fadiga: Option<FadigaEstudo>,
    /// parte do volume que fica na otimização topológica (B133); `None` = a sugerida pela tela
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_alvo: Option<f64>,
    /// quantos modos de vibração calcular (B194); `None` = o sugerido pela tela
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modos: Option<u8>,
    /// calor em regime parado (B194)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub termico: Option<crate::estudo_fisica::EstudoTermico>,
}

/// Por onde o fluido passa (B603).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaminhoFluido {
    /// em volta da peça, ao longo do eixo 0 (X), 1 (Y) ou 2 (Z)
    Fora { eixo: u8, inverter: bool },
    /// por dentro dela, de uma abertura a outras
    Dentro,
}

/// Escoamento laminar em volta ou por dentro de um corpo da peça (B603). Só dados: o cálculo é do crate
/// `fenkra-escoamento`, e o resultado não vai no arquivo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EstudoEscoamento {
    /// corpo analisado; `None` = o único da peça
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corpo: Option<Id>,
    pub fluido: String,
    /// kg/m³
    pub densidade: f64,
    /// viscosidade dinâmica, Pa·s
    pub viscosidade: f64,
    /// m/s
    pub velocidade: f64,
    pub caminho: CaminhoFluido,
    /// por dentro: centro da abertura de entrada e depois os das saídas; vazio = as maiores da peça
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aberturas: Vec<[f64; 3]>,
    /// `Valor` não é usado aqui: a grade tem três níveis
    #[serde(default)]
    pub grade: TamanhoElemento,
    /// limites que o resultado precisa respeitar (B196)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub metas: Vec<crate::estudo_fisica::MetaEscoamento>,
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
                Condicao { nome: "Fixação 1".into(), tipo: TipoCondicao::Fixacao, inverter: false, faces: vec![face], so_encosta: false },
                Condicao { nome: "Peso".into(), tipo: TipoCondicao::Peso { g: 1., direcao: DirecaoCarga::Z }, inverter: true, faces: vec![], so_encosta: false },
            ],
            ..Default::default()
        });
        let volta: Document = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(volta.estudos, d.estudos);
        // B193: sem alvo grava igual a antes; com alvo, ele volta
        assert!(serde_json::to_value(&d.estudos[0]).unwrap().get("alvo").is_none());
        d.estudos[0].alvo = Some([2., 4.]);
        let volta: Document = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(volta.estudos[0].alvo, Some([2., 4.]));
    }

    /// B160 e B133: sem os campos novos grava igual a antes; com eles, tudo volta.
    #[test]
    fn fadiga_encosto_e_volume_vao_e_voltam() {
        let mut e = Estudo { condicoes: vec![Condicao { nome: "Base".into(), tipo: TipoCondicao::Fixacao, inverter: false, faces: vec![], so_encosta: false }], ..Default::default() };
        let v = serde_json::to_value(&e).unwrap();
        assert!(v.get("fadiga").is_none() && v.get("volume_alvo").is_none() && v["condicoes"][0].get("so_encosta").is_none());
        assert_eq!(serde_json::from_value::<Estudo>(v).unwrap(), e);
        e.condicoes[0].so_encosta = true;
        e.volume_alvo = Some(0.35);
        e.fadiga = Some(FadigaEstudo { curva: vec![[1e3, 400.], [1e6, 100.]], limite: true, ruptura: Some(500.), ..Default::default() });
        assert_eq!(serde_json::from_str::<Estudo>(&serde_json::to_string(&e).unwrap()).unwrap(), e);
    }

    /// B603: idem para o escoamento.
    #[test]
    fn arquivo_antigo_abre_sem_escoamento_e_ele_volta_igual() {
        let mut d = Document::new("p");
        let antigo = serde_json::to_value(&d).unwrap();
        assert!(antigo.get("escoamento").is_none());
        assert_eq!(serde_json::from_value::<Document>(antigo).unwrap().escoamento, None);
        d.escoamento = Some(EstudoEscoamento {
            corpo: None,
            fluido: "Água".into(),
            densidade: 998.,
            viscosidade: 1.002e-3,
            velocidade: 0.01,
            caminho: CaminhoFluido::Dentro,
            aberturas: vec![[0., 1., 2.], [9., 1., 2.]],
            grade: TamanhoElemento::Fino,
            metas: vec![crate::estudo_fisica::MetaEscoamento { grandeza: crate::estudo_fisica::GrandezaMeta::Queda, limite: 500., maximo: true }],
        });
        let volta: Document = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(volta.escoamento, d.escoamento);
    }
}
