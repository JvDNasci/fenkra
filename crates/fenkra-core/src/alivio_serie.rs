// SPDX-License-Identifier: LGPL-2.1-or-later
//! Regra dos furos de alívio em série na alma de uma nervura ou caverna (B582, ADR 0151): os centros e os
//! diâmetros saem da altura local da alma, sem sketch. O cálculo mora em `fenkra_solidos::chapa_alivio`.

use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct SerieAlivio {
    /// reparte por passo em vez de quantidade
    #[serde(default)]
    pub por_passo: bool,
    pub n: String,
    pub passo: String,
    /// diâmetro do furo dividido pela altura da alma naquele lugar
    pub proporcao: String,
    /// chapa plana que sobra do pé do colar até a borda da alma, outro furo ou o colar vizinho (mm)
    pub margem: String,
    /// abaixo deste diâmetro o furo não é feito
    pub d_min: String,
    /// maior diâmetro; `None` não limita
    #[serde(default)]
    pub d_max: Option<String>,
}

impl Default for SerieAlivio {
    /// Valores de partida do programa, sem norma.
    fn default() -> Self {
        SerieAlivio { por_passo: false, n: "4".into(), passo: "80".into(), proporcao: "0.5".into(), margem: "10".into(), d_min: "10".into(), d_max: None }
    }
}

impl SerieAlivio {
    pub fn expressoes(&mut self) -> impl Iterator<Item = &mut String> + '_ {
        [&mut self.n, &mut self.passo, &mut self.proporcao, &mut self.margem, &mut self.d_min].into_iter().chain(self.d_max.as_mut())
    }
}
