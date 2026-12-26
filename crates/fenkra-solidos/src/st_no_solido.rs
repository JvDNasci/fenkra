// SPDX-License-Identifier: LGPL-2.1-or-later
//! Ponto dentro de um sólido fechado pela malha dele (B631). A verificação das soldas faz milhares
//! dessas perguntas, e a distância exata do kernel a cada uma dominava o tempo da conta.

use crate::geo3d::{self, V3};
use fenkra_kernel::{cross, Shape};

/// Triângulos do sólido (vértice e duas arestas).
pub(crate) struct Malha(Vec<[V3; 3]>);

/// Direções sem alinhamento com as faces usuais; a maioria decide quando um raio raspa uma aresta.
const DIRECOES: [V3; 3] = [[0.5309, 0.6157, 0.5821], [-0.7211, 0.2969, 0.6260], [0.1777, -0.8389, 0.5145]];

impl Malha {
    pub fn de(s: &Shape) -> Option<Malha> {
        let m = s.mesh_angle(0.05, 0.2).ok()?;
        let p = |i: u32| {
            let k = i as usize * 3;
            [m.positions[k] as f64, m.positions[k + 1] as f64, m.positions[k + 2] as f64]
        };
        Self::de_triangulos(m.indices.chunks_exact(3).map(|t| [p(t[0]), p(t[1]), p(t[2])]))
    }

    pub fn de_triangulos(t: impl Iterator<Item = [V3; 3]>) -> Option<Malha> {
        let v: Vec<[V3; 3]> = t.map(|[a, b, c]| [a, geo3d::sub(b, a), geo3d::sub(c, a)]).collect();
        (!v.is_empty()).then_some(Malha(v))
    }

    /// Distâncias em que o raio de `o` no sentido `d` (unitário) cruza a superfície.
    fn cruzamentos<'a>(&'a self, o: V3, d: V3) -> impl Iterator<Item = f64> + 'a {
        self.0.iter().filter_map(move |[a, e1, e2]| {
            let h = cross(d, *e2);
            let det = geo3d::dot(*e1, h);
            if det.abs() < 1e-12 {
                return None;
            }
            let s = geo3d::sub(o, *a);
            let u = geo3d::dot(s, h) / det;
            let q = cross(s, *e1);
            let v = geo3d::dot(d, q) / det;
            let t = geo3d::dot(*e2, q) / det;
            (u >= 0. && v >= 0. && u + v <= 1. && t > 1e-9).then_some(t)
        })
    }

    pub fn contem(&self, p: V3) -> bool {
        DIRECOES.iter().filter(|d| geo3d::unit(**d).is_some_and(|d| self.cruzamentos(p, d).count() % 2 == 1)).count() >= 2
    }

    /// Distância até a superfície.
    fn distancia(&self, p: V3) -> f64 {
        self.0.iter().map(|[a, e1, e2]| ate_o_triangulo(p, *a, *e1, *e2)).fold(f64::MAX, f64::min)
    }

    /// Distância com sinal (negativa) quando `p` está mais de 1 µm dentro.
    pub fn profundidade(&self, p: V3) -> Option<f64> {
        if !self.contem(p) {
            return None;
        }
        let d = self.distancia(p);
        (d > 1e-3).then_some(-d)
    }

    /// Quanto se anda de `p`, dentro do sólido, no sentido `dir` até sair.
    pub fn ate_sair(&self, p: V3, dir: V3) -> Option<f64> {
        let d = geo3d::unit(dir)?;
        self.cruzamentos(p, d).reduce(f64::min)
    }
}

/// Distância de um ponto a um triângulo (dado por um vértice e duas arestas): a projeção no plano,
/// quando cai dentro, senão o mais perto dos três lados.
fn ate_o_triangulo(p: V3, a: V3, e1: V3, e2: V3) -> f64 {
    let w = geo3d::sub(p, a);
    let (d11, d12, d22) = (geo3d::dot(e1, e1), geo3d::dot(e1, e2), geo3d::dot(e2, e2));
    let (w1, w2) = (geo3d::dot(w, e1), geo3d::dot(w, e2));
    let det = d11 * d22 - d12 * d12;
    if det > 1e-18 {
        let (u, v) = ((d22 * w1 - d12 * w2) / det, (d11 * w2 - d12 * w1) / det);
        if u >= 0. && v >= 0. && u + v <= 1. {
            let n = geo3d::add(geo3d::mul(e1, u), geo3d::mul(e2, v));
            return geo3d::norm(geo3d::sub(w, n));
        }
    }
    let lado = |o: V3, d: V3| {
        let w = geo3d::sub(p, o);
        let l2 = geo3d::dot(d, d);
        let t = if l2 > 0. { (geo3d::dot(w, d) / l2).clamp(0., 1.) } else { 0. };
        geo3d::norm(geo3d::sub(w, geo3d::mul(d, t)))
    };
    lado(a, e1).min(lado(a, e2)).min(lado(geo3d::add(a, e1), geo3d::sub(e2, e1)))
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Cubo de lado 10 com um canto na origem, em 12 triângulos.
    fn cubo() -> Malha {
        let p = |i: usize| [if i & 1 > 0 { 10. } else { 0. }, if i & 2 > 0 { 10. } else { 0. }, if i & 4 > 0 { 10. } else { 0. }];
        let faces = [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]];
        Malha::de_triangulos(faces.into_iter().flat_map(|f| [[p(f[0]), p(f[1]), p(f[2])], [p(f[0]), p(f[2]), p(f[3])]])).unwrap()
    }

    #[test]
    fn dentro_fora_profundidade_e_saida() {
        let c = cubo();
        assert!(c.contem([5., 5., 5.]));
        assert!(!c.contem([15., 5., 5.]));
        assert!(!c.contem([-0.01, 5., 5.]));
        assert!((c.profundidade([2., 5., 5.]).unwrap() + 2.).abs() < 1e-9);
        assert!(c.profundidade([0.0005, 5., 5.]).is_none(), "na casca não conta");
        assert!((c.ate_sair([2., 5., 5.], [1., 0., 0.]).unwrap() - 8.).abs() < 1e-9);
    }
}
