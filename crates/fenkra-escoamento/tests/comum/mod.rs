// SPDX-License-Identifier: LGPL-2.1-or-later
//! Peças dos testes do domínio de fluido.

use fenkra_escoamento::*;
use std::f64::consts::PI;

/// Bloco de 40 × 20 × 20 mm com furo passante em X de `n` lados e raio 5, no centro.
pub fn tubo(n: usize) -> Superficie {
    let mut s = Superficie::default();
    let ang = |k: usize| 2. * PI * (k as f64 + 0.5) / n as f64;
    for x in [0., 40.] {
        s.pos.extend((0..n).map(|k| [x, 10. + 5. * ang(k).cos(), 10. + 5. * ang(k).sin()]));
        // fora: os mesmos ângulos, levados à borda do quadrado
        s.pos.extend((0..n).map(|k| {
            let (c, s) = (ang(k).cos(), ang(k).sin());
            let r = 10. / c.abs().max(s.abs());
            [x, 10. + r * c, 10. + r * s]
        }));
    }
    let i = |x: usize, fora: usize, k: usize| (x * 2 * n + fora * n + k % n) as u32;
    for k in 0..n {
        for q in [
            [i(0, 1, k), i(0, 1, k + 1), i(1, 1, k + 1), i(1, 1, k)],
            [i(0, 0, k), i(1, 0, k), i(1, 0, k + 1), i(0, 0, k + 1)],
            [i(0, 0, k), i(0, 0, k + 1), i(0, 1, k + 1), i(0, 1, k)],
            [i(1, 0, k), i(1, 1, k), i(1, 1, k + 1), i(1, 0, k + 1)],
        ] {
            s.tri.extend([[q[0], q[1], q[2]], [q[0], q[2], q[3]]]);
        }
    }
    s
}

/// Cubo de lado 10 na origem.
pub fn cubo() -> Superficie {
    let p = |i: usize| [if i & 1 == 1 { 10. } else { 0. }, if i & 2 == 2 { 10. } else { 0. }, if i & 4 == 4 { 10. } else { 0. }];
    let q: [[u32; 4]; 6] = [[0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6]];
    Superficie { pos: (0..8).map(p).collect(), tri: q.iter().flat_map(|c| [[c[0], c[1], c[2]], [c[0], c[2], c[3]]]).collect() }
}

pub fn dentro() -> DominioFluido {
    let s = tubo(32);
    let g = Grade::duto(&s, 16., &[]).unwrap();
    assert_eq!(g.aberturas.len(), 2);
    dominio_fluido(&s, &g, &g.dominio(&[]).unwrap()).unwrap()
}
