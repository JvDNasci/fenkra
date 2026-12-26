// SPDX-License-Identifier: LGPL-2.1-or-later
//! Face B-spline montada em Rust, sem kernel: dois caminhos que terminam no mesmo dado.
//!
//! - [`unir_bezier`] (B521, B535): uma grade de remendos bicúbicos vizinhos vira uma face só. Se a junção
//!   é C2, a grade já é uma spline cúbica uniforme e os polos dela saem da forma polar dos remendos, sem
//!   aproximar nada. Cada polo é calculado pelos dois remendos mais afastados que o enxergam: a diferença
//!   entre as duas contas é a prova de que a junção é lisa.
//! - [`interpolar`] (B499): estações com os polos de Bézier de cada seção viram uma face que passa por
//!   todas. As fileiras de polos usam a mesma interpolação, então a tangente na borda é a pedida em cada
//!   estação, e não a que uma aproximação devolver.

use crate::subd::{add, mul, norma, sub, V3};

/// Face B-spline de nós presos nas pontas. Os polos vão com o índice de u por fora.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceBspline {
    pub grau: [usize; 2],
    /// quantos polos em u e em v
    pub n: [usize; 2],
    pub polos: Vec<V3>,
    /// nós com repetição, `n + grau + 1` em cada direção
    pub nos: [Vec<f64>; 2],
}

fn entre(a: V3, b: V3, t: f64) -> V3 {
    add(mul(a, 1. - t), mul(b, t))
}

/// Forma polar do segmento cúbico de Bézier em `[0, 1]` nos três argumentos (vale fora do intervalo).
fn polar(q: &[V3; 4], t: [f64; 3]) -> V3 {
    let mut p = q.to_vec();
    for x in t {
        p = p.windows(2).map(|w| entre(w[0], w[1], x)).collect();
    }
    p[0]
}

/// Nós uniformes presos nas pontas: `m` vãos de tamanho 1, grau 3.
fn nos_uniformes(m: usize) -> Vec<f64> {
    (0..m + 7).map(|i| (i as f64 - 3.).clamp(0., m as f64)).collect()
}

/// Segmentos seguidos de Bézier na spline cúbica uniforme. Devolve os polos (`m + 3`) e a maior diferença
/// entre os segmentos que enxergam o mesmo polo: zero quando a junção é C2.
fn unir_linha(segs: &[[V3; 4]]) -> (Vec<V3>, f64) {
    let m = segs.len();
    let nos = nos_uniformes(m);
    let mut erro: f64 = 0.;
    let polos = (0..m + 3)
        .map(|i| {
            let em = |s: usize| polar(&segs[s], [nos[i + 1] - s as f64, nos[i + 2] - s as f64, nos[i + 3] - s as f64]);
            let (lo, hi) = (i.saturating_sub(3), i.min(m - 1));
            erro = erro.max(norma(sub(em(lo), em(hi))));
            em((lo + hi) / 2)
        })
        .collect();
    (polos, erro)
}

/// Junta a grade `r[i][j]` de remendos bicúbicos (i em u, j em v) numa face só. `None` quando a grade é
/// irregular ou quando alguma junção não é C2 dentro de `tol`.
pub fn unir_bezier(r: &[Vec<[[V3; 4]; 4]>], tol: f64) -> Option<FaceBspline> {
    let (m, n) = (r.len(), r.first()?.len());
    if n == 0 || r.iter().any(|l| l.len() != n) {
        return None;
    }
    // em u: cada fileira de polos de v anda pelos m remendos
    let mut meio = vec![vec![[[0.; 3]; 4]; n]; m + 3];
    for j in 0..n {
        for b in 0..4 {
            let segs: Vec<[V3; 4]> = r.iter().map(|l| [0, 1, 2, 3].map(|a| l[j][a][b])).collect();
            let (p, erro) = unir_linha(&segs);
            if erro > tol {
                return None;
            }
            for (i, x) in p.into_iter().enumerate() {
                meio[i][j][b] = x;
            }
        }
    }
    let mut polos = Vec::with_capacity((m + 3) * (n + 3));
    for linha in &meio {
        let (p, erro) = unir_linha(linha);
        if erro > tol {
            return None;
        }
        polos.extend(p);
    }
    Some(FaceBspline { grau: [3, 3], n: [m + 3, n + 3], polos, nos: [nos_uniformes(m), nos_uniformes(n)] })
}

/// Vão que contém `t` e as quatro funções de base cúbicas não nulas nele.
fn base_cubica(nos: &[f64], n: usize, t: f64) -> (usize, [f64; 4]) {
    let mut k = 3;
    while k + 1 < n && t >= nos[k + 1] {
        k += 1;
    }
    let mut b = [1., 0., 0., 0.];
    for p in 1..=3 {
        let mut guardado = 0.;
        for r in 0..p {
            let (dir, esq) = (nos[k + r + 1] - t, t - nos[k + 1 + r - p]);
            let x = b[r] / (dir + esq);
            b[r] = guardado + dir * x;
            guardado = esq * x;
        }
        b[p] = guardado;
    }
    (k, b)
}

/// Face que passa por todas as estações: `estacoes[i]` são os polos de Bézier da seção i, todas com o
/// mesmo grau. Cúbica ao longo das estações, igualmente espaçadas (no mínimo quatro).
pub fn interpolar(estacoes: &[Vec<V3>]) -> Option<FaceBspline> {
    let (n, k) = (estacoes.len(), estacoes.first()?.len());
    if n < 4 || k < 2 || estacoes.iter().any(|e| e.len() != k) {
        return None;
    }
    let u = |i: usize| i as f64 / (n - 1) as f64;
    // nós pela média de três parâmetros: a matriz fica bem condicionada
    let mut nos = vec![0.; 4];
    nos.extend((1..n - 3).map(|j| (u(j) + u(j + 1) + u(j + 2)) / 3.));
    nos.extend([1.; 4]);
    let mut a = vec![vec![0.; n]; n];
    for (i, linha) in a.iter_mut().enumerate() {
        let (vao, b) = base_cubica(&nos, n, u(i));
        for (r, x) in b.iter().enumerate() {
            linha[vao - 3 + r] = *x;
        }
    }
    let lado: Vec<Vec<f64>> = estacoes.iter().map(|e| e.iter().flatten().copied().collect()).collect();
    let x = crate::subd_brep::resolver(a, lado);
    let polos: Vec<V3> = x.iter().flat_map(|l| l.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect::<Vec<_>>()).collect();
    if polos.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    let mut nos_v = vec![0.; k];
    nos_v.extend(vec![1.; k]);
    Some(FaceBspline { grau: [3, k - 1], n: [n, k], polos, nos: [nos, nos_v] })
}

impl FaceBspline {
    /// A mesma face com u e v trocados (a normal vira).
    pub fn transposta(&self) -> FaceBspline {
        let [n, m] = self.n;
        let polos = (0..m).flat_map(|j| (0..n).map(move |i| self.polos[i * m + j])).collect();
        FaceBspline { grau: [self.grau[1], self.grau[0]], n: [m, n], polos, nos: [self.nos[1].clone(), self.nos[0].clone()] }
    }

    /// Ponto da face por de Boor (usado nos testes e em medidas sem kernel).
    pub fn ponto(&self, u: f64, v: f64) -> V3 {
        let em = |p: &[V3], d: usize, t: f64| -> V3 {
            let (g, n, nos) = (self.grau[d], self.n[d], &self.nos[d]);
            let mut k = g;
            while k + 1 < n && t >= nos[k + 1] {
                k += 1;
            }
            let mut q: Vec<V3> = p[k - g..=k].to_vec();
            for r in 1..=g {
                for j in (r..=g).rev() {
                    let (a, b) = (nos[j + k - g], nos[j + 1 + k - r]);
                    q[j] = entre(q[j - 1], q[j], (t - a) / (b - a));
                }
            }
            q[g]
        };
        let linhas: Vec<V3> = self.polos.chunks_exact(self.n[1]).map(|l| em(l, 1, v)).collect();
        em(&linhas, 0, u)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Remendo de Bézier de z = f(x)·g(y) com cúbicas, cortado do polinômio: x em [i, i+1], y em [j, j+1].
    fn remendo(i: usize, j: usize) -> [[V3; 4]; 4] {
        // a forma polar de x³ é abc e a de x é (a+b+c)/3
        let args = |s: usize, k: usize| [0, 1, 2].map(|p| s as f64 + if p < k { 1. } else { 0. });
        let mut q = [[[0.; 3]; 4]; 4];
        for (a, l) in q.iter_mut().enumerate() {
            for (b, p) in l.iter_mut().enumerate() {
                let (x, y) = (args(i, a), args(j, b));
                *p = [x.iter().sum::<f64>() / 3., y.iter().sum::<f64>() / 3., 0.01 * x.iter().product::<f64>() + 0.02 * y.iter().product::<f64>()];
            }
        }
        q
    }

    #[test]
    fn grade_lisa_vira_uma_face_exata() {
        let g: Vec<Vec<_>> = (0..5).map(|i| (0..3).map(|j| remendo(i, j)).collect()).collect();
        let f = unir_bezier(&g, 1e-9).expect("a grade é C2");
        assert_eq!((f.n, f.polos.len()), ([8, 6], 48));
        assert_eq!((f.nos[0].len(), f.nos[1].len()), (12, 10));
        // z = 0,01·x³ + 0,02·y³ em qualquer ponto, também dentro dos vãos
        for (u, v) in [(0., 0.), (5., 3.), (2.5, 1.25), (4., 2.)] {
            let p = f.ponto(u, v);
            let z = 0.01 * u.powi(3) + 0.02 * v.powi(3);
            assert!(norma(sub(p, [u, v, z])) < 1e-9, "{p:?} contra {z}");
        }
    }

    #[test]
    fn quina_entre_remendos_nao_junta() {
        let mut g: Vec<Vec<_>> = (0..3).map(|i| (0..2).map(|j| remendo(i, j)).collect()).collect();
        // dobra o último remendo para cima mantendo a borda comum
        for q in &mut g[2] {
            for l in q.iter_mut().skip(1) {
                l.iter_mut().for_each(|p| p[2] += 1.);
            }
        }
        assert!(unir_bezier(&g, 1e-6).is_none());
    }

    #[test]
    fn interpolacao_passa_pelas_estacoes() {
        let est: Vec<Vec<V3>> = (0..9).map(|i| (0..4).map(|k| [i as f64 * 5., k as f64 * 10., (i as f64 * 0.7).sin() * k as f64]).collect()).collect();
        let f = interpolar(&est).unwrap();
        for (i, e) in est.iter().enumerate() {
            let u = i as f64 / 8.;
            assert!(norma(sub(f.ponto(u, 0.), e[0])) < 1e-9);
            assert!(norma(sub(f.ponto(u, 1.), e[3])) < 1e-9);
        }
        // trocar u e v não muda os pontos
        let t = f.transposta();
        assert!(norma(sub(f.ponto(0.3, 0.7), t.ponto(0.7, 0.3))) < 1e-9);
        assert!(interpolar(&est[..3]).is_none(), "três estações não bastam para a cúbica");
    }
}
