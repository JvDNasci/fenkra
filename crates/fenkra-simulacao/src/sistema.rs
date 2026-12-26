// SPDX-License-Identifier: LGPL-2.1-or-later
//! Sistema esparso por blocos 3 × 3 e gradiente conjugado em vários fios.
//!
//! O precondicionador soma duas partes: a inversa do bloco diagonal de cada nó e uma correção grossa,
//! com os seis movimentos de corpo rígido de cada bloco de nós vizinhos. A parte grossa leva a carga de
//! uma ponta à outra de peças esbeltas, onde só a diagonal precisaria de milhares de passos.

use crate::grade::V3;
use crate::{Controle, ErroSim};

/// Fios de cálculo: deixa folga para a interface.
pub fn fios() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get()).saturating_sub(2).clamp(1, 8)
}

/// Aplica `f` a cada item, em vários fios, na ordem.
pub fn em_paralelo<T: Sync, R: Send>(itens: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    if itens.len() < 64 {
        return itens.iter().map(f).collect();
    }
    let passo = itens.len().div_ceil(fios());
    let f = &f;
    std::thread::scope(|s| {
        let v: Vec<_> = itens.chunks(passo).map(|c| s.spawn(move || c.iter().map(f).collect::<Vec<R>>())).collect();
        v.into_iter().flat_map(|h| h.join().expect("fio de cálculo")).collect()
    })
}

/// Matriz simétrica guardada inteira, uma linha de blocos por nó.
pub struct Matriz {
    pub ini: Vec<usize>,
    pub col: Vec<u32>,
    pub val: Vec<[f64; 9]>,
}

impl Matriz {
    /// Estrutura a partir das listas de nós que cada elemento liga.
    pub fn nova(nos: usize, elementos: impl Iterator<Item = Vec<u32>>) -> Matriz {
        let mut viz: Vec<Vec<u32>> = (0..nos).map(|i| vec![i as u32]).collect();
        for e in elementos {
            for &a in &e {
                let v = &mut viz[a as usize];
                v.extend_from_slice(&e);
                if v.len() > 400 {
                    v.sort_unstable();
                    v.dedup();
                }
            }
        }
        let mut ini = vec![0];
        let mut col = vec![];
        for v in &mut viz {
            v.sort_unstable();
            v.dedup();
            col.extend_from_slice(v);
            ini.push(col.len());
            *v = vec![];
        }
        let val = vec![[0.; 9]; col.len()];
        Matriz { ini, col, val }
    }

    pub fn nos(&self) -> usize {
        self.ini.len() - 1
    }

    pub fn somar(&mut self, a: u32, b: u32, m: &[f64; 9]) {
        let (i, j) = (self.ini[a as usize], self.ini[a as usize + 1]);
        let k = self.col[i..j].binary_search(&b).expect("bloco previsto na estrutura");
        for (v, x) in self.val[i + k].iter_mut().zip(m) {
            *v += x;
        }
    }

    fn linha(&self, i: usize, x: &[V3]) -> V3 {
        let mut s = [0.; 3];
        for k in self.ini[i]..self.ini[i + 1] {
            let (m, v) = (&self.val[k], &x[self.col[k] as usize]);
            s[0] += m[0] * v[0] + m[1] * v[1] + m[2] * v[2];
            s[1] += m[3] * v[0] + m[4] * v[1] + m[5] * v[2];
            s[2] += m[6] * v[0] + m[7] * v[1] + m[8] * v[2];
        }
        s
    }

    /// `y = A x`.
    pub fn vezes(&self, x: &[V3], y: &mut [V3]) {
        let n = self.nos();
        if self.col.len() < 60_000 {
            for (i, v) in y.iter_mut().enumerate() {
                *v = self.linha(i, x);
            }
            return;
        }
        // faixas com a mesma quantidade de blocos
        let f = fios();
        std::thread::scope(|s| {
            let mut resto = y;
            let mut a = 0;
            for t in 1..=f {
                let b = if t == f { n } else { self.ini.partition_point(|v| *v < self.col.len() * t / f).min(n).max(a) };
                let (faixa, r) = resto.split_at_mut(b - a);
                resto = r;
                let base = a;
                s.spawn(move || {
                    for (i, v) in faixa.iter_mut().enumerate() {
                        *v = self.linha(base + i, x);
                    }
                });
                a = b;
            }
        });
    }
}

pub(crate) fn escalar(a: &[V3], b: &[V3]) -> f64 {
    a.iter().zip(b).map(|(p, q)| p[0] * q[0] + p[1] * q[1] + p[2] * q[2]).sum()
}

fn inversa3(m: &[f64; 9]) -> [f64; 9] {
    let c = [m[4] * m[8] - m[5] * m[7], m[5] * m[6] - m[3] * m[8], m[3] * m[7] - m[4] * m[6]];
    let d = m[0] * c[0] + m[1] * c[1] + m[2] * c[2];
    if d.abs() < 1e-300 {
        return [0.; 9];
    }
    [c[0], m[2] * m[7] - m[1] * m[8], m[1] * m[5] - m[2] * m[4], c[1], m[0] * m[8] - m[2] * m[6], m[2] * m[3] - m[0] * m[5], c[2], m[1] * m[6] - m[0] * m[7], m[0] * m[4] - m[1] * m[3]].map(|v| v / d)
}

/// Precondicionador pronto: quem resolve várias vezes com a mesma matriz (modos, flambagem) monta uma vez só.
pub(crate) struct Precond {
    diag: Vec<[f64; 9]>,
    grupo: Vec<u32>,
    /// posição do nó em relação ao centro do grupo, na escala do grupo
    braco: Vec<V3>,
    /// Cholesky da matriz grossa, por linhas
    l: Vec<f64>,
    n: usize,
}

/// Colunas da base de corpo rígido no nó: 3 translações e 3 rotações.
fn base(r: V3) -> [[f64; 6]; 3] {
    [[1., 0., 0., 0., r[2], -r[1]], [0., 1., 0., -r[2], 0., r[0]], [0., 0., 1., r[1], -r[0], 0.]]
}

impl Precond {
    pub(crate) fn novo(a: &Matriz, pos: &[V3]) -> Precond {
        let n = a.nos();
        let diag = (0..n)
            .map(|i| {
                let k = a.ini[i] + a.col[a.ini[i]..a.ini[i + 1]].binary_search(&(i as u32)).expect("diagonal");
                inversa3(&a.val[k])
            })
            .collect();
        // blocos de nós: caixas iguais, tantas quantas couberem em ~220 grupos
        let (lo, hi) = crate::grade::caixa(pos);
        let mut lado = (0..3).map(|k| hi[k] - lo[k]).fold(0., f64::max) * 1.001 + 1e-9;
        let agrupa = |lado: f64| {
            let mut m = std::collections::HashMap::new();
            let g: Vec<u32> = pos
                .iter()
                .map(|p| {
                    let c = [0, 1, 2].map(|k| ((p[k] - lo[k]) / lado) as i32);
                    let prox = m.len() as u32;
                    *m.entry(c).or_insert(prox)
                })
                .collect();
            (g, m.len())
        };
        let (mut grupo, mut ng) = agrupa(lado);
        if n > 200 {
            loop {
                let (g, q) = agrupa(lado * 0.8);
                if q > 220 || q * 30 > n {
                    break;
                }
                lado *= 0.8;
                (grupo, ng) = (g, q);
            }
        }
        let mut c = vec![([0.; 3], 0.); ng];
        for (p, g) in pos.iter().zip(&grupo) {
            let e = &mut c[*g as usize];
            e.0 = [0, 1, 2].map(|k| e.0[k] + p[k]);
            e.1 += 1.;
        }
        let braco: Vec<V3> = pos.iter().zip(&grupo).map(|(p, g)| [0, 1, 2].map(|k| (p[k] - c[*g as usize].0[k] / c[*g as usize].1) / lado * 2.)).collect();
        let m = ng * 6;
        let mut l = vec![0.; m * m];
        for i in 0..n {
            let (bi, gi) = (base(braco[i]), grupo[i] as usize * 6);
            for k in a.ini[i]..a.ini[i + 1] {
                let j = a.col[k] as usize;
                let gj = grupo[j] as usize * 6;
                if gj > gi {
                    continue;
                }
                let (bj, v) = (base(braco[j]), &a.val[k]);
                for q in 0..6 {
                    let t = [0, 1, 2].map(|r| v[r * 3] * bj[0][q] + v[r * 3 + 1] * bj[1][q] + v[r * 3 + 2] * bj[2][q]);
                    for p in 0..6 {
                        l[(gi + p) * m + gj + q] += bi[0][p] * t[0] + bi[1][p] * t[1] + bi[2][p] * t[2];
                    }
                }
            }
        }
        cholesky(&mut l, m);
        Precond { diag, grupo, braco, l, n: m }
    }

    fn aplicar(&self, r: &[V3], z: &mut [V3]) {
        let n = self.n;
        let mut c = vec![0.; n];
        for ((v, g), b) in r.iter().zip(&self.grupo).zip(&self.braco) {
            let bi = base(*b);
            for p in 0..6 {
                c[*g as usize * 6 + p] += bi[0][p] * v[0] + bi[1][p] * v[1] + bi[2][p] * v[2];
            }
        }
        // L Lᵀ c = r; direção sem rigidez (pivô zerado) fica de fora
        for i in 0..n {
            let d = self.l[i * n + i];
            let s: f64 = self.l[i * n..i * n + i].iter().zip(&c).map(|(a, b)| a * b).sum();
            c[i] = if d > 0. { (c[i] - s) / d } else { 0. };
        }
        for i in (0..n).rev() {
            let d = self.l[i * n + i];
            c[i] = if d > 0. { c[i] / d } else { 0. };
            let ci = c[i];
            for (v, a) in c[..i].iter_mut().zip(&self.l[i * n..i * n + i]) {
                *v -= a * ci;
            }
        }
        for (i, v) in z.iter_mut().enumerate() {
            let (d, x) = (&self.diag[i], &r[i]);
            let bi = base(self.braco[i]);
            let g = &c[self.grupo[i] as usize * 6..][..6];
            for k in 0..3 {
                v[k] = d[k * 3] * x[0] + d[k * 3 + 1] * x[1] + d[k * 3 + 2] * x[2] + (0..6).map(|p| bi[k][p] * g[p]).sum::<f64>();
            }
        }
    }
}

/// Cholesky no triângulo de baixo; pivô nulo (grupo degenerado) zera a linha e a coluna.
fn cholesky(l: &mut [f64], n: usize) {
    for j in 0..n {
        let orig = l[j * n + j];
        let (antes, daqui) = l.split_at_mut(j * n);
        let lj = &mut daqui[..n];
        // linha j pelas linhas anteriores
        for k in 0..j {
            let lk = &antes[k * n..k * n + n];
            let s: f64 = lj[..k].iter().zip(&lk[..k]).map(|(a, b)| a * b).sum();
            lj[k] = if lk[k] > 0. { (lj[k] - s) / lk[k] } else { 0. };
        }
        let d = orig - lj[..j].iter().map(|v| v * v).sum::<f64>();
        lj[j] = if d > orig * 1e-10 && d > 0. { d.sqrt() } else { 0. };
    }
}

pub struct Solucao {
    pub x: Vec<V3>,
    pub passos: usize,
    pub residuo: f64,
}

/// Resolve `A x = b` até o resíduo relativo `tol`.
pub fn resolver(a: &Matriz, b: &[V3], pos: &[V3], tol: f64, c: &Controle) -> Result<Solucao, ErroSim> {
    // sem carga não há o que resolver: nem monta o precondicionador
    if escalar(b, b) == 0. {
        return Ok(Solucao { x: vec![[0.; 3]; b.len()], passos: 0, residuo: 0. });
    }
    resolver_com(a, b, &Precond::novo(a, pos), tol, c)
}

/// Como [`resolver`], com o precondicionador já pronto: serve para vários `b` com a mesma matriz.
pub(crate) fn resolver_com(a: &Matriz, b: &[V3], pc: &Precond, tol: f64, c: &Controle) -> Result<Solucao, ErroSim> {
    let n = b.len();
    let nb = escalar(b, b).sqrt();
    if nb == 0. {
        return Ok(Solucao { x: vec![[0.; 3]; n], passos: 0, residuo: 0. });
    }
    let maximo = 20_000;
    let mut x = vec![[0.; 3]; n];
    let mut r = b.to_vec();
    let mut z = vec![[0.; 3]; n];
    pc.aplicar(&r, &mut z);
    let mut p = z.clone();
    let mut ap = vec![[0.; 3]; n];
    let mut rz = escalar(&r, &z);
    for passo in 1..=maximo {
        if c.cancelado() {
            return Err(ErroSim::Cancelado);
        }
        a.vezes(&p, &mut ap);
        let pap = escalar(&p, &ap);
        if pap <= 0. || !pap.is_finite() {
            return Err(ErroSim::NaoConvergiu { passos: passo, residuo: escalar(&r, &r).sqrt() / nb });
        }
        let alfa = rz / pap;
        for i in 0..n {
            for k in 0..3 {
                x[i][k] += alfa * p[i][k];
                r[i][k] -= alfa * ap[i][k];
            }
        }
        let res = escalar(&r, &r).sqrt() / nb;
        // o progresso anda com a ordem de grandeza do resíduo
        c.progresso(0.3 + 0.65 * (res.max(tol).log10() / tol.log10()).clamp(0., 1.) as f32);
        if res < tol {
            return Ok(Solucao { x, passos: passo, residuo: res });
        }
        pc.aplicar(&r, &mut z);
        let novo = escalar(&r, &z);
        let beta = novo / rz;
        rz = novo;
        for i in 0..n {
            for k in 0..3 {
                p[i][k] = z[i][k] + beta * p[i][k];
            }
        }
    }
    Err(ErroSim::NaoConvergiu { passos: maximo, residuo: escalar(&r, &r).sqrt() / nb })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fila de molas de rigidez 1 presa numa ponta e puxada na outra com força 1: o nó i anda i + 1.
    #[test]
    fn fila_de_molas() {
        let n = 300;
        let mut a = Matriz::nova(n, (1..n).map(|i| vec![i as u32 - 1, i as u32]));
        let id = [1., 0., 0., 0., 1., 0., 0., 0., 1.];
        a.somar(0, 0, &id);
        for i in 1..n as u32 {
            a.somar(i, i, &id);
            a.somar(i - 1, i - 1, &id);
            a.somar(i, i - 1, &id.map(|v: f64| -v));
            a.somar(i - 1, i, &id.map(|v: f64| -v));
        }
        let pos: Vec<V3> = (0..n).map(|i| [i as f64, 0., 0.]).collect();
        let mut b = vec![[0.; 3]; n];
        b[n - 1] = [1., 0., 0.];
        let s = resolver(&a, &b, &pos, 1e-10, &Controle::default()).unwrap();
        for (i, v) in s.x.iter().enumerate() {
            assert!((v[0] - (i + 1) as f64).abs() < 1e-5, "{i}: {v:?}");
        }
    }
}
