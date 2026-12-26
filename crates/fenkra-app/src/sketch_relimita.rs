// SPDX-License-Identifier: LGPL-2.1-or-later
//! Relimitação do sketch (B18): aparar e estender em linha, arco, círculo, elipse e spline.
//!
//! Toda curva vira um `Traco`, um caminho parametrizado de 0 a 1. Cruzar dois traços dá os pontos de
//! corte; o trecho sob o cursor é o que fica entre os cortes vizinhos. A prévia e o clique usam o
//! mesmo plano (`plano_aparar`, `plano_estender`): o que aparece em vermelho é o que sai de verdade.
//! A ponta nova guarda o vínculo com a curva que a cortou (`PointOnCurve`), então ela acompanha o
//! limite quando o sketch muda.

use crate::sketch_elipse_corta::Elipse;
use crate::sketch_ui::Tool;
use fenkra_core::sketch::{Curve, Kind, SkCurve};
use fenkra_core::{Id, SketchData};
use std::collections::HashSet;
use std::f64::consts::TAU;

type P = [f64; 2];

/// Folga de comprimento para dizer que um ponto toca a curva: o solver entrega pontas a ~1e-9 do
/// limite, e uma folga exata perderia o corte num encontro em T resolvido.
const FOLGA: f64 = 1e-6;
/// Amostras por trecho de spline nos cruzamentos.
const POR_TRECHO: usize = 24;

fn dist(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn gira(x: f64) -> f64 {
    x.rem_euclid(TAU)
}

/// Fração do giro que vai de `a0` até o ângulo `ang`. Depois do fim, passa de 1.
fn no_giro(ang: f64, a0: f64, varre: f64) -> f64 {
    let mut d = if varre >= 0. { gira(ang - a0) } else { gira(a0 - ang) };
    // um fio antes do início é o próprio início
    if TAU - d < 1e-9 {
        d = 0.;
    }
    d / varre.abs().max(1e-12)
}

/// Caminho parametrizado de 0 a 1 de uma curva do sketch.
#[derive(Clone, Debug)]
pub enum Traco {
    Reta { a: P, b: P },
    /// `varre` com sinal: positivo é anti-horário. Círculo: `varre` = uma volta.
    Arco { c: P, r: f64, a0: f64, varre: f64 },
    /// Elipse ou trecho dela; `t0` e `varre` no parâmetro dela, com o sinal do arco
    Elipse { e: Elipse, t0: f64, varre: f64 },
    /// Polilinha densa (spline); `acum` é o comprimento acumulado em cada ponto.
    Poli { pts: Vec<P>, acum: Vec<f64> },
}

impl Traco {
    pub fn poli(pts: Vec<P>) -> Self {
        let mut acum = vec![0.];
        for w in pts.windows(2) {
            acum.push(acum.last().unwrap() + dist(w[0], w[1]));
        }
        Traco::Poli { pts, acum }
    }

    pub fn fechado(&self) -> bool {
        matches!(self, Traco::Arco { varre, .. } | Traco::Elipse { varre, .. } if varre.abs() >= TAU - 1e-12)
    }

    pub fn comprimento(&self) -> f64 {
        match self {
            Traco::Reta { a, b } => dist(*a, *b),
            Traco::Arco { r, varre, .. } => r * varre.abs(),
            Traco::Elipse { e, varre, .. } => e.perimetro() * varre.abs() / TAU,
            Traco::Poli { acum, .. } => *acum.last().unwrap_or(&0.),
        }
    }

    /// Folga em unidades do parâmetro.
    fn folga_u(&self) -> f64 {
        FOLGA / self.comprimento().max(1e-9)
    }

    pub fn em(&self, u: f64) -> P {
        match self {
            Traco::Reta { a, b } => [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u],
            Traco::Arco { c, r, a0, varre } => {
                let t = a0 + varre * u;
                [c[0] + r * t.cos(), c[1] + r * t.sin()]
            }
            Traco::Elipse { e, t0, varre } => e.em(t0 + varre * u),
            Traco::Poli { pts, acum } => {
                let (total, n) = (*acum.last().unwrap_or(&0.), pts.len());
                if n < 2 || total <= 0. {
                    return pts.first().copied().unwrap_or([0., 0.]);
                }
                let s = u.clamp(0., 1.) * total;
                let k = acum.partition_point(|x| *x < s).clamp(1, n - 1);
                let d = (acum[k] - acum[k - 1]).max(1e-15);
                let t = (s - acum[k - 1]) / d;
                [pts[k - 1][0] + (pts[k][0] - pts[k - 1][0]) * t, pts[k - 1][1] + (pts[k][1] - pts[k - 1][1]) * t]
            }
        }
    }

    /// Parâmetro do ponto do traço mais perto de `p`. Fora do arco, passa de 1.
    pub fn param(&self, p: P) -> f64 {
        match self {
            Traco::Reta { a, b } => {
                let d = [b[0] - a[0], b[1] - a[1]];
                ((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-18)
            }
            Traco::Arco { c, a0, varre, .. } => no_giro((p[1] - c[1]).atan2(p[0] - c[0]), *a0, *varre),
            Traco::Elipse { e, t0, varre } => no_giro(e.param(p), *t0, *varre),
            Traco::Poli { pts, acum } => {
                let (mut melhor, mut u) = (f64::MAX, 0.);
                for (k, w) in pts.windows(2).enumerate() {
                    let t = Traco::Reta { a: w[0], b: w[1] }.param(p).clamp(0., 1.);
                    let q = [w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t];
                    let d = dist(p, q);
                    if d < melhor {
                        melhor = d;
                        u = acum[k] + (acum[k + 1] - acum[k]) * t;
                    }
                }
                u / acum.last().copied().unwrap_or(1.).max(1e-12)
            }
        }
    }

    /// O ponto `p`, já sobre a curva de base, está dentro do trecho?
    fn contem(&self, p: P) -> bool {
        let (u, f) = (self.param(p), self.folga_u());
        match self {
            Traco::Arco { .. } | Traco::Elipse { .. } if self.fechado() => true,
            // pelo fim do arco, o parâmetro de um ponto logo antes do início passa de 1
            Traco::Arco { varre, .. } | Traco::Elipse { varre, .. } => u <= 1. + f || (TAU / varre.abs() - u) <= f,
            _ => (-f..=1. + f).contains(&u),
        }
    }

    /// Polilinha do trecho de `lo` a `hi`. Num traço fechado, `hi < lo` dá a volta pelo início.
    pub fn trecho(&self, lo: f64, hi: f64) -> Vec<P> {
        let hi = if hi < lo { hi + 1. } else { hi };
        match self {
            Traco::Reta { .. } => vec![self.em(lo), self.em(hi)],
            Traco::Arco { varre, .. } | Traco::Elipse { varre, .. } => {
                let n = ((varre.abs() * (hi - lo)) / 0.08).ceil().clamp(2., 256.) as usize;
                (0..=n).map(|i| self.em(lo + (hi - lo) * i as f64 / n as f64)).collect()
            }
            Traco::Poli { pts, acum } => {
                let total = acum.last().copied().unwrap_or(0.).max(1e-12);
                let mut v = vec![self.em(lo)];
                v.extend(pts.iter().zip(acum).filter(|(_, s)| **s / total > lo && **s / total < hi).map(|(p, _)| *p));
                v.push(self.em(hi));
                v
            }
        }
    }
}

/// Traço da curva. Ponto isolado não tem caminho.
pub fn traco(sk: &SketchData, id: Id) -> Option<Traco> {
    Some(match &sk.curve(id)?.geom {
        Curve::Line { a, b } => Traco::Reta { a: sk.pos(*a), b: sk.pos(*b) },
        Curve::Circle { c, r } => Traco::Arco { c: sk.pos(*c), r: *r, a0: 0., varre: TAU },
        Curve::Arc { c, s, e } => {
            let (pc, ps, pe) = (sk.pos(*c), sk.pos(*s), sk.pos(*e));
            let a0 = (ps[1] - pc[1]).atan2(ps[0] - pc[0]);
            let a1 = (pe[1] - pc[1]).atan2(pe[0] - pc[0]);
            let v = gira(a1 - a0);
            Traco::Arco { c: pc, r: dist(ps, pc), a0, varre: if v < 1e-12 { TAU } else { v } }
        }
        // a mesma curva que a tela desenha e o kernel recebe, com `POR_TRECHO` amostras por vão (B573:
        // medir por outra curva punha o corte até 1 mm fora do que se via)
        Curve::Spline { .. } => Traco::poli(sk.spline_pelos_nos(id, POR_TRECHO)),
        Curve::Ellipse { c, major, minor, t0, t1, .. } => Traco::Elipse { e: Elipse { c: sk.pos(*c), maior: *major, menor: *minor }, t0: *t0, varre: t1 - t0 },
        Curve::Point { .. } => return None,
    })
}

fn reta_reta(a: P, b: P, c: P, d: P) -> Option<P> {
    let (r, s) = ([b[0] - a[0], b[1] - a[1]], [d[0] - c[0], d[1] - c[1]]);
    let den = r[0] * s[1] - r[1] * s[0];
    if den.abs() < 1e-14 * (r[0].hypot(r[1]) * s[0].hypot(s[1])).max(1e-30) {
        return None;
    }
    let t = ((c[0] - a[0]) * s[1] - (c[1] - a[1]) * s[0]) / den;
    Some([a[0] + r[0] * t, a[1] + r[1] * t])
}

pub(crate) fn reta_circulo(a: P, b: P, c: P, r: f64) -> Vec<P> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0].hypot(d[1]);
    if l < 1e-15 {
        return vec![];
    }
    let u = [d[0] / l, d[1] / l];
    let t0 = (c[0] - a[0]) * u[0] + (c[1] - a[1]) * u[1];
    let pe = [a[0] + u[0] * t0, a[1] + u[1] * t0];
    let h = dist(pe, c);
    if h > r + FOLGA {
        return vec![];
    }
    // tangente: um ponto só, mesmo com o erro de arredondamento
    if (h - r).abs() <= FOLGA {
        return vec![pe];
    }
    let m = (r * r - h * h).sqrt();
    vec![[pe[0] - u[0] * m, pe[1] - u[1] * m], [pe[0] + u[0] * m, pe[1] + u[1] * m]]
}

pub(crate) fn circulo_circulo(c1: P, r1: f64, c2: P, r2: f64) -> Vec<P> {
    let d = dist(c1, c2);
    if d < 1e-12 || d > r1 + r2 + FOLGA || d < (r1 - r2).abs() - FOLGA {
        return vec![];
    }
    let a = (d * d + r1 * r1 - r2 * r2) / (2. * d);
    let h2 = r1 * r1 - a * a;
    let u = [(c2[0] - c1[0]) / d, (c2[1] - c1[1]) / d];
    let m = [c1[0] + u[0] * a, c1[1] + u[1] * a];
    if h2 <= FOLGA * FOLGA {
        return vec![m];
    }
    let h = h2.sqrt();
    vec![[m[0] - u[1] * h, m[1] + u[0] * h], [m[0] + u[1] * h, m[1] - u[0] * h]]
}

fn caixa(pts: &[P]) -> (P, P) {
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in pts {
        for i in 0..2 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    (lo, hi)
}

/// Pontos em que os dois traços se encontram.
pub fn cruzamentos(x: &Traco, y: &Traco) -> Vec<P> {
    match (x, y) {
        (Traco::Poli { pts, .. }, o) | (o, Traco::Poli { pts, .. }) => {
            // o outro lado, se também for polilinha, cai aqui de novo em cada trecho
            let caixa_o = match o {
                Traco::Poli { pts: q, .. } => Some(caixa(q)),
                _ => None,
            };
            let mut v = vec![];
            for w in pts.windows(2) {
                if let Some((lo, hi)) = caixa_o {
                    let (a, b) = caixa(w);
                    if a[0] > hi[0] + FOLGA || a[1] > hi[1] + FOLGA || b[0] < lo[0] - FOLGA || b[1] < lo[1] - FOLGA {
                        continue;
                    }
                }
                v.extend(cruzamentos(&Traco::Reta { a: w[0], b: w[1] }, o));
            }
            v
        }
        (Traco::Elipse { e, .. }, o) | (o, Traco::Elipse { e, .. }) => {
            let v = match o {
                Traco::Reta { a, b } => e.com_reta(*a, *b, FOLGA),
                Traco::Arco { c, r, .. } => e.onde_zera(|p| dist(p, *c) - r, FOLGA),
                Traco::Elipse { e: outra, .. } => e.onde_zera(|p| outra.fora(p), FOLGA),
                Traco::Poli { .. } => vec![],
            };
            v.into_iter().filter(|p| x.contem(*p) && y.contem(*p)).collect()
        }
        (Traco::Reta { a, b }, Traco::Reta { a: c, b: d }) => reta_reta(*a, *b, *c, *d).into_iter().filter(|p| x.contem(*p) && y.contem(*p)).collect(),
        (Traco::Reta { a, b }, Traco::Arco { c, r, .. }) | (Traco::Arco { c, r, .. }, Traco::Reta { a, b }) => reta_circulo(*a, *b, *c, *r).into_iter().filter(|p| x.contem(*p) && y.contem(*p)).collect(),
        (Traco::Arco { c: c1, r: r1, .. }, Traco::Arco { c: c2, r: r2, .. }) => circulo_circulo(*c1, *r1, *c2, *r2).into_iter().filter(|p| x.contem(*p) && y.contem(*p)).collect(),
    }
}

/// Um ponto em que outra curva corta a curva dada.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corte {
    pub u: f64,
    pub p: P,
    /// a curva que corta
    pub por: Id,
}

/// Cortes de um traço pelas outras curvas do sketch, em ordem de parâmetro, sem repetição.
fn cortes_em(sk: &SketchData, t: &Traco, ignora: Id) -> Vec<Corte> {
    let mut v: Vec<Corte> = vec![];
    // os eixos da elipse tocam nela por construção, e os pedaços dela são a mesma curva: não são limite
    let da_mesma = sk.elipse_de(ignora).filter(|e| e.curva == ignora).map(|e| (sk.pedacos_da_elipse(&e), e));
    let ignora = |c: Id| c == ignora || da_mesma.as_ref().is_some_and(|(p, e)| c == e.maior || c == e.menor || p.contains(&c));
    for c in sk.curves.iter().filter(|c| !ignora(c.id)) {
        let Some(o) = traco(sk, c.id) else { continue };
        v.extend(cruzamentos(t, &o).into_iter().map(|p| Corte { u: t.param(p), p, por: c.id }));
    }
    v.sort_by(|a, b| a.u.total_cmp(&b.u));
    v.dedup_by(|b, a| dist(a.p, b.p) < FOLGA);
    v
}

/// Pontos de corte da curva. As pontas de um traço aberto não cortam nada.
pub fn cortes(sk: &SketchData, curva: Id) -> Vec<Corte> {
    let Some(t) = traco(sk, curva) else { return vec![] };
    let f = t.folga_u();
    let mut v = cortes_em(sk, &t, curva);
    if !t.fechado() {
        v.retain(|c| c.u > f && c.u < 1. - f);
    }
    v
}

/// O que o aparar vai fazer no trecho sob o cursor.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanoAparar {
    pub curva: Id,
    /// parâmetros do trecho que sai. Num círculo, `hi < lo` quando ele passa pelo início.
    pub lo: f64,
    pub hi: f64,
    /// polilinha do trecho que sai
    pub sai: Vec<P>,
    /// todos os pontos de corte da curva
    pub cortes: Vec<P>,
    /// os cortes que limitam o trecho: de 0 (a curva sai inteira) a 2
    pub limites: Vec<Corte>,
}

/// O trecho entre os cortes vizinhos do cursor.
pub fn plano_aparar(sk: &SketchData, curva: Id, cursor: P) -> Option<PlanoAparar> {
    // a elipse de fora tem a forma da origem, e o eixo é a medida da elipse: não há trecho para tirar
    let elipse = matches!(sk.curve(curva).map(|c| &c.geom), Some(Curve::Ellipse { .. }));
    if elipse && !sk.e_elipse_propria(curva) || !elipse && sk.elipse_de(curva).is_some() {
        return None;
    }
    let t = traco(sk, curva)?;
    let cs = cortes(sk, curva);
    let pontos: Vec<P> = cs.iter().map(|c| c.p).collect();
    let u = t.param(cursor).clamp(0., 1.);
    if t.fechado() {
        // com menos de dois cortes não há trecho: a volta sai inteira
        if cs.len() < 2 {
            return Some(PlanoAparar { curva, lo: 0., hi: 1., sai: t.trecho(0., 1.), cortes: pontos, limites: vec![] });
        }
        let antes = *cs.iter().rev().find(|c| c.u <= u).unwrap_or(cs.last()?);
        let depois = *cs.iter().find(|c| c.u > u).unwrap_or(cs.first()?);
        return Some(PlanoAparar { curva, lo: antes.u, hi: depois.u, sai: t.trecho(antes.u, depois.u), cortes: pontos, limites: vec![antes, depois] });
    }
    let antes = cs.iter().rev().find(|c| c.u < u).copied();
    let depois = cs.iter().find(|c| c.u > u).copied();
    let (lo, hi) = (antes.map_or(0., |c| c.u), depois.map_or(1., |c| c.u));
    Some(PlanoAparar { curva, lo, hi, sai: t.trecho(lo, hi), cortes: pontos, limites: antes.into_iter().chain(depois).collect() })
}

/// Remove os pontos que ninguém mais usa (os fixos ficam) e as restrições que ficaram sem alvo.
fn limpa_soltos(sk: &mut SketchData) {
    let usados: HashSet<Id> = sk.curves.iter().flat_map(|c| SketchData::curve_points(&c.geom)).collect();
    sk.points.retain(|p| p.fixed || usados.contains(&p.id));
    sk.prune_constraints();
}

fn troca_geom(sk: &mut SketchData, curva: Id, geom: Curve) {
    if let Some(c) = sk.curves.iter_mut().find(|c| c.id == curva) {
        c.geom = geom;
    }
}

/// A linha passa a ter estas pontas. O que falava do tamanho dela (cota, igualdade, ponto no meio) não
/// vale mais; o que fala da direção continua.
fn troca_linha(sk: &mut SketchData, linha: Id, a: Id, b: Id) {
    troca_geom(sk, linha, Curve::Line { a, b });
    sk.constraints.retain(|k| !match k.kind {
        Kind::Length(l, _) | Kind::Midpoint(_, l) => l == linha,
        Kind::Equal(x, y) => x == linha || y == linha,
        _ => false,
    });
}

/// Ponto novo no corte, preso à curva que cortou: a ponta segue o limite quando ele se mexe.
fn ponto_no_corte(sk: &mut SketchData, al: &mut impl FnMut() -> Id, c: Corte) -> Id {
    let id = sk.add_point(al, c.p[0], c.p[1]);
    sk.add_constraint(al, Kind::PointOnCurve(id, c.por));
    id
}

/// Apara o trecho sob o cursor. É sempre o trecho do `plano_aparar`.
pub fn aparar(sk: &mut SketchData, al: &mut impl FnMut() -> Id, curva: Id, cursor: P) -> Result<(), &'static str> {
    let Some(plano) = plano_aparar(sk, curva, cursor) else { return Err("esse elemento não tem trecho para aparar") };
    let Some(SkCurve { geom, construction, .. }) = sk.curve(curva).cloned() else { return Err("esse elemento não tem trecho para aparar") };
    let antes = plano.limites.iter().find(|c| c.u == plano.lo).copied();
    let depois = plano.limites.iter().find(|c| c.u == plano.hi).copied();
    match (geom, antes, depois) {
        (Curve::Line { .. } | Curve::Arc { .. } | Curve::Circle { .. } | Curve::Ellipse { .. } | Curve::Spline { .. }, None, None) => sk.remove_curve(curva),
        (Curve::Line { a, .. }, Some(c), None) => {
            let n = ponto_no_corte(sk, al, c);
            troca_linha(sk, curva, a, n);
        }
        (Curve::Line { b, .. }, None, Some(c)) => {
            let n = ponto_no_corte(sk, al, c);
            troca_linha(sk, curva, n, b);
        }
        (Curve::Line { a, b }, Some(c1), Some(c2)) => {
            let (n1, n2) = (ponto_no_corte(sk, al, c1), ponto_no_corte(sk, al, c2));
            troca_linha(sk, curva, a, n1);
            let nova = sk.add_curve(al, Curve::Line { a: n2, b }, construction);
            // os dois pedaços seguem na mesma reta, com a direção e as cotas que ela tinha
            sk.add_constraint(al, Kind::Colinear(curva, nova));
            sk.herda_dominio(curva, &[nova]);
        }
        (Curve::Arc { c, s, .. }, Some(k), None) => {
            let n = ponto_no_corte(sk, al, k);
            troca_geom(sk, curva, Curve::Arc { c, s, e: n });
        }
        (Curve::Arc { c, e, .. }, None, Some(k)) => {
            let n = ponto_no_corte(sk, al, k);
            troca_geom(sk, curva, Curve::Arc { c, s: n, e });
        }
        (Curve::Arc { c, s, e }, Some(k1), Some(k2)) => {
            let (n1, n2) = (ponto_no_corte(sk, al, k1), ponto_no_corte(sk, al, k2));
            troca_geom(sk, curva, Curve::Arc { c, s, e: n1 });
            let nova = sk.add_curve(al, Curve::Arc { c, s: n2, e }, construction);
            // o raio do arco é implícito: os dois trechos seguem no mesmo círculo
            sk.add_constraint(al, Kind::Equal(curva, nova));
            sk.herda_dominio(curva, &[nova]);
        }
        // o círculo vira o arco que sobra, do fim do trecho que sai até o começo dele
        (Curve::Circle { c, .. }, Some(k1), Some(k2)) => {
            let (n1, n2) = (ponto_no_corte(sk, al, k1), ponto_no_corte(sk, al, k2));
            troca_geom(sk, curva, Curve::Arc { c, s: n2, e: n1 });
        }
        // a elipse inteira também; com pontas próprias, ela segue os mesmos eixos
        (Curve::Ellipse { c, s, major, minor, t0, t1, .. }, Some(k1), Some(k2)) if s == c => {
            let (n1, n2) = (ponto_no_corte(sk, al, k1), ponto_no_corte(sk, al, k2));
            troca_geom(sk, curva, Curve::Ellipse { c, s: n2, e: n1, major, minor, t0, t1 });
        }
        (Curve::Ellipse { c, s, e, major, minor, t0, t1 }, antes, depois) => {
            let n1 = antes.map(|k| ponto_no_corte(sk, al, k));
            let n2 = depois.map(|k| ponto_no_corte(sk, al, k));
            let de = |s: Id, e: Id| Curve::Ellipse { c, s, e, major, minor, t0, t1 };
            match (n1, n2) {
                (Some(n1), Some(n2)) => {
                    troca_geom(sk, curva, de(s, n1));
                    let nova = sk.add_curve(al, de(n2, e), construction);
                    sk.herda_eixos(curva, nova);
                    sk.herda_dominio(curva, &[nova]);
                }
                (Some(n), None) => troca_geom(sk, curva, de(s, n)),
                (None, Some(n)) => troca_geom(sk, curva, de(n, e)),
                (None, None) => {}
            }
        }
        (Curve::Spline { pts }, antes, depois) => aparar_spline(sk, al, curva, &pts, construction, antes, depois),
        (Curve::Circle { .. } | Curve::Point { .. }, ..) => return Err("esse elemento não tem trecho para aparar"),
    }
    limpa_soltos(sk);
    // os parâmetros do trecho saem das pontas novas
    sk.escreve_elipses();
    Ok(())
}

/// A spline perde o trecho entre os cortes. As tangentes dos pontos que ficam são gravadas, porque a
/// tangente automática depende dos vizinhos e mudaria o que sobrou. A forma só muda no trecho que foi
/// cortado ao meio: a tangente é uma por ponto e o pedaço menor pediria outra escala.
fn aparar_spline(sk: &mut SketchData, al: &mut impl FnMut() -> Id, curva: Id, pts: &[Id], construction: bool, antes: Option<Corte>, depois: Option<Corte>) {
    let uv: Vec<P> = pts.iter().map(|q| sk.pos(*q)).collect();
    let m = sk.tangentes_da_spline(curva);
    let contatos = contatos_da_spline(sk, curva);
    let Some(t @ Traco::Poli { .. }) = traco(sk, curva) else { return };
    let Traco::Poli { acum, .. } = &t else { return };
    let total = acum.last().copied().unwrap_or(1.).max(1e-12);
    let u_no: Vec<f64> = (0..pts.len()).map(|k| acum[k * POR_TRECHO] / total).collect();
    // tangente da ponta nova: direção da curva, com o tamanho da corda até o ponto vizinho
    let ponta = |c: &Corte, viz: P| {
        let (a, b) = (t.em((c.u - 1e-4).max(0.)), t.em((c.u + 1e-4).min(1.)));
        let l = dist(a, b).max(1e-12);
        let k = dist(c.p, viz) / l;
        [(b[0] - a[0]) * k, (b[1] - a[1]) * k]
    };
    // o ponto vizinho ao corte serve a um trecho inteiro e a um encurtado: a tangente fica na média
    // das duas escalas, para o erro se dividir em vez de cair todo no trecho menor
    let ajusta = |tan: [f64; 2], no: P, longe: P, c: &Corte| {
        let k = (1. + (dist(no, c.p) / dist(no, longe).max(1e-12)).min(1.)) / 2.;
        [tan[0] * k, tan[1] * k]
    };
    sk.spline_tan.retain(|x| x.curve != curva);
    let mut pedacos: Vec<Vec<(Id, [f64; 2])>> = vec![];
    if let Some(c) = antes {
        let fica = u_no.iter().filter(|u| **u < c.u).count().max(1);
        let mut v: Vec<(Id, [f64; 2])> = (0..fica).map(|k| (pts[k], m[k])).collect();
        v[fica - 1].1 = ajusta(m[fica - 1], uv[fica - 1], uv[fica.min(uv.len() - 1)], &c);
        let tan = ponta(&c, uv[fica - 1]);
        v.push((ponto_no_corte(sk, al, c), tan));
        pedacos.push(v);
    }
    if let Some(c) = depois {
        let de = u_no.iter().position(|u| *u > c.u).unwrap_or(pts.len() - 1);
        let mut v: Vec<(Id, [f64; 2])> = (de..pts.len()).map(|k| (pts[k], m[k])).collect();
        v[0].1 = ajusta(m[de], uv[de], uv[de.saturating_sub(1)], &c);
        let tan = ponta(&c, uv[de]);
        v.insert(0, (ponto_no_corte(sk, al, c), tan));
        pedacos.push(v);
    }
    let mut feitas: Vec<Id> = vec![];
    for (i, p) in pedacos.into_iter().enumerate() {
        let ids: Vec<Id> = p.iter().map(|x| x.0).collect();
        let alvo = if i == 0 {
            troca_geom(sk, curva, Curve::Spline { pts: ids });
            curva
        } else {
            let nova = sk.add_curve(al, Curve::Spline { pts: ids }, construction);
            sk.herda_dominio(curva, &[nova]);
            nova
        };
        for (id, tan) in p {
            sk.set_spline_tangent(alvo, id, Some(tan));
        }
        feitas.push(alvo);
    }
    // a tangência vale no ponto comum às duas curvas: ela vai com o pedaço que ficou com ele, e sai se
    // o ponto foi embora com o trecho aparado
    for (id, outra) in contatos {
        match feitas.iter().find(|s| sk.spline_contact(**s, outra).is_some()) {
            Some(s) => {
                if let Some(k) = sk.constraints.iter_mut().find(|k| k.id == id) {
                    k.kind = Kind::Tangent(*s, outra);
                }
            }
            None => sk.constraints.retain(|k| k.id != id),
        }
    }
}

/// Tangências da spline num ponto comum: a restrição e a outra curva.
fn contatos_da_spline(sk: &SketchData, curva: Id) -> Vec<(Id, Id)> {
    sk.constraints
        .iter()
        .filter_map(|k| match k.kind {
            Kind::Tangent(a, b) if a == curva => Some((k.id, b)),
            Kind::Tangent(a, b) if b == curva => Some((k.id, a)),
            _ => None,
        })
        .filter(|(_, outra)| sk.spline_contact(curva, *outra).is_some())
        .collect()
}

/// O que o estender vai fazer na ponta perto do cursor.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanoEstender {
    pub curva: Id,
    /// ponta que sai do lugar
    pub ponta: Id,
    /// onde ela chega
    pub destino: P,
    /// a curva que a recebe
    pub alvo: Id,
    /// polilinha do trecho que nasce
    pub novo: Vec<P>,
}

const SO_ESTENDE: &str = "estender funciona em linha, arco, arco de elipse e spline";
const ELIPSE_DE_FORA: &str = "a elipse trazida do 3D segue a origem e não se estende";

/// Distância que basta para sair de qualquer curva do sketch, olhando de `de`.
fn alcance(sk: &SketchData, de: P) -> f64 {
    let longe = sk.points.iter().map(|p| dist(de, [p.x, p.y])).fold(0., f64::max);
    let raio = sk.curves.iter().filter_map(|c| if let Curve::Circle { r, .. } = c.geom { Some(r) } else { None }).fold(0., f64::max);
    2. * (longe + raio) + 1.
}

/// A ponta mais perto do cursor vai até a primeira curva no caminho, seguindo a linha ou o círculo.
pub fn plano_estender(sk: &SketchData, curva: Id, cursor: P) -> Result<PlanoEstender, &'static str> {
    let (ponta, caminho) = match sk.curve(curva).map(|c| &c.geom) {
        Some(Curve::Line { a, b }) => {
            let (pa, pb) = (sk.pos(*a), sk.pos(*b));
            let fim = dist(cursor, pb) < dist(cursor, pa);
            let (de, para, ponta) = if fim { (pa, pb, *b) } else { (pb, pa, *a) };
            let l = dist(de, para).max(1e-12);
            let k = alcance(sk, para) / l;
            (ponta, Traco::Reta { a: para, b: [para[0] + (para[0] - de[0]) * k, para[1] + (para[1] - de[1]) * k] })
        }
        Some(Curve::Arc { s, e, .. }) => {
            let Some(Traco::Arco { c, r, a0, varre }) = traco(sk, curva) else { return Err(SO_ESTENDE) };
            let (ps, pe) = (sk.pos(*s), sk.pos(*e));
            // o que falta para fechar a volta, no sentido da ponta
            let falta = TAU - varre;
            if dist(cursor, pe) < dist(cursor, ps) {
                (*e, Traco::Arco { c, r, a0: a0 + varre, varre: falta })
            } else {
                (*s, Traco::Arco { c, r, a0, varre: -falta })
            }
        }
        Some(Curve::Ellipse { c, s, e, .. }) => {
            if !sk.e_elipse_propria(curva) {
                return Err(ELIPSE_DE_FORA);
            }
            if s == c {
                return Err("a elipse inteira não tem ponta para estender");
            }
            let Some(Traco::Elipse { e: el, t0, varre }) = traco(sk, curva) else { return Err(SO_ESTENDE) };
            let falta = TAU - varre;
            if dist(cursor, sk.pos(*e)) < dist(cursor, sk.pos(*s)) {
                (*e, Traco::Elipse { e: el, t0: t0 + varre, varre: falta })
            } else {
                (*s, Traco::Elipse { e: el, t0, varre: -falta })
            }
        }
        Some(Curve::Spline { pts }) => {
            let (Some(&ini), Some(&fim)) = (pts.first(), pts.last()) else { return Err(SO_ESTENDE) };
            if ini == fim {
                return Err("spline fechada não tem ponta para estender");
            }
            let m = sk.tangentes_da_spline(curva);
            // segue reta na direção em que a curva chega à ponta: é o que mantém a tangência nela
            let ultima = dist(cursor, sk.pos(fim)) < dist(cursor, sk.pos(ini));
            let (ponta, d) = if ultima { (fim, m[m.len() - 1]) } else { (ini, [-m[0][0], -m[0][1]]) };
            let de = sk.pos(ponta);
            let k = alcance(sk, de) / d[0].hypot(d[1]).max(1e-12);
            (ponta, Traco::Reta { a: de, b: [de[0] + d[0] * k, de[1] + d[1] * k] })
        }
        _ => return Err(SO_ESTENDE),
    };
    let f = caminho.folga_u();
    let Some(alvo) = cortes_em(sk, &caminho, curva).into_iter().find(|c| c.u > f) else {
        return Err("não há curva no caminho da ponta para estender até ela");
    };
    Ok(PlanoEstender { curva, ponta, destino: alvo.p, alvo: alvo.por, novo: caminho.trecho(0., alvo.u) })
}

/// Estende a ponta perto do cursor. É sempre o que o `plano_estender` mostra.
pub fn estender(sk: &mut SketchData, al: &mut impl FnMut() -> Id, curva: Id, cursor: P) -> Result<(), &'static str> {
    let plano = plano_estender(sk, curva, cursor)?;
    let n = ponto_no_corte(sk, al, Corte { u: 0., p: plano.destino, por: plano.alvo });
    match sk.curve(curva).map(|c| c.geom.clone()) {
        Some(Curve::Line { a, b }) => {
            let (na, nb) = if b == plano.ponta { (a, n) } else { (n, b) };
            troca_linha(sk, curva, na, nb);
        }
        Some(Curve::Arc { c, s, e }) => {
            let (ns, ne) = if e == plano.ponta { (s, n) } else { (n, e) };
            troca_geom(sk, curva, Curve::Arc { c, s: ns, e: ne });
        }
        Some(Curve::Ellipse { c, s, e, major, minor, t0, t1 }) => {
            let (s, e) = if e == plano.ponta { (s, n) } else { (n, e) };
            troca_geom(sk, curva, Curve::Ellipse { c, s, e, major, minor, t0, t1 });
        }
        Some(Curve::Spline { pts }) => estender_spline(sk, curva, &pts, plano.ponta, n),
        _ => {}
    }
    limpa_soltos(sk);
    sk.escreve_elipses();
    Ok(())
}

/// A spline ganha o ponto `novo` depois da ponta. As tangentes de quem já existia são gravadas, porque
/// a tangente automática depende dos vizinhos e mexeria na forma que já estava lá. No trecho novo a
/// tangente da ponta fica limitada a três vezes a corda: acima disso a cúbica de Hermite passa do
/// destino e volta, mesmo com tudo sobre a mesma reta. Só extensão curta chega a esse limite.
fn estender_spline(sk: &mut SketchData, curva: Id, pts: &[Id], ponta: Id, novo: Id) {
    let uv: Vec<P> = pts.iter().map(|q| sk.pos(*q)).collect();
    let m = sk.tangentes_da_spline(curva);
    let ultima = pts.last() == Some(&ponta);
    let i = if ultima { pts.len() - 1 } else { 0 };
    let corda = dist(uv[i], sk.pos(novo));
    let tam = m[i][0].hypot(m[i][1]).max(1e-12);
    let k = (3. * corda / tam).min(1.);
    for (j, (p, t)) in pts.iter().zip(&m).enumerate() {
        let t = if j == i { [t[0] * k, t[1] * k] } else { *t };
        sk.set_spline_tangent(curva, *p, Some(t));
    }
    sk.set_spline_tangent(curva, novo, Some([m[i][0] * corda / tam, m[i][1] * corda / tam]));
    let mut ids = pts.to_vec();
    ids.insert(if ultima { ids.len() } else { 0 }, novo);
    troca_geom(sk, curva, Curve::Spline { pts: ids });
}

/// B551: trecho marcado pelo corte rápido (arrastar o cursor sobre os trechos, como um pincel).
#[derive(Clone, Debug, PartialEq)]
pub struct Marcado {
    /// ponto da curva por onde o cursor passou: acha o trecho de novo na hora de aparar
    pub em: P,
    /// polilinha do trecho que sai (a prévia em vermelho)
    pub sai: Vec<P>,
}

/// Distância de `p` a uma polilinha.
fn dist_poli(poli: &[P], p: P) -> f64 {
    match poli {
        [] => f64::MAX,
        [q] => dist(*q, p),
        _ => poli.windows(2).map(|w| {
            let t = Traco::Reta { a: w[0], b: w[1] };
            dist(t.em(t.param(p).clamp(0., 1.)), p)
        }).fold(f64::MAX, f64::min),
    }
}

/// B551: marca o trecho de `curva` sob `cursor`, se ele ainda não foi marcado. `tol` (no plano): um
/// ponto a menos disso de um trecho já marcado é o mesmo trecho, então passar de novo, ou parar
/// perto do cruzamento, não marca duas vezes. Devolve se marcou.
pub fn marcar(marcados: &mut Vec<Marcado>, sk: &SketchData, curva: Id, cursor: P, tol: f64) -> bool {
    if sk.e_eixo(curva) || marcados.iter().any(|m| dist_poli(&m.sai, cursor) < tol) {
        return false;
    }
    let (Some(t), Some(plano)) = (traco(sk, curva), plano_aparar(sk, curva, cursor)) else { return false };
    let em = t.em(t.param(cursor).clamp(0., 1.));
    marcados.push(Marcado { em, sai: plano.sai });
    true
}

/// Curva (sem eixos nem pontos) que passa a menos de `tol` de `p`; a mais perto.
fn curva_em(sk: &SketchData, p: P, tol: f64) -> Option<Id> {
    sk.curves
        .iter()
        .filter(|c| !sk.e_eixo(c.id))
        .filter_map(|c| {
            let t = traco(sk, c.id)?;
            let d = dist(t.em(t.param(p).clamp(0., 1.)), p);
            (d < tol).then_some((d, c.id))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|x| x.1)
}

/// B551: apara todos os trechos marcados, na ordem em que o cursor passou, numa mudança só do
/// sketch (um passo de desfazer). Cada trecho é achado de novo pelo ponto marcado, porque aparar um
/// trecho no meio cria uma curva nova para o pedaço que sobra. Devolve quantos saíram.
pub fn aparar_marcados(sk: &mut SketchData, al: &mut impl FnMut() -> Id, marcados: &[Marcado], tol: f64) -> usize {
    let mut n = 0;
    for m in marcados {
        if let Some(c) = curva_em(sk, m.em, tol) {
            n += usize::from(aparar(sk, al, c, m.em).is_ok());
        }
    }
    n
}

/// Com Shift segurado, Aparar age como Estender e Estender como Aparar.
pub fn efetiva(t: Tool, shift: bool) -> Tool {
    match (t, shift) {
        (Tool::Trim, true) => Tool::Extend,
        (Tool::Extend, true) => Tool::Trim,
        _ => t,
    }
}

/// O que um clique faz com a ferramenta de relimitar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gesto {
    Nada,
    Agir,
    /// clique no vazio ou botão direito: a ferramenta encerra
    Encerrar,
}

/// Decide o gesto. Fora da seleção prévia o clique é recusado, não encerra: há curva ali.
pub fn gesto(sobre_curva: bool, fora_da_selecao: bool, esquerdo: bool, direito: bool) -> Gesto {
    if direito {
        Gesto::Encerrar
    } else if !esquerdo || fora_da_selecao {
        Gesto::Nada
    } else if sobre_curva {
        Gesto::Agir
    } else {
        Gesto::Encerrar
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::collections::HashMap;

    fn ids() -> impl FnMut() -> Id {
        let mut n = 1000u64;
        move || {
            n += 1;
            Id(n)
        }
    }

    fn linha(sk: &mut SketchData, al: &mut impl FnMut() -> Id, a: P, b: P) -> Id {
        let (p, q) = (sk.add_point(al, a[0], a[1]), sk.add_point(al, b[0], b[1]));
        sk.add_curve(al, Curve::Line { a: p, b: q }, false)
    }

    fn circulo(sk: &mut SketchData, al: &mut impl FnMut() -> Id, c: P, r: f64) -> Id {
        let p = sk.add_point(al, c[0], c[1]);
        sk.add_curve(al, Curve::Circle { c: p, r }, false)
    }

    fn arco(sk: &mut SketchData, al: &mut impl FnMut() -> Id, c: P, s: P, e: P) -> Id {
        let (pc, ps, pe) = (sk.add_point(al, c[0], c[1]), sk.add_point(al, s[0], s[1]), sk.add_point(al, e[0], e[1]));
        sk.add_curve(al, Curve::Arc { c: pc, s: ps, e: pe }, false)
    }

    fn perto(a: P, b: P) -> bool {
        dist(a, b) < 1e-6
    }

    #[test]
    fn linha_entre_dois_cortes_vira_dois_trechos_presos_aos_limites() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let h = linha(&mut sk, &mut al, [-20., 0.], [20., 0.]);
        sk.add_constraint(&mut al, Kind::Horizontal(h));
        let v1 = linha(&mut sk, &mut al, [-5., -9.], [-5., 9.]);
        let v2 = linha(&mut sk, &mut al, [5., -9.], [5., 9.]);
        let p = plano_aparar(&sk, h, [1., 0.]).unwrap();
        assert_eq!(p.limites.len(), 2);
        assert_eq!(p.cortes.len(), 2);
        assert!(perto(p.sai[0], [-5., 0.]) && perto(*p.sai.last().unwrap(), [5., 0.]));
        aparar(&mut sk, &mut al, h, [1., 0.]).unwrap();
        assert_eq!(sk.curves.len(), 4);
        // as pontas novas seguem as verticais, e os dois trechos continuam horizontais
        assert_eq!(sk.constraints.iter().filter(|k| matches!(k.kind, Kind::PointOnCurve(_, c) if c == v1 || c == v2)).count(), 2);
        // os dois na mesma reta: a horizontal de um vale para o outro
        assert_eq!(sk.constraints.iter().filter(|k| matches!(k.kind, Kind::Colinear(x, _) if x == h)).count(), 1);
        let rel = sk.solve(&HashMap::new(), &[]);
        // 4 graus de cada vertical e 3 da reta horizontal (altura e as duas pontas de fora)
        assert!(rel.failing.is_empty() && rel.redundant == 0 && rel.dof == 11, "{rel:?}");
    }

    /// B551 (aceite): arrastar sobre três trechos corta os três numa mudança só. O cursor passa várias
    /// vezes pelo mesmo trecho e para perto de um cruzamento, e nada é marcado duas vezes.
    #[test]
    fn corte_rapido_apara_os_tres_trechos_do_arraste() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let h = linha(&mut sk, &mut al, [-20., 0.], [20., 0.]);
        for x in [-10., 0., 10.] {
            linha(&mut sk, &mut al, [x, -9.], [x, 9.]);
        }
        let v3 = sk.curves[3].id;
        let tol = 0.5;
        let mut m = vec![];
        // o rastro do cursor: dois pontos no 1º trecho, um junto ao cruzamento, o 2º trecho, e a vertical da direita
        let rastro = [(h, [-15., 0.]), (h, [-14., 0.1]), (h, [-10.2, 0.]), (h, [-5., 0.]), (h, [-4., 0.]), (v3, [10., 5.])];
        let marcou: Vec<bool> = rastro.iter().map(|(c, q)| marcar(&mut m, &sk, *c, *q, tol)).collect();
        assert_eq!(marcou, [true, false, false, true, false, true]);
        assert_eq!(m.len(), 3);
        // o que vai sair, antes de aparar: de -20 a -10, de -10 a 0 e a metade de cima da vertical em x = 10
        assert!(perto(m[0].sai[0], [-20., 0.]) && perto(*m[0].sai.last().unwrap(), [-10., 0.]));
        assert!(perto(m[1].sai[0], [-10., 0.]) && perto(*m[1].sai.last().unwrap(), [0., 0.]));
        assert!(perto(m[2].sai[0], [10., 0.]) && perto(*m[2].sai.last().unwrap(), [10., 9.]));
        assert_eq!(aparar_marcados(&mut sk, &mut al, &m, tol), 3);
        // a horizontal ficou de 0 a 20 e a vertical da direita de -9 a 0
        let horizontais: Vec<Traco> = sk.curves.iter().filter_map(|c| traco(&sk, c.id)).filter(|t| matches!(t, Traco::Reta { a, b } if a[1].abs() < 1e-9 && b[1].abs() < 1e-9)).collect();
        assert_eq!(horizontais.len(), 1);
        let (lo, hi) = match &horizontais[0] {
            Traco::Reta { a, b } => (a[0].min(b[0]), a[0].max(b[0])),
            _ => unreachable!(),
        };
        assert!((lo - 0.).abs() < 1e-6 && (hi - 20.).abs() < 1e-6, "{lo} {hi}");
        let t = traco(&sk, v3).unwrap();
        assert!((t.comprimento() - 9.).abs() < 1e-6);
        assert!(sk.solve(&HashMap::new(), &[]).failing.is_empty());
        // o eixo do sketch não é marcado
        let mut e = SketchData::default();
        let mut al2 = ids();
        e.garantir_eixos(&mut al2);
        let eixo = e.eixos.unwrap().h;
        assert!(!marcar(&mut vec![], &e, eixo, [3., 0.], tol));
    }

    #[test]
    fn arco_perde_so_o_trecho_clicado() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let a = arco(&mut sk, &mut al, [0., 0.], [10., 0.], [-10., 0.]);
        linha(&mut sk, &mut al, [0., 0.], [0., 20.]);
        let meio = 2f64.sqrt() * 5.;
        // fora do cruzamento em (0, 10): o lado direito sai
        let p = plano_aparar(&sk, a, [meio, meio]).unwrap();
        assert!(perto(p.sai[0], [10., 0.]) && perto(*p.sai.last().unwrap(), [0., 10.]));
        aparar(&mut sk, &mut al, a, [meio, meio]).unwrap();
        let t = traco(&sk, a).unwrap();
        assert!(perto(t.em(0.), [0., 10.]) && perto(t.em(1.), [-10., 0.]));
        assert!((t.comprimento() - 10. * std::f64::consts::FRAC_PI_2).abs() < 1e-6);
    }

    #[test]
    fn arco_cortado_duas_vezes_fica_em_dois_com_o_mesmo_raio() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let a = arco(&mut sk, &mut al, [0., 0.], [10., 0.], [-10., 0.]);
        let meio = 2f64.sqrt() * 5.;
        linha(&mut sk, &mut al, [0., 0.], [20., 20.]);
        linha(&mut sk, &mut al, [0., 0.], [-20., 20.]);
        aparar(&mut sk, &mut al, a, [0., 10.]).unwrap();
        let arcos: Vec<Id> = sk.curves.iter().filter(|c| matches!(c.geom, Curve::Arc { .. })).map(|c| c.id).collect();
        assert_eq!(arcos.len(), 2);
        assert!(sk.constraints.iter().any(|k| matches!(k.kind, Kind::Equal(x, y) if x == arcos[0] && y == arcos[1])));
        assert!(perto(traco(&sk, arcos[0]).unwrap().em(1.), [meio, meio]));
        assert!(perto(traco(&sk, arcos[1]).unwrap().em(0.), [-meio, meio]));
    }

    #[test]
    fn circulo_cortado_vira_o_arco_que_sobra() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let c = circulo(&mut sk, &mut al, [0., 0.], 10.);
        sk.add_constraint(&mut al, Kind::Diameter(c, "20".into()));
        linha(&mut sk, &mut al, [-20., 0.], [20., 0.]);
        // clique em cima: sai a metade de cima, e fica a de baixo
        let p = plano_aparar(&sk, c, [0., 10.]).unwrap();
        assert_eq!(p.limites.len(), 2);
        aparar(&mut sk, &mut al, c, [0., 10.]).unwrap();
        let t = traco(&sk, c).unwrap();
        assert!(matches!(sk.curve(c).unwrap().geom, Curve::Arc { .. }));
        assert!(perto(t.em(0.5), [0., -10.]), "{:?}", t.em(0.5));
        // a cota do círculo continua valendo no arco
        assert!(sk.constraints.iter().any(|k| matches!(k.kind, Kind::Diameter(x, _) if x == c)));
        assert!(sk.solve(&HashMap::new(), &[]).failing.is_empty());
    }

    #[test]
    fn circulo_cortado_passando_pelo_inicio_da_volta() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let c = circulo(&mut sk, &mut al, [0., 0.], 10.);
        linha(&mut sk, &mut al, [0., -20.], [0., 20.]);
        // o ângulo 0 fica dentro do trecho clicado: lo > hi
        let p = plano_aparar(&sk, c, [10., 0.]).unwrap();
        assert!(p.hi < p.lo);
        assert!(p.sai.iter().any(|q| perto(*q, [10., 0.])) || p.sai.iter().any(|q| dist(*q, [10., 0.]) < 0.5));
        aparar(&mut sk, &mut al, c, [10., 0.]).unwrap();
        assert!(perto(traco(&sk, c).unwrap().em(0.5), [-10., 0.]));
    }

    #[test]
    fn circulo_sem_dois_cortes_sai_inteiro() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let c = circulo(&mut sk, &mut al, [0., 0.], 10.);
        // tangente: um corte só
        linha(&mut sk, &mut al, [-20., 10.], [20., 10.]);
        assert_eq!(cortes(&sk, c).len(), 1);
        assert!(plano_aparar(&sk, c, [0., -10.]).unwrap().limites.is_empty());
        aparar(&mut sk, &mut al, c, [0., -10.]).unwrap();
        assert!(sk.curve(c).is_none());
        assert_eq!(sk.points.len(), 2);
    }

    #[test]
    fn linha_cortada_por_spline_e_spline_cortada_por_linha() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let pts: Vec<Id> = [[-20., 0.], [-10., 4.], [0., 0.], [10., -4.], [20., 0.]].map(|q| sk.add_point(&mut al, q[0], q[1])).to_vec();
        let s = sk.add_curve(&mut al, Curve::Spline { pts }, false);
        let v = linha(&mut sk, &mut al, [5., -20.], [5., 20.]);
        let antes = traco(&sk, s).unwrap();
        // o corte da linha é na spline
        let cl = cortes(&sk, v);
        assert_eq!(cl.len(), 1);
        assert!(cl[0].por == s && dist(cl[0].p, antes.em(antes.param(cl[0].p))) < 1e-6);
        // apara a spline à direita: o que fica termina na vertical e segue por onde passava
        aparar(&mut sk, &mut al, s, [15., -3.]).unwrap();
        let t = traco(&sk, s).unwrap();
        assert!((t.em(1.)[0] - 5.).abs() < 1e-6);
        for u in [0., 0.25, 0.5, 0.75] {
            let q = t.em(u);
            let d = dist(q, antes.em(antes.param(q)));
            assert!(d < 0.2, "desviou em {u}: {q:?}");
        }
        assert_eq!(sk.curves.iter().filter(|c| matches!(c.geom, Curve::Spline { .. })).count(), 1);
    }

    #[test]
    fn a_curva_medida_e_a_curva_desenhada() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let (s, _) = spline(&mut sk, &mut al);
        let t = traco(&sk, s).unwrap();
        // y = 5 − (x − 10)²/20, conferida nas amostras
        let Traco::Poli { pts, .. } = &t else { panic!() };
        assert_eq!(pts.len(), 2 * POR_TRECHO + 1);
        assert!(pts.iter().all(|q| (q[1] - (5. - (q[0] - 10.).powi(2) / 20.)).abs() < 1e-9));
    }

    #[test]
    fn linha_aparada_na_spline_segue_a_curva() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let (s, pts) = spline(&mut sk, &mut al);
        let v = linha(&mut sk, &mut al, [5., -20.], [5., 20.]);
        aparar(&mut sk, &mut al, v, [5., 15.]).unwrap();
        assert!(sk.constraints.iter().any(|k| matches!(k.kind, Kind::PointOnCurve(_, c) if c == s)));
        // o meio da spline sobe para 10: y = 10 − (x − 10)²/10, e a ponta aparada vai com ela
        sk.point_mut(pts[1]).unwrap().y = 10.;
        assert!(sk.solve(&HashMap::new(), &pts).converged);
        let q = traco(&sk, v).unwrap().em(1.);
        assert!((q[1] - (10. - (q[0] - 10.).powi(2) / 10.)).abs() < 1e-6, "{q:?}");
    }

    #[test]
    fn aparar_tira_o_que_falava_do_tamanho_e_o_dominio_segue_inteiro() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let h = linha(&mut sk, &mut al, [-20., 0.], [20., 0.]);
        let igual = linha(&mut sk, &mut al, [-20., 30.], [20., 30.]);
        let m = sk.add_point(&mut al, 0., 0.);
        sk.add_curve(&mut al, Curve::Point { p: m }, true);
        sk.add_constraint(&mut al, Kind::Equal(h, igual));
        sk.add_constraint(&mut al, Kind::Midpoint(m, h));
        sk.add_constraint(&mut al, Kind::Parallel(h, igual));
        let d = sk.add_dominio(&mut al, &[h]).unwrap();
        for x in [-5., 5.] {
            linha(&mut sk, &mut al, [x, -9.], [x, 9.]);
        }
        aparar(&mut sk, &mut al, h, [1., 0.]).unwrap();
        assert!(!sk.constraints.iter().any(|k| matches!(k.kind, Kind::Equal(..) | Kind::Midpoint(..))));
        assert!(sk.constraints.iter().any(|k| matches!(k.kind, Kind::Parallel(..))));
        assert_eq!(sk.dominio(d).unwrap().curvas.len(), 2, "os dois pedaços ficam no domínio");
    }

    #[test]
    fn tangencia_da_spline_sai_com_o_ponto_de_contato() {
        for (cursor, fica) in [([19., 0.], false), ([1., 0.], true)] {
            let (mut sk, mut al) = (SketchData::default(), ids());
            let (s, pts) = spline(&mut sk, &mut al);
            let fora = sk.add_point(&mut al, 40., -10.);
            let l = sk.add_curve(&mut al, Curve::Line { a: pts[2], b: fora }, false);
            sk.add_constraint(&mut al, Kind::Tangent(s, l));
            linha(&mut sk, &mut al, [5., -20.], [5., 20.]);
            linha(&mut sk, &mut al, [15., -20.], [15., 20.]);
            aparar(&mut sk, &mut al, s, cursor).unwrap();
            assert_eq!(sk.constraints.iter().any(|k| matches!(k.kind, Kind::Tangent(..))), fica, "{cursor:?}");
        }
    }

    #[test]
    fn spline_cortada_em_dois_pontos_vira_duas() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let pts: Vec<Id> = [[-20., 0.], [0., 4.], [20., 0.]].map(|q| sk.add_point(&mut al, q[0], q[1])).to_vec();
        let s = sk.add_curve(&mut al, Curve::Spline { pts }, false);
        linha(&mut sk, &mut al, [-5., -20.], [-5., 20.]);
        linha(&mut sk, &mut al, [5., -20.], [5., 20.]);
        aparar(&mut sk, &mut al, s, [0., 4.]).unwrap();
        let sp: Vec<Id> = sk.curves.iter().filter(|c| matches!(c.geom, Curve::Spline { .. })).map(|c| c.id).collect();
        assert_eq!(sp.len(), 2);
        assert!((traco(&sk, sp[0]).unwrap().em(1.)[0] + 5.).abs() < 1e-6);
        assert!((traco(&sk, sp[1]).unwrap().em(0.)[0] - 5.).abs() < 1e-6);
    }

    #[test]
    fn estender_linha_mostra_o_alvo_e_prende_a_ponta() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let h = linha(&mut sk, &mut al, [0., 0.], [5., 0.]);
        let c = circulo(&mut sk, &mut al, [20., 0.], 5.);
        let p = plano_estender(&sk, h, [4., 0.]).unwrap();
        assert_eq!(p.alvo, c);
        assert!(perto(p.destino, [15., 0.]));
        assert!(perto(p.novo[0], [5., 0.]) && perto(*p.novo.last().unwrap(), [15., 0.]));
        estender(&mut sk, &mut al, h, [4., 0.]).unwrap();
        assert!((traco(&sk, h).unwrap().comprimento() - 15.).abs() < 1e-6);
        assert!(sk.constraints.iter().any(|k| matches!(k.kind, Kind::PointOnCurve(_, x) if x == c)));
    }

    #[test]
    fn estender_arco_segue_o_circulo_nos_dois_sentidos() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let a = arco(&mut sk, &mut al, [0., 0.], [10., 0.], [0., 10.]);
        linha(&mut sk, &mut al, [-20., 0.], [-5., 0.]);
        linha(&mut sk, &mut al, [0., -20.], [0., -5.]);
        // ponta final: anti-horário até a linha em (-10, 0)
        let p = plano_estender(&sk, a, [1., 10.]).unwrap();
        assert!(perto(p.destino, [-10., 0.]), "{:?}", p.destino);
        // ponta inicial: horário até (0, -10)
        let q = plano_estender(&sk, a, [10., 1.]).unwrap();
        assert!(perto(q.destino, [0., -10.]), "{:?}", q.destino);
        estender(&mut sk, &mut al, a, [1., 10.]).unwrap();
        let t = traco(&sk, a).unwrap();
        assert!(perto(t.em(1.), [-10., 0.]) && (t.comprimento() - 10. * std::f64::consts::PI).abs() < 1e-6);
    }

    /// Spline de três pontos, indo para a direita.
    fn spline(sk: &mut SketchData, al: &mut impl FnMut() -> Id) -> (Id, Vec<Id>) {
        let pts: Vec<Id> = [[0., 0.], [10., 5.], [20., 0.]].iter().map(|q| sk.add_point(al, q[0], q[1])).collect();
        (sk.add_curve(al, Curve::Spline { pts: pts.clone() }, false), pts)
    }

    /// A curva amostrada entre dois nós não muda de lugar: distância de cada ponto de `a` a `b`.
    fn desvio(a: &Traco, b: &Traco) -> f64 {
        (0..=200).map(|i| a.em(i as f64 / 200.)).map(|q| dist(q, b.em(b.param(q).clamp(0., 1.)))).fold(0., f64::max)
    }

    #[test]
    fn estender_spline_segue_a_tangente_da_ponta_e_nao_mexe_no_resto() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let (s, pts) = spline(&mut sk, &mut al);
        let antes = traco(&sk, s).unwrap();
        // a curva desenhada é a parábola y = 5 − (x − 10)²/20: chega à ponta com inclinação −1
        let d = sk.tangentes_da_spline(s)[2];
        assert!(perto(d, [10., -10.]), "{d:?}");
        // parede vertical no caminho da ponta final
        let w = linha(&mut sk, &mut al, [40., -60.], [40., 60.]);
        let p = plano_estender(&sk, s, [19., 0.]).unwrap();
        assert_eq!((p.alvo, p.ponta), (w, pts[2]));
        let y = d[1] / d[0] * 20.;
        assert!(perto(p.destino, [40., y]), "{:?}", p.destino);
        assert!(perto(p.novo[0], [20., 0.]) && perto(*p.novo.last().unwrap(), [40., y]));
        estender(&mut sk, &mut al, s, [19., 0.]).unwrap();
        let Some(Curve::Spline { pts: novos }) = sk.curve(s).map(|c| c.geom.clone()) else { panic!() };
        assert_eq!(novos.len(), 4);
        assert_eq!(novos[..3], pts[..]);
        assert!(sk.constraints.iter().any(|k| matches!(k.kind, Kind::PointOnCurve(q, x) if q == novos[3] && x == w)));
        let depois = traco(&sk, s).unwrap();
        assert!(desvio(&antes, &depois) < 1e-6, "a parte que existia ficou como estava");
        assert!(perto(depois.em(1.), [40., y]));
        // a chegada ao destino é reta: o meio da extensão está sobre a tangente da ponta
        let meio = depois.em(depois.param([30., y / 2.]).clamp(0., 1.));
        assert!(dist(meio, [30., y / 2.]) < 1e-6, "{meio:?}");
        assert!(sk.solve(&HashMap::new(), &[]).converged);
    }

    #[test]
    fn estender_spline_pela_ponta_inicial_mantem_o_sentido() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let (s, pts) = spline(&mut sk, &mut al);
        let antes = traco(&sk, s).unwrap();
        linha(&mut sk, &mut al, [-20., -60.], [-20., 60.]);
        estender(&mut sk, &mut al, s, [1., 0.]).unwrap();
        let Some(Curve::Spline { pts: novos }) = sk.curve(s).map(|c| c.geom.clone()) else { panic!() };
        assert_eq!(novos[1..], pts[..], "o ponto novo entra no começo");
        let depois = traco(&sk, s).unwrap();
        assert!((depois.em(0.)[0] + 20.).abs() < 1e-6, "{:?}", depois.em(0.));
        assert!(desvio(&antes, &depois) < 1e-6);
    }

    #[test]
    fn extensao_curta_de_spline_nao_passa_do_destino() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let (s, _) = spline(&mut sk, &mut al);
        // a tangente da ponta é bem maior que os 0,5 que faltam até a parede
        linha(&mut sk, &mut al, [20.5, -60.], [20.5, 60.]);
        estender(&mut sk, &mut al, s, [19., 0.]).unwrap();
        let t = traco(&sk, s).unwrap();
        let fim = t.em(1.)[0];
        assert!((0..=400).map(|i| t.em(i as f64 / 400.)[0]).all(|x| x <= fim + 1e-9), "a curva não passa da parede");
    }

    #[test]
    fn spline_fechada_nao_estende() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let p: Vec<Id> = [[0., 0.], [10., 0.], [5., 8.]].iter().map(|q| sk.add_point(&mut al, q[0], q[1])).collect();
        let s = sk.add_curve(&mut al, Curve::Spline { pts: vec![p[0], p[1], p[2], p[0]] }, false);
        assert!(plano_estender(&sk, s, [1., 0.]).is_err());
    }

    #[test]
    fn estender_recusa_antes_do_clique() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let c = circulo(&mut sk, &mut al, [0., 0.], 5.);
        let h = linha(&mut sk, &mut al, [10., 0.], [20., 0.]);
        assert!(plano_estender(&sk, c, [5., 0.]).is_err());
        // a ponta perto de x = 20 olha para fora: nada no caminho
        assert!(plano_estender(&sk, h, [19., 0.]).is_err());
        assert!(plano_estender(&sk, h, [11., 0.]).is_ok());
    }

    #[test]
    fn encontro_em_t_resolvido_ainda_corta() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let h = linha(&mut sk, &mut al, [-10., 0.], [10., 0.]);
        // a vertical para a um fio da horizontal, como depois do solver
        linha(&mut sk, &mut al, [0., 1e-8], [0., 10.]);
        assert_eq!(cortes(&sk, h).len(), 1);
    }

    #[test]
    fn elipse_externa_recusa_aparar_antes_do_clique() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let forma = fenkra_core::projecao::Exata::Elipse { c: [0., 0.], maior: [10., 0.], menor: 5., t0: 0., t1: TAU };
        sk.add_link_exata(&mut al, fenkra_core::sketch::LinkSrc::Edge { mid: [0.; 3] }, false, &forma, false);
        let e = sk.curves[0].id;
        // corta outras curvas, mas ela mesma não apara
        let h = linha(&mut sk, &mut al, [-20., 0.], [20., 0.]);
        assert_eq!(cortes(&sk, h).len(), 2);
        assert!(plano_aparar(&sk, e, [0., 5.]).is_none());
        assert!(aparar(&mut sk, &mut al, e, [0., 5.]).is_err());
        assert!(sk.curve(e).is_some());
    }

    /// Elipse de semieixos 20 e 10 na origem, com os eixos parados.
    fn elipse(sk: &mut SketchData, al: &mut impl FnMut() -> Id) -> fenkra_core::sketch_elipse::EixosElipse {
        let e = sk.add_elipse(al, [0., 0.], [20., 0.], 10., false);
        for l in [e.maior, e.menor] {
            let Some(Curve::Line { a, b }) = sk.curve(l).map(|c| c.geom.clone()) else { unreachable!() };
            sk.add_constraint(al, Kind::Fixed(a));
            sk.add_constraint(al, Kind::Fixed(b));
        }
        e
    }

    fn arco_de_elipse(sk: &SketchData, c: Id) -> (P, P, f64, f64) {
        let Some(Curve::Ellipse { s, e, t0, t1, .. }) = sk.curve(c).map(|x| x.geom.clone()) else { panic!("não é elipse") };
        (sk.pos(s), sk.pos(e), t0, t1)
    }

    #[test]
    fn elipse_aparada_por_uma_reta_guarda_os_eixos() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let e = elipse(&mut sk, &mut al);
        // sem outra curva, os eixos dela não são limite: ela sai inteira
        assert!(plano_aparar(&sk, e.curva, [20., 0.]).unwrap().limites.is_empty());
        assert!(plano_aparar(&sk, e.maior, [1., 0.]).is_none(), "o eixo é medida, não se apara");
        let v = linha(&mut sk, &mut al, [10., -30.], [10., 30.]);
        // em x = 10, cos t = 1/2: y = 10 sen 60 = 8,660254
        let y = 75f64.sqrt();
        assert_eq!(cortes(&sk, e.curva).len(), 2);
        aparar(&mut sk, &mut al, e.curva, [20., 0.]).unwrap();
        let (s, f, t0, t1) = arco_de_elipse(&sk, e.curva);
        assert!(perto(s, [10., y]) && perto(f, [10., -y]), "{s:?} {f:?}");
        assert!((t0 - TAU / 6.).abs() < 1e-6 && (t1 - TAU * 5. / 6.).abs() < 1e-6, "{t0} {t1}");
        // as pontas andam na elipse e na reta: levar a reta para x = 0 as leva ao topo e ao fundo
        for p in &SketchData::curve_points(&sk.curve(v).unwrap().geom.clone()) {
            sk.point_mut(*p).unwrap().x = 0.;
            sk.add_constraint(&mut al, Kind::Fixed(*p));
        }
        let r = sk.solve(&HashMap::new(), &[]);
        assert!(r.converged && r.dof == 0, "{r:?}");
        let (s, f, t0, t1) = arco_de_elipse(&sk, e.curva);
        assert!(perto(s, [0., 10.]) && perto(f, [0., -10.]));
        assert!((t0 - TAU / 4.).abs() < 1e-6 && (t1 - TAU * 3. / 4.).abs() < 1e-6);
    }

    #[test]
    fn aparar_a_elipse_no_meio_deixa_dois_pedacos_com_os_mesmos_eixos() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let e = elipse(&mut sk, &mut al);
        for x in [-10., 0., 10.] {
            linha(&mut sk, &mut al, [x, -30.], [x, 30.]);
        }
        aparar(&mut sk, &mut al, e.curva, [20., 0.]).unwrap();
        // sobrou o trecho da esquerda, de 60 a 300 graus: tirar o topo entre x = -10 e x = 0 o parte
        aparar(&mut sk, &mut al, e.curva, [-5., 9.7]).unwrap();
        let pedacos = sk.pedacos_da_elipse(&e);
        assert_eq!(pedacos.len(), 2);
        let y = 75f64.sqrt();
        let (s, f, ..) = arco_de_elipse(&sk, pedacos[0]);
        assert!(perto(s, [10., y]) && perto(f, [0., 10.]));
        let (s, f, ..) = arco_de_elipse(&sk, pedacos[1]);
        assert!(perto(s, [-10., y]) && perto(f, [10., -y]));
        assert!(sk.solve(&HashMap::new(), &[]).converged);
        // apagar um pedaço não leva os eixos do outro; apagar o último, sim
        sk.remove_curve(pedacos[1]);
        assert!(sk.curve(pedacos[0]).is_some() && sk.curve(e.maior).is_some());
        sk.remove_curve(pedacos[0]);
        assert!(sk.curve(e.maior).is_none() && sk.elipses.is_empty());
    }

    #[test]
    fn arco_de_elipse_se_estende_ate_a_proxima_curva() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let e = elipse(&mut sk, &mut al);
        assert!(plano_estender(&sk, e.curva, [20., 0.]).is_err(), "inteira, não tem ponta");
        let v = linha(&mut sk, &mut al, [10., -30.], [10., 30.]);
        aparar(&mut sk, &mut al, e.curva, [20., 0.]).unwrap();
        sk.remove_curve(v);
        linha(&mut sk, &mut al, [15., 0.], [15., 30.]);
        estender(&mut sk, &mut al, e.curva, [10., 8.6]).unwrap();
        // em x = 15, cos t = 3/4: y = 10 raiz(7) / 4
        let (s, f, ..) = arco_de_elipse(&sk, e.curva);
        assert!(perto(s, [15., 2.5 * 7f64.sqrt()]) && perto(f, [10., -(75f64.sqrt())]), "{s:?} {f:?}");
        assert!(sk.solve(&HashMap::new(), &[]).converged);
    }

    #[test]
    fn circulo_e_elipse_se_cortam_no_lugar_certo() {
        // círculo de raio 10 em (20, 0): x²/400 + y²/100 = 1 e (x - 20)² + y² = 100 dão
        // 3x²/4 - 40x + 400 = 0, x = (40 - raiz(400)) / 1,5 = 13,333333
        let el = Traco::Elipse { e: Elipse { c: [0., 0.], maior: [20., 0.], menor: 10. }, t0: 0., varre: TAU };
        let ci = Traco::Arco { c: [20., 0.], r: 10., a0: 0., varre: TAU };
        let mut v = cruzamentos(&el, &ci);
        v.sort_by(|a, b| a[1].total_cmp(&b[1]));
        let x = 40. / 3.;
        let y = (100f64 - (x - 20f64).powi(2)).sqrt();
        assert!(v.len() == 2 && perto(v[0], [x, -y]) && perto(v[1], [x, y]), "{v:?}");
        // de raio 5 em (25, 0) só encosta, em (20, 0)
        let v = cruzamentos(&Traco::Arco { c: [25., 0.], r: 5., a0: 0., varre: TAU }, &el);
        assert!(!v.is_empty() && v.iter().all(|p| dist(*p, [20., 0.]) < 1e-3), "{v:?}");
        // ponto mais perto fora dela: de (0, 30), o topo
        assert!(perto(el.em(el.param([0., 30.])), [0., 10.]));
    }

    #[test]
    fn meia_elipse_vira_solido() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (mut sk, mut al) = (SketchData::default(), ids());
        let e = elipse(&mut sk, &mut al);
        let v = linha(&mut sk, &mut al, [10., -30.], [10., 30.]);
        aparar(&mut sk, &mut al, e.curva, [20., 0.]).unwrap();
        aparar(&mut sk, &mut al, v, [10., 25.]).unwrap();
        aparar(&mut sk, &mut al, v, [10., -25.]).unwrap();
        assert!(sk.solve(&HashMap::new(), &[]).converged);
        // área da elipse menos a tampa: 200 pi - 200 (pi/3 - raiz(3)/4) = 505,481561; largura -20 a 10
        let (ok, volume, caixa) = crate::sketch_canto::tests::extruda(sk, 2.);
        assert!(ok && (volume - 505.481_560_86 * 2.).abs() < 1e-2, "{volume}");
        assert!((caixa[0] - 30.).abs() < 0.1 && (caixa[1] - 20.).abs() < 0.1 && (caixa[2] - 2.).abs() < 1e-3, "{caixa:?}");
    }

    #[test]
    fn shift_alterna_e_gestos_encerram() {
        assert_eq!(efetiva(Tool::Trim, true), Tool::Extend);
        assert_eq!(efetiva(Tool::Extend, true), Tool::Trim);
        assert_eq!(efetiva(Tool::Trim, false), Tool::Trim);
        assert_eq!(gesto(true, false, true, false), Gesto::Agir);
        assert_eq!(gesto(false, false, true, false), Gesto::Encerrar);
        assert_eq!(gesto(true, false, false, true), Gesto::Encerrar);
        assert_eq!(gesto(false, true, true, false), Gesto::Nada);
        assert_eq!(gesto(true, false, false, false), Gesto::Nada);
    }
}
