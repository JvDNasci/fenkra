// SPDX-License-Identifier: LGPL-2.1-or-later
//! B573: o que faltava ao solver e à checagem do esboço.
//!
//! - Ponto preso a uma spline: a restrição existia, mas não gerava equação nenhuma. Aparecia o símbolo
//!   e o ponto saía da curva no primeiro arraste.
//! - Arco espelhado: a simetria dos três pontos já garante os dois raios iguais, então a equação do
//!   próprio arco sobrava e o esboço inteiro passava a "Redundante".
//! - Pontas soltas e encontros de três ou mais curvas, contados do mesmo jeito que o perfil se fecha.

use crate::sketch::{spline_tangents, Curve, Kind, SketchData};
use crate::spline::Hermite;
use crate::Id;
use std::collections::{HashMap, HashSet};

type P2 = [f64; 2];

/// Pontas do perfil que não fecham, no plano do esboço.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PontasSoltas {
    /// pontas em que só uma curva chega
    pub abertas: Vec<P2>,
    /// lugares em que três ou mais pontas se encontram
    pub encontros: Vec<P2>,
}

/// Representante do grupo de `x`.
pub(crate) fn raiz(p: &HashMap<Id, Id>, x: Id) -> Id {
    let mut r = x;
    while let Some(&q) = p.get(&r) {
        if q == r {
            break;
        }
        r = q;
    }
    r
}

/// Distância com sinal de `q` à curva: positiva de um lado, negativa do outro e zero em cima dela.
/// Fora das pontas vale a reta tangente da ponta, como a linha vale além dos seus extremos.
pub(crate) fn fora_da_spline(h: &Hermite<2>, q: P2) -> f64 {
    const POR_VAO: usize = 12;
    let vaos = h.u.len() - 1;
    let u = |k: usize| {
        let i = (k / POR_VAO).min(vaos - 1);
        h.u[i] + (h.u[i + 1] - h.u[i]) * (k - i * POR_VAO) as f64 / POR_VAO as f64
    };
    let d2 = |t: f64| {
        let c = h.ponto(t);
        (c[0] - q[0]).powi(2) + (c[1] - q[1]).powi(2)
    };
    let n = vaos * POR_VAO;
    let perto = (0..=n).min_by(|a, b| d2(u(*a)).total_cmp(&d2(u(*b)))).unwrap_or(0);
    // a menor distância é onde o raio até a curva fica perpendicular a ela: a derivada muda de sinal
    let desce = |t: f64| {
        let (c, d) = (h.ponto(t), h.derivada(t));
        d[0] * (c[0] - q[0]) + d[1] * (c[1] - q[1])
    };
    let (mut a, mut b) = (u(perto.saturating_sub(1)), u((perto + 1).min(n)));
    let t = if desce(a) >= 0. {
        a
    } else if desce(b) <= 0. {
        b
    } else {
        for _ in 0..60 {
            let m = (a + b) / 2.;
            if desce(m) < 0. {
                a = m;
            } else {
                b = m;
            }
        }
        (a + b) / 2.
    };
    let (c, d) = (h.ponto(t), h.derivada(t));
    (d[0] * (q[1] - c[1]) - d[1] * (q[0] - c[0])) / d[0].hypot(d[1]).max(1e-12)
}

impl SketchData {
    /// A curva que a spline desenha passando pelos pontos `p` (os dela, onde o solver os tiver).
    pub(crate) fn hermite_da_spline(&self, curve: Id, p: &[P2]) -> Option<Hermite<2>> {
        if p.len() < 2 {
            return None;
        }
        let tangente = self.constraints.iter().any(|c| matches!(c.kind, Kind::Tangent(a, b) if a == curve || b == curve));
        if tangente || self.spline_tan.iter().any(|t| t.curve == curve) {
            let m = spline_tangents(p, &self.own_tangents(curve));
            return Some(Hermite { u: (0..p.len()).map(|i| i as f64).collect(), p: p.to_vec(), m });
        }
        Hermite::interpolada(p, false)
    }

    /// Tangente em cada nó da spline como ela está desenhada, na escala de `set_spline_tangent`: um vão
    /// entre nós vale 1. Gravá-las mantém a forma quando a curva ganha ou perde um pedaço.
    pub fn tangentes_da_spline(&self, curve: Id) -> Vec<P2> {
        let Some(Curve::Spline { pts }) = self.curve(curve).map(|c| &c.geom) else { return vec![] };
        let p: Vec<P2> = pts.iter().map(|q| self.pos(*q)).collect();
        let Some(h) = self.hermite_da_spline(curve, &p) else { return vec![[0., 0.]; p.len()] };
        let vaos: Vec<f64> = h.u.windows(2).map(|w| w[1] - w[0]).collect();
        h.m.iter()
            .enumerate()
            .map(|(i, m)| {
                // o nó interno serve a dois vãos de cordas diferentes: vale a média deles
                let (a, b) = (vaos[i.saturating_sub(1)], vaos[i.min(vaos.len() - 1)]);
                let k = (a + b) / 2.;
                [m[0] * k, m[1] * k]
            })
            .collect()
    }

    /// Arcos cujos dois raios já saem iguais pela simetria com um arco anterior: os três pontos são
    /// espelhos dos três do outro, na mesma linha.
    pub(crate) fn arcos_espelhados(&self) -> HashSet<Id> {
        let simetrias: HashSet<(Id, Id, Id)> = self
            .constraints
            .iter()
            .filter_map(|c| if let Kind::Symmetric(a, b, l) = c.kind { Some([(a, b, l), (b, a, l)]) } else { None })
            .flatten()
            .collect();
        if simetrias.is_empty() {
            return HashSet::new();
        }
        let linhas: HashSet<Id> = simetrias.iter().map(|s| s.2).collect();
        let arcos: Vec<(Id, [Id; 3])> = self.curves.iter().filter_map(|c| if let Curve::Arc { c: o, s, e } = c.geom { Some((c.id, [o, s, e])) } else { None }).collect();
        // o mesmo ponto nos dois arcos só é espelho dele mesmo se estiver preso à linha
        let par = |a: Id, b: Id, l: Id| if a == b { self.ponta_na_linha(a, l) } else { simetrias.contains(&(a, b, l)) };
        // B613: a elipse aparada também: as pontas da cópia já caem sobre a elipse espelhada. Só vale se
        // os eixos dela são mesmo a imagem dos eixos da outra
        let elipses: Vec<(Id, [Id; 3], [f64; 2], f64)> = self
            .curves
            .iter()
            .filter_map(|k| match k.geom {
                Curve::Ellipse { c, s, e, major, minor, .. } if s != c && self.e_elipse_propria(k.id) => Some((k.id, [c, s, e], major, minor)),
                _ => None,
            })
            .collect();
        let imagem = |a: [f64; 2], b: [f64; 2], l: Id| {
            let Some(Curve::Line { a: p, b: q }) = self.curve(l).map(|k| &k.geom) else { return false };
            let (p, q) = (self.pos(*p), self.pos(*q));
            let d = [q[0] - p[0], q[1] - p[1]];
            let k = 2. * (a[0] * d[0] + a[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-18);
            let r = [k * d[0] - a[0], k * d[1] - a[1]];
            // o sentido do semieixo não importa
            (r[0] - b[0]).hypot(r[1] - b[1]).min((r[0] + b[0]).hypot(r[1] + b[1])) < 1e-6 * (1. + a[0].hypot(a[1]))
        };
        let espelhadas = elipses.iter().enumerate().filter(|(i, (_, q, mb, nb))| {
            elipses[..*i].iter().any(|(_, p, ma, na)| {
                (na - nb).abs() < 1e-6 * (1. + na) && linhas.iter().any(|l| par(p[0], q[0], *l) && par(p[1], q[2], *l) && par(p[2], q[1], *l) && imagem(*ma, *mb, *l))
            })
        });
        arcos
            .iter()
            .enumerate()
            .filter(|(i, (_, q))| {
                arcos[..*i].iter().any(|(_, p)| {
                    linhas.iter().any(|l| par(p[0], q[0], *l) && ((par(p[1], q[1], *l) && par(p[2], q[2], *l)) || (par(p[1], q[2], *l) && par(p[2], q[1], *l))))
                })
            })
            .map(|(_, (id, _))| *id)
            .chain(espelhadas.map(|(_, (id, ..))| *id))
            .collect()
    }

    /// Une as pontas das curvas do perfil: as de mesmo ponto, as coincidentes por restrição e as que
    /// estão no mesmo lugar. Devolve os grupos e a lista de pontas.
    pub(crate) fn pontas_unidas(&self) -> (HashMap<Id, Id>, Vec<Id>) {
        let mut grupo: HashMap<Id, Id> = HashMap::new();
        let une = |g: &mut HashMap<Id, Id>, a: Id, b: Id| {
            let (ra, rb) = (raiz(g, a), raiz(g, b));
            if ra != rb {
                g.insert(ra, rb);
            }
        };
        for c in &self.constraints {
            if let Kind::Coincident(a, b) = c.kind {
                une(&mut grupo, a, b);
            }
        }
        let pontas: Vec<Id> = self
            .curves
            .iter()
            .filter(|c| !c.construction)
            .flat_map(|c| match &c.geom {
                Curve::Line { a, b } => vec![*a, *b],
                Curve::Arc { s, e, .. } => vec![*s, *e],
                Curve::Spline { pts } if pts.len() >= 2 => vec![pts[0], pts[pts.len() - 1]],
                Curve::Ellipse { c, s, e, .. } if s != c => vec![*s, *e],
                _ => vec![],
            })
            .collect();
        let lugar: Vec<P2> = pontas.iter().map(|p| self.pos(*p)).collect();
        let escala = lugar.iter().fold(0f64, |m, q| m.max(q[0].abs()).max(q[1].abs())).max(1.);
        let tol = escala * 1e-7 + 1e-9;
        for i in 0..pontas.len() {
            for j in i + 1..pontas.len() {
                let (a, b) = (lugar[i], lugar[j]);
                if (a[0] - b[0]).abs() <= tol && (a[1] - b[1]).abs() <= tol {
                    une(&mut grupo, pontas[i], pontas[j]);
                }
            }
        }
        (grupo, pontas)
    }

    /// Pontas que não encontram outra curva e encontros de três ou mais, na ordem do desenho.
    pub fn pontas_soltas(&self) -> PontasSoltas {
        let (grupo, pontas) = self.pontas_unidas();
        let mut conta: Vec<(Id, usize)> = vec![];
        let mut onde: HashMap<Id, usize> = HashMap::new();
        for p in pontas {
            let i = *onde.entry(raiz(&grupo, p)).or_insert_with(|| {
                conta.push((p, 0));
                conta.len() - 1
            });
            conta[i].1 += 1;
        }
        let lugares = |f: &dyn Fn(usize) -> bool| -> Vec<P2> { conta.iter().filter(|c| f(c.1)).map(|c| self.pos(c.0)).collect() };
        PontasSoltas { abertas: lugares(&|n| n == 1), encontros: lugares(&|n| n > 2) }
    }

    /// `nova` nasceu entre curvas vizinhas (o arco de um filete): entra em todo domínio que tem todas
    /// elas. Fora dele, o contorno do domínio ficaria aberto naquele canto.
    pub fn entra_no_dominio(&mut self, vizinhas: &[Id], nova: Id) {
        for d in self.dominios.iter_mut().filter(|d| vizinhas.iter().all(|v| d.curvas.contains(v)) && !d.curvas.contains(&nova)) {
            d.curvas.push(nova);
        }
    }

    /// A curva `velha` foi dividida ou trocada: os domínios que a tinham passam a ter também `novas`.
    pub fn herda_dominio(&mut self, velha: Id, novas: &[Id]) {
        for d in self.dominios.iter_mut().filter(|d| d.curvas.contains(&velha)) {
            for n in novas {
                if !d.curvas.contains(n) {
                    d.curvas.push(*n);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "sketch_sobre_testes.rs"]
mod testes;
