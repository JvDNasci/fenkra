// SPDX-License-Identifier: LGPL-2.1-or-later
//! Sobreposição na folha: caixa de cada texto contra as linhas e os outros textos. Serve à conferência
//! e à escolha do lugar de balões, chamadas e símbolos.

use crate::layout::{text_width, Align, Item, Prim};
use crate::source::Models;
use crate::{Drawing, V2};
use fenkra_core::Id;

/// Folga mínima entre o texto e uma linha (mm).
const FOLGA: f64 = 0.2;

/// Texto girado: cantos da caixa da linha de base à altura da maiúscula.
#[derive(Clone, Debug)]
pub struct Caixa {
    pub texto: String,
    origem: V2,
    eixo: V2,
    lo: V2,
    hi: V2,
}

impl Caixa {
    fn nova(pos: V2, texto: &str, size: f64, angle: f64, align: Align) -> Caixa {
        let w = text_width(texto, size);
        let x0 = match align {
            Align::Left => 0.,
            Align::Center => -w / 2.,
            Align::Right => -w,
        };
        let (s, c) = angle.to_radians().sin_cos();
        // o acento de maiúscula sobe além da altura da letra
        let alto = if texto.chars().any(|c| "ÁÀÂÃÉÊÍÓÔÕÚ".contains(c)) { 1.25 } else { 1. };
        Caixa { texto: texto.to_string(), origem: pos, eixo: [c, s], lo: [x0, 0.], hi: [x0 + w, size * alto] }
    }

    /// Ponto da folha no sistema do texto.
    fn local(&self, q: V2) -> V2 {
        let d = [q[0] - self.origem[0], q[1] - self.origem[1]];
        [d[0] * self.eixo[0] + d[1] * self.eixo[1], -d[0] * self.eixo[1] + d[1] * self.eixo[0]]
    }

    fn cantos(&self) -> [V2; 4] {
        [[self.lo[0], self.lo[1]], [self.hi[0], self.lo[1]], [self.hi[0], self.hi[1]], [self.lo[0], self.hi[1]]].map(|p| [self.origem[0] + p[0] * self.eixo[0] - p[1] * self.eixo[1], self.origem[1] + p[0] * self.eixo[1] + p[1] * self.eixo[0]])
    }

    /// O segmento passa por dentro da caixa (com a folga)?
    fn cortada(&self, a: V2, b: V2) -> bool {
        let (p, q) = (self.local(a), self.local(b));
        let (mut t0, mut t1) = (0f64, 1f64);
        for k in 0..2 {
            let (lo, hi) = (self.lo[k] - FOLGA, self.hi[k] + FOLGA);
            let d = q[k] - p[k];
            if d.abs() < 1e-12 {
                if p[k] <= lo || p[k] >= hi {
                    return false;
                }
                continue;
            }
            let (mut u, mut v) = ((lo - p[k]) / d, (hi - p[k]) / d);
            if u > v {
                std::mem::swap(&mut u, &mut v);
            }
            (t0, t1) = (t0.max(u), t1.min(v));
        }
        t0 < t1
    }

    /// Cobre a outra caixa? Encostar não conta: pede 0,4 mm de invasão nos dois eixos.
    fn cobre(&self, o: &Caixa) -> bool {
        let env = |c: &Caixa| c.cantos().iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]));
        let (a, b) = (env(self), env(o));
        (0..2).all(|k| a.1[k].min(b.1[k]) - a.0[k].max(b.0[k]) > 0.4)
    }
}

/// Pontos ocupados por um item (no texto, os cantos da caixa).
pub fn pontos(it: &Item) -> Vec<V2> {
    match &it.prim {
        Prim::Line { pts, .. } | Prim::Fill { pts } => pts.clone(),
        Prim::Text { pos, text, size, angle, align } => Caixa::nova(*pos, text, *size, *angle, *align).cantos().to_vec(),
    }
}

/// Textos e segmentos já desenhados.
#[derive(Default)]
pub struct Obstaculos {
    pub textos: Vec<Caixa>,
    segmentos: Vec<(V2, V2)>,
}

impl Obstaculos {
    pub fn de(itens: &[Item]) -> Obstaculos {
        let mut o = Obstaculos::default();
        for it in itens {
            match &it.prim {
                Prim::Line { pts, .. } => o.segmentos.extend(pts.windows(2).map(|w| (w[0], w[1]))),
                Prim::Fill { pts } => o.segmentos.extend(pts.iter().zip(pts.iter().cycle().skip(1)).map(|(a, b)| (*a, *b))),
                Prim::Text { pos, text, size, angle, align } if !text.trim().is_empty() => o.textos.push(Caixa::nova(*pos, text, *size, *angle, *align)),
                Prim::Text { .. } => {}
            }
        }
        o
    }

    pub fn da_folha(d: &Drawing, folha: Id, m: &mut Models) -> Obstaculos {
        Obstaculos::de(&itens_sem_tabelas(d, folha, m))
    }

    /// Quanto custa acrescentar estes itens: texto coberto pesa muito; linha cruzando linha, pouco.
    pub fn custo(&self, novos: &[Item]) -> f64 {
        let n = Obstaculos::de(novos);
        let mut ruins = 0;
        for t in &n.textos {
            ruins += self.textos.iter().filter(|o| t.cobre(o)).count();
            ruins += self.segmentos.iter().chain(&n.segmentos).filter(|s| t.cortada(s.0, s.1)).count().min(8);
        }
        for t in &self.textos {
            ruins += n.segmentos.iter().filter(|s| t.cortada(s.0, s.1)).count().min(8);
        }
        let lado = |a: V2, b: V2, p: V2| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        let cruzam = n.segmentos.iter().map(|a| self.segmentos.iter().filter(|b| lado(a.0, a.1, b.0) * lado(a.0, a.1, b.1) < 0. && lado(b.0, b.1, a.0) * lado(b.0, b.1, a.1) < 0.).count()).sum::<usize>();
        ruins as f64 * 1000. + cruzam as f64 * 12.
    }

    /// Textos cobertos por outro texto ou cortados por linha.
    pub fn conflitos(&self) -> Vec<(String, String)> {
        let mut out = vec![];
        for (i, a) in self.textos.iter().enumerate() {
            out.extend(self.textos[i + 1..].iter().filter(|b| a.cobre(b)).map(|b| (a.texto.clone(), b.texto.clone())));
            if self.segmentos.iter().any(|s| a.cortada(s.0, s.1)) {
                out.push((a.texto.clone(), "linha".into()));
            }
        }
        out
    }
}

/// A folha sem as tabelas, para medir e procurar lugar: elas moram numa coluna à parte e refazer as
/// listas (que recalculam a peça) a cada anotação levaria minutos.
pub fn itens_sem_tabelas(d: &Drawing, folha: Id, m: &mut Models) -> Vec<Item> {
    let mut d = d.clone();
    d.tables.clear();
    crate::layout::sheet(&d, folha, m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linha_por_dentro_do_texto_e_conflito_e_por_baixo_nao() {
        // "10" a 3,5 mm: largura 2 x 556/1000 x 3,5/0,72 = 5,41 mm, de y = 0 a 3,5
        let c = Caixa::nova([0., 0.], "10", 3.5, 0., Align::Left);
        assert!((c.hi[0] - 5.406).abs() < 0.01);
        assert!(c.cortada([-1., 1.], [10., 1.]));
        assert!(c.cortada([2., -5.], [2., 5.]));
        assert!(!c.cortada([-1., -0.8], [10., -0.8]));
        // girado 90 graus, o texto sobe pelo eixo y
        let g = Caixa::nova([0., 0.], "10", 3.5, 90., Align::Left);
        assert!(g.cortada([-5., 3.], [1., 3.]));
        assert!(!g.cortada([1., -5.], [1., 9.]));
    }
}
