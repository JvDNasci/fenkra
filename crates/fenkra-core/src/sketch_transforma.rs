// SPDX-License-Identifier: LGPL-2.1-or-later
//! B613: girar e escalar a geometria escolhida.
//!
//! Mover os pontos não basta: as restrições puxariam tudo de volta na primeira solução. Cada restrição
//! da seleção é reescrita para dizer a mesma coisa da forma transformada (a horizontal girada de 30° vira
//! ângulo de 30°; o comprimento escalado por 2 dobra o valor). O que liga a seleção ao resto e não se
//! cumpre mais sai, e a contagem volta para a interface avisar.

use crate::expr;
use crate::sketch::{Curve, Eq, Kind, SketchData};
use crate::sketch_padrao::TipoPadrao;
use crate::Id;
use std::collections::{HashMap, HashSet};

type P2 = [f64; 2];
type Vars = HashMap<String, f64>;

/// O que aconteceu com as restrições.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Transformado {
    /// reescritas na forma nova
    pub reescritas: usize,
    /// retiradas porque deixaram de valer
    pub retiradas: usize,
}

pub const PRESO: &str = "há ponto fixo na seleção: solte-o ou use-o como centro";
pub const EXTERNA: &str = "a geometria externa segue a origem dela e não se transforma";
pub const COPIA: &str = "a cópia segue o original: escolha o original ou solte o padrão";

fn numero(v: f64) -> String {
    let r = (v * 1e9).round() / 1e9;
    if r == 0. { "0".into() } else { r.to_string() }
}

/// Expressão com uma operação em volta; número simples já sai calculado.
fn com(e: &str, f: impl Fn(f64) -> f64, texto: impl Fn(&str) -> String) -> String {
    match e.trim().replace(',', ".").parse::<f64>() {
        Ok(v) => numero(f(v)),
        Err(_) => texto(e.trim()),
    }
}
fn soma(e: &str, d: f64) -> String {
    com(e, |v| v + d, |e| format!("({e}) + {}", numero(d)))
}
fn vezes(e: &str, f: f64) -> String {
    com(e, |v| v * f, |e| format!("({e}) * {}", numero(f)))
}

impl SketchData {
    /// Curvas e pontos que um arrasto da seleção realmente move. A cópia de padrão dá lugar ao original,
    /// a elipse leva os eixos, e o padrão escolhido inteiro leva o seu centro.
    pub fn o_que_move(&self, sel: &[Id]) -> (Vec<Id>, HashSet<Id>) {
        let mut curvas: Vec<Id> = vec![];
        for c in self.com_eixos_da_elipse(sel) {
            let o = self.original_de(c);
            if self.curve(o).is_some() && !self.e_eixo(o) && !curvas.contains(&o) {
                curvas.push(o);
            }
        }
        let mut pts: HashSet<Id> = curvas.iter().filter_map(|c| self.curve(*c)).flat_map(|c| Self::curve_points(&c.geom)).collect();
        for p in &self.padroes {
            if let (TipoPadrao::Circular { centro, .. }, true) = (&p.tipo, self.padrao_inteiro(p.id, sel)) {
                pts.insert(*centro);
            }
        }
        (curvas, pts)
    }

    /// A seleção tem os originais e todas as cópias do padrão.
    pub fn padrao_inteiro(&self, id: Id, sel: &[Id]) -> bool {
        self.padrao(id).is_some_and(|p| !p.copias.is_empty() && p.curvas.iter().chain(p.copias.iter().flat_map(|c| &c.curvas)).all(|c| sel.contains(c)))
    }

    fn prepara(&self, sel: &[Id], centro: P2) -> Result<(Vec<Id>, HashSet<Id>), &'static str> {
        if sel.iter().any(|c| self.e_externa(*c)) {
            return Err(EXTERNA);
        }
        if sel.iter().any(|c| self.e_copia(*c) && !sel.contains(&self.original_de(*c))) {
            return Err(COPIA);
        }
        let (curvas, pts) = self.o_que_move(sel);
        let presos = self.fixed_ids();
        let longe = |p: &Id| {
            let q = self.pos(*p);
            (q[0] - centro[0]).hypot(q[1] - centro[1]) > 1e-6
        };
        if pts.iter().any(|p| presos.contains(p) && longe(p)) {
            return Err(PRESO);
        }
        Ok((curvas, pts))
    }

    /// Gira as curvas `graus` (anti-horário) em torno de `centro`.
    pub fn girar(&mut self, sel: &[Id], centro: P2, graus: f64, vars: &Vars) -> Result<Transformado, &'static str> {
        let (curvas, pts) = self.prepara(sel, centro)?;
        let a = graus.to_radians();
        let (s, c) = a.sin_cos();
        let gira = |v: P2| [v[0] * c - v[1] * s, v[0] * s + v[1] * c];
        let dentro = |ids: &[Id]| ids.iter().all(|r| pts.contains(r) || curvas.contains(r));
        let quartos = (graus / 90.).round();
        let reto = (graus - quartos * 90.).abs() < 1e-9;
        let troca = reto && quartos.rem_euclid(2.) == 1.;

        let mut out = Transformado::default();
        let mut ancora: Option<(Id, bool)> = None;
        let antes = self.clone();
        for k in &mut self.constraints {
            if !dentro(&k.kind.refs()) {
                continue;
            }
            let novo = match &k.kind {
                Kind::Horizontal(l) | Kind::Vertical(l) => {
                    let h = matches!(k.kind, Kind::Horizontal(_));
                    if reto {
                        if h != troca { Kind::Horizontal(*l) } else { Kind::Vertical(*l) }
                    } else {
                        // um ângulo editável para o conjunto; as outras seguem a primeira
                        match ancora {
                            None => {
                                ancora = Some((*l, h));
                                Kind::LineAngle(*l, numero(if h { graus } else { graus + 90. }))
                            }
                            Some((g, gh)) if gh == h => Kind::Parallel(g, *l),
                            Some((g, _)) => Kind::Perpendicular(g, *l),
                        }
                    }
                }
                Kind::LineAngle(l, v) => Kind::LineAngle(*l, soma(v, graus)),
                Kind::HorizontalPts(p, q) if troca => Kind::VerticalPts(*p, *q),
                Kind::VerticalPts(p, q) if troca => Kind::HorizontalPts(*p, *q),
                Kind::DistanceX(p, q, v) if troca => Kind::DistanceY(*p, *q, v.clone()),
                Kind::DistanceY(p, q, v) if troca => Kind::DistanceX(*p, *q, v.clone()),
                // a distância na horizontal entre dois pontos na mesma altura é a distância entre eles
                Kind::DistanceX(p, q, v) | Kind::DistanceY(p, q, v) if !reto => {
                    let (p0, q0) = (antes.pos(*p), antes.pos(*q));
                    let outra = if matches!(k.kind, Kind::DistanceX(..)) { q0[1] - p0[1] } else { q0[0] - p0[0] };
                    if outra.abs() > 1e-6 {
                        continue;
                    }
                    Kind::Distance(*p, *q, v.clone())
                }
                _ => continue,
            };
            if novo != k.kind {
                k.kind = novo;
                out.reescritas += 1;
            }
        }
        for p in self.points.iter_mut().filter(|p| pts.contains(&p.id)) {
            let v = gira([p.x - centro[0], p.y - centro[1]]);
            (p.x, p.y) = (centro[0] + v[0], centro[1] + v[1]);
        }
        for t in self.spline_tan.iter_mut().filter(|t| curvas.contains(&t.curve)) {
            t.dir = gira(t.dir);
        }
        let inteiros: Vec<Id> = self.padroes.iter().map(|p| p.id).filter(|p| antes.padrao_inteiro(*p, sel)).collect();
        for p in self.padroes.iter_mut().filter(|p| inteiros.contains(&p.id)) {
            if let TipoPadrao::Linear { direcao, angulo, .. } = &mut p.tipo {
                if direcao.is_none_or(|d| !curvas.contains(&d)) {
                    *angulo = soma(angulo, graus);
                }
            }
        }
        out.retiradas = self.fecha(vars);
        Ok(out)
    }

    /// Multiplica as distâncias das curvas a `centro` por `f`.
    pub fn escalar(&mut self, sel: &[Id], centro: P2, f: f64, vars: &Vars) -> Result<Transformado, &'static str> {
        if !f.is_finite() || f <= 1e-9 {
            return Err("o fator precisa ser maior que zero");
        }
        let (curvas, pts) = self.prepara(sel, centro)?;
        let mut out = Transformado::default();
        for k in &mut self.constraints {
            if !k.kind.refs().iter().all(|r| pts.contains(r) || curvas.contains(r)) || matches!(k.kind, Kind::Angle(..) | Kind::AngleSupp(..) | Kind::LineAngle(..)) {
                continue;
            }
            if let Some(v) = k.kind.value_mut() {
                *v = vezes(v, f);
                out.reescritas += 1;
            }
        }
        for p in self.points.iter_mut().filter(|p| pts.contains(&p.id)) {
            (p.x, p.y) = (centro[0] + (p.x - centro[0]) * f, centro[1] + (p.y - centro[1]) * f);
        }
        for c in self.curves.iter_mut().filter(|c| curvas.contains(&c.id)) {
            if let Curve::Circle { r, .. } = &mut c.geom {
                *r *= f;
            }
        }
        for t in self.spline_tan.iter_mut().filter(|t| curvas.contains(&t.curve)) {
            t.dir = [t.dir[0] * f, t.dir[1] * f];
        }
        let inteiros: Vec<Id> = self.padroes.iter().map(|p| p.id).filter(|p| self.padrao_inteiro(*p, sel)).collect();
        for p in self.padroes.iter_mut().filter(|p| inteiros.contains(&p.id)) {
            if let TipoPadrao::Linear { passo, passo2, .. } = &mut p.tipo {
                *passo = vezes(passo, f);
                if !passo2.trim().is_empty() {
                    *passo2 = vezes(passo2, f);
                }
            }
        }
        out.retiradas = self.fecha(vars);
        Ok(out)
    }

    /// Atualiza o que deriva dos pontos e tira as restrições que a forma nova já não cumpre.
    fn fecha(&mut self, vars: &Vars) -> usize {
        self.escreve_elipses();
        let der = self.derivados(vars, &mut vec![]);
        self.escreve_copias(&der);
        let vals = self.values(vars, &mut vec![]);
        let fora: Vec<Id> = {
            let (sys, x) = self.monta(&vals, &HashSet::new(), der);
            sys.eqs
                .iter()
                .filter(|(_, e)| {
                    let mut r = vec![];
                    sys.residual(&x, e, &mut r);
                    matches!(e, Eq::K(..)) && r.iter().any(|v| v.abs() > 1e-5)
                })
                .map(|(id, _)| *id)
                .collect()
        };
        self.constraints.retain(|c| !fora.contains(&c.id));
        fora.len()
    }

    /// Fator de uma escala pelo mouse: 1 quando o cursor está à distância do ponto mais afastado.
    pub fn raio_da_selecao(&self, sel: &[Id], centro: P2) -> f64 {
        let (curvas, pts) = self.o_que_move(sel);
        let d = |q: P2| (q[0] - centro[0]).hypot(q[1] - centro[1]);
        let pontos = pts.iter().map(|p| d(self.pos(*p)));
        let raios = curvas.iter().filter_map(|c| match self.curve(*c).map(|x| &x.geom) {
            Some(Curve::Circle { c, r }) => Some(d(self.pos(*c)) + r),
            _ => None,
        });
        pontos.chain(raios).fold(0., f64::max)
    }
}

/// Valor digitado (ângulo ou fator), com expressão.
pub fn valor(e: &str, vars: &Vars) -> Option<f64> {
    expr::eval_str(e.trim(), vars).ok().filter(|v| v.is_finite())
}

#[cfg(test)]
#[path = "sketch_transforma_testes.rs"]
mod testes;
