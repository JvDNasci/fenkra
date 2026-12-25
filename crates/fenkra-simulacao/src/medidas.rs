// SPDX-License-Identifier: LGPL-2.1-or-later
//! Espessura e vãos da peça por raios, e o tamanho automático do elemento.

use crate::grade::{area_vet, caixa, cruz, dot, norma, raio_concavo, sub, V3};
use crate::sistema::em_paralelo;
use crate::MalhaFechada;

/// Paredes e vãos mais estreitos (mm). `None` no vão = nenhuma parede de frente para outra por fora.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Medidas {
    pub espessura: f64,
    pub vao: Option<f64>,
    pub diagonal: f64,
    pub volume: f64,
    /// menor raio de furo ou canto arredondado por dentro
    pub raio_concavo: Option<f64>,
    /// há canto vivo por dentro (raio zero)
    pub canto_vivo: bool,
}

/// Distância até o primeiro triângulo voltado contra o raio (ou a favor, para sair do material).
fn raio(m: &MalhaFechada, o: V3, d: V3, saindo: bool, ignora: usize) -> Option<f64> {
    let mut melhor = f64::MAX;
    for (t, tri) in m.tri.iter().enumerate() {
        if t == ignora {
            continue;
        }
        let p = tri.map(|i| m.pos[i as usize]);
        let (e1, e2) = (sub(p[1], p[0]), sub(p[2], p[0]));
        let h = cruz(d, e2);
        let a = dot(e1, h);
        // a > 0: o raio bate na frente do triângulo (entra no material)
        if (a > 0.) == saindo || a.abs() < 1e-14 {
            continue;
        }
        let s = sub(o, p[0]);
        let u = dot(s, h) / a;
        let q = cruz(s, e1);
        let v = dot(d, q) / a;
        if u < 0. || v < 0. || u + v > 1. {
            continue;
        }
        let x = dot(e2, q) / a;
        if x > 1e-9 && x < melhor {
            melhor = x;
        }
    }
    (melhor < f64::MAX).then_some(melhor)
}

/// Mede por amostras: pontos espalhados pela área, um raio para dentro e um para fora.
pub fn medir(m: &MalhaFechada) -> Medidas {
    let (lo, hi) = caixa(&m.pos);
    let diagonal = norma(sub(hi, lo));
    let areas: Vec<f64> = (0..m.tri.len()).map(|t| norma(area_vet(&m.pontos(t)))).collect();
    let total: f64 = areas.iter().sum();
    let n = (40_000_000 / m.tri.len().max(1)).clamp(60, 1500);
    let mut amostras = vec![];
    let (mut soma, mut k) = (0., 0usize);
    for (t, a) in areas.iter().enumerate() {
        soma += a;
        while soma >= (k as f64 + 0.5) * total / n as f64 && k < n {
            // posição quase aleatória e repetível no triângulo
            let (mut u, mut v) = ((k as f64 * 0.754_877_666) % 1., (k as f64 * 0.569_840_291) % 1.);
            if u + v > 1. {
                (u, v) = (1. - u, 1. - v);
            }
            amostras.push((t, u, v));
            k += 1;
        }
    }
    let r = em_paralelo(&amostras, |(t, u, v)| {
        let p = m.pontos(*t);
        let a = area_vet(&p);
        let nn = a.map(|x| x / norma(a).max(1e-300));
        let o = [0, 1, 2].map(|k| p[0][k] + (p[1][k] - p[0][k]) * u + (p[2][k] - p[0][k]) * v);
        (raio(m, o, nn.map(|x| -x), true, *t), raio(m, o, nn, false, *t))
    });
    // o canto vivo dá medidas quase nulas: vale o valor passado por 3% das amostras
    let menor = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v.get(v.len() * 3 / 100).copied()
    };
    let minimo_vao = r.len() / 50;
    let vaos: Vec<f64> = r.iter().filter_map(|x| x.1).collect();
    let (raio_concavo, canto_vivo) = raio_concavo(m);
    Medidas { espessura: menor(r.iter().filter_map(|x| x.0).collect()).unwrap_or(diagonal), vao: (vaos.len() > minimo_vao).then(|| menor(vaos)).flatten(), diagonal, volume: m.volume().abs(), raio_concavo, canto_vivo }
}

/// Refino pedido sem número: quantos elementos, mais ou menos, a peça recebe.
pub fn tamanho_automatico(d: &Medidas, elementos: f64) -> f64 {
    let h = (d.volume / elementos).cbrt();
    // parede fina pede elemento menor que ela, até o limite do que cabe na memória
    let fino = (d.volume / 14_000.).cbrt();
    let h = h.min(d.espessura.max(fino));
    // dois algarismos bastam e ficam legíveis
    let p = 10f64.powf(h.log10().floor() - 1.);
    (h / p).floor() * p
}
