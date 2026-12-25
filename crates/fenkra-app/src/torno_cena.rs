// SPDX-License-Identifier: LGPL-2.1-or-later
//! O que o torneamento desenha no 3D (B587): barra e castanha na preparação, material que resta, caminho
//! e ponta da ferramenta na simulação.

use crate::cam_cena::{cor, f3, tinge};
use crate::cam_ui::Etapa;
use crate::render::{push_wide, MeshVertex, Scene};
use crate::torno_ui::{batida, com, Estado};
use eframe::egui::Visuals;
use fenkra_cam::torno::simula::{Barra, Forma};
use fenkra_cam::torno::{MontadoTorno, ProgramaTorno};

/// Lados do sólido girado.
const N: usize = 56;
/// Opacidade da barra em volta da peça.
const VEU: f32 = 0.14;

pub fn na_cena(v: &Visuals, s: &mut Scene) {
    com(|e| {
        if !e.aberto {
            return;
        }
        let Some(m) = e.montado() else { return };
        if e.etapa == Etapa::Simular {
            if let Some(p) = e.programa.clone().filter(|_| e.em_dia()) {
                return simulacao(&p, e, v, s);
            }
        }
        let neutro = cor(crate::theme::papel_neutro());
        veu(&m, &[[m.tras, m.raio_bruto], [m.frente, m.raio_bruto]], [neutro[0], neutro[1], neutro[2], VEU], s);
        let linha = cor(v.text_color());
        for z in [m.tras, m.frente] {
            circulo(&m, z, m.raio_bruto, linha, 1.5, s);
        }
        castanha(&m, v, s);
        eixo_e_zero(&m, v, s);
        if e.etapa == Etapa::Gcode {
            if let Some(p) = e.programa.clone().filter(|_| e.em_dia()) {
                caminho(&p, f64::MAX, v, s);
            }
        }
        limites(&m, s);
    });
}

fn no_modelo(m: &MontadoTorno, z: f64, r: f64, a: f64) -> [f32; 3] {
    f3(m.quadro.para_modelo([r * a.cos(), r * a.sin(), z]))
}

fn volta(k: usize) -> f64 {
    std::f64::consts::TAU * k as f64 / N as f64
}

fn circulo(m: &MontadoTorno, z: f64, r: f64, c: [f32; 4], largura: f32, s: &mut Scene) {
    let l: Vec<[f32; 3]> = (0..=N).map(|k| no_modelo(m, z, r, volta(k))).collect();
    push_wide(&mut s.wide, &l, c, largura, 0);
}

/// Casca translúcida de um perfil `[z, r]`, só com triângulos soltos.
fn veu(m: &MontadoTorno, perfil: &[[f64; 2]], c: [f32; 4], s: &mut Scene) {
    for w in perfil.windows(2) {
        for k in 0..N {
            let (a, b) = (volta(k), volta(k + 1));
            let q = [no_modelo(m, w[0][0], w[0][1], a), no_modelo(m, w[0][0], w[0][1], b), no_modelo(m, w[1][0], w[1][1], b), no_modelo(m, w[1][0], w[1][1], a)];
            let n = f3(m.quadro.direcao_no_modelo([a.cos(), a.sin(), 0.]));
            for i in [0, 1, 2, 0, 2, 3] {
                s.ghost.push(MeshVertex { pos: q[i], nrm: n, col: c, mat: [1., 0., 1., 0.] });
            }
        }
    }
}

/// Três castanhas encostadas na barra, na região presa.
fn castanha(m: &MontadoTorno, v: &Visuals, s: &mut Scene) {
    let c = tinge(cor(crate::theme::papel_neutro()), cor(v.text_color()), 0.35);
    let (r0, r1) = (m.raio_bruto, m.castanha_raio.max(m.raio_bruto + 5.));
    let (z0, z1) = (m.tras, m.castanha_z);
    let meia = 0.35 * r0.max(6.);
    for k in 0..3 {
        let a = std::f64::consts::TAU * f64::from(k) / 3. + std::f64::consts::FRAC_PI_2;
        let (u, t) = ([a.cos(), a.sin()], [-a.sin(), a.cos()]);
        let p = |r: f64, l: f64, z: f64| [u[0] * r + t[0] * l, u[1] * r + t[1] * l, z];
        let q = [p(r0, -meia, z0), p(r1, -meia, z0), p(r1, meia, z0), p(r0, meia, z0), p(r0, -meia, z1), p(r1, -meia, z1), p(r1, meia, z1), p(r0, meia, z1)];
        for (f, n) in [([0, 3, 2, 1], [0., 0., -1.]), ([4, 5, 6, 7], [0., 0., 1.]), ([0, 1, 5, 4], [-t[0], -t[1], 0.]), ([3, 7, 6, 2], [t[0], t[1], 0.]), ([1, 2, 6, 5], [u[0], u[1], 0.]), ([0, 4, 7, 3], [-u[0], -u[1], 0.])] {
            quadra(m, f.map(|i| q[i]), n, c, s);
        }
    }
}

fn quadra(m: &MontadoTorno, q: [[f64; 3]; 4], n: [f64; 3], c: [f32; 4], s: &mut Scene) {
    let nrm = f3(m.quadro.direcao_no_modelo(n));
    let base = s.mesh.len() as u32;
    s.mesh.extend(q.map(|p| MeshVertex { pos: f3(m.quadro.para_modelo(p)), nrm, col: c, mat: [0.5, 0.15, 1., 0.] }));
    s.indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
}

/// Eixo tracejado e as setas do zero: Z ao longo do eixo e X para o lado da ferramenta.
fn eixo_e_zero(m: &MontadoTorno, v: &Visuals, s: &mut Scene) {
    let eixo = |z: f64| f3(m.quadro.para_modelo([0., 0., z]));
    push_wide(&mut s.wide, &[eixo(m.tras - 10.), eixo(m.frente + 10.)], cor(v.text_color()), 1.2, 2);
    let l = (0.6 * m.raio_bruto).max(8.);
    for (p, c) in [([l, 0., 0.], cor(crate::theme::eixo_sketch(false))), ([0., 0., l], cor(crate::theme::accent(v)))] {
        push_wide(&mut s.wide, &[eixo(0.), f3(m.quadro.para_modelo(p))], c, 3.5, 0);
    }
}

/// A vista tem de caber a barra e a castanha.
fn limites(m: &MontadoTorno, s: &mut Scene) {
    let r = m.raio_bruto.max(0.6 * m.castanha_raio);
    let cantos = [[-r, -r, m.tras], [r, r, m.frente + 10.]].map(|p| glam::Vec3::from(f3(m.quadro.para_modelo(p))));
    let (lo, hi) = (cantos[0].min(cantos[1]), cantos[0].max(cantos[1]));
    s.bounds = Some(s.bounds.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))));
}

/// Perfil da barra em poucos pontos: junta células de mesmo raio e trechos retos.
fn perfil(b: &Barra) -> Vec<[f64; 2]> {
    let mut v: Vec<[f64; 2]> = vec![];
    let mut i = 0;
    while i < b.r.len() {
        let mut k = i + 1;
        while k < b.r.len() && (b.r[k] - b.r[i]).abs() < 0.004 {
            k += 1;
        }
        let (z0, z1) = (b.z0 + i as f64 * b.dz, b.z0 + k as f64 * b.dz);
        if k - i == 1 {
            v.push([0.5 * (z0 + z1), b.r[i]]);
        } else {
            v.extend([[z0, b.r[i]], [z1, b.r[i]]]);
        }
        i = k;
    }
    v
}

fn barra(m: &MontadoTorno, b: &Barra, raio: f64, v: &Visuals, s: &mut Scene) {
    let neutro = cor(crate::theme::papel_neutro());
    let usinado = tinge(neutro, cor(crate::theme::accent(v)), 0.45);
    let mut l = perfil(b);
    // tampas até o eixo
    let (a, z) = (l.first().copied().unwrap_or_default(), l.last().copied().unwrap_or_default());
    l.insert(0, [a[0], 0.]);
    l.push([z[0], 0.]);
    for w in l.windows(2) {
        let (d, h) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
        let len = d.hypot(h);
        if len < 1e-9 {
            continue;
        }
        let (nr, nz) = (d / len, -h / len);
        let bruto = w[0][1].max(w[1][1]) >= raio - 1e-6 && h.abs() < 1e-6;
        let c = if bruto { neutro } else { usinado };
        let base = s.mesh.len() as u32;
        for k in 0..=N {
            let t = volta(k);
            let n = f3(m.quadro.direcao_no_modelo([nr * t.cos(), nr * t.sin(), nz]));
            for p in w {
                s.mesh.push(MeshVertex { pos: no_modelo(m, p[0], p[1], t), nrm: n, col: c, mat: [0.4, 0.25, 1., 0.] });
            }
        }
        for k in 0..N as u32 {
            s.indices.extend([0, 2, 3, 0, 3, 1].map(|i| base + 2 * k + i));
        }
    }
}

/// Caminho até `t` no plano da ferramenta; o que falta sai apagado. Rápido tracejado, corte cheio.
fn caminho(p: &ProgramaTorno, t: f64, v: &Visuals, s: &mut Scene) {
    let m = &p.montado;
    let fundo = cor(v.extreme_bg_color);
    let (corte, rapido) = (cor(crate::theme::accent(v)), tinge(cor(v.text_color()), fundo, 0.35));
    let agora = p.simulacao.em(t).0;
    let passos = &p.simulacao.passos;
    let cada = passos.len() / 20_000 + 1;
    for (i, x) in passos.iter().enumerate().filter(|(i, x)| x.rapido || i % cada == 0) {
        let c = if x.rapido { rapido } else { corte };
        let c = if i > agora { tinge(c, fundo, 0.5) } else { c };
        push_wide(&mut s.wide, &[no_modelo(m, x.a[0], x.a[1], 0.), no_modelo(m, x.b[0], x.b[1], 0.)], c, if x.rapido { 1.2 } else { 2. }, u8::from(x.rapido));
    }
}

/// Pastilha com a ponta programada em `[z, r]`: a forma que corta, com 3 mm de cada lado do plano.
fn pastilha(m: &MontadoTorno, f: Forma, p: [f64; 2], bate: bool, s: &mut Scene) {
    let c = if bate { cor(crate::theme::st_err()) } else { cor(crate::theme::papel_ferramenta()) };
    let alto = 14.;
    let [s0, s1] = match f {
        Forma::Externa { .. } => [0., 12.],
        _ => f.alcance(alto),
    };
    let n = 24;
    let pts: Vec<[f64; 2]> = (0..=n).map(|k| s0 + (s1 - s0) * f64::from(k) / f64::from(n)).map(|x| [p[0] + x, p[1] + f.altura(x).min(alto)]).collect();
    let topo = p[1] + alto;
    for w in pts.windows(2) {
        for (y, ny) in [(-3., -1.), (3., 1.)] {
            quadra(m, [[w[0][1], y, w[0][0]], [w[1][1], y, w[1][0]], [topo, y, w[1][0]], [topo, y, w[0][0]]], [0., ny, 0.], c, s);
        }
        quadra(m, [[w[0][1], -3., w[0][0]], [w[1][1], -3., w[1][0]], [w[1][1], 3., w[1][0]], [w[0][1], 3., w[0][0]]], [-1., 0., 0.], c, s);
    }
    let (a, b) = (pts[0], pts[pts.len() - 1]);
    for (q, nz) in [(a, -1.), (b, 1.)] {
        quadra(m, [[q[1], -3., q[0]], [q[1], 3., q[0]], [topo, 3., q[0]], [topo, -3., q[0]]], [0., 0., nz], c, s);
    }
    // suporte atrás da pastilha
    let sup = tinge(c, cor(crate::theme::papel_neutro()), if bate { 0. } else { 0.6 });
    let (z0, z1, r1) = (a[0], b[0], topo + 30.);
    for (y, ny) in [(-4., -1.), (4., 1.)] {
        quadra(m, [[topo, y, z0], [topo, y, z1], [r1, y, z1], [r1, y, z0]], [0., ny, 0.], sup, s);
    }
    for (z, nz) in [(z0, -1.), (z1, 1.)] {
        quadra(m, [[topo, -4., z], [topo, 4., z], [r1, 4., z], [r1, -4., z]], [0., 0., nz], sup, s);
    }
}

fn simulacao(p: &ProgramaTorno, e: &mut Estado, v: &Visuals, s: &mut Scene) {
    s.mesh.clear();
    s.indices.clear();
    s.edges.clear();
    s.lines.clear();
    s.overlay.clear();
    s.wide.clear();
    s.fill.clear();
    let m = &p.montado;
    barra(m, &p.simulacao.barra(e.t), m.raio_bruto, v, s);
    castanha(m, v, s);
    limites(m, s);
    if e.caminho {
        caminho(p, e.t, v, s);
    }
    let i = p.simulacao.em(e.t).0;
    if let (Some(pos), Some(x)) = (p.simulacao.posicao(e.t), p.simulacao.passos.get(i).or(p.simulacao.passos.last())) {
        pastilha(m, x.forma, pos, batida(p, e.t).is_some(), s);
    }
}
