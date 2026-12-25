// SPDX-License-Identifier: LGPL-2.1-or-later
//! Sorteio determinístico e amostragem de formas.

use glam::{Vec2, Vec3};
use std::f32::consts::PI;

/// PCG de 32 bits. A semente sai do ponto da imagem e do número da amostra: o mesmo raio dá o mesmo
/// resultado com qualquer número de fios e em qualquer ladrilho.
#[derive(Clone)]
pub struct Sorteio(u64);

fn misturar(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}

impl Sorteio {
    pub fn novo(semente: u64, x: u32, y: u32, amostra: u32) -> Sorteio {
        Sorteio(misturar(misturar(semente ^ 0x9e3779b97f4a7c15) ^ ((x as u64) << 40 | (y as u64) << 20 | amostra as u64)))
    }
    pub fn u32(&mut self) -> u32 {
        let s = self.0;
        self.0 = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let x = (((s >> 18) ^ s) >> 27) as u32;
        x.rotate_right((s >> 59) as u32)
    }
    /// Em [0, 1).
    pub fn f(&mut self) -> f32 {
        (self.u32() >> 8) as f32 * (1. / 16777216.)
    }
    pub fn v2(&mut self) -> Vec2 {
        Vec2::new(self.f(), self.f())
    }
}

pub fn disco(u: Vec2) -> Vec2 {
    let (r, t) = (u.x.sqrt(), 2. * PI * u.y);
    Vec2::new(r * t.cos(), r * t.sin())
}

/// Base ortonormal em volta de `n`.
pub fn base(n: Vec3) -> (Vec3, Vec3) {
    n.any_orthonormal_pair()
}

/// Direção no hemisfério de `n` com densidade cos(θ)/π.
pub fn cosseno(n: Vec3, u: Vec2) -> Vec3 {
    let d = disco(u);
    let (t, b) = base(n);
    (t * d.x + b * d.y + n * (1. - d.length_squared()).max(0.).sqrt()).normalize()
}

/// Direção uniforme no cone de meio ângulo com cosseno `cos_max` em volta de `eixo`.
pub fn cone(eixo: Vec3, cos_max: f32, u: Vec2) -> Vec3 {
    let c = 1. - u.x * (1. - cos_max);
    let s = (1. - c * c).max(0.).sqrt();
    let (t, b) = base(eixo);
    let f = 2. * PI * u.y;
    t * (s * f.cos()) + b * (s * f.sin()) + eixo * c
}

pub fn para_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

pub fn para_tela(c: f32) -> f32 {
    let c = c.clamp(0., 1.);
    if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1. / 2.4) - 0.055 }
}

pub fn luminancia(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

/// Cor de um corpo negro em RGB linear, com luminância 1. Lugar de Planck pela aproximação cúbica
/// de Kim e outros (1667 a 25000 K), de xy para XYZ e para as primárias sRGB.
pub fn kelvin(t: f32) -> Vec3 {
    let t = t.clamp(1700., 25000.);
    let x = if t <= 4000. {
        -0.2661239e9 / (t * t * t) - 0.2343589e6 / (t * t) + 0.8776956e3 / t + 0.179910
    } else {
        -3.0258469e9 / (t * t * t) + 2.1070379e6 / (t * t) + 0.2226347e3 / t + 0.240390
    };
    let y = if t <= 2222. {
        -1.1063814 * x * x * x - 1.34811020 * x * x + 2.18555832 * x - 0.20219683
    } else if t <= 4000. {
        -0.9549476 * x * x * x - 1.37418593 * x * x + 2.09137015 * x - 0.16748867
    } else {
        3.0817580 * x * x * x - 5.87338670 * x * x + 3.75112997 * x - 0.37001483
    };
    let (xx, yy, zz) = (x / y, 1., (1. - x - y) / y);
    let c = Vec3::new(3.2406 * xx - 1.5372 * yy - 0.4986 * zz, -0.9689 * xx + 1.8758 * yy + 0.0415 * zz, 0.0557 * xx - 0.2040 * yy + 1.0570 * zz).max(Vec3::ZERO);
    c / luminancia(c).max(1e-6)
}
