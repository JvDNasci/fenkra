// SPDX-License-Identifier: LGPL-2.1-or-later
//! Até três planos no corte 3D (ADR 0152). Somados, cada plano tira o seu lado; no quarto de corte só
//! some o que todos cortam. Nos dois casos a parte que resta de cada tampa é uma região convexa cortada
//! pelos outros planos: o contorno é aparado e fechado de novo, e preenchimento, hachura, área, régua e
//! seleção continuam lendo os mesmos segmentos.

use crate::corte3d::{self, base, faixa, Corpo, Corte3d, Secao, FOLGA};
use crate::estilo::Rgb;
use crate::render::{LineVertex, MeshVertex};
use fenkra_core::PlanoCorte;
use glam::{Vec2, Vec3};

/// Planos que o sombreador aceita ao mesmo tempo.
pub const MAX_PLANOS: usize = 3;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Plano {
    pub normal: Vec3,
    /// posição ao longo de `normal`, em mm; `None` = meio do modelo
    pub pos: Option<f32>,
    pub inverte: bool,
}

impl Plano {
    pub fn novo(normal: Vec3) -> Self {
        Plano { normal, pos: None, inverte: false }
    }

    /// Posição em uso: a escolhida, presa ao modelo, ou o meio dele.
    pub fn posicao(&self, limites: (Vec3, Vec3)) -> f32 {
        let (a, b) = faixa(limites, self.normal);
        self.pos.map_or((a + b) / 2., |p| p.clamp(a, b))
    }

    /// Normal do lado que some e distância.
    pub fn equacao(&self, limites: (Vec3, Vec3)) -> [f32; 4] {
        let s = if self.inverte { -1. } else { 1. };
        let n = self.normal * s;
        [n.x, n.y, n.z, self.posicao(limites) * s]
    }

    pub fn salvo(&self, limites: (Vec3, Vec3)) -> PlanoCorte {
        PlanoCorte { normal: self.normal.to_array().map(f64::from), pos: self.posicao(limites) as f64, inverte: self.inverte }
    }

    pub fn de_salvo(p: &PlanoCorte) -> Self {
        Plano { normal: Vec3::from(p.normal.map(|x| x as f32)).normalize_or(Vec3::Z), pos: Some(p.pos as f32), inverte: p.inverte }
    }
}

impl Corte3d {
    pub fn lista(&self) -> Vec<Plano> {
        let primeiro = Plano { normal: self.normal, pos: self.pos, inverte: self.inverte };
        std::iter::once(primeiro).chain(self.extras.iter().copied()).collect()
    }

    /// Troca todos os planos. Lista vazia não muda nada: o corte sempre tem um.
    pub fn por_lista(&mut self, v: &[Plano]) {
        let Some((p, resto)) = v.split_first() else { return };
        (self.normal, self.pos, self.inverte) = (p.normal, p.pos, p.inverte);
        self.extras = resto.iter().copied().take(MAX_PLANOS - 1).collect();
        self.ativo = self.ativo.min(self.extras.len());
        self.pontos.clear();
    }

    pub fn trocar(&mut self, k: usize, p: Plano) {
        let mut v = self.lista();
        if let Some(x) = v.get_mut(k) {
            *x = p;
            self.por_lista(&v);
        }
    }

    /// Mais um plano, no primeiro eixo que ainda não tem um.
    pub fn mais_um(&mut self) {
        let mut v = self.lista();
        if v.len() >= MAX_PLANOS {
            return;
        }
        let livre = [Vec3::X, Vec3::Y, Vec3::Z].into_iter().find(|n| v.iter().all(|p| p.normal.dot(*n).abs() < 0.9));
        v.push(Plano::novo(livre.unwrap_or(Vec3::X)));
        self.por_lista(&v);
        self.ativo = v.len() - 1;
    }

    pub fn tirar(&mut self, k: usize) {
        let mut v = self.lista();
        if v.len() > 1 && k < v.len() {
            v.remove(k);
            self.por_lista(&v);
        }
    }

    /// Dois planos em pé pelo meio, tirando o quarto virado para quem olha.
    pub fn quarto_de_corte(&mut self, limites: (Vec3, Vec3), olho: Vec3) {
        let meio = (limites.0 + limites.1) / 2.;
        let v = [Vec3::Y, Vec3::X].map(|n| Plano { inverte: (olho - meio).dot(n) < 0., ..Plano::novo(n) });
        self.por_lista(&v);
        self.quarto = true;
    }

    /// Só some o que todos os planos cortam? Com um plano só não há diferença.
    pub fn so_o_canto(&self) -> bool {
        self.quarto && !self.extras.is_empty()
    }

    pub fn equacoes(&self, limites: Option<(Vec3, Vec3)>) -> Vec<[f32; 4]> {
        match limites {
            Some(l) if self.ligado => self.lista().iter().map(|p| p.equacao(l)).collect(),
            _ => vec![],
        }
    }
}

/// O ponto some da vista com esses planos?
pub fn some(planos: &[[f32; 4]], quarto: bool, p: Vec3) -> bool {
    let corta = |q: &[f32; 4]| Vec3::from_slice(&q[..3]).dot(p) > q[3];
    if quarto { !planos.is_empty() && planos.iter().all(corta) } else { planos.iter().any(corta) }
}

/// Parte da região par-ímpar com `a · p <= b`, com o contorno fechado ao longo da linha de corte.
pub fn aparar(segs: &[[Vec2; 2]], a: Vec2, b: f32) -> Vec<[Vec2; 2]> {
    let l = a.length();
    if l < 1e-5 {
        // plano paralelo ao da tampa: fica tudo ou nada
        return if b >= 0. { segs.to_vec() } else { vec![] };
    }
    let (a, b) = (a / l, b / l);
    let (mut out, mut cruza) = (vec![], vec![]);
    for s in segs {
        // o canto que duas retas dividem pode sair com um nada de diferença em cada uma: em cima da linha
        // conta como dentro nas duas, senão o contorno não fecha
        let d = s.map(|p| a.dot(p) - b).map(|x| if x.abs() < 1e-4 { 0. } else { x });
        match d.map(|x| x <= 0.) {
            [true, true] => out.push(*s),
            [false, false] => {}
            [comeca_dentro, _] => {
                let q = s[0].lerp(s[1], d[0] / (d[0] - d[1]));
                cruza.push(q);
                out.push(if comeca_dentro { [s[0], q] } else { [q, s[1]] });
            }
        }
    }
    let ao_longo = a.perp();
    cruza.sort_by(|p, q| ao_longo.dot(*p).total_cmp(&ao_longo.dot(*q)));
    out.extend(cruza.chunks_exact(2).map(|c| [c[0], c[1]]));
    out
}

/// Apara os segmentos da tampa `[n, d]` pelos semiespaços `n · p <= w` que devem ficar.
pub fn aparar_por(mut segs: Vec<[Vec2; 2]>, n: Vec3, d: f32, ficam: &[[f32; 4]]) -> Vec<[Vec2; 2]> {
    let (u, v) = base(n);
    for f in ficam {
        let m = Vec3::from_slice(&f[..3]);
        segs = aparar(&segs, Vec2::new(m.dot(u), m.dot(v)), f[3] - d * m.dot(n));
    }
    segs
}

/// Seções e vértices das tampas de todos os planos.
pub fn tampar(corpos: &[Corpo], planos: &[[f32; 4]], quarto: bool, tamanho: f32, texto: Rgb, campo: Rgb) -> (Vec<Secao>, Vec<MeshVertex>, Vec<LineVertex>) {
    let folga = tamanho * FOLGA;
    let (mut secoes, mut faces, mut linhas) = (vec![], vec![], vec![]);
    for (i, plano) in planos.iter().enumerate() {
        // somados: a tampa fica onde os outros não cortam; no quarto: só onde todos os outros cortam
        let ficam: Vec<[f32; 4]> = planos.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, q)| if quarto { [-q[0], -q[1], -q[2], folga - q[3]] } else { [q[0], q[1], q[2], q[3] - folga] }).collect();
        let (s, f, l) = corte3d::tampar(corpos, *plano, &ficam, tamanho, texto, campo);
        secoes.extend(s.into_iter().map(|s| Secao { plano: i, ..s }));
        faces.extend(f);
        linhas.extend(l);
    }
    (secoes, faces, linhas)
}

#[cfg(test)]
#[path = "corte3d_planos_testes.rs"]
mod testes;
