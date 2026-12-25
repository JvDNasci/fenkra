// SPDX-License-Identifier: LGPL-2.1-or-later
//! Camadas e aparência de linha (B602 e B607).
//!
//! A aparência de um traço é resolvida do mais específico para o mais geral: **linha**, **peça**,
//! **vista** e **camada**. Cada nível só diz o que quer mudar; o resto vem do nível de baixo.

use serde::{Deserialize, Serialize};

/// Tipo de traço.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum TipoTraco {
    #[default]
    Continua,
    Tracejada,
    TracoPonto,
}

impl TipoTraco {
    pub const TODOS: [TipoTraco; 3] = [TipoTraco::Continua, TipoTraco::Tracejada, TipoTraco::TracoPonto];
    pub fn label(self) -> &'static str {
        match self {
            TipoTraco::Continua => "Contínua",
            TipoTraco::Tracejada => "Tracejada",
            TipoTraco::TracoPonto => "Traço-ponto",
        }
    }
    /// Pelo nome do tipo de linha de um arquivo DXF.
    pub fn do_nome_dxf(nome: &str) -> TipoTraco {
        let n = nome.to_uppercase();
        if n.contains("CENTER") || n.contains("DASHDOT") || n.contains("CENTRO") || n.contains("PONTO") {
            TipoTraco::TracoPonto
        } else if n.contains("DASH") || n.contains("HIDDEN") || n.contains("TRAC") {
            TipoTraco::Tracejada
        } else {
            TipoTraco::Continua
        }
    }
}

/// O que um nível muda no traço; `None` deixa como vem do nível mais geral.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Aparencia {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cor: Option<[u8; 3]>,
    /// mm no papel
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub espessura: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tipo: Option<TipoTraco>,
}

impl Aparencia {
    pub fn vazia(&self) -> bool {
        *self == Aparencia::default()
    }
    /// `self` (mais específica) por cima de `base` (mais geral).
    pub fn sobre(&self, base: &Aparencia) -> Aparencia {
        Aparencia { cor: self.cor.or(base.cor), espessura: self.espessura.or(base.espessura), tipo: self.tipo.or(base.tipo) }
    }
    /// Junta os quatro níveis, na ordem de prioridade.
    pub fn resolver(linha: &Aparencia, peca: &Aparencia, vista: &Aparencia, camada: &Aparencia) -> Aparencia {
        linha.sobre(peca).sobre(vista).sobre(camada)
    }
}

fn sim() -> bool {
    true
}

/// Camada: nome, aparência e os três interruptores.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Camada {
    pub nome: String,
    #[serde(default)]
    pub estilo: Aparencia,
    #[serde(default = "sim")]
    pub ligada: bool,
    #[serde(default)]
    pub travada: bool,
    #[serde(default = "sim")]
    pub imprime: bool,
}

impl Camada {
    pub fn nova(nome: &str) -> Self {
        Camada { nome: nome.into(), estilo: Aparencia::default(), ligada: true, travada: false, imprime: true }
    }
}

/// Cor do índice da paleta de 256 do DXF. O 7 (preto no papel) e os fora da faixa são a cor padrão.
pub fn cor_do_indice(i: u16) -> Option<[u8; 3]> {
    Some(match i {
        1 => [255, 0, 0],
        2 => [200, 160, 0],
        3 => [0, 150, 0],
        4 => [0, 140, 170],
        5 => [0, 0, 255],
        6 => [190, 0, 190],
        8 => [110, 110, 110],
        9 => [160, 160, 160],
        10..=249 => {
            // 24 matizes de 15 graus, cada um com 5 claridades (par cheia, ímpar lavada)
            let matiz = ((i - 10) / 10) as f64 * 15.;
            let k = (i - 10) % 10;
            let v = [1., 0.8, 0.6, 0.5, 0.3][(k / 2) as usize];
            let s = if k % 2 == 0 { 1. } else { 0.5 };
            let f = |n: f64| {
                let a = (n + matiz / 60.) % 6.;
                (255. * v * (1. - s * a.min(4. - a).clamp(0., 1.))).round() as u8
            };
            [f(5.), f(3.), f(1.)]
        }
        250..=254 => {
            let c = 50 + (i - 250) as u8 * 40;
            [c, c, c]
        }
        _ => return None,
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn prioridade_linha_peca_vista_camada() {
        let a = |cor: Option<u8>, e: Option<f64>| Aparencia { cor: cor.map(|c| [c; 3]), espessura: e, tipo: None };
        let r = Aparencia::resolver(&a(Some(1), None), &a(Some(2), Some(0.7)), &a(None, Some(0.5)), &a(Some(4), Some(0.25)));
        assert_eq!((r.cor, r.espessura), (Some([1; 3]), Some(0.7)));
        let r = Aparencia::resolver(&a(None, None), &a(None, None), &a(None, Some(0.5)), &a(Some(4), Some(0.25)));
        assert_eq!((r.cor, r.espessura), (Some([4; 3]), Some(0.5)));
        assert_eq!(cor_do_indice(7), None);
        assert_eq!(cor_do_indice(10), Some([255, 0, 0]));
        assert_eq!(cor_do_indice(90), Some([0, 255, 0]));
        assert_eq!(TipoTraco::do_nome_dxf("HIDDEN2"), TipoTraco::Tracejada);
        assert_eq!(TipoTraco::do_nome_dxf("CENTER"), TipoTraco::TracoPonto);
    }
}
