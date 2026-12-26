// SPDX-License-Identifier: LGPL-2.1-or-later
//! Menor distância entre duas malhas, com o ponto de cada uma (B122).
//!
//! Desce as duas árvores juntas e abandona o par de caixas que já está mais longe que a melhor resposta.
//! Nas folhas a distância é exata entre triângulos: vértice contra face, aresta contra aresta, ou zero
//! quando um fura o outro.

use super::{ponto_no_triangulo, raio_triangulo, Bvh, Caixa, Filhos};
use crate::{add, dot, mul, sub, V3};

/// A menor distância entre duas malhas e onde ela acontece: `pontos[0]` na primeira, `pontos[1]` na outra.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Afastamento {
    pub distancia: f64,
    pub pontos: [V3; 2],
}

/// Pontos mais próximos dos segmentos `p`–`q` e `r`–`s`.
fn segmentos(p: V3, q: V3, r: V3, s: V3) -> (V3, V3) {
    let (d1, d2, w) = (sub(q, p), sub(s, r), sub(p, r));
    let (a, e, f) = (dot(d1, d1), dot(d2, d2), dot(d2, w));
    let zero = 1e-24;
    let (t, u) = if a <= zero && e <= zero {
        (0., 0.)
    } else if a <= zero {
        (0., (f / e).clamp(0., 1.))
    } else {
        let c = dot(d1, w);
        if e <= zero {
            ((-c / a).clamp(0., 1.), 0.)
        } else {
            let b = dot(d1, d2);
            let den = a * e - b * b;
            // paralelos: qualquer ponto do primeiro serve, e o outro lado acerta o resto
            let t = if den > 1e-12 * a * e { ((b * f - c * e) / den).clamp(0., 1.) } else { 0. };
            let u = (b * t + f) / e;
            if u < 0. {
                ((-c / a).clamp(0., 1.), 0.)
            } else if u > 1. {
                (((b - c) / a).clamp(0., 1.), 1.)
            } else {
                (t, u)
            }
        }
    };
    (add(p, mul(d1, t)), add(r, mul(d2, u)))
}

/// Distância ao quadrado entre dois triângulos, com os pontos.
fn triangulos(a: &[V3; 3], b: &[V3; 3]) -> (f64, [V3; 2]) {
    for (t, o) in [(a, b), (b, a)] {
        for i in 0..3 {
            let (p, d) = (t[i], sub(t[(i + 1) % 3], t[i]));
            if let Some(s) = raio_triangulo(p, d, *o).filter(|s| *s <= 1.) {
                let x = add(p, mul(d, s));
                return (0., [x, x]);
            }
        }
    }
    let mut melhor = (f64::INFINITY, [a[0], b[0]]);
    let mut ver = |x: V3, y: V3| {
        let d = sub(x, y);
        let d2 = dot(d, d);
        if d2 < melhor.0 {
            melhor = (d2, [x, y]);
        }
    };
    for p in a {
        ver(*p, ponto_no_triangulo(*p, *b));
    }
    for p in b {
        ver(ponto_no_triangulo(*p, *a), *p);
    }
    for i in 0..3 {
        for j in 0..3 {
            let (x, y) = segmentos(a[i], a[(i + 1) % 3], b[j], b[(j + 1) % 3]);
            ver(x, y);
        }
    }
    melhor
}

/// Menor distância possível entre o que está em duas caixas, ao quadrado.
fn caixas(a: &Caixa, b: &Caixa) -> f64 {
    (0..3).map(|i| (a.lo[i] - b.hi[i]).max(b.lo[i] - a.hi[i]).max(0.).powi(2)).sum()
}

impl Bvh {
    /// Menor distância entre as superfícies das duas malhas. Uma peça inteira dentro da outra dá a
    /// distância entre as cascas: quem precisa saber disso pergunta a [`Bvh::contem`].
    pub fn distancia(&self, outra: &Bvh) -> Option<Afastamento> {
        if self.vazia() || outra.vazia() {
            return None;
        }
        let entre = |i: u32, j: u32| caixas(&self.nos[i as usize].caixa, &outra.nos[j as usize].caixa);
        let mut melhor = (f64::INFINITY, [[0.; 3]; 2]);
        let mut pilha = vec![(entre(0, 0), 0u32, 0u32)];
        while let Some((d, i, j)) = pilha.pop() {
            if d >= melhor.0 {
                continue;
            }
            let mut filhos: Vec<(u32, u32)> = Vec::with_capacity(4);
            match (self.nos[i as usize].filhos, outra.nos[j as usize].filhos) {
                (Filhos::Folha { inicio: ai, fim: af }, Filhos::Folha { inicio: bi, fim: bf }) => {
                    for &f in &self.ordem[ai as usize..af as usize] {
                        for &g in &outra.ordem[bi as usize..bf as usize] {
                            let r = triangulos(&self.tris[f as usize], &outra.tris[g as usize]);
                            if r.0 < melhor.0 {
                                melhor = r;
                            }
                        }
                    }
                }
                (Filhos::Ramo { esquerda, direita }, Filhos::Folha { .. }) => filhos.extend([(esquerda, j), (direita, j)]),
                (Filhos::Folha { .. }, Filhos::Ramo { esquerda, direita }) => filhos.extend([(i, esquerda), (i, direita)]),
                (Filhos::Ramo { esquerda: e1, direita: d1 }, Filhos::Ramo { esquerda: e2, direita: d2 }) => filhos.extend([(e1, e2), (e1, d2), (d1, e2), (d1, d2)]),
            }
            let mut novos: Vec<(f64, u32, u32)> = filhos.into_iter().map(|(a, b)| (entre(a, b), a, b)).collect();
            // o par mais perto sai primeiro da pilha: a resposta boa cedo poda o resto
            novos.sort_by(|x, y| y.0.total_cmp(&x.0));
            pilha.extend(novos);
        }
        melhor.0.is_finite().then(|| Afastamento { distancia: melhor.0.sqrt(), pontos: melhor.1 })
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::teste::{caixa, esfera};
    use crate::Malha;

    fn em(mut m: Malha, d: V3) -> Bvh {
        m.pos.iter_mut().for_each(|p| *p = add(*p, d));
        Bvh::nova(&m)
    }

    #[test]
    fn face_quina_e_aresta_dao_a_distancia_da_conta() {
        let a = em(caixa([10., 10., 10.]), [0.; 3]);
        // frente a frente: 17 - 10 = 7
        let r = a.distancia(&em(caixa([4., 4., 4.]), [17., 3., 3.])).unwrap();
        assert!((r.distancia - 7.).abs() < 1e-12);
        assert!((r.pontos[0][0] - 10.).abs() < 1e-12 && (r.pontos[1][0] - 17.).abs() < 1e-12);
        // aresta contra aresta paralela: raiz de 3² + 4² = 5
        let r = a.distancia(&em(caixa([4., 4., 4.]), [13., 14., 3.])).unwrap();
        assert!((r.distancia - 5.).abs() < 1e-12);
        // canto contra canto: raiz de 2² + 3² + 6² = 7
        let r = a.distancia(&em(caixa([4., 4., 4.]), [12., 13., 16.])).unwrap();
        assert!((r.distancia - 7.).abs() < 1e-12);
        assert_eq!(r.pontos, [[10., 10., 10.], [12., 13., 16.]]);
    }

    #[test]
    fn cruzada_e_encostada_dao_zero() {
        let a = em(caixa([10., 10., 10.]), [0.; 3]);
        assert_eq!(a.distancia(&em(caixa([10., 10., 10.]), [5., 5., 5.])).unwrap().distancia, 0.);
        assert!(a.distancia(&em(caixa([10., 10., 10.]), [10., 0., 0.])).unwrap().distancia < 1e-12);
    }

    #[test]
    fn a_poda_da_o_mesmo_que_olhar_todos_os_pares() {
        let (a, b) = (em(esfera(10., 12), [0.; 3]), em(esfera(4., 9), [11., 9., 5.]));
        let todos = a.tris.iter().flat_map(|x| b.tris.iter().map(move |y| triangulos(x, y).0)).fold(f64::INFINITY, f64::min).sqrt();
        let r = a.distancia(&b).unwrap();
        assert!((r.distancia - todos).abs() < 1e-12, "{} e {todos}", r.distancia);
        let d = sub(r.pontos[0], r.pontos[1]);
        assert!((dot(d, d).sqrt() - r.distancia).abs() < 1e-9, "os pontos têm a distância que o resultado diz");
        // centros a raiz(121 + 81 + 25) = 15,0665; a malha fica por dentro da esfera, então a folga
        // passa de 15,0665 - 14 = 1,0665
        assert!(r.distancia >= 1.0665 && r.distancia < 1.7, "{}", r.distancia);
    }
}
