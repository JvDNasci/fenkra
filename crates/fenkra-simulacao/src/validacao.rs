// SPDX-License-Identifier: LGPL-2.1-or-later
//! B195: casos de resposta conhecida que a pessoa roda no próprio computador. O erro mostrado é o medido
//! na hora, pelo mesmo motor da peça; nada vem de uma tabela gravada.
//!
//! Todos em aço, E = 200 000 MPa e ν = 0,3. A conta à mão de cada referência está ao lado do caso.

use crate::contato::resolver_contato;
use crate::flambagem::resolver_flambagem;
use crate::{Apoio, Carga, Controle, ErroSim, Interno, MalhaFechada, Material, Modelo, Resultado};

/// Material dos casos.
pub const ACO: Material = Material { e: Some(200_000.), nu: 0.3, escoamento: Some(250.), densidade: 7.85 };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caso {
    BarraPuxada,
    BalancoFlecha,
    BalancoTensao,
    BiapoiadaFlecha,
    BiapoiadaTensao,
    PlacaComFuro,
    /// B160
    EulerBalanco,
    EulerApoiada,
    TiraQueDescola,
    /// B194
    BalancoFrequencia,
    BiapoiadaFrequencia,
    BarraCalor,
    ParedeConveccao,
    BarraTermica,
}

/// O que um caso deu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Medido {
    pub calculado: f64,
    /// diferença relativa, com sinal
    pub erro: f64,
    /// ficou dentro do limite do caso
    pub aceito: bool,
    pub segundos: f64,
}

impl Caso {
    pub const TODOS: [Caso; 14] = [
        Caso::BarraPuxada,
        Caso::BalancoFlecha,
        Caso::BalancoTensao,
        Caso::BiapoiadaFlecha,
        Caso::BiapoiadaTensao,
        Caso::PlacaComFuro,
        Caso::EulerBalanco,
        Caso::EulerApoiada,
        Caso::TiraQueDescola,
        Caso::BalancoFrequencia,
        Caso::BiapoiadaFrequencia,
        Caso::BarraCalor,
        Caso::ParedeConveccao,
        Caso::BarraTermica,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Caso::BarraPuxada => "Barra puxada: alongamento",
            Caso::BalancoFlecha => "Viga em balanço: flecha",
            Caso::BalancoTensao => "Viga em balanço: tensão",
            Caso::BiapoiadaFlecha => "Viga biapoiada: flecha",
            Caso::BiapoiadaTensao => "Viga biapoiada: tensão",
            Caso::PlacaComFuro => "Placa com furo: pico de tensão",
            Caso::EulerBalanco => "Coluna em balanço: carga de flambagem",
            Caso::EulerApoiada => "Coluna engastada e apoiada: carga de flambagem",
            Caso::TiraQueDescola => "Tira que descola da base: flecha",
            Caso::BalancoFrequencia => "Viga em balanço: frequência",
            Caso::BiapoiadaFrequencia => "Viga biapoiada: frequência",
            Caso::BarraCalor => "Barra: calor que passa",
            Caso::ParedeConveccao => "Parede com ar: temperatura",
            Caso::BarraTermica => "Barra presa e aquecida: tensão",
        }
    }

    /// A peça, a carga e a fórmula, em uma frase.
    pub fn conta(self) -> &'static str {
        match self {
            Caso::BarraPuxada => "Barra de 100 × 10 × 10 mm puxada com 10 kN: PL/AE.",
            Caso::BalancoFlecha => "Viga de 200 mm, seção 10 × 20 mm, 1 kN na ponta: PL³/3EI mais o cortante.",
            Caso::BalancoTensao => "A mesma viga em balanço, no meio do vão: Mc/I.",
            Caso::BiapoiadaFlecha => "Vão de 400 mm, seção 10 × 20 mm, 10 N/mm: 5qL⁴/384EI mais o cortante.",
            Caso::BiapoiadaTensao => "A mesma viga biapoiada, embaixo no meio do vão: qL²/8 dividido por I/c.",
            Caso::PlacaComFuro => "Placa de 200 × 100 × 4 mm com furo de 10 mm puxada a 100 MPa: fórmula de Heywood.",
            Caso::EulerBalanco => "Coluna de 200 mm, seção 10 × 20 mm, livre na ponta: π²EI/4L², menos o cortante.",
            Caso::EulerApoiada => "Coluna de 400 mm, seção 10 × 20 mm, ponta que gira sem sair do lugar: 20,19 EI/L², menos o cortante.",
            Caso::TiraQueDescola => "Tira de 200 × 10 × 5 mm apertada contra a base com 0,5 N/mm e erguida na ponta com 30 N: solta 2P/q = 120 mm e sobe qs⁴/24EI.",
            Caso::BalancoFrequencia => "Viga de 200 mm, seção 10 × 20 mm, presa numa ponta: 1,8751²/2π · √(EI/ρAL⁴), no lado fino.",
            Caso::BiapoiadaFrequencia => "Vão de 400 mm, seção 10 × 20 mm: π/2 · √(EI/ρAL⁴), no lado fino.",
            Caso::BarraCalor => "Barra de 100 × 10 × 10 mm, 50 W/(m·K), de 100 °C a 20 °C: kAΔT/L.",
            Caso::ParedeConveccao => "Parede de 20 mm, 15 W/(m·K), 100 °C de um lado e ar a 20 °C com 25 W/(m²·K) do outro: resistências em série.",
            Caso::BarraTermica => "Barra presa nas duas pontas e aquecida 100 °C, com 12 µm/(m·K): EαΔT.",
        }
    }

    pub fn unidade(self) -> &'static str {
        match self {
            Caso::BarraPuxada | Caso::BalancoFlecha | Caso::BiapoiadaFlecha | Caso::TiraQueDescola => "mm",
            Caso::EulerBalanco | Caso::EulerApoiada => "N",
            Caso::BalancoFrequencia | Caso::BiapoiadaFrequencia => "Hz",
            Caso::BarraCalor => "W",
            Caso::ParedeConveccao => "°C",
            Caso::BalancoTensao | Caso::BiapoiadaTensao | Caso::PlacaComFuro | Caso::BarraTermica => "MPa",
        }
    }

    pub fn referencia(self) -> f64 {
        // I = 10·20³/12 = 6666,67 mm⁴; κGA = 5/6 · 76923,08 · 200 = 1,28205e7 N
        const I: f64 = 10. * 8000. / 12.;
        const FRACO: f64 = 20. * 1000. / 12.;
        const ONDA: f64 = 5_047_544.7;
        const GIRO: f64 = 2.886_751_345_9;
        const KGA: f64 = 5. / 6. * (200_000. / 2.6) * 200.;
        match self {
            // 1e4·100/(100·2e5) = 0,05
            Caso::BarraPuxada => 1e4 * 100. / (100. * 2e5),
            // 1000·8e6/(3·2e5·6666,67) + 1000·200/1,28205e7 = 2 + 0,0156
            Caso::BalancoFlecha => 1000. * 8e6 / (3. * 2e5 * I) + 1000. * 200. / KGA,
            // 1000·100·10/6666,67 = 150
            Caso::BalancoTensao => 1000. * 100. * 10. / I,
            // 5·10·2,56e10/(384·2e5·6666,67) + 10·400²/(8·1,28205e7) = 2,5 + 0,0156
            Caso::BiapoiadaFlecha => 5. * 10. * 400f64.powi(4) / (384. * 2e5 * I) + 10. * 160_000. / (8. * KGA),
            // M = 10·400²/8 = 2e5; 2e5·10/6666,67 = 300
            Caso::BiapoiadaTensao => 10. * 160_000. / 8. * 10. / I,
            // d/W = 0,1: [2 + (1 − 0,1)³]/(1 − 0,1)·100 = 2,729/0,9·100 = 303,2
            Caso::PlacaComFuro => (2. + 0.9f64.powi(3)) / 0.9 * 100.,
            // eixo fraco: I = 20·10³/12 = 1666,67. π²·2e5·1666,67/(4·200²) = 20 561,7; com o cortante, 20 528,7
            Caso::EulerBalanco => com_cortante(std::f64::consts::PI.powi(2) * 2e5 * FRACO / (4. * 4e4), KGA),
            // tan(kL) = kL dá kL = 4,49341: 20,1907·2e5·1666,67/400² = 42 064; com o cortante, 41 926
            Caso::EulerApoiada => com_cortante(4.493_409_458f64.powi(2) * 2e5 * FRACO / 16e4, KGA),
            // I = 10·5³/12 = 104,167; s = 2·30/0,5 = 120. Superposição na parte solta:
            // Ps³/3EI − qs⁴/8EI = qs⁴/24EI = 0,5·120⁴/(24·2e5·104,167) = 0,20736. O cortante se anula:
            // Ps − qs²/2 = 0
            Caso::TiraQueDescola => 0.5 * 120f64.powi(4) / (24. * 2e5 * (10. * 125. / 12.)),
            // √(E/ρ) = √(2e5/7,85e-9) = 5,04755e6 mm/s; raio de giração 10/√12 = 2,88675 mm
            // 1,875104²/2π · 5,04755e6 · 2,88675/200² = 203,85
            Caso::BalancoFrequencia => 1.875_104f64.powi(2) / std::f64::consts::TAU * ONDA * GIRO / 40_000.,
            // π/2 · 5,04755e6 · 2,88675/400² = 143,05
            Caso::BiapoiadaFrequencia => std::f64::consts::FRAC_PI_2 * ONDA * GIRO / 160_000.,
            // 50 · 1e-4 · 80/0,1 = 4
            Caso::BarraCalor => 50. * 1e-4 * 80. / 0.1,
            // q = 80/(0,02/15 + 1/25) = 1935,48 W/m²; 20 + 1935,48/25 = 97,419
            Caso::ParedeConveccao => 20. + 80. / (0.02 / 15. + 1. / 25.) / 25.,
            // 2e5 · 1,2e-5 · 100 = 240
            Caso::BarraTermica => 2e5 * 1.2e-5 * 100.,
        }
    }

    /// Erro aceito, em fração.
    pub fn limite(self) -> f64 {
        match self {
            Caso::BarraPuxada | Caso::BalancoFlecha | Caso::BiapoiadaFlecha | Caso::BalancoFrequencia | Caso::BiapoiadaFrequencia => 0.01,
            Caso::BarraCalor | Caso::ParedeConveccao | Caso::BarraTermica => 0.005,
            Caso::BalancoTensao | Caso::BiapoiadaTensao => 0.02,
            Caso::EulerBalanco | Caso::EulerApoiada => 0.03,
            Caso::PlacaComFuro | Caso::TiraQueDescola => 0.05,
        }
    }

    pub fn rodar(self, ctl: &Controle) -> Result<Medido, ErroSim> {
        let modelo = |malha, fixas: &[u32], cargas, tamanho| Modelo { malha, material: ACO, fixas: fixas.to_vec(), cargas, tamanho };
        let (r, calculado) = match self {
            Caso::BarraPuxada => {
                let m = modelo(caixa(100., 10., 10.), &[0], vec![Carga::Forca { faces: vec![1], vetor: [1e4, 0., 0.] }], 2.5);
                let r = Interno.com_apoios(&m, &[], ctl)?;
                let v = media(&r, |p| p[0] > 99.99, |i| r.desloc[i][0] as f64);
                (r, v)
            }
            Caso::BalancoFlecha | Caso::BalancoTensao => {
                let m = modelo(caixa(200., 10., 20.), &[0], vec![Carga::Forca { faces: vec![1], vetor: [0., 0., -1000.] }], 5.);
                let r = Interno.com_apoios(&m, &[], ctl)?;
                let v = if self == Caso::BalancoFlecha { media(&r, |p| p[0] > 199.99, |i| -r.desloc[i][2] as f64) } else { media(&r, |p| (p[0] - 100.).abs() < 0.01 && p[2] > 19.99, |i| r.vm[i] as f64) };
                (r, v)
            }
            // meia viga: o meio do vão é plano de simetria (só X preso) e a outra ponta apoia sem impedir o giro
            Caso::BiapoiadaFlecha | Caso::BiapoiadaTensao => {
                let m = modelo(caixa(200., 10., 20.), &[], vec![Carga::Pressao { faces: vec![5], valor: 1. }], 5.);
                let r = Interno.com_apoios(&m, &[Apoio { face: 0, eixos: [true, false, false] }, Apoio { face: 1, eixos: [false, true, true] }], ctl)?;
                let v = if self == Caso::BiapoiadaFlecha { media(&r, |p| p[0] < 0.01, |i| -r.desloc[i][2] as f64) } else { media(&r, |p| p[0] < 0.01 && p[2] < 0.01, |i| r.vm[i] as f64) };
                (r, v)
            }
            Caso::PlacaComFuro => {
                let m = modelo(placa_furada(200., 100., 4., 5., 192), &[0], vec![Carga::Pressao { faces: vec![1], valor: -100. }], 2.5);
                let r = Interno.com_apoios(&m, &[], ctl)?;
                let v = r.pos.iter().zip(&r.vm).filter(|(p, _)| p[0].hypot(p[1]) < 5.01).map(|x| *x.1 as f64).fold(0., f64::max);
                (r, v)
            }
            // 1 kN de compressão: o fator vezes 1000 é a carga crítica
            Caso::EulerBalanco | Caso::EulerApoiada => {
                let l = if self == Caso::EulerBalanco { 200. } else { 400. };
                let m = modelo(caixa(l, 10., 20.), &[0], vec![Carga::Forca { faces: vec![1], vetor: [-1000., 0., 0.] }], 5.);
                let ap = [Apoio { face: 1, eixos: [false, true, true] }];
                let f = resolver_flambagem(&m, if self == Caso::EulerBalanco { &[] } else { &ap }, 1, ctl)?;
                let v = f.modos.first().map_or(f64::NAN, |x| x.fator * 1000.);
                (f.estatico, v)
            }
            Caso::TiraQueDescola => {
                let cargas = vec![Carga::Pressao { faces: vec![5], valor: 0.05 }, Carga::Forca { faces: vec![1], vetor: [0., 0., 30.] }];
                let r = resolver_contato(&modelo(caixa(200., 10., 5.), &[0], cargas, 2.5), &[], &[4], ctl)?.resultado;
                let v = media(&r, |p| p[0] > 199.99, |i| r.desloc[i][2] as f64);
                (r, v)
            }
            Caso::BalancoFrequencia | Caso::BiapoiadaFrequencia | Caso::BarraCalor | Caso::ParedeConveccao | Caso::BarraTermica => {
                let (v, segundos) = crate::validacao_fisica::rodar(self, ctl)?;
                (Resultado { segundos, ..Default::default() }, v)
            }
        };
        let erro = calculado / self.referencia() - 1.;
        Ok(Medido { calculado, erro, aceito: erro.abs() <= self.limite(), segundos: r.segundos })
    }
}

/// Carga crítica com a coluna que também cede ao cortante: 1/P = 1/P₀ + 1/κGA.
fn com_cortante(p: f64, kga: f64) -> f64 {
    p / (1. + p / kga)
}

/// Média de um valor nos pontos escolhidos; NaN se não há nenhum, e aí o caso não é aceito.
pub(crate) fn media(r: &Resultado, onde: impl Fn(&[f32; 3]) -> bool, valor: impl Fn(usize) -> f64) -> f64 {
    let v: Vec<f64> = (0..r.pos.len()).filter(|i| onde(&r.pos[*i])).map(valor).collect();
    v.iter().sum::<f64>() / v.len() as f64
}

/// Caixa com um canto na origem. Faces: 0 x = 0, 1 x = l, 2 y = 0, 3 y = b, 4 z = 0, 5 z = h.
pub fn caixa(l: f64, b: f64, h: f64) -> MalhaFechada {
    let p = |i: usize| [if i & 1 == 1 { l } else { 0. }, if i & 2 == 2 { b } else { 0. }, if i & 4 == 4 { h } else { 0. }];
    let q: [[u32; 4]; 6] = [[0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6]];
    let mut m = MalhaFechada { pos: (0..8).map(p).collect(), ..Default::default() };
    for (f, c) in q.iter().enumerate() {
        m.tri.extend([[c[0], c[1], c[2]], [c[0], c[2], c[3]]]);
        m.face.extend([f as u32; 2]);
    }
    m
}

/// Placa centrada com furo passante de raio `r` em `n` lados (múltiplo de 8). Faces: 0 x−, 1 x+, 2 y−, 3 y+,
/// 4 baixo, 5 cima, 6 furo.
pub fn placa_furada(l: f64, b: f64, t: f64, r: f64, n: usize) -> MalhaFechada {
    use std::f64::consts::{FRAC_PI_2, TAU};
    let mut m = MalhaFechada::default();
    let canto = b.atan2(l);
    // metade dos passos de cada quadrante até o canto e metade depois: o canto exato entra no contorno
    let ang = |i: usize| {
        let q = n / 4;
        let (s, k) = (i / q, i % q);
        let c = if s % 2 == 0 { canto } else { FRAC_PI_2 - canto };
        let h = q / 2;
        let a = if k < h { c * k as f64 / h as f64 } else { c + (FRAC_PI_2 - c) * (k - h) as f64 / h as f64 };
        s as f64 * FRAC_PI_2 + a
    };
    for z in [0., t] {
        for i in 0..n {
            let a = ang(i);
            m.pos.push([r * a.cos(), r * a.sin(), z]);
        }
        for i in 0..n {
            let a = ang(i);
            let e = (l / 2. / a.cos().abs().max(1e-12)).min(b / 2. / a.sin().abs().max(1e-12));
            m.pos.push([e * a.cos(), e * a.sin(), z]);
        }
    }
    let id = |z: usize, fora: usize, i: usize| (z * 2 * n + fora * n + i % n) as u32;
    for i in 0..n {
        let am = (ang(i) + if i + 1 == n { TAU } else { ang(i + 1) }) / 2.;
        let em_x = am.cos().abs() * b > am.sin().abs() * l;
        let lado = match (em_x, am.cos() > 0., am.sin() > 0.) {
            (true, false, _) => 0,
            (true, true, _) => 1,
            (false, _, false) => 2,
            (false, _, true) => 3,
        };
        for (q, f) in [
            ([id(1, 0, i), id(1, 1, i), id(1, 1, i + 1), id(1, 0, i + 1)], 5),
            ([id(0, 0, i), id(0, 0, i + 1), id(0, 1, i + 1), id(0, 1, i)], 4),
            ([id(0, 0, i), id(1, 0, i), id(1, 0, i + 1), id(0, 0, i + 1)], 6),
            ([id(0, 1, i), id(0, 1, i + 1), id(1, 1, i + 1), id(1, 1, i)], lado),
        ] {
            m.tri.extend([[q[0], q[1], q[2]], [q[0], q[2], q[3]]]);
            m.face.extend([f; 2]);
        }
    }
    m
}
