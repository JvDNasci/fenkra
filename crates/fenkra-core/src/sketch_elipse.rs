// SPDX-License-Identifier: LGPL-2.1-or-later
//! B613: elipse desenhada no sketch, comandada por dois eixos.
//!
//! A elipse trazida de fora (`crate::projecao`) guarda a forma em números, e o solver não a muda. A
//! elipse do próprio sketch precisa ser cotada, e para isso ganha dois eixos: linhas de construção com o
//! centro no meio e perpendiculares entre si. São os eixos que o solver resolve (cinco graus de
//! liberdade: centro, giro e dois comprimentos), e a forma da curva sai deles depois. Assim cota de
//! comprimento, ângulo, horizontal e simetria valem na elipse sem equação própria.

use crate::sketch::{Curve, Kind, LinkShape, SketchData};
use crate::Id;
use serde::{Deserialize, Serialize};

type P2 = [f64; 2];

/// Curva da elipse e as linhas dos seus dois eixos. Os nomes valem ao desenhar: a cota pode deixar o
/// "menor" maior que o outro, e a curva acompanha.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct EixosElipse {
    pub curva: Id,
    pub maior: Id,
    pub menor: Id,
}

impl SketchData {
    /// Elipse inteira de centro `c`, com a ponta de um eixo em `ponta` e o outro semieixo medindo `semi`.
    pub fn add_elipse(&mut self, al: &mut impl FnMut() -> Id, c: P2, ponta: P2, semi: f64, construction: bool) -> EixosElipse {
        let u = [ponta[0] - c[0], ponta[1] - c[1]];
        let a = u[0].hypot(u[1]).max(1e-9);
        let v = [-u[1] / a * semi, u[0] / a * semi];
        let pc = self.add_point(al, c[0], c[1]);
        let mut eixo = |s: &mut Self, d: P2| {
            let p = s.add_point(al, c[0] - d[0], c[1] - d[1]);
            let q = s.add_point(al, c[0] + d[0], c[1] + d[1]);
            let l = s.add_curve(al, Curve::Line { a: p, b: q }, true);
            s.add_constraint(al, Kind::Midpoint(pc, l));
            l
        };
        let maior = eixo(self, u);
        let menor = eixo(self, v);
        self.add_constraint(al, Kind::Perpendicular(maior, menor));
        let curva = self.add_curve(al, Curve::Ellipse { c: pc, s: pc, e: pc, major: u, minor: semi, t0: 0., t1: std::f64::consts::TAU }, construction);
        let e = EixosElipse { curva, maior, menor };
        self.elipses.push(e);
        self.escreve_elipses();
        e
    }

    /// Eixos da elipse a que a curva pertence (a própria elipse ou um dos eixos).
    pub fn elipse_de(&self, c: Id) -> Option<EixosElipse> {
        self.elipses.iter().copied().find(|e| [e.curva, e.maior, e.menor].contains(&c))
    }

    /// Elipse desenhada no sketch, e não a trazida de fora.
    pub fn e_elipse_propria(&self, c: Id) -> bool {
        self.elipses.iter().any(|e| e.curva == c)
    }

    /// As curvas dadas com a elipse e os dois eixos juntos, sem repetir: mover ou copiar só parte
    /// deles entortaria a forma.
    pub fn com_eixos_da_elipse(&self, curvas: &[Id]) -> Vec<Id> {
        let mut v: Vec<Id> = vec![];
        for c in curvas {
            let grupo = self.elipse_de(*c).map_or(vec![*c], |e| vec![e.curva, e.maior, e.menor]);
            for g in grupo {
                if !v.contains(&g) {
                    v.push(g);
                }
            }
        }
        v
    }

    /// Registra as elipses copiadas: `mapa` leva cada curva do original à cópia.
    pub fn copiar_elipses(&mut self, mapa: &std::collections::HashMap<Id, Id>) {
        let novas: Vec<EixosElipse> = self
            .elipses
            .iter()
            .filter_map(|e| Some(EixosElipse { curva: *mapa.get(&e.curva)?, maior: *mapa.get(&e.maior)?, menor: *mapa.get(&e.menor)? }))
            .collect();
        self.elipses.extend(novas);
    }

    /// Religa a elipse aos eixos num sketch lido de um arquivo que só guarda curvas e restrições: duas
    /// linhas de construção perpendiculares, com o meio no centro e o tamanho dos semieixos.
    pub fn reconhecer_elipses(&mut self) {
        let meia = |s: &Self, l: Id| match s.curve(l) {
            Some(crate::sketch::SkCurve { construction: true, geom: Curve::Line { a, b }, .. }) => {
                let (a, b) = (s.pos(*a), s.pos(*b));
                Some([(b[0] - a[0]) / 2., (b[1] - a[1]) / 2.])
            }
            _ => None,
        };
        let inteiras: Vec<(Id, Id, P2, f64)> = self
            .curves
            .iter()
            .filter_map(|c| match c.geom {
                Curve::Ellipse { c: pc, s, major, minor, .. } if s == pc && self.elipse_de(c.id).is_none() => Some((c.id, pc, major, minor)),
                _ => None,
            })
            .collect();
        for (curva, centro, major, minor) in inteiras {
            let livres: Vec<Id> = self.constraints.iter().filter_map(|k| if let Kind::Midpoint(p, l) = k.kind { (p == centro && self.elipse_de(l).is_none()).then_some(l) } else { None }).collect();
            let achou = livres.iter().flat_map(|u| livres.iter().map(move |v| (*u, *v))).find(|(u, v)| {
                let (Some(a), Some(b)) = (meia(self, *u), meia(self, *v)) else { return false };
                let perp = self.constraints.iter().any(|k| matches!(k.kind, Kind::Perpendicular(x, y) if (x, y) == (*u, *v) || (y, x) == (*u, *v)));
                let folga = 1e-6 * (1. + minor);
                // o sentido da linha não importa: o eixo é o mesmo
                let igual = (a[0] - major[0]).hypot(a[1] - major[1]).min((a[0] + major[0]).hypot(a[1] + major[1])) < folga;
                perp && igual && (b[0].hypot(b[1]) - minor).abs() < folga
            });
            if let Some((maior, menor)) = achou {
                self.elipses.push(EixosElipse { curva, maior, menor });
            }
        }
    }

    /// Passa para a curva a forma que os eixos têm agora. O kernel pede o semieixo maior primeiro.
    pub(crate) fn escreve_elipses(&mut self) {
        for k in 0..self.elipses.len() {
            let e = self.elipses[k];
            let meio = |l: Id| match self.curve(l).map(|c| &c.geom) {
                Some(Curve::Line { a, b }) => {
                    let (a, b) = (self.pos(*a), self.pos(*b));
                    Some([(b[0] - a[0]) / 2., (b[1] - a[1]) / 2.])
                }
                _ => None,
            };
            let (Some(u), Some(v)) = (meio(e.maior), meio(e.menor)) else { continue };
            let (a, b) = (u[0].hypot(u[1]), v[0].hypot(v[1]));
            if let Some(Curve::Ellipse { major, minor, .. }) = self.curves.iter_mut().find(|c| c.id == e.curva).map(|c| &mut c.geom) {
                (*major, *minor) = if a >= b { (u, b) } else { (v, a) };
            }
        }
    }

    /// A curva vem do 3D (converter, projetar, interseção): só a origem dela a muda.
    pub fn e_externa(&self, c: Id) -> bool {
        self.links.iter().any(|l| match &l.shape {
            LinkShape::Circle { curve, .. } | LinkShape::Line { curve, .. } | LinkShape::Arc { curve, .. } | LinkShape::Ellipse { curve, .. } => *curve == c,
            LinkShape::Poly { points, .. } => self.curve(c).is_some_and(|x| Self::curve_points(&x.geom).iter().all(|p| points.contains(p))),
        })
    }
}

/// Resíduo de um ponto sobre a elipse: zero nela, e em milímetros perto dela.
pub(crate) fn fora_da_elipse(q: P2, c: P2, u: P2, v: P2) -> f64 {
    let (a, b) = (u[0].hypot(u[1]).max(1e-9), v[0].hypot(v[1]).max(1e-9));
    let d = [q[0] - c[0], q[1] - c[1]];
    let (x, y) = ((d[0] * u[0] + d[1] * u[1]) / a, (d[0] * v[0] + d[1] * v[1]) / b);
    ((x / a).hypot(y / b) - 1.) * (a * b).sqrt()
}

/// Resíduo da reta `p`–`q` tangente à elipse: distância do centro menos a meia largura dela na normal.
pub(crate) fn folga_da_tangente(p: P2, q: P2, c: P2, u: P2, v: P2) -> f64 {
    let d = [q[0] - p[0], q[1] - p[1]];
    let l = d[0].hypot(d[1]).max(1e-12);
    let n = [-d[1] / l, d[0] / l];
    let dist = (n[0] * (c[0] - p[0]) + n[1] * (c[1] - p[1])).abs();
    dist - (n[0] * u[0] + n[1] * u[1]).hypot(n[0] * v[0] + n[1] * v[1])
}
