// SPDX-License-Identifier: LGPL-2.1-or-later
//! Linha do tempo com vários movimentos ao mesmo tempo: caminho da câmera por pontos, giro, explosão e
//! juntas. Só contas; quem sabe o que é uma junta é o app.

use crate::filme::{suavizar, Pose};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Um valor que vai de `de` a `ate` entre dois instantes (segundos).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Trecho {
    pub inicio: f32,
    pub fim: f32,
    pub de: f32,
    pub ate: f32,
    pub suave: bool,
}

impl Trecho {
    /// Fração percorrida no instante `s`: 0 antes do começo, 1 depois do fim. Trecho sem duração salta.
    pub fn fracao(&self, s: f32) -> f32 {
        if self.fim - self.inicio < 1e-4 {
            return if s >= self.inicio { 1. } else { 0. };
        }
        let t = ((s - self.inicio) / (self.fim - self.inicio)).clamp(0., 1.);
        if self.suave { suavizar(t) } else { t }
    }
    pub fn valor(&self, s: f32) -> f32 {
        self.de + (self.ate - self.de) * self.fracao(s)
    }
}

/// Qual dos trechos do mesmo movimento manda no instante `s`: o que começou por último ou, antes de
/// todos, o primeiro a começar.
pub fn ativo(trechos: &[Trecho], s: f32) -> Option<usize> {
    let por_inicio = |a: &(usize, &Trecho), b: &(usize, &Trecho)| a.1.inicio.total_cmp(&b.1.inicio);
    trechos.iter().enumerate().filter(|t| t.1.inicio <= s).max_by(por_inicio).or_else(|| trechos.iter().enumerate().min_by(por_inicio)).map(|t| t.0)
}

/// Valor de um movimento feito de vários trechos (explodir, segurar e montar são dois trechos).
pub fn valor(trechos: &[Trecho], s: f32) -> Option<f32> {
    ativo(trechos, s).map(|i| trechos[i].valor(s))
}

/// Soma dos trechos: dois giros seguidos se acumulam.
pub fn soma(trechos: &[Trecho], s: f32) -> f32 {
    trechos.iter().map(|t| t.valor(s)).sum()
}

/// Curva de Catmull-Rom entre `b` e `c`.
fn curva(a: f32, b: f32, c: f32, d: f32, t: f32) -> f32 {
    let (t2, t3) = (t * t, t * t * t);
    0.5 * (2. * b + (c - a) * t + (2. * a - 5. * b + 4. * c - d) * t2 + (3. * b - a - 3. * c + d) * t3)
}

/// Câmera na fração `t` (0 a 1) de um caminho que passa por todos os pontos sem parar neles, em trechos
/// de mesma duração e sempre pelo giro mais curto.
pub fn caminho(pontos: &[Pose], t: f32) -> Option<Pose> {
    let n = pontos.len();
    if n < 2 {
        return pontos.first().copied();
    }
    let mut p = pontos.to_vec();
    for i in 1..n {
        p[i].giro = p[i - 1].giro + (p[i].giro - p[i - 1].giro + PI).rem_euclid(TAU) - PI;
    }
    let x = t.clamp(0., 1.) * (n - 1) as f32;
    let i = (x as usize).min(n - 2);
    let u = x - i as f32;
    let (a, b, c, d) = (p[i.saturating_sub(1)], p[i], p[i + 1], p[(i + 2).min(n - 1)]);
    let k = |f: fn(&Pose) -> f32| curva(f(&a), f(&b), f(&c), f(&d), u);
    // a curva passa um pouco do ponto; a distância e a inclinação não podem sair do que foi marcado
    let entre = |f: fn(&Pose) -> f32| {
        let (lo, hi) = pontos.iter().fold((f32::MAX, f32::MIN), |(l, h), q| (l.min(f(q)), h.max(f(q))));
        k(f).clamp(lo, hi)
    };
    let alvo = glam::Vec3::new(k(|q| q.alvo.x), k(|q| q.alvo.y), k(|q| q.alvo.z));
    Some(Pose { alvo, giro: k(|q| q.giro), inclinacao: entre(|q| q.inclinacao).clamp(-FRAC_PI_2, FRAC_PI_2), distancia: entre(|q| q.distancia) })
}

/// As duas poses mostram a mesma imagem? O giro conta sem as voltas inteiras.
pub fn mesma_pose(a: &Pose, b: &Pose) -> bool {
    let volta = (a.giro - b.giro + PI).rem_euclid(TAU) - PI;
    let d = a.distancia.abs().max(1e-3);
    volta.abs() < 1e-3 && (a.inclinacao - b.inclinacao).abs() < 1e-3 && (a.distancia - b.distancia).abs() < d * 1e-3 && (a.alvo - b.alvo).length() < d * 1e-3
}
