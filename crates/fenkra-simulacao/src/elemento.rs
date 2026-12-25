// SPDX-License-Identifier: LGPL-2.1-or-later
//! Hexaedro quadrático de 20 nós sobre uma caixa alinhada aos eixos da grade.
//!
//! O elemento contém todos os polinômios de grau 2, então a flexão pura sai exata e ele não trava como
//! o hexaedro linear. Numa caixa a transformação para a referência é só escala, sem distorção.

/// Posição de cada nó em meios passos (0, 1, 2) por eixo: os 8 cantos e os 12 meios de aresta.
pub const NOS: [[u8; 3]; 20] = [
    [0, 0, 0], [2, 0, 0], [0, 2, 0], [2, 2, 0], [0, 0, 2], [2, 0, 2], [0, 2, 2], [2, 2, 2],
    [1, 0, 0], [1, 2, 0], [1, 0, 2], [1, 2, 2],
    [0, 1, 0], [2, 1, 0], [0, 1, 2], [2, 1, 2],
    [0, 0, 1], [2, 0, 1], [0, 2, 1], [2, 2, 1],
];

/// Gauss de 2 e 3 pontos em [-1, 1].
pub const G2: [(f64, f64); 2] = [(-0.577_350_269_189_625_8, 1.), (0.577_350_269_189_625_8, 1.)];
pub const G3: [(f64, f64); 3] = [(-0.774_596_669_241_483_4, 5. / 9.), (0., 8. / 9.), (0.774_596_669_241_483_4, 5. / 9.)];

/// Funções de forma em `x` (referência, vale também fora de [-1, 1]: é o polinômio prolongado).
pub fn forma(x: [f64; 3]) -> [f64; 20] {
    let mut n = [0.; 20];
    for (v, no) in n.iter_mut().zip(NOS) {
        let s = no.map(|k| k as f64 - 1.);
        let f = |i: usize| 1. + x[i] * s[i];
        *v = match no.iter().position(|k| *k == 1) {
            None => 0.125 * f(0) * f(1) * f(2) * (x[0] * s[0] + x[1] * s[1] + x[2] * s[2] - 2.),
            Some(m) => {
                let (a, b) = ((m + 1) % 3, (m + 2) % 3);
                0.25 * (1. - x[m] * x[m]) * f(a) * f(b)
            }
        };
    }
    n
}

/// Derivadas das funções de forma na referência.
pub fn derivadas(x: [f64; 3]) -> [[f64; 3]; 20] {
    let mut d = [[0.; 3]; 20];
    for (g, no) in d.iter_mut().zip(NOS) {
        let s = no.map(|k| k as f64 - 1.);
        let f = |i: usize| 1. + x[i] * s[i];
        match no.iter().position(|k| *k == 1) {
            None => {
                let soma = x[0] * s[0] + x[1] * s[1] + x[2] * s[2];
                for (i, gi) in g.iter_mut().enumerate() {
                    let (a, b) = ((i + 1) % 3, (i + 2) % 3);
                    // d/dxi [ f_i (soma - 2) ] = s_i (soma - 2) + f_i s_i
                    *gi = 0.125 * f(a) * f(b) * s[i] * (soma - 2. + f(i));
                }
            }
            Some(m) => {
                let (a, b) = ((m + 1) % 3, (m + 2) % 3);
                let q = 1. - x[m] * x[m];
                g[m] = -0.5 * x[m] * f(a) * f(b);
                g[a] = 0.25 * q * s[a] * f(b);
                g[b] = 0.25 * q * f(a) * s[b];
            }
        }
    }
    d
}

/// Constantes de Lamé de um material isotrópico.
pub fn lame(e: f64, nu: f64) -> (f64, f64) {
    (e * nu / ((1. + nu) * (1. - 2. * nu)), e / (2. * (1. + nu)))
}

/// Matriz de rigidez 60 × 60 (por linhas, graus na ordem nó·3 + eixo) para os pontos de integração
/// `(posição na referência, volume que o ponto representa)`.
pub fn rigidez(dim: [f64; 3], pontos: &[([f64; 3], f64)], lambda: f64, mu: f64) -> Vec<f64> {
    // g·gᵀ acumulado, com g = dN_a/dx_i
    let mut m = vec![0.; 3600];
    for (x, w) in pontos {
        let d = derivadas(*x);
        let mut g = [0.; 60];
        for a in 0..20 {
            for i in 0..3 {
                g[a * 3 + i] = d[a][i] * 2. / dim[i];
            }
        }
        for r in 0..60 {
            let f = g[r] * w;
            for (v, gc) in m[r * 60..r * 60 + 60].iter_mut().zip(&g) {
                *v += f * gc;
            }
        }
    }
    let mut k = vec![0.; 3600];
    for a in 0..20 {
        for b in 0..20 {
            let at = |i: usize, j: usize| m[(a * 3 + i) * 60 + b * 3 + j];
            let tr = at(0, 0) + at(1, 1) + at(2, 2);
            for i in 0..3 {
                for j in 0..3 {
                    k[(a * 3 + i) * 60 + b * 3 + j] = lambda * at(i, j) + mu * at(j, i) + if i == j { mu * tr } else { 0. };
                }
            }
        }
    }
    k
}

/// Tensão `[xx, yy, zz, xy, yz, zx]` no ponto `x` pelos deslocamentos dos 20 nós.
pub fn tensao(dim: [f64; 3], x: [f64; 3], u: &[[f64; 3]; 20], lambda: f64, mu: f64) -> [f64; 6] {
    let d = derivadas(x);
    let mut h = [[0.; 3]; 3]; // h[i][j] = du_i/dx_j
    for a in 0..20 {
        for i in 0..3 {
            for j in 0..3 {
                h[i][j] += u[a][i] * d[a][j] * 2. / dim[j];
            }
        }
    }
    let t = lambda * (h[0][0] + h[1][1] + h[2][2]);
    [t + 2. * mu * h[0][0], t + 2. * mu * h[1][1], t + 2. * mu * h[2][2], mu * (h[0][1] + h[1][0]), mu * (h[1][2] + h[2][1]), mu * (h[2][0] + h[0][2])]
}

pub fn von_mises(s: [f64; 6]) -> f64 {
    let d = (s[0] - s[1]).powi(2) + (s[1] - s[2]).powi(2) + (s[2] - s[0]).powi(2);
    (0.5 * d + 3. * (s[3] * s[3] + s[4] * s[4] + s[5] * s[5])).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formas_somam_um_valem_um_no_proprio_no_e_as_derivadas_conferem() {
        for (a, no) in NOS.iter().enumerate() {
            let n = forma(no.map(|k| k as f64 - 1.));
            for (b, v) in n.iter().enumerate() {
                assert!((v - if a == b { 1. } else { 0. }).abs() < 1e-14);
            }
        }
        let x = [0.31, -0.72, 1.4];
        assert!((forma(x).iter().sum::<f64>() - 1.).abs() < 1e-13);
        let d = derivadas(x);
        for i in 0..3 {
            let (mut p, mut q) = (x, x);
            p[i] += 1e-6;
            q[i] -= 1e-6;
            let (np, nq) = (forma(p), forma(q));
            for a in 0..20 {
                assert!((d[a][i] - (np[a] - nq[a]) / 2e-6).abs() < 1e-8);
            }
        }
    }

    #[test]
    fn von_mises_de_tracao_e_de_cisalhamento() {
        assert!((von_mises([100., 0., 0., 0., 0., 0.]) - 100.).abs() < 1e-12);
        // cisalhamento puro: raiz de 3 vezes a tensão cisalhante
        assert!((von_mises([0., 0., 0., 100., 0., 0.]) - 173.205_080_756_9).abs() < 1e-6);
    }
}
