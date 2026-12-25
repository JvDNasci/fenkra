// SPDX-License-Identifier: LGPL-2.1-or-later
//! Luzes e ambiente, com a amostragem direta de cada um.

use crate::amostra::{base, cone, disco, luminancia};
use glam::{Vec2, Vec3};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Debug)]
pub enum Luz {
    /// `intensidade`: potência por ângulo sólido (a irradiância a 1 mm)
    Ponto { pos: Vec3, intensidade: Vec3, raio: f32 },
    /// ponto que só ilumina dentro de um cone, com borda suave entre os dois cossenos
    Foco { pos: Vec3, eixo: Vec3, intensidade: Vec3, raio: f32, cos_dentro: f32, cos_fora: f32 },
    /// retângulo de lados `2u` e `2v` que emite para o lado de `u × v`
    Area { centro: Vec3, u: Vec3, v: Vec3, radiancia: Vec3 },
    /// direção do chão para o sol; `irradiancia` numa superfície voltada para ele
    Sol { direcao: Vec3, meio_angulo: f32, irradiancia: Vec3 },
}

/// Uma amostra de luz vista do ponto `p`.
pub struct Direta {
    pub wi: Vec3,
    pub dist: f32,
    /// radiância dividida pela densidade (ângulo sólido)
    pub li: Vec3,
    /// densidade; 0 para luz pontual, que o raio sorteado pela superfície nunca acerta
    pub pdf: f32,
}

fn cos_sol(a: f32) -> f32 {
    a.max(2e-3).cos()
}

impl Luz {
    pub fn amostrar(&self, p: Vec3, u: Vec2) -> Option<Direta> {
        match self {
            Luz::Ponto { pos, intensidade, raio } | Luz::Foco { pos, intensidade, raio, .. } => {
                // lâmpada pequena: um disco voltado para o ponto dá a sombra suave
                let para = *pos - p;
                let d = para.length();
                let (t, b) = base(para / d.max(1e-6));
                let k = disco(u) * *raio;
                let v = para + t * k.x + b * k.y;
                let dist = v.length().max(1e-4);
                let wi = v / dist;
                let mut li = *intensidade / (dist * dist);
                if let Luz::Foco { eixo, cos_dentro, cos_fora, .. } = self {
                    let c = (-wi).dot(*eixo);
                    let t = ((c - cos_fora) / (cos_dentro - cos_fora).max(1e-4)).clamp(0., 1.);
                    li *= t * t * (3. - 2. * t);
                }
                Some(Direta { wi, dist, li, pdf: 0. })
            }
            Luz::Area { centro, u: a, v: b, radiancia } => {
                let q = *centro + *a * (2. * u.x - 1.) + *b * (2. * u.y - 1.);
                let v = q - p;
                let d2 = v.length_squared().max(1e-8);
                let dist = d2.sqrt();
                let wi = v / dist;
                let n = a.cross(*b);
                let area = 4. * n.length();
                let cos = -wi.dot(n.normalize_or(Vec3::Z));
                if cos <= 1e-4 {
                    return None;
                }
                let pdf = d2 / (cos * area);
                Some(Direta { wi, dist, li: *radiancia / pdf, pdf })
            }
            Luz::Sol { direcao, meio_angulo, irradiancia } => {
                let c = cos_sol(*meio_angulo);
                let wi = cone(*direcao, c, u);
                Some(Direta { wi, dist: f32::INFINITY, li: *irradiancia, pdf: 1. / (TAU * (1. - c)) })
            }
        }
    }

    /// Raio que acerta a luz (painel ou disco do sol): (distância, radiância, densidade).
    pub fn acerto(&self, o: Vec3, d: Vec3) -> Option<(f32, Vec3, f32)> {
        match self {
            Luz::Area { centro, u, v, radiancia } => {
                let n = u.cross(*v);
                let area = 4. * n.length();
                let n = n.normalize_or(Vec3::Z);
                let den = d.dot(n);
                if den >= -1e-6 {
                    return None;
                }
                let t = (*centro - o).dot(n) / den;
                let q = o + d * t - *centro;
                if t <= 0. || q.dot(*u).abs() > u.length_squared() || q.dot(*v).abs() > v.length_squared() {
                    return None;
                }
                Some((t, *radiancia, t * t / (-den * area)))
            }
            Luz::Sol { direcao, meio_angulo, irradiancia } => {
                let c = cos_sol(*meio_angulo);
                (d.dot(*direcao) >= c).then(|| {
                    let om = TAU * (1. - c);
                    (f32::INFINITY, *irradiancia / om, 1. / om)
                })
            }
            _ => None,
        }
    }
}

/// Luz que vem de todo lado.
#[derive(Debug)]
pub enum Ambiente {
    Liso(Vec3),
    /// céu calculado: chão, horizonte e zênite
    Ceu { chao: Vec3, horizonte: Vec3, zenite: Vec3 },
    Imagem { l: usize, a: usize, rgb: Vec<Vec3>, giro: f32, linhas: Vec<f32>, colunas: Vec<f32> },
}

fn acumular(v: &[f32]) -> Vec<f32> {
    let mut s = 0.;
    let mut c: Vec<f32> = v.iter().map(|x| { s += x; s }).collect();
    let t = s.max(1e-20);
    c.iter_mut().for_each(|x| *x /= t);
    c
}

impl Ambiente {
    pub fn preto() -> Ambiente {
        Ambiente::Liso(Vec3::ZERO)
    }

    /// Panorama equirretangular em cor linear. Amostrado por importância: linhas e colunas claras
    /// são sorteadas mais vezes.
    pub fn imagem(l: usize, a: usize, rgb: Vec<Vec3>, giro: f32) -> Ambiente {
        let mut linhas = vec![0.; a];
        let mut colunas = Vec::with_capacity(l * a);
        for y in 0..a {
            let seno = (PI * (y as f32 + 0.5) / a as f32).sin();
            let w: Vec<f32> = (0..l).map(|x| (luminancia(rgb[y * l + x]) + 1e-4) * seno).collect();
            linhas[y] = w.iter().sum();
            colunas.extend(acumular(&w));
        }
        Ambiente::Imagem { l, a, rgb, giro, linhas: acumular(&linhas), colunas }
    }

    pub fn nulo(&self) -> bool {
        matches!(self, Ambiente::Liso(c) if *c == Vec3::ZERO)
    }

    pub fn radiancia(&self, d: Vec3) -> Vec3 {
        match self {
            Ambiente::Liso(c) => *c,
            Ambiente::Ceu { chao, horizonte, zenite } => {
                if d.z >= 0. {
                    horizonte.lerp(*zenite, d.z.sqrt())
                } else {
                    horizonte.lerp(*chao, (-d.z * 6.).min(1.))
                }
            }
            Ambiente::Imagem { l, a, rgb, giro, .. } => {
                let u = ((d.y.atan2(d.x) - giro) / TAU + 0.5).rem_euclid(1.);
                let v = d.z.clamp(-1., 1.).acos() / PI;
                rgb[((v * *a as f32) as usize).min(a - 1) * l + ((u * *l as f32) as usize).min(l - 1)]
            }
        }
    }

    /// Densidade da direção `d` na amostragem direta.
    pub fn pdf(&self, d: Vec3) -> f32 {
        match self {
            Ambiente::Imagem { l, a, giro, linhas, colunas, .. } => {
                let u = ((d.y.atan2(d.x) - giro) / TAU + 0.5).rem_euclid(1.);
                let v = d.z.clamp(-1., 1.).acos() / PI;
                let (x, y) = (((u * *l as f32) as usize).min(l - 1), ((v * *a as f32) as usize).min(a - 1));
                let dif = |c: &[f32], i: usize| c[i] - if i > 0 { c[i - 1] } else { 0. };
                let p = dif(linhas, y) * dif(&colunas[y * l..(y + 1) * l], x);
                p * (*l * *a) as f32 / (2. * PI * PI * (v * PI).sin().max(1e-4))
            }
            _ => 1. / (4. * PI),
        }
    }

    /// Direção, radiância sobre densidade e densidade.
    pub fn amostrar(&self, u: Vec2) -> (Vec3, Vec3, f32) {
        let d = match self {
            Ambiente::Imagem { l, a, giro, linhas, colunas, .. } => {
                let pega = |c: &[f32], u: f32| {
                    let i = c.partition_point(|x| *x <= u).min(c.len() - 1);
                    let antes = if i > 0 { c[i - 1] } else { 0. };
                    (i, (u - antes) / (c[i] - antes).max(1e-9))
                };
                let (y, fy) = pega(linhas, u.y);
                let (x, fx) = pega(&colunas[y * l..(y + 1) * l], u.x);
                let fi = ((x as f32 + fx) / *l as f32 - 0.5) * TAU + giro;
                let t = (y as f32 + fy) / *a as f32 * PI;
                Vec3::new(t.sin() * fi.cos(), t.sin() * fi.sin(), t.cos())
            }
            _ => {
                let z = 1. - 2. * u.x;
                let r = (1. - z * z).max(0.).sqrt();
                Vec3::new(r * (TAU * u.y).cos(), r * (TAU * u.y).sin(), z)
            }
        };
        let pdf = self.pdf(d).max(1e-8);
        (d, self.radiancia(d) / pdf, pdf)
    }
}

/// Posição do sol: (azimute em graus a partir do norte, para leste; altura em graus). Fórmulas
/// aproximadas de declinação e ângulo horário; hora solar local, erro de cerca de um grau.
pub fn sol(latitude: f32, dia_do_ano: u32, hora: f32) -> (f32, f32) {
    let dec = (-23.44f32).to_radians() * (TAU * (dia_do_ano as f32 + 10.) / 365.).cos();
    let h = (15. * (hora - 12.)).to_radians();
    let lat = latitude.to_radians();
    let alt = (lat.sin() * dec.sin() + lat.cos() * dec.cos() * h.cos()).clamp(-1., 1.).asin();
    let leste = -dec.cos() * h.sin();
    let norte = dec.sin() * lat.cos() - dec.cos() * lat.sin() * h.cos();
    (leste.atan2(norte).to_degrees().rem_euclid(360.), alt.to_degrees())
}
