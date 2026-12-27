// SPDX-License-Identifier: LGPL-2.1-or-later
//! Como cada carga se espalha na superfície e no corpo, já no referencial da grade.

use crate::grade::{area_vet, cruz, dot, norma, sub, Rot};
use crate::{Carga, MalhaFechada};

type V3 = [f64; 3];

enum Espalha {
    Uniforme(V3),
    Normal(f64),
    /// direção da força e a escala da pressão
    Mancal(V3, f64),
    /// centro da área e o vetor que, cruzado com o braço, dá a tração
    Momento(V3, V3),
    Corpo,
}

pub(crate) struct Cargas<'a> {
    cargas: &'a [Carga],
    espalha: Vec<Espalha>,
    fixa: V3,
    giros: Vec<[V3; 3]>,
}

fn soma(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Resolve J·x = m, com J simétrica 3 × 3.
fn resolver3(j: [V3; 3], m: V3) -> V3 {
    let c = [cruz(j[1], j[2]), cruz(j[2], j[0]), cruz(j[0], j[1])];
    let d = dot(j[0], c[0]);
    if d.abs() < 1e-300 {
        return [0.; 3];
    }
    [0, 1, 2].map(|i| (c[0][i] * m[0] + c[1][i] * m[1] + c[2][i] * m[2]) / d)
}

impl<'a> Cargas<'a> {
    /// `malha` e cargas no referencial da peça; o que sai daqui está no da grade, girado por `rot`.
    pub fn novas(cargas: &'a [Carga], malha: &MalhaFechada, rot: &Rot) -> Self {
        let tris = |faces: &'a [u32]| (0..malha.tri.len()).filter(move |t| faces.contains(&malha.face[*t])).map(|t| malha.pontos(t));
        // o mesmo que `rot.ida`, para vetores: a grade só gira, não desloca
        let ida = |v: &V3| rot.ida(*v);
        let espalha = cargas
            .iter()
            .map(|c| match c {
                Carga::Forca { faces, vetor } => Espalha::Uniforme(ida(vetor).map(|v| v / malha.area(faces))),
                Carga::Pressao { valor, .. } => Espalha::Normal(*valor),
                Carga::Mancal { faces, vetor } => {
                    let (f, n) = (*vetor, norma(*vetor));
                    let u = f.map(|x| x / n.max(1e-300));
                    // soma de A·cos² no lado encostado: é o que dá a força pedida
                    let s: f64 = tris(faces).map(|p| area_vet(&p)).map(|a| (-dot(a, u)).max(0.).powi(2) / norma(a).max(1e-300)).sum();
                    if s > 1e-6 * malha.area(faces) { Espalha::Mancal(ida(&u), n / s) } else { Espalha::Uniforme(ida(&f).map(|v| v / malha.area(faces))) }
                }
                Carga::Momento { faces, vetor } => {
                    let area = malha.area(faces).max(1e-300);
                    // pontos médios das arestas: exatos até o segundo grau
                    let pontos = || tris(faces).flat_map(|p| {
                        let w = norma(area_vet(&p)) / 3.;
                        [0, 1, 2].map(|i| (soma(p[i], p[(i + 1) % 3]).map(|x| x / 2.), w))
                    });
                    let c = pontos().fold([0.; 3], |a, (x, w)| soma(a, x.map(|v| v * w / area)));
                    let mut j = [[0.; 3]; 3];
                    for (x, w) in pontos() {
                        let r = sub(x, c);
                        for a in 0..3 {
                            for b in 0..3 {
                                j[a][b] += w * (if a == b { dot(r, r) } else { 0. } - r[a] * r[b]);
                            }
                        }
                    }
                    Espalha::Momento(ida(&c), ida(&resolver3(j, *vetor)))
                }
                Carga::Volume { .. } | Carga::Rotacao { .. } => Espalha::Corpo,
            })
            .collect();
        let fixa = cargas.iter().fold([0.; 3], |a, c| if let Carga::Volume { aceleracao } = c { soma(a, *aceleracao) } else { a });
        let giros = cargas.iter().filter_map(|c| if let Carga::Rotacao { centro, velocidade, aceleracao } = c { Some([ida(centro), ida(velocidade), ida(aceleracao)]) } else { None }).collect();
        Cargas { cargas, espalha, fixa: ida(&fixa), giros }
    }

    /// Cargas que agem na face.
    pub fn na_face(&self, face: u32) -> Vec<usize> {
        (0..self.cargas.len()).filter(|i| self.cargas[*i].faces().is_some_and(|f| f.contains(&face))).collect()
    }

    /// Força por área da carga `i` no ponto `x`, com a normal `n` para fora da peça.
    pub fn tracao(&self, i: usize, x: V3, n: V3) -> V3 {
        match &self.espalha[i] {
            Espalha::Uniforme(t) => *t,
            Espalha::Normal(p) => n.map(|v| -v * p),
            Espalha::Mancal(u, k) => {
                let c = (-dot(n, *u)).max(0.) * k;
                n.map(|v| -v * c)
            }
            Espalha::Momento(c, g) => cruz(*g, sub(x, *c)),
            Espalha::Corpo => [0.; 3],
        }
    }

    pub fn no_corpo(&self) -> bool {
        norma(self.fixa) > 0. || self.giros.iter().any(|g| norma(g[1]) + norma(g[2]) > 0.)
    }

    /// Aceleração que o corpo sente no ponto (mm/s²).
    pub fn aceleracao(&self, x: V3) -> V3 {
        self.giros.iter().fold(self.fixa, |a, [c, w, al]| {
            let r = sub(x, *c);
            sub(sub(a, cruz(*al, r)), cruz(*w, cruz(*w, r)))
        })
    }
}
