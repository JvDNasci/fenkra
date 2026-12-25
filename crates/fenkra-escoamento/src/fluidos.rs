// SPDX-License-Identifier: LGPL-2.1-or-later
//! Fluidos de partida, a 20 °C e pressão atmosférica. Fontes em `docs/arquitetura/procedencia.md`.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fluido {
    /// kg/m³
    pub densidade: f64,
    /// viscosidade dinâmica, Pa·s
    pub viscosidade: f64,
}

impl Fluido {
    /// Viscosidade cinemática, m²/s.
    pub fn cinematica(&self) -> f64 {
        self.viscosidade / self.densidade
    }
}

/// Nome e propriedades. O óleo e a glicerina mudam muito com a temperatura: a interface avisa.
pub const FLUIDOS: [(&str, Fluido); 4] = [
    ("Água", Fluido { densidade: 998., viscosidade: 1.002e-3 }),
    ("Ar", Fluido { densidade: 1.204, viscosidade: 1.82e-5 }),
    ("Óleo SAE 30", Fluido { densidade: 879., viscosidade: 0.287 }),
    ("Glicerina", Fluido { densidade: 1261., viscosidade: 1.49 }),
];
