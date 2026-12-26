// SPDX-License-Identifier: LGPL-2.1-or-later
//! Espalhamento na superfície: verniz, brilho de microfacetas GGX, difuso de Lambert e vidro.
//! Modelo de Walter e outros (2007), com a amostragem das normais visíveis de Heitz (2018) e a
//! aproximação de Fresnel de Schlick; reescrito a partir das publicações.
//!
//! Tudo no sistema da superfície: a normal é +Z, `wo` aponta para quem olha e `wi` para a luz.

use crate::amostra::{disco, luminancia};
use crate::Material;
use glam::{Vec2, Vec3};
use std::f32::consts::PI;

/// Material já avaliado num ponto (cor com textura).
#[derive(Clone, Copy)]
pub struct Sup {
    pub cor: Vec3,
    pub metal: f32,
    pub alfa: f32,
    pub especular: f32,
    pub transparencia: f32,
    pub ior: f32,
    pub verniz: f32,
}

impl Sup {
    pub fn de(m: &Material, cor: Vec3) -> Sup {
        Sup { cor, metal: m.metal.clamp(0., 1.), alfa: (m.rugosidade * m.rugosidade).clamp(1e-3, 1.), especular: m.especular, transparencia: m.transparencia.clamp(0., 1.), ior: m.ior.max(1.0001), verniz: m.verniz.clamp(0., 1.) }
    }
    fn f0(&self) -> Vec3 {
        let k = ((self.ior - 1.) / (self.ior + 1.)).powi(2) * self.especular;
        Vec3::splat(k).lerp(self.cor, self.metal)
    }
}

pub fn schlick(f0: Vec3, cos: f32) -> Vec3 {
    f0 + (Vec3::ONE - f0) * (1. - cos.clamp(0., 1.)).powi(5)
}

/// Fresnel exato de um dielétrico: fração refletida para o cosseno de incidência `ci` e a razão
/// `eta` = índice do lado de lá / índice do lado de cá.
pub fn fresnel(ci: f32, eta: f32) -> f32 {
    let ci = ci.clamp(0., 1.);
    let st2 = (1. - ci * ci) / (eta * eta);
    if st2 >= 1. {
        return 1.; // reflexão total
    }
    let ct = (1. - st2).sqrt();
    let rs = (ci - eta * ct) / (ci + eta * ct);
    let rp = (eta * ci - ct) / (eta * ci + ct);
    0.5 * (rs * rs + rp * rp)
}

fn d_ggx(h: Vec3, a: f32) -> f32 {
    let a2 = a * a;
    let k = h.z * h.z * (a2 - 1.) + 1.;
    a2 / (PI * k * k).max(1e-12)
}

fn lambda(w: Vec3, a: f32) -> f32 {
    let t2 = (w.x * w.x + w.y * w.y) / (w.z * w.z).max(1e-12);
    ((1. + a * a * t2).sqrt() - 1.) * 0.5
}

fn g1(w: Vec3, a: f32) -> f32 {
    1. / (1. + lambda(w, a))
}

/// Normal de microfaceta visível de `v`.
fn vndf(v: Vec3, a: f32, u: Vec2) -> Vec3 {
    let vh = Vec3::new(a * v.x, a * v.y, v.z).normalize();
    let l = vh.x * vh.x + vh.y * vh.y;
    let t1 = if l > 0. { Vec3::new(-vh.y, vh.x, 0.) / l.sqrt() } else { Vec3::X };
    let t2 = vh.cross(t1);
    let mut p = disco(u);
    let s = 0.5 * (1. + vh.z);
    p.y = (1. - s) * (1. - p.x * p.x).max(0.).sqrt() + s * p.y;
    let n = t1 * p.x + t2 * p.y + vh * (1. - p.length_squared()).max(0.).sqrt();
    Vec3::new(a * n.x, a * n.y, n.z.max(1e-6)).normalize()
}

/// Refletância (sem o cosseno) e densidade de um lobo GGX.
fn ggx(wo: Vec3, wi: Vec3, a: f32) -> (Vec3, f32, f32) {
    let h = (wo + wi).normalize();
    let d = d_ggx(h, a);
    let g2 = 1. / (1. + lambda(wo, a) + lambda(wi, a));
    let f = d * g2 / (4. * wo.z * wi.z);
    let pdf = g1(wo, a) * d / (4. * wo.z);
    (h, f, pdf)
}

/// Alfa do verniz (rugosidade 0,1).
const ALFA_VERNIZ: f32 = 0.01;

/// Probabilidade de cada lobo refletor: (verniz, brilho, difuso).
fn pesos(s: &Sup, wo: Vec3) -> (f32, f32, f32) {
    let verniz = s.verniz * fresnel(wo.z, 1.5);
    let f = luminancia(schlick(s.f0(), wo.z));
    let brilho = if s.especular > 0. || s.metal > 0. { f.max(0.04) } else { 0. };
    let difuso = (1. - s.metal) * luminancia(s.cor) * (1. - s.transparencia);
    let v = if s.verniz > 0. { verniz.max(0.1 * s.verniz) } else { 0. };
    let t = v + brilho + difuso;
    if t <= 0. {
        return (0., 0., 1.);
    }
    (v / t, brilho / t, difuso / t)
}

/// Parte refletora (sem o vidro): valor vezes cosseno, e densidade da amostragem.
pub fn avaliar(s: &Sup, wo: Vec3, wi: Vec3) -> (Vec3, f32) {
    if wo.z <= 0. || wi.z <= 0. {
        return (Vec3::ZERO, 0.);
    }
    let (pv, pb, pd) = pesos(s, wo);
    let opaco = 1. - s.transparencia * (1. - s.metal);
    let mut f = Vec3::ZERO;
    let mut pdf = 0.;
    let mut resta = 1.;
    if pv > 0. {
        let (h, fr, p) = ggx(wo, wi, ALFA_VERNIZ);
        f += Vec3::splat(s.verniz * fresnel(wo.dot(h), 1.5) * fr);
        pdf += pv * p;
        // o que o verniz reflete não chega à camada de baixo
        resta = 1. - s.verniz * fresnel(wo.z, 1.5);
    }
    let mut fh = Vec3::ZERO;
    if pb > 0. {
        let (h, fr, p) = ggx(wo, wi, s.alfa);
        fh = schlick(s.f0(), wo.dot(h));
        f += fh * fr * resta * opaco;
        pdf += pb * p;
    }
    if pd > 0. {
        // o difuso fica com o que o brilho não refletiu
        let kd = (1. - s.metal) * (1. - s.transparencia) * (1. - luminancia(fh));
        f += s.cor * (kd * resta / PI);
        pdf += pd * wi.z / PI;
    }
    (f * wi.z, pdf)
}

/// O que sobra da luz em cada superfície de vidro atravessada. A cor escolhida é a de uma peça oca
/// vista por inteiro (quatro superfícies); a maciça sai mais clara.
pub fn tinta_do_vidro(cor: Vec3) -> Vec3 {
    cor.max(Vec3::ZERO).powf(0.25)
}

/// Direção sorteada: `peso` = f · cos / densidade. `especular` marca o raio que atravessa o vidro
/// (ou reflete nele), que não tem amostragem direta das luzes.
pub struct Saida {
    pub wi: Vec3,
    pub peso: Vec3,
    pub pdf: f32,
    pub especular: bool,
}

pub fn amostrar(s: &Sup, wo: Vec3, de_dentro: bool, l: f32, escolha: f32, u: Vec2) -> Option<Saida> {
    let vidro = s.transparencia * (1. - s.metal);
    if l < vidro {
        // vidro: reflete ou refrata na microfaceta
        let h = if s.alfa < 2e-3 { Vec3::Z } else { vndf(wo, s.alfa, u) };
        let c = wo.dot(h).max(0.);
        let eta = if de_dentro { 1. / s.ior } else { s.ior };
        let f = fresnel(c, eta);
        let (wi, peso) = if escolha < f {
            (2. * c * h - wo, Vec3::ONE)
        } else {
            let st2 = (1. - c * c) / (eta * eta);
            let ct = (1. - st2).max(0.).sqrt();
            (-wo / eta + h * (c / eta - ct), tinta_do_vidro(s.cor))
        };
        let g = if s.alfa < 2e-3 { 1. } else { g1(wi, s.alfa) };
        return Some(Saida { wi: wi.normalize(), peso: peso * g, pdf: 0., especular: true });
    }
    let (pv, pb, _) = pesos(s, wo);
    let wi = if escolha < pv + pb {
        let a = if escolha < pv { ALFA_VERNIZ } else { s.alfa };
        let h = vndf(wo, a, u);
        2. * wo.dot(h) * h - wo
    } else {
        let d = disco(u);
        Vec3::new(d.x, d.y, (1. - d.length_squared()).max(0.).sqrt())
    };
    if wi.z <= 0. {
        return None;
    }
    let (f, pdf) = avaliar(s, wo, wi);
    if pdf <= 0. {
        return None;
    }
    // o sorteio do vidro já tirou a sua fração: divide pela probabilidade de chegar aqui
    Some(Saida { wi, peso: f / pdf / (1. - vidro), pdf: pdf * (1. - vidro), especular: false })
}
