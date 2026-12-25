// SPDX-License-Identifier: LGPL-2.1-or-later
//! O que de cada item aparece numa vista: a malha das peças desenhada com teste de profundidade na
//! direção da vista. A ponta do balão sai daqui, e a conferência e o caminho das chamadas também.

use crate::layout::{self, Item, Prim};
use crate::source::{Axes, Model, Models};
use crate::{Source, View, ViewKind, V2, V3};
use fenkra_kernel::Shape;

/// Menor mancha visível que aceita a ponta do balão: distância até a borda dela, em mm de folha.
const FOLGA_MINIMA: f64 = 0.25;
/// Pixels no lado maior da vista.
const LADO: f64 = 1400.;
/// Trecho da chamada junto da ponta que não conta: ali ela sai da própria peça (mm de folha).
const SAIDA: f64 = 1.5;

type Tri = [V3; 3];

/// Triângulos, no mundo, de cada item das listas (e da forma inteira, que também tampa).
pub(crate) struct Cena {
    pub itens: Vec<(String, Vec<Tri>)>,
    resto: Vec<Tri>,
}

fn triangulos(s: &Shape, ao_mundo: impl Fn(V3) -> V3) -> Vec<Tri> {
    let diagonal = s.bbox().map_or(100., |(lo, hi)| (0..3).map(|k| (hi[k] - lo[k]).powi(2)).sum::<f64>().sqrt());
    let Ok(m) = s.mesh((diagonal / 2000.).max(0.01)) else { return vec![] };
    let pt = |i: u32| ao_mundo([0, 1, 2].map(|k| m.positions[i as usize * 3 + k] as f64));
    m.indices.chunks_exact(3).map(|t| [pt(t[0]), pt(t[1]), pt(t[2])]).collect()
}

/// Itens da lista de corte (peça) ou de materiais (montagem), com a geometria de todas as cópias.
pub(crate) fn cena(m: &mut Models, fonte: &Source) -> Cena {
    let pasta = m.full(&fonte.path).parent().map(|p| p.to_path_buf());
    let l = m.load(fonte);
    let resto = l.shape.as_ref().map_or(vec![], |s| triangulos(s, |p| p));
    let itens = match &l.model {
        Model::Part(doc) => {
            let membros = fenkra_solidos::structural_members(doc);
            let grupos = fenkra_solidos::structural_groups(doc);
            let linhas = fenkra_solidos::linhas_de_corte(doc);
            crate::source::itens_da_peca(doc)
                .iter()
                .filter_map(|g| {
                    let primeiro = g.membro?;
                    // todos os membros da linha: a ponta vai para o que aparece melhor
                    let copias: Vec<(fenkra_core::Id, usize)> = match linhas.iter().find(|r| r.members.first() == Some(&primeiro)) {
                        Some(r) => r.members.clone(),
                        None => grupos.iter().find(|x| x.members.iter().any(|y| (y.feature, y.index) == primeiro))?.members.iter().map(|y| (y.feature, y.index)).collect(),
                    };
                    let tris = copias
                        .iter()
                        .filter_map(|(feature, index)| membros.iter().find(|i| i.feature == *feature && i.index == *index))
                        .flat_map(|it| {
                            let (o, x, z) = (it.frame.origin, it.frame.x, it.frame.normal);
                            let y = fenkra_kernel::cross(z, x);
                            triangulos(&it.shape, |c| [0, 1, 2].map(|k| o[k] + x[k] * c[0] + y[k] * c[1] + z[k] * c[2]))
                        })
                        .collect();
                    Some((g.item.to_string(), tris))
                })
                .collect()
        }
        Model::Asm(a) => {
            let mut a = (**a).clone();
            a.assign_items(pasta.as_deref());
            fenkra_montagem::bom::bom(&a, pasta.as_deref(), fenkra_montagem::bom::BomLevel::Topo)
                .iter()
                .map(|r| {
                    let nomes: Vec<&String> = a.nodes.iter().filter(|n| matches!(&n.kind, fenkra_montagem::NodeKind::Part { path } | fenkra_montagem::NodeKind::SubAssembly { path } if *path == r.key)).map(|n| &n.name).collect();
                    let tris = l
                        .piece_names
                        .iter()
                        .zip(&l.pieces)
                        .filter(|(p, _)| nomes.iter().any(|n| *p == *n || p.starts_with(&format!("{n} / "))))
                        .flat_map(|(_, s)| triangulos(s, |p| p))
                        .collect();
                    (r.item.clone(), tris)
                })
                .collect()
        }
    };
    Cena { itens, resto }
}

/// A vista mostra o modelo inteiro em 3D (e não a planificada, um corte ou um detalhe)?
pub(crate) fn mostra_o_modelo(v: &View) -> bool {
    matches!(v.kind, ViewKind::Standard(_) | ViewKind::Projected { .. } | ViewKind::Camera { .. })
}

/// Quem aparece em cada ponto da vista: 0 nada, 1 o que não é item, 2 em diante o item (índice + 2).
pub(crate) struct Mapa {
    lo: V2,
    passo: f64,
    largura: usize,
    altura: usize,
    dono: Vec<u16>,
    fundura: Vec<f64>,
    /// distância até outro dono (mm do modelo)
    folga: Vec<f64>,
}

impl Mapa {
    pub fn novo(cena: &Cena, ax: &Axes, lo: V2, hi: V2) -> Mapa {
        let passo = ((hi[0] - lo[0]).max(hi[1] - lo[1]) / LADO).max(1e-6);
        let largura = ((hi[0] - lo[0]) / passo) as usize + 3;
        let altura = ((hi[1] - lo[1]) / passo) as usize + 3;
        let n = largura * altura;
        let mut m = Mapa { lo: [lo[0] - passo, lo[1] - passo], passo, largura, altura, dono: vec![0; n], fundura: vec![f64::MIN; n], folga: vec![] };
        for t in &cena.resto {
            m.pintar(ax, t, 1);
        }
        for (k, (_, tris)) in cena.itens.iter().enumerate() {
            for t in tris {
                m.pintar(ax, t, k as u16 + 2);
            }
        }
        m.medir();
        m
    }

    fn pintar(&mut self, ax: &Axes, t: &Tri, dono: u16) {
        let q = t.map(|p| ax.project(p));
        let z = t.map(|p| p[0] * ax.toward[0] + p[1] * ax.toward[1] + p[2] * ax.toward[2]);
        let area = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[2][0] - q[0][0]) * (q[1][1] - q[0][1]);
        if area.abs() < 1e-9 {
            return;
        }
        let faixa = |k: usize, n: usize| {
            let a = q.iter().map(|p| p[k]).fold(f64::MAX, f64::min);
            let b = q.iter().map(|p| p[k]).fold(f64::MIN, f64::max);
            let i = |v: f64| (((v - self.lo[k]) / self.passo).max(0.) as usize).min(n - 1);
            i(a)..=i(b)
        };
        let (colunas, linhas) = (faixa(0, self.largura), faixa(1, self.altura));
        for j in linhas {
            for i in colunas.clone() {
                let p = [self.lo[0] + (i as f64 + 0.5) * self.passo, self.lo[1] + (j as f64 + 0.5) * self.passo];
                let lado = |a: V2, b: V2| ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])) / area;
                let w = [lado(q[1], q[2]), lado(q[2], q[0]), lado(q[0], q[1])];
                if w.iter().any(|x| *x < -1e-9) {
                    continue;
                }
                let prof = w[0] * z[0] + w[1] * z[1] + w[2] * z[2];
                let c = j * self.largura + i;
                // o item ganha do resto na mesma face (a forma inteira repete a superfície dele)
                let empate = if dono > 1 { 0.05 } else { 0. };
                if prof > self.fundura[c] - empate {
                    self.fundura[c] = self.fundura[c].max(prof);
                    self.dono[c] = dono;
                }
            }
        }
    }

    /// Distância de cada ponto à borda da mancha em que está (duas passadas).
    fn medir(&mut self) {
        let (w, h) = (self.largura, self.altura);
        let mut d: Vec<f64> = (0..w * h)
            .map(|c| {
                let (i, j) = (c % w, c / w);
                let borda = i == 0 || j == 0 || i + 1 == w || j + 1 == h || [c - 1, c + 1, c - w, c + w].iter().any(|v| self.dono[*v] != self.dono[c]);
                if borda { 0.5 } else { f64::MAX }
            })
            .collect();
        let diagonal = std::f64::consts::SQRT_2;
        for j in 1..h - 1 {
            for i in 1..w - 1 {
                let c = j * w + i;
                d[c] = d[c].min(d[c - 1] + 1.).min(d[c - w] + 1.).min(d[c - w - 1] + diagonal).min(d[c - w + 1] + diagonal);
            }
        }
        for j in (1..h - 1).rev() {
            for i in (1..w - 1).rev() {
                let c = j * w + i;
                d[c] = d[c].min(d[c + 1] + 1.).min(d[c + w] + 1.).min(d[c + w + 1] + diagonal).min(d[c + w - 1] + diagonal);
            }
        }
        self.folga = d.into_iter().map(|x| x * self.passo).collect();
    }

    fn celula(&self, q: V2) -> Option<usize> {
        let [i, j] = [0, 1].map(|k| ((q[k] - self.lo[k]) / self.passo).floor());
        (i >= 0. && j >= 0. && (i as usize) < self.largura && (j as usize) < self.altura).then(|| j as usize * self.largura + i as usize)
    }

    /// Quem aparece no ponto da vista (mm do modelo).
    pub fn dono(&self, q: V2) -> u16 {
        self.celula(q).map_or(0, |c| self.dono[c])
    }

    /// O item aparece no ponto ou num vizinho dele?
    pub fn mostra(&self, q: V2, dono: u16) -> bool {
        let p = self.passo;
        [-p, 0., p].iter().any(|dx| [-p, 0., p].iter().any(|dy| self.dono([q[0] + dx, q[1] + dy]) == dono))
    }

    /// O ponto visível do item com mais folga até as outras peças: (ponto da vista, mundo), se a
    /// mancha der para uma ponta nesta escala.
    pub fn melhor(&self, dono: u16, ax: &Axes, escala: f64) -> Option<(V2, V3)> {
        let c = (0..self.dono.len()).filter(|c| self.dono[*c] == dono).max_by(|a, b| self.folga[*a].total_cmp(&self.folga[*b]))?;
        if self.folga[c] * escala < FOLGA_MINIMA {
            return None;
        }
        let q = [self.lo[0] + ((c % self.largura) as f64 + 0.5) * self.passo, self.lo[1] + ((c / self.largura) as f64 + 0.5) * self.passo];
        let base = ax.unproject(q);
        Some((q, [0, 1, 2].map(|k| base[k] + ax.toward[k] * self.fundura[c])))
    }

    /// Quanto (mm de folha) os traços de uma anotação passam por cima de peças que não são `proprio`
    /// (0 = qualquer peça conta), fora o trecho junto da ponta.
    pub fn sobre_pecas(&self, v: &View, p: &crate::source::Proj, itens: &[Item], ponta: V2, proprio: u16) -> f64 {
        let mut total = 0.;
        for it in itens {
            let Prim::Line { pts, .. } = &it.prim else { continue };
            for w in pts.windows(2) {
                let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
                let n = (d[0].hypot(d[1]) / 0.3).ceil().max(1.) as usize;
                let trecho = d[0].hypot(d[1]) / n as f64;
                for i in 0..n {
                    let t = (i as f64 + 0.5) / n as f64;
                    let s = [w[0][0] + d[0] * t, w[0][1] + d[1] * t];
                    let dono = self.dono(layout::from_sheet(v, p, s));
                    if dono != 0 && dono != proprio && (s[0] - ponta[0]).hypot(s[1] - ponta[1]) > SAIDA {
                        total += trecho;
                    }
                }
            }
        }
        total
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Quadrado no plano z, de (x0, y0) a (x1, y1).
    fn quadrado(x0: f64, y0: f64, x1: f64, y1: f64, z: f64) -> Vec<Tri> {
        vec![[[x0, y0, z], [x1, y0, z], [x1, y1, z]], [[x0, y0, z], [x1, y1, z], [x0, y1, z]]]
    }

    #[test]
    fn a_ponta_cai_no_que_se_ve_e_peca_tampada_nao_recebe_ponta() {
        // o item 1 (índice 2) fica 6 mm à mostra ao lado do 2; o 3 fica todo atrás do 2
        let cena = Cena {
            itens: vec![("1".into(), quadrado(0., 0., 10., 10., 0.)), ("2".into(), quadrado(6., 0., 20., 10., 5.)), ("3".into(), quadrado(12., 2., 16., 8., 1.))],
            resto: vec![],
        };
        let ax = Axes::new([0., 0., 1.], [1., 0., 0.]);
        let m = Mapa::novo(&cena, &ax, [0., 0.], [20., 10.]);
        let (q, mundo) = m.melhor(2, &ax, 1.).unwrap();
        assert!((q[0] - 3.).abs() < 0.2 && q[1] > 2.8 && q[1] < 7.2, "{q:?}");
        assert!(mundo[2].abs() < 1e-9, "{mundo:?}");
        assert!(m.mostra(q, 2) && !m.mostra(q, 3));
        assert_eq!(m.dono([14., 5.]), 3);
        assert!(m.melhor(4, &ax, 1.).is_none());
    }
}
