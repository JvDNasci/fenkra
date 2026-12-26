// SPDX-License-Identifier: LGPL-2.1-or-later
//! O que a bancada CAM desenha no 3D: bloco e zero na preparação, geometria escolhida nas operações e,
//! na simulação, o material que resta, o caminho e a ferramenta com o porta-ferramenta.

use crate::cam_ui::{batida, com, Estado, Etapa};
use crate::render::{push_wide, MeshVertex, Scene};
use eframe::egui::{Color32, Visuals};
use fenkra_cam::preparo::{montar, Montado, Quadro};
use fenkra_cam::simula::{Classe, Quadra};
use fenkra_cam::Programa;
use fenkra_core::cam::{AlvoGeo, Ferramenta, TipoFerramenta};

type V3 = [f64; 3];

/// Altura do porta-ferramenta desenhado (mm).
const SUPORTE: f64 = 25.;
/// Teto de segmentos do caminho na tela: passou disso, desenha um a cada tantos.
const TETO_CAMINHO: usize = 40_000;

pub(crate) fn cor(c: Color32) -> [f32; 4] {
    [c.r(), c.g(), c.b(), 255].map(|v| f32::from(v) / 255.)
}

pub(crate) fn f3(p: V3) -> [f32; 3] {
    p.map(|v| v as f32)
}

pub(crate) fn tinge(a: [f32; 4], b: [f32; 4], k: f32) -> [f32; 4] {
    [0, 1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * k)
}

pub fn na_cena(v: &Visuals, s: &mut Scene) {
    crate::torno_cena::na_cena(v, s);
    com(|e| {
        if !e.aberto {
            return;
        }
        if e.etapa == Etapa::Simular && e.em_dia() {
            if let Some(p) = e.programa.clone() {
                return simulacao(&p, e, v, s);
            }
        }
        let Some(sit) = &e.situacao else { return };
        let m = montar(&sit.cam.preparo, sit.caixa);
        bloco(&m, v, s);
        zero(&m, v, s);
        if e.etapa == Etapa::Operacoes {
            alvos(e, v, s);
        }
        if e.etapa == Etapa::Gcode && e.em_dia() {
            if let Some(p) = &e.programa {
                caminho(p, f64::MAX, e, v, s);
            }
        }
    });
}

/// Bloco bruto: arestas e um véu leve.
fn bloco(m: &Montado, v: &Visuals, s: &mut Scene) {
    let c = |i: usize| m.quadro.para_modelo([0, 1, 2].map(|k| if i >> k & 1 == 0 { m.bloco.min[k] } else { m.bloco.max[k] }));
    let linha = cor(v.text_color());
    for i in 0..8 {
        for k in 0..3 {
            if i >> k & 1 == 0 {
                push_wide(&mut s.wide, &[f3(c(i)), f3(c(i | 1 << k))], linha, 1.5, 1);
            }
        }
    }
    let veu = cor(crate::theme::papel_neutro());
    for q in [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]] {
        for i in [0, 1, 2, 0, 2, 3] {
            s.ghost.push(MeshVertex { pos: f3(c(q[i])), nrm: [0., 0., 1.], col: [veu[0], veu[1], veu[2], 0.10], mat: [1., 0., 1., 0.] });
        }
    }
    // o zero e a ferramenta podem ficar fora da peça: a vista tem de enquadrar o bloco
    let (a, b) = (glam::Vec3::from(f3(c(0))), glam::Vec3::from(f3(c(7))));
    let (lo, hi) = (a.min(b), a.max(b));
    s.bounds = Some(s.bounds.map_or((lo, hi), |(x, y)| (x.min(lo), y.max(hi))));
}

/// Zero da peça: uma seta por eixo da máquina, com a ponta cheia.
fn zero(m: &Montado, v: &Visuals, s: &mut Scene) {
    let t = m.bloco.tamanho();
    let l = (0.22 * t[0].max(t[1])).max(8.);
    let cores = [cor(crate::theme::eixo_sketch(false)), cor(crate::theme::eixo_sketch(true)), cor(crate::theme::accent(v))];
    for (k, c) in cores.into_iter().enumerate() {
        let mut p = [0.; 3];
        p[k] = l;
        let mut q = [0.; 3];
        q[k] = 0.78 * l;
        push_wide(&mut s.wide, &[f3(m.quadro.para_modelo([0.; 3])), f3(m.quadro.para_modelo(q))], c, 3.5, 0);
        solido(&m.quadro, s, k, [0.; 3], &[(0.78 * l, 0.06 * l), (l, 0.)], c);
    }
}

/// Sólido de revolução em volta do eixo `k` da máquina, em `base`, por pares (altura, raio).
fn solido(q: &Quadro, s: &mut Scene, k: usize, base: V3, perfil: &[(f64, f64)], c: [f32; 4]) {
    const N: usize = 28;
    let (i, j) = ((k + 1) % 3, (k + 2) % 3);
    let em = |h: f64, r: f64, t: f64| {
        let mut p = base;
        p[k] += h;
        p[i] += r * t.cos();
        p[j] += r * t.sin();
        p
    };
    let ang = |n: usize| std::f64::consts::TAU * n as f64 / N as f64;
    for w in perfil.windows(2) {
        let ((h0, r0), (h1, r1)) = (w[0], w[1]);
        // normal do cone: para fora no raio e inclinada na altura
        let (dh, dr) = (h1 - h0, r1 - r0);
        let len = dh.hypot(dr).max(1e-9);
        let (nr, nh) = (dh / len, -dr / len);
        for n in 0..N {
            let (a, b) = (ang(n), ang(n + 1));
            let nrm = |t: f64| {
                let mut d = [0.; 3];
                d[k] = nh;
                d[i] = nr * t.cos();
                d[j] = nr * t.sin();
                f3(q.direcao_no_modelo(d))
            };
            let base = s.mesh.len() as u32;
            for (h, r, t) in [(h0, r0, a), (h0, r0, b), (h1, r1, b), (h1, r1, a)] {
                s.mesh.push(MeshVertex { pos: f3(q.para_modelo(em(h, r, t))), nrm: nrm(t), col: c, mat: [0.45, 0.2, 1., 0.] });
            }
            s.indices.extend([0, 1, 2, 0, 2, 3].map(|x| base + x));
        }
    }
}

/// Contorno das faces, furos e arestas da operação aberta.
fn alvos(e: &Estado, v: &Visuals, s: &mut Scene) {
    let c = cor(crate::theme::accent(v));
    let Some(Ok(g)) = e.situacao.as_ref().zip(e.op).and_then(|(s, o)| s.alvos.get(&o)) else { return };
    for a in g {
        match a {
            AlvoGeo::Face { aneis, .. } => aneis.iter().for_each(|l| {
                let p: Vec<[f32; 3]> = l.iter().chain(l.first()).map(|p| f3(*p)).collect();
                push_wide(&mut s.wide, &p, c, 4., 0);
            }),
            AlvoGeo::Aresta(l) => push_wide(&mut s.wide, &l.iter().map(|p| f3(*p)).collect::<Vec<_>>(), c, 4., 0),
            // só a borda: aresta de um triângulo que nenhum vizinho divide
            AlvoGeo::Malha(t) => {
                let q = |p: &V3| p.map(|x| (x * 1000.).round() as i64);
                let mut n: std::collections::HashMap<_, (u8, [V3; 2])> = Default::default();
                for t in t {
                    for k in 0..3 {
                        let (a, b) = (t[k], t[(k + 1) % 3]);
                        let (i, j) = (q(&a), q(&b));
                        n.entry(if i < j { (i, j) } else { (j, i) }).or_insert((0, [a, b])).0 += 1;
                    }
                }
                n.values().filter(|x| x.0 == 1).for_each(|(_, [a, b])| push_wide(&mut s.wide, &[f3(*a), f3(*b)], c, 4., 0));
            }
            AlvoGeo::Cilindro { a, b, raio, .. } => {
                push_wide(&mut s.wide, &[f3(*a), f3(*b)], c, 2.5, 2);
                let d = glam::DVec3::from(*b) - glam::DVec3::from(*a);
                let x = d.normalize_or_zero().any_orthonormal_vector();
                let y = d.normalize_or_zero().cross(x);
                for o in [a, b] {
                    let l: Vec<[f32; 3]> = (0..=48).map(|k| std::f64::consts::TAU * k as f64 / 48.).map(|t| f3((glam::DVec3::from(*o) + (x * t.cos() + y * t.sin()) * *raio).into())).collect();
                    push_wide(&mut s.wide, &l, c, 4., 0);
                }
            }
        }
    }
}

/// Caixa em volta da ferramenta no instante `t`, no modelo, para levar a vista até lá.
pub fn em_volta(p: &Programa, t: f64) -> Option<(glam::Vec3, glam::Vec3)> {
    let c = glam::Vec3::from(f3(p.montado.quadro.para_modelo(p.simulacao.posicao(t)?)));
    let b = p.montado.bloco.tamanho();
    let r = glam::Vec3::splat((0.3 * b[0].max(b[1])).max(10.) as f32);
    Some((c - r, c + r))
}

/// Caixa, no modelo, de tudo que a ferramenta ocupa no programa inteiro: é fixa, para a vista não pular.
fn alcance(p: &Programa) -> Option<(glam::Vec3, glam::Vec3)> {
    let mut c: Option<(glam::DVec3, glam::DVec3)> = None;
    for x in &p.simulacao.passos {
        let f = p.ferramentas.iter().find(|(i, _)| Some(*i) == x.op).map(|(_, f)| f);
        let (r, h) = match f {
            Some(f) if f.tipo == TipoFerramenta::Feixe => (6., p.montado.bloco.max[2].max(0.) + 22.),
            Some(f) => (0.5 * f.suporte_diametro.max(f.diametro), f.balanco + SUPORTE),
            None => (0., 0.),
        };
        for q in [x.a, x.b].map(glam::DVec3::from) {
            let (lo, hi) = (q - glam::dvec3(r, r, 0.), q + glam::dvec3(r, r, h));
            c = Some(c.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))));
        }
    }
    let (a, b) = c?;
    let q = |v: glam::DVec3| glam::Vec3::from(f3(p.montado.quadro.para_modelo(v.into())));
    let (a, b) = (q(a), q(b));
    Some((a.min(b), a.max(b)))
}

/// Caminho até o instante `t`, com o que falta mais apagado. Rápido tracejado, corte cheio. A operação
/// escolhida sai mais grossa; as outras, finas e apagadas, ou fora da vista com o filtro ligado.
fn caminho(p: &Programa, t: f64, e: &Estado, v: &Visuals, s: &mut Scene) {
    // operação desligada ou apagada não está no programa: vale a vista de todas
    let escolhida = e.op.filter(|o| p.assinaturas.iter().any(|a| a.0 == *o));
    let fundo = cor(v.extreme_bg_color);
    let (corte, rapido) = (cor(crate::theme::accent(v)), cor(crate::theme::st_warn()));
    let agora = p.simulacao.em(t).0;
    let passos = &p.simulacao.passos;
    let cada = passos.len() / TETO_CAMINHO + 1;
    let q = &p.montado.quadro;
    for (i, x) in passos.iter().enumerate().filter(|(i, x)| x.rapido || cada == 1 || i % cada == 0) {
        let (outra, ela) = (escolhida.is_some_and(|o| x.op != Some(o)), escolhida.is_some() && x.op == escolhida);
        if (x.rapido && !e.rep.rapidos) || (outra && e.rep.so_ela) {
            continue;
        }
        let c = if x.rapido { rapido } else { corte };
        let c = if i > agora { tinge(c, fundo, 0.45) } else { c };
        let c = if outra { tinge(c, fundo, 0.55) } else { c };
        let largura = if x.rapido { 1.2 } else if ela { 2.8 } else if outra { 1.1 } else { 1.8 };
        push_wide(&mut s.wide, &[f3(q.para_modelo(x.a)), f3(q.para_modelo(x.b))], c, largura, u8::from(x.rapido));
    }
}

/// Ferramenta com a ponta em `p`: corte, cabo e porta-ferramenta. Na batida, tudo na cor de erro.
fn ferramenta(q: &Quadro, f: &Ferramenta, p: V3, topo: f64, bate: bool, s: &mut Scene) {
    let erro = cor(crate::theme::st_err());
    let c = |x: [f32; 4], claro: f32| if bate { tinge(erro, [1.; 4], claro) } else { tinge(x, [1.; 4], claro) };
    let (fer, neutro) = (cor(crate::theme::papel_ferramenta()), cor(crate::theme::papel_neutro()));
    if f.tipo == TipoFerramenta::Feixe {
        let alto = topo + 4.;
        let r = (0.5 * f.diametro).max(0.25);
        solido(q, s, 2, [p[0], p[1], 0.], &[(p[2].min(0.) - 1., r), (alto, r)], c(fer, 0.));
        solido(q, s, 2, [p[0], p[1], alto], &[(0., 0.), (0., 1.5), (10., 6.), (18., 6.), (18., 0.)], c(neutro, 0.2));
        return;
    }
    let r = 0.5 * f.diametro;
    let ponta = if f.tipo == TipoFerramenta::Broca { r / (0.5 * f.angulo_ponta).to_radians().tan() } else { 0. };
    if f.tipo == TipoFerramenta::Esferica {
        // meia esfera em arcos de 15° e o corte reto acima dela
        let mut l: Vec<(f64, f64)> = (0..=6).map(|k| f64::from(k) * 15_f64.to_radians()).map(|t| (r * (1. - t.cos()), r * t.sin())).collect();
        l.extend([(f.corte_util.max(r), r), (f.corte_util.max(r), 0.)]);
        solido(q, s, 2, p, &l, c(fer, 0.));
    } else {
        solido(q, s, 2, p, &[(0., 0.), (ponta, r), (f.corte_util.max(ponta), r), (f.corte_util.max(ponta), 0.)], c(fer, 0.));
    }
    let k = 0.5 * f.cabo_diametro;
    solido(q, s, 2, p, &[(f.corte_util, 0.), (f.corte_util, k), (f.balanco, k)], c(neutro, 0.35));
    let u = 0.5 * f.suporte_diametro;
    solido(q, s, 2, p, &[(f.balanco, 0.), (f.balanco, 0.8 * u), (f.balanco + 4., u), (f.balanco + SUPORTE, u), (f.balanco + SUPORTE, 0.)], c(neutro, 0.));
}

fn simulacao(p: &Programa, e: &mut Estado, v: &Visuals, s: &mut Scene) {
    // o material toma o lugar da peça; sketch e planos saem da frente
    s.mesh.clear();
    s.indices.clear();
    s.edges.clear();
    s.lines.clear();
    s.overlay.clear();
    s.wide.clear();
    s.fill.clear();
    if let Some(c) = alcance(p).filter(|_| e.rep.ferramenta) {
        s.bounds = Some(s.bounds.map_or(c, |(a, b)| (a.min(c.0), b.max(c.1))));
    }
    let q = &p.montado.quadro;
    let neutro = cor(crate::theme::papel_neutro());
    let usinado = tinge(neutro, cor(crate::theme::accent(v)), 0.45);
    let quadras: Vec<Quadra> = if e.rep.comparar {
        p.resto.superficie(&p.comparacao.classes)
    } else {
        if e.rep.mapa.is_none() {
            e.ir(e.rep.t);
        }
        e.rep.mapa.as_ref().map(|(m, _)| m.superficie(&[])).unwrap_or_default()
    };
    let (b, topo) = (p.montado.bloco, p.montado.bloco.max[2]);
    let na_borda = |k: usize, x: f64| x <= b.min[k] + 1e-6 || x >= b.max[k] - 1e-6;
    for x in &quadras {
        let c = if e.rep.comparar {
            match x.classe {
                Classe::Certa => tinge(cor(crate::theme::st_ok()), neutro, 0.35),
                Classe::Sobra => cor(crate::theme::st_warn()),
                Classe::Invasao => cor(crate::theme::st_err()),
                Classe::Fora => tinge(neutro, cor(v.extreme_bg_color), 0.35),
            }
        } else {
            // superfície original do bloco num tom, superfície cortada em outro
            let bruto = if x.n[2] != 0. { x.v[0][2] >= topo - 1e-6 } else if x.n[0] != 0. { na_borda(0, x.v[0][0]) } else { na_borda(1, x.v[0][1]) };
            if bruto { neutro } else { usinado }
        };
        let nrm = f3(q.direcao_no_modelo(x.n));
        let base = s.mesh.len() as u32;
        s.mesh.extend(x.v.map(|a| MeshVertex { pos: f3(q.para_modelo(a)), nrm, col: c, mat: [0.7, 0., 1., 0.] }));
        s.indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
    }
    if e.rep.comparar {
        return;
    }
    caminho(p, e.rep.t, e, v, s);
    let bate = batida(p, e.rep.t).is_some();
    let Some(pos) = p.simulacao.posicao(e.rep.t) else { return };
    let op = p.simulacao.passos.get(p.simulacao.em(e.rep.t).0).or(p.simulacao.passos.last()).and_then(|x| x.op);
    if e.rep.ferramenta {
        let f = p.ferramentas.iter().find(|(i, _)| Some(*i) == op).or(p.ferramentas.last());
        if let Some((_, f)) = f {
            ferramenta(q, f, pos, topo, bate, s);
        }
    }
    if bate {
        // cruz no lugar da batida, por cima de tudo
        let erro = cor(crate::theme::st_err());
        for k in 0..3 {
            for lado in [-12., 12.] {
                let mut a = pos;
                a[k] += lado;
                for x in [pos, a] {
                    s.overlay.push(crate::render::LineVertex { pos: f3(q.para_modelo(x)), col: erro });
                }
            }
        }
    }
}
