// SPDX-License-Identifier: LGPL-2.1-or-later
//! Peças que os modos de vibração e o calor (B194) dividem, sobre a grade ligada do motor estático.

use super::{norma, Apoio, Elem, LIVRE, PRESA};
use crate::elemento::G3;
use crate::grade::{area_vet, Celula, Grade, V3};
use crate::{ErroSim, MalhaFechada};
use std::collections::HashMap;

/// Matriz 20 × 20 de um elemento com uma incógnita por nó, por linhas.
pub(super) type Escalar = [f64; 400];

/// Cópia da malha com as normais para fora; erro se as áreas orientadas não se anulam.
pub(super) fn orientada(m: &MalhaFechada) -> Result<MalhaFechada, ErroSim> {
    let mut malha = m.clone();
    if malha.volume() < 0. {
        for t in &mut malha.tri {
            t.swap(1, 2);
        }
    }
    let (soma, total) = (0..malha.tri.len()).fold(([0.; 3], 0.), |(s, t): (V3, f64), i| {
        let a = area_vet(&malha.pontos(i));
        ([s[0] + a[0], s[1] + a[1], s[2] + a[2]], t + norma(a))
    });
    if total <= 0. || norma(soma) > 1e-4 * total {
        return Err(ErroSim::MalhaAberta);
    }
    Ok(malha)
}

/// Pontos de integração do material da célula: posição na referência e volume que representam.
pub(super) fn volume_de(g: &Grade, c: usize) -> Vec<(V3, f64)> {
    if let Celula::Cortada(i) = g.celulas[c] {
        return g.cortadas[i as usize].pontos.clone();
    }
    let d = g.dim(c);
    let v = d[0] * d[1] * d[2] / 8.;
    let mut p = Vec::with_capacity(27);
    for a in G3 {
        for b in G3 {
            for q in G3 {
                p.push(([a.0, b.0, q.0], a.1 * b.1 * q.1 * v));
            }
        }
    }
    p
}

/// Lado médio da célula.
pub(super) fn lado(g: &Grade, c: usize) -> f64 {
    let d = g.dim(c);
    (d[0] * d[1] * d[2]).cbrt()
}

/// Direções presas numa face, como soma de d·dᵀ nos eixos da grade.
pub(super) fn presa(g: &Grade, fixas: &[u32], apoios: &[Apoio], face: u32) -> [V3; 3] {
    if fixas.contains(&face) {
        return PRESA;
    }
    let mut p = LIVRE;
    for a in apoios.iter().filter(|a| a.face == face) {
        for (_, eixo) in a.eixos.iter().zip(PRESA).filter(|(sim, _)| **sim) {
            let d = g.rot.ida(eixo);
            for i in 0..3 {
                for j in 0..3 {
                    p[i][j] += d[i] * d[j];
                }
            }
        }
    }
    p
}

/// `Tᵀ K T` de uma matriz escalar: uma linha por nó livre do elemento.
pub(super) fn reduzir_escalar(el: &Elem, k: &Escalar) -> Vec<f64> {
    let n = el.nos.len();
    let Some(t) = &el.t else { return k.to_vec() };
    let mut kt = vec![0.; 20 * n];
    for p in 0..20 {
        for q in 0..20 {
            for j in 0..n {
                kt[p * n + j] += k[p * 20 + q] * t[q * n + j];
            }
        }
    }
    let mut r = vec![0.; n * n];
    for p in 0..20 {
        for i in 0..n {
            let w = t[p * n + i];
            if w != 0. {
                for j in 0..n {
                    r[i * n + j] += w * kt[p * n + j];
                }
            }
        }
    }
    r
}


/// Guarda uma matriz por tamanho de célula cheia: elas se repetem muito.
pub(super) struct PorTamanho<M> {
    escala: f64,
    feitas: HashMap<[i64; 3], M>,
}

impl<M> PorTamanho<M> {
    pub(super) fn nova(g: &Grade, celulas: impl Iterator<Item = usize>, faz: impl Fn(usize) -> M) -> Self {
        let escala = g.linhas.iter().map(|l| l[l.len() - 1] - l[0]).fold(0., f64::max);
        let mut s = PorTamanho { escala, feitas: HashMap::new() };
        for c in celulas.filter(|c| g.celulas[*c] == Celula::Cheia) {
            let k = s.chave(g, c);
            if s.feitas.len() < 1000 && !s.feitas.contains_key(&k) {
                s.feitas.insert(k, faz(c));
            }
        }
        s
    }
    fn chave(&self, g: &Grade, c: usize) -> [i64; 3] {
        g.dim(c).map(|v| (v / self.escala * 1e9).round() as i64)
    }
    pub(super) fn da(&self, g: &Grade, c: usize) -> Option<&M> {
        if g.celulas[c] != Celula::Cheia {
            return None;
        }
        self.feitas.get(&self.chave(g, c))
    }
}
