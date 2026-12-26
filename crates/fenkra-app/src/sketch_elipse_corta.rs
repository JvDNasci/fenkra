// SPDX-License-Identifier: LGPL-2.1-or-later
//! B613: contas da elipse para aparar, estender e prender o cursor.
//!
//! A elipse não vira polilinha para ser cortada: numa polilinha de 96 lados o corte cairia fora dela
//! por alguns centésimos de milímetro, e o solver teria de puxar a ponta de volta. Com reta a conta é
//! fechada; com círculo, arco ou outra elipse, procura-se onde a distância troca de sinal.

use fenkra_core::projecao::elipse_em;
use fenkra_core::sketch_elipse::parametro_na_elipse;
use std::f64::consts::{PI, TAU};

type P = [f64; 2];

/// Elipse inteira: centro, semieixo maior (vetor) e tamanho do menor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Elipse {
    pub c: P,
    pub maior: P,
    pub menor: f64,
}

impl Elipse {
    pub fn em(&self, t: f64) -> P {
        elipse_em(self.c, self.maior, self.menor, t)
    }

    /// Semieixo menor como vetor, a 90 graus do maior no sentido anti-horário.
    fn v(&self) -> P {
        let a = self.maior[0].hypot(self.maior[1]).max(1e-300);
        [-self.maior[1] / a * self.menor, self.maior[0] / a * self.menor]
    }

    /// Parâmetro do ponto da elipse mais perto de `p`. Parte do ângulo e refina: num ponto fora dela o
    /// mais perto não está na direção do centro.
    pub fn param(&self, p: P) -> f64 {
        let (u, v) = (self.maior, self.v());
        let mut t = parametro_na_elipse(p, self.c, self.maior, self.menor);
        for _ in 0..8 {
            let (sn, cs) = t.sin_cos();
            let e = [0, 1].map(|i| self.c[i] + u[i] * cs + v[i] * sn - p[i]);
            let d1 = [0, 1].map(|i| v[i] * cs - u[i] * sn);
            let d2 = [0, 1].map(|i| -u[i] * cs - v[i] * sn);
            let g = e[0] * d1[0] + e[1] * d1[1];
            let h = d1[0] * d1[0] + d1[1] * d1[1] + e[0] * d2[0] + e[1] * d2[1];
            // perto do centro a distância não tem mínimo por aqui: fica o ângulo
            if h <= 1e-12 {
                break;
            }
            let passo = (g / h).clamp(-0.5, 0.5);
            t -= passo;
            if passo.abs() < 1e-14 {
                break;
            }
        }
        t
    }

    /// Perímetro aproximado (segunda fórmula de Ramanujan).
    pub fn perimetro(&self) -> f64 {
        let (a, b) = (self.maior[0].hypot(self.maior[1]), self.menor);
        let h = ((a - b) / (a + b).max(1e-300)).powi(2);
        PI * (a + b) * (1. + 3. * h / (10. + (4. - 3. * h).sqrt()))
    }

    /// Onde a reta por `a` e `b` corta a elipse. A menos de `folga` da tangência, é um ponto só.
    pub fn com_reta(&self, a: P, b: P, folga: f64) -> Vec<P> {
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = d[0].hypot(d[1]);
        if l < 1e-15 {
            return vec![];
        }
        // na normal da reta: P cos t + Q sen t = K, em milímetros
        let n = [-d[1] / l, d[0] / l];
        let v = self.v();
        let (p, q) = (n[0] * self.maior[0] + n[1] * self.maior[1], n[0] * v[0] + n[1] * v[1]);
        let k = n[0] * (a[0] - self.c[0]) + n[1] * (a[1] - self.c[1]);
        let r = p.hypot(q);
        let fi = q.atan2(p);
        if k.abs() > r + folga {
            return vec![];
        }
        if (k.abs() - r).abs() <= folga {
            return vec![self.em(if k >= 0. { fi } else { fi + PI })];
        }
        let g = (k / r).acos();
        vec![self.em(fi - g), self.em(fi + g)]
    }

    /// Onde a elipse encontra a curva cuja distância com sinal é `f`: cruzando, ou só encostando.
    pub fn onde_zera(&self, f: impl Fn(P) -> f64, folga: f64) -> Vec<P> {
        const N: usize = 360;
        let g = |t: f64| f(self.em(t));
        let t = |k: usize| TAU * k as f64 / N as f64;
        let val: Vec<f64> = (0..N).map(|k| g(t(k))).collect();
        let raiz = |mut a: f64, mut b: f64| {
            let sa = g(a) > 0.;
            for _ in 0..60 {
                let m = (a + b) / 2.;
                if (g(m) > 0.) == sa {
                    a = m;
                } else {
                    b = m;
                }
            }
            self.em((a + b) / 2.)
        };
        let mut out = vec![];
        for k in 0..N {
            let (ant, m, seg) = (val[(k + N - 1) % N], val[k], val[(k + 1) % N]);
            let passo = TAU / N as f64;
            if (m > 0.) != (seg > 0.) {
                out.push(raiz(t(k), t(k) + passo));
            }
            // sem troca de sinal dos dois lados, mas o mais perto do zero: pode encostar, ou cruzar duas
            // vezes entre as amostras
            let s = if m > 0. { 1. } else { -1. };
            if (ant > 0.) == (m > 0.) && (seg > 0.) == (m > 0.) && s * m <= s * ant && s * m < s * seg {
                let (mut a, mut b) = (t(k) - passo, t(k) + passo);
                for _ in 0..80 {
                    let (x, y) = (a + (b - a) / 3., b - (b - a) / 3.);
                    if s * g(x) < s * g(y) {
                        b = y;
                    } else {
                        a = x;
                    }
                }
                let e = (a + b) / 2.;
                if g(e).abs() <= folga {
                    out.push(self.em(e));
                } else if s * g(e) < 0. {
                    out.push(raiz(t(k) - passo, e));
                    out.push(raiz(e, t(k) + passo));
                }
            }
        }
        out
    }

    /// Distância aproximada, com sinal, de `p` à elipse: exata em zero, negativa por dentro.
    pub fn fora(&self, p: P) -> f64 {
        let a = self.maior[0].hypot(self.maior[1]).max(1e-300);
        let d = [p[0] - self.c[0], p[1] - self.c[1]];
        let x = (d[0] * self.maior[0] + d[1] * self.maior[1]) / a;
        let y = (d[1] * self.maior[0] - d[0] * self.maior[1]) / a;
        ((x / a).hypot(y / self.menor.max(1e-300)) - 1.) * (a * self.menor).sqrt()
    }
}
