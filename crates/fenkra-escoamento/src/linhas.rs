// SPDX-License-Identifier: LGPL-2.1-or-later
//! Linhas de corrente: o caminho de uma partícula solta no fluido, para desenhar no 3D.

use crate::calculo::Resultado;
use crate::geometria::V3;
use crate::nucleo::FORA;

#[derive(Clone, Debug, Default)]
pub struct Linha {
    /// mm
    pub pontos: Vec<[f32; 3]>,
    /// velocidade em cada ponto, m/s
    pub veloc: Vec<f32>,
    /// instante em que a partícula passa em cada ponto, s
    pub tempo: Vec<f32>,
}

impl Resultado {
    /// Velocidade (m/s) e pressão (Pa) no ponto, misturando as oito células vizinhas. Do lado da parede a
    /// velocidade cai a zero. `None` fora do fluido.
    pub fn em(&self, p: V3) -> Option<[f64; 4]> {
        let g: V3 = std::array::from_fn(|k| (p[k] - self.origem[k]) / self.passo);
        if (0..3).any(|k| g[k] < 0. || g[k] >= self.dims[k] as f64) {
            return None;
        }
        let em = |q: [usize; 3]| self.mapa[q[0] + self.dims[0] * (q[1] + self.dims[1] * q[2])];
        if em(g.map(|v| v as usize)) == FORA {
            return None;
        }
        let (mut u, mut pr, mut peso) = ([0.; 3], 0., 0.);
        for canto in 0..8 {
            let (mut w, mut q) = (1., [0; 3]);
            for k in 0..3 {
                let x = g[k] - 0.5;
                let (i, t) = (x.floor(), x - x.floor());
                let d = canto >> k & 1;
                w *= if d == 1 { t } else { 1. - t };
                q[k] = (i as i64 + d as i64).clamp(0, self.dims[k] as i64 - 1) as usize;
            }
            let c = em(q);
            if c != FORA {
                let v = self.campo[c as usize];
                (0..3).for_each(|k| u[k] += w * v[k] as f64);
                pr += w * v[3] as f64;
                peso += w;
            }
        }
        (peso > 0.).then(|| [u[0], u[1], u[2], pr / peso])
    }

    /// Linhas que saem da entrada, umas `quantas`, espalhadas por igual na seção.
    pub fn linhas(&self, quantas: usize) -> Vec<Linha> {
        let sementes = &self.sementes;
        if sementes.is_empty() || quantas == 0 {
            return vec![];
        }
        // uma a cada `pula` células nas duas direções do plano
        let pula = ((sementes.len() as f64 / quantas as f64).sqrt().round() as usize).max(1);
        sementes.iter().filter(|s| s.0 % pula == pula / 2 && s.1 % pula == pula / 2).map(|s| self.linha(s.2)).filter(|l| l.pontos.len() > 2).collect()
    }

    /// Segue o fluido a partir de `p`, em passos de meia célula (ponto médio).
    pub fn linha(&self, p: V3) -> Linha {
        let mut l = Linha::default();
        let (mut p, mut t) = (p, 0.);
        let lento = 1e-4 * self.veloc_max;
        for _ in 0..8 * (self.dims[0] + self.dims[1] + self.dims[2]) {
            let Some(u) = self.em(p) else { break };
            let v = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
            if v <= lento {
                break;
            }
            l.pontos.push(p.map(|x| x as f32));
            l.veloc.push(v as f32);
            l.tempo.push(t as f32);
            let anda = |u: [f64; 4], v: f64, h: f64| -> V3 { std::array::from_fn(|k| p[k] + u[k] / v * h) };
            let Some(m) = self.em(anda(u, v, self.passo * 0.25)) else { break };
            let vm = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
            if vm <= lento {
                break;
            }
            let novo = anda(m, vm, self.passo * 0.5);
            t += self.passo * 0.5e-3 / vm;
            p = novo;
        }
        l
    }
}
