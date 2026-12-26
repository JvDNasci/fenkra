// SPDX-License-Identifier: LGPL-2.1-or-later
//! B193: ler o resultado num ponto e ao longo de uma linha da superfície.

use crate::grade::{dot, norma, sub, V3};
use crate::Resultado;

/// O resultado num ponto da superfície, interpolado no triângulo mais perto do ponto pedido.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leitura {
    pub pos: V3,
    /// distância do ponto pedido à superfície (mm)
    pub longe: f64,
    /// tensão de von Mises (MPa)
    pub vm: f64,
    pub desloc: V3,
    /// vértices do resultado e o peso de cada um
    pub vertices: [u32; 3],
    pub pesos: V3,
}

impl Leitura {
    pub fn deslocamento(&self) -> f64 {
        norma(self.desloc)
    }
}

/// Pesos dos três cantos no ponto do triângulo mais perto de `p`.
fn mais_perto(p: V3, [a, b, c]: [V3; 3]) -> V3 {
    let (ab, ac) = (sub(b, a), sub(c, a));
    let ap = sub(p, a);
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0. && d2 <= 0. {
        return [1., 0., 0.];
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0. && d4 <= d3 {
        return [0., 1., 0.];
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        let v = d1 / (d1 - d3);
        return [1. - v, v, 0.];
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0. && d5 <= d6 {
        return [0., 0., 1.];
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        let w = d2 / (d2 - d6);
        return [1. - w, 0., w];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 >= d3 && d5 >= d6 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return [0., 1. - w, w];
    }
    let s = va + vb + vc;
    [va / s, vb / s, vc / s]
}

/// Lê o ponto da superfície mais perto de `p`; `None` sem resultado.
pub fn em(r: &Resultado, p: V3) -> Option<Leitura> {
    let pt = |i: u32| r.pos[i as usize].map(f64::from);
    let mut melhor: Option<(f64, [u32; 3], V3, V3)> = None;
    for t in &r.tri {
        let q = t.map(pt);
        let w = mais_perto(p, q);
        let x = [0, 1, 2].map(|k| (0..3).map(|j| w[j] * q[j][k]).sum::<f64>());
        let d = norma(sub(x, p));
        // triângulo sem área pode dar NaN: a comparação falha e ele fica de fora
        if d < melhor.map_or(f64::INFINITY, |m| m.0) {
            melhor = Some((d, *t, w, x));
        }
    }
    let (longe, vertices, pesos, pos) = melhor?;
    let mistura = |v: &dyn Fn(usize) -> f64| (0..3).map(|j| pesos[j] * v(vertices[j] as usize)).sum::<f64>();
    Some(Leitura { pos, longe, vm: mistura(&|i| f64::from(r.vm[i])), desloc: [0, 1, 2].map(|k| mistura(&|i| f64::from(r.desloc[i][k]))), vertices, pesos })
}

/// `n` leituras de `a` a `b`, com a distância desde `a`. Onde a reta passa a mais de `folga` da superfície
/// (um furo no caminho, ou a reta por dentro da peça), a leitura é `None`: ali não há o que mostrar.
pub fn linha(r: &Resultado, a: V3, b: V3, n: usize, folga: f64) -> Vec<(f64, Option<Leitura>)> {
    let total = norma(sub(b, a));
    let n = n.max(2);
    (0..n)
        .map(|i| {
            let f = i as f64 / (n - 1) as f64;
            let p = [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * f);
            (total * f, em(r, p).filter(|l| l.longe <= folga))
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Dois quadrados de 10 × 10 em Z = 0, com um vão entre X = 10 e X = 20. Tensão 3·X, deslocamento 0,01·X em Z.
    fn campo() -> Resultado {
        let mut r = Resultado::default();
        for x0 in [0f32, 20.] {
            let n = r.pos.len() as u32;
            for (x, y) in [(x0, 0.), (x0 + 10., 0.), (x0 + 10., 10.), (x0, 10.)] {
                r.pos.push([x, y, 0.]);
                r.vm.push(3. * x);
                r.desloc.push([0., 0., 0.01 * x]);
            }
            r.tri.extend([[n, n + 1, n + 2], [n, n + 2, n + 3]]);
        }
        r
    }

    #[test]
    fn campo_linear_volta_exato() {
        let l = em(&campo(), [4., 3., 0.5]).unwrap();
        assert!((l.vm - 12.).abs() < 1e-5 && (l.deslocamento() - 0.04).abs() < 1e-7 && (l.longe - 0.5).abs() < 1e-9, "{l:?}");
        // fora da borda: lê o ponto da borda, a 2 mm
        let l = em(&campo(), [4., -2., 0.]).unwrap();
        assert!((l.vm - 12.).abs() < 1e-5 && (l.longe - 2.).abs() < 1e-9);
        assert_eq!(em(&Resultado::default(), [0.; 3]), None);
    }

    /// Reta de X = 0 a 30 em 7 pontos, a cada 5 mm: o de X = 15 cai no vão, a 5 mm de tudo.
    #[test]
    fn linha_abre_no_vao() {
        let v = linha(&campo(), [0., 5., 0.], [30., 5., 0.], 7, 1.);
        let vm: Vec<Option<i64>> = v.iter().map(|x| x.1.map(|l| l.vm.round() as i64)).collect();
        assert_eq!(vm, [Some(0), Some(15), Some(30), None, Some(60), Some(75), Some(90)]);
        assert!((v[6].0 - 30.).abs() < 1e-12);
    }
}
