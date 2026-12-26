// SPDX-License-Identifier: LGPL-2.1-or-later
//! B573: dividir uma curva do sketch em duas, sem mudar o desenho.
//!
//! Dividir troca uma curva por dois pedaços com um ponto comum. O primeiro pedaço guarda o id da curva,
//! e com ele as restrições que falam da curva inteira (direção, raio, centro): a segunda metade as
//! recebe pelo vínculo com a primeira, e não por cópia, que deixaria equação sobrando. Linha fica
//! colinear; arco e elipse já dividem o centro ou os eixos; spline fica tangente no ponto comum.
//!
//! A cota de comprimento vira distância entre as pontas de fora, que é a mesma medida. O que falava do
//! tamanho da linha inteira e não tem outra forma de ser dito (igualdade, ponto no meio) sai, e quem
//! chama recebe a conta para avisar.

use crate::sketch::{Constraint, Curve, Kind, SketchData};
use crate::sketch_elipse::parametro_na_elipse;
use crate::Id;
use std::collections::HashSet;
use std::f64::consts::TAU;

type P2 = [f64; 2];

pub const EIXO: &str = "o eixo do sketch não se divide";
pub const DE_FORA: &str = "geometria trazida do 3D segue a origem e não se divide";
pub const EIXO_DA_ELIPSE: &str = "o eixo comanda a elipse: divida a própria elipse";
pub const NA_PONTA: &str = "o corte cai na ponta da curva: escolha um ponto no meio dela";
pub const SO_PONTAS: &str = "esta spline só tem as duas pontas: acrescente um ponto nela e divida nele";
pub const SEM_TRECHO: &str = "um ponto não se divide: escolha uma linha, arco, círculo, elipse ou spline";
pub const DOIS_CORTES: &str = "curva fechada precisa de dois pontos de corte afastados";

/// O que segura o ponto de corte no lugar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Preso {
    /// desliza ao longo da curva
    Livre,
    /// fica no cruzamento com esta curva
    Curva(Id),
    /// é um ponto que já estava preso à curva
    Ponto(Id),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corte {
    pub p: P2,
    pub preso: Preso,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dividida {
    /// o segundo pedaço; o primeiro continua com o id da curva
    pub nova: Id,
    /// restrições do tamanho da linha inteira que não valem mais
    pub sairam: usize,
}

fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl SketchData {
    /// A curva pode ser dividida? O erro diz por que não.
    pub fn pode_dividir(&self, curva: Id) -> Result<(), &'static str> {
        let geom = self.curve(curva).map(|c| &c.geom).ok_or(SEM_TRECHO)?;
        if self.e_eixo(curva) {
            return Err(EIXO);
        }
        if self.e_copia(curva) {
            return Err(crate::sketch_transforma::COPIA);
        }
        if self.e_externa(curva) {
            return Err(DE_FORA);
        }
        match geom {
            Curve::Point { .. } => Err(SEM_TRECHO),
            Curve::Ellipse { .. } if !self.e_elipse_propria(curva) => Err(DE_FORA),
            Curve::Ellipse { .. } => Ok(()),
            _ if self.elipse_de(curva).is_some() => Err(EIXO_DA_ELIPSE),
            Curve::Spline { pts } if pts.len() < 3 => Err(SO_PONTAS),
            _ => Ok(()),
        }
    }

    /// Curva sem pontas: dividir pede dois cortes.
    pub fn sem_pontas(&self, curva: Id) -> bool {
        match self.curve(curva).map(|c| &c.geom) {
            Some(Curve::Circle { .. }) => true,
            Some(Curve::Ellipse { c, s, .. }) => s == c,
            _ => false,
        }
    }

    /// Nó interno da spline mais perto de `p`. Só no nó a divisão guarda a forma: entre dois nós, o vão
    /// cortado pediria outra tangente no nó vizinho, que também serve ao vão do outro lado.
    pub fn no_da_spline(&self, curva: Id, p: P2) -> Option<usize> {
        let Some(Curve::Spline { pts }) = self.curve(curva).map(|c| &c.geom) else { return None };
        (1..pts.len().saturating_sub(1)).min_by(|a, b| dist(self.pos(pts[*a]), p).total_cmp(&dist(self.pos(pts[*b]), p)))
    }

    /// Ângulo (ou parâmetro da elipse) de `p` visto do centro da curva redonda.
    fn giro_em(&self, g: &Curve, p: P2) -> f64 {
        match g {
            Curve::Circle { c, .. } | Curve::Arc { c, .. } => {
                let o = self.pos(*c);
                (p[1] - o[1]).atan2(p[0] - o[0])
            }
            Curve::Ellipse { c, major, minor, .. } => parametro_na_elipse(p, self.pos(*c), *major, *minor),
            _ => 0.,
        }
    }

    /// Onde `p` cai na curva: 0 no começo e 1 no fim. Na curva redonda, passa de 1 fora do trecho.
    fn fracao(&self, g: &Curve, p: P2) -> f64 {
        let volta = |de: P2, ate: P2| {
            let a0 = self.giro_em(g, de);
            let v = (self.giro_em(g, ate) - a0).rem_euclid(TAU);
            (self.giro_em(g, p) - a0).rem_euclid(TAU) / if v < 1e-12 { TAU } else { v }
        };
        match g {
            Curve::Line { a, b } => {
                let (a, b) = (self.pos(*a), self.pos(*b));
                let d = [b[0] - a[0], b[1] - a[1]];
                ((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-18)
            }
            Curve::Arc { s, e, .. } => volta(self.pos(*s), self.pos(*e)),
            Curve::Ellipse { c, s, e, .. } if s != c => volta(self.pos(*s), self.pos(*e)),
            _ => 0.,
        }
    }

    /// As duas curvas se encontram numa ponta: mesmo ponto, coincidência ou ponta presa à outra curva.
    fn encosta(&self, a: Id, b: Id) -> bool {
        let pontas = |c: Id| match self.curve(c).map(|k| &k.geom) {
            Some(Curve::Line { a, b }) => vec![*a, *b],
            Some(Curve::Arc { s, e, .. }) => vec![*s, *e],
            Some(Curve::Ellipse { c, s, e, .. }) if s != c => vec![*s, *e],
            Some(Curve::Spline { pts }) => pts.clone(),
            _ => vec![],
        };
        let (pa, pb) = (pontas(a), pontas(b));
        pa.iter().any(|p| pb.contains(p))
            || self.constraints.iter().any(|k| match k.kind {
                Kind::Coincident(p, q) => (pa.contains(&p) && pb.contains(&q)) || (pa.contains(&q) && pb.contains(&p)),
                Kind::PointOnCurve(p, c) => (c == b && pa.contains(&p)) || (c == a && pb.contains(&p)),
                _ => false,
            })
    }

    /// Ponto do corte. O que já estava preso à curva vira a ponta comum, e a restrição que o prendia
    /// sai: a ponta já está na curva por construção.
    fn ponto_do_corte(&mut self, al: &mut impl FnMut() -> Id, curva: Id, k: &Corte) -> Id {
        match k.preso {
            Preso::Ponto(q) if self.point(q).is_some() => {
                self.constraints.retain(|c| c.kind != Kind::PointOnCurve(q, curva));
                q
            }
            Preso::Curva(por) => {
                let n = self.add_point(al, k.p[0], k.p[1]);
                // no ponto de tangência as duas condições puxam na mesma direção: uma delas sobraria
                let tangente = self.constraints.iter().any(|c| matches!(c.kind, Kind::Tangent(a, b) if (a, b) == (curva, por) || (a, b) == (por, curva)));
                if !tangente {
                    self.add_constraint(al, Kind::PointOnCurve(n, por));
                }
                n
            }
            _ => self.add_point(al, k.p[0], k.p[1]),
        }
    }

    /// Divide a curva: um corte na aberta, dois na fechada (círculo e elipse inteira). O desenho não
    /// muda; na spline, os cortes caem no nó interno mais perto. Com erro, nada muda.
    pub fn dividir(&mut self, al: &mut impl FnMut() -> Id, curva: Id, cortes: &[Corte]) -> Result<Dividida, &'static str> {
        self.pode_dividir(curva)?;
        let Some(antiga) = self.curve(curva).cloned() else { return Err(SEM_TRECHO) };
        let geom = antiga.geom.clone();
        let fechada = self.sem_pontas(curva);
        let (Some(k1), k2) = (cortes.first().copied(), cortes.get(1).copied()) else { return Err(NA_PONTA) };
        if let Curve::Spline { pts } = &geom {
            return self.divide_spline(al, curva, pts, k1.p, antiga.construction);
        }
        if fechada {
            let Some(k2) = k2 else { return Err(DOIS_CORTES) };
            if dist(k1.p, k2.p) < 1e-6 {
                return Err(DOIS_CORTES);
            }
        } else {
            let (ini, fim) = match &geom {
                Curve::Line { a, b } => (*a, *b),
                Curve::Arc { s, e, .. } | Curve::Ellipse { s, e, .. } => (*s, *e),
                _ => return Err(SEM_TRECHO),
            };
            let u = self.fracao(&geom, k1.p);
            if u <= 0. || u >= 1. || dist(k1.p, self.pos(ini)) < 1e-6 || dist(k1.p, self.pos(fim)) < 1e-6 {
                return Err(NA_PONTA);
            }
        }
        // de que lado do corte fica cada ponto que estava preso à curva
        let (g0, g1) = (self.giro_em(&geom, k1.p), k2.map(|k| self.giro_em(&geom, k.p)));
        let u1 = self.fracao(&geom, k1.p);
        let na_segunda = |s: &Self, p: P2| match g1 {
            Some(g1) if fechada => (s.giro_em(&geom, p) - g0).rem_euclid(TAU) > (g1 - g0).rem_euclid(TAU),
            _ => s.fracao(&geom, p) > u1,
        };
        let presos: Vec<(Id, Id)> = self.constraints.iter().filter_map(|c| if let Kind::PointOnCurve(p, x) = c.kind { (x == curva).then_some((c.id, p)) } else { None }).collect();
        let eu: &Self = self;
        let mudam: HashSet<Id> = presos.into_iter().filter(|(_, p)| na_segunda(eu, eu.pos(*p))).map(|(c, _)| c).collect();

        let n1 = self.ponto_do_corte(al, curva, &k1);
        let n2 = match k2 {
            Some(k) if fechada => self.ponto_do_corte(al, curva, &k),
            _ => n1,
        };
        let (primeira, segunda) = match geom.clone() {
            Curve::Line { a, b } => (Curve::Line { a, b: n1 }, Curve::Line { a: n1, b }),
            Curve::Arc { c, s, e } => (Curve::Arc { c, s, e: n1 }, Curve::Arc { c, s: n1, e }),
            Curve::Circle { c, .. } => (Curve::Arc { c, s: n1, e: n2 }, Curve::Arc { c, s: n2, e: n1 }),
            Curve::Ellipse { c, s, e, major, minor, t0, t1 } => {
                let de = |s: Id, e: Id| Curve::Ellipse { c, s, e, major, minor, t0, t1 };
                if fechada {
                    (de(n1, n2), de(n2, n1))
                } else {
                    (de(s, n1), de(n1, e))
                }
            }
            Curve::Spline { .. } | Curve::Point { .. } => return Err(SEM_TRECHO),
        };
        self.troca(curva, primeira);
        let nova = self.add_curve(al, segunda, antiga.construction);
        self.herda_eixos(curva, nova);
        let mut sairam = 0;
        if let Curve::Line { a, b } = geom {
            sairam = self.repassa_da_linha(curva, nova, [a, b], n1);
            self.add_constraint(al, Kind::Colinear(curva, nova));
        }
        self.repassa(curva, nova, &mudam);
        self.escreve_elipses();
        Ok(Dividida { nova, sairam })
    }

    fn troca(&mut self, curva: Id, geom: Curve) {
        if let Some(c) = self.curves.iter_mut().find(|c| c.id == curva) {
            c.geom = geom;
        }
    }

    /// O que falava do comprimento da linha: a cota passa a medir entre as pontas de fora, e o ponto no
    /// meio que virou o corte faz as metades iguais. O resto sai; devolve quantas saíram.
    fn repassa_da_linha(&mut self, linha: Id, nova: Id, [a, b]: [Id; 2], corte: Id) -> usize {
        let antes = self.constraints.len();
        let troca = |k: Constraint| {
            let kind = match k.kind {
                Kind::Length(l, v) if l == linha => Kind::Distance(a, b, v),
                Kind::Midpoint(p, l) if l == linha && p == corte => Kind::Equal(linha, nova),
                Kind::Midpoint(_, l) if l == linha => return None,
                Kind::Equal(x, y) if x == linha || y == linha => return None,
                outra => outra,
            };
            Some(Constraint { kind, ..k })
        };
        self.constraints = std::mem::take(&mut self.constraints).into_iter().filter_map(troca).collect();
        antes - self.constraints.len()
    }

    /// Passa para o segundo pedaço o que depende do lugar: os pontos presos nele (`mudam`) e as relações
    /// com a curva que só ele encosta. Domínios e padrões que tinham a curva ganham o pedaço novo.
    fn repassa(&mut self, curva: Id, nova: Id, mudam: &HashSet<Id>) {
        let vizinhas: HashSet<Id> = self
            .constraints
            .iter()
            .filter_map(|k| match k.kind {
                Kind::Tangent(x, y) | Kind::Colinear(x, y) if x == curva => Some(y),
                Kind::Tangent(x, y) | Kind::Colinear(x, y) if y == curva => Some(x),
                _ => None,
            })
            .filter(|x| *x != nova && !self.encosta(curva, *x) && self.encosta(nova, *x))
            .collect();
        for k in self.constraints.iter_mut() {
            let vai = mudam.contains(&k.id) || matches!(k.kind, Kind::Tangent(x, y) | Kind::Colinear(x, y) if vizinhas.contains(&x) || vizinhas.contains(&y));
            if vai {
                if let Some(outra) = k.kind.remapeada(|r| Some(if r == curva { nova } else { r })) {
                    k.kind = outra;
                }
            }
        }
        self.herda_dominio(curva, &[nova]);
        // as cópias são refeitas com os dois pedaços na próxima sincronização
        for p in self.padroes.iter_mut().filter(|p| p.curvas.contains(&curva)) {
            p.curvas.push(nova);
        }
    }

    /// Divide a spline no nó interno mais perto de `p`. As tangentes ficam gravadas quando a forma vinha
    /// da interpolação pelos pontos: sem os vizinhos do outro pedaço, ela sairia diferente.
    fn divide_spline(&mut self, al: &mut impl FnMut() -> Id, curva: Id, pts: &[Id], p: P2, construction: bool) -> Result<Dividida, &'static str> {
        let k = self.no_da_spline(curva, p).ok_or(SO_PONTAS)?;
        let uv: Vec<P2> = pts.iter().map(|q| self.pos(*q)).collect();
        let Some(h) = self.hermite_da_spline(curva, &uv) else { return Err(SO_PONTAS) };
        // com alguma tangente própria a curva já é a que se guarda por nó; as automáticas dos outros
        // nós continuam saindo dos mesmos vizinhos
        let por_no = self.spline_tan.iter().any(|t| t.curve == curva) || self.constraints.iter().any(|c| matches!(c.kind, Kind::Tangent(a, b) if a == curva || b == curva));
        let proprias = self.own_tangents(curva);
        let todas = self.tangentes_da_spline(curva);
        let vao = |i: usize| h.u[i + 1] - h.u[i];
        let no_corte = |escala: f64| Some([h.m[k][0] * escala, h.m[k][1] * escala]);
        let guarda = |i: usize| if por_no { proprias[i] } else { Some(todas[i]) };
        // o nó do corte é ponta nos dois pedaços: cada um leva a escala exata do seu vão
        let (um, dois) = (no_corte(vao(k - 1)), no_corte(vao(k)));
        let mut t1: Vec<(Id, Option<P2>)> = (0..k).map(|i| (pts[i], guarda(i))).collect();
        t1.push((pts[k], um));
        let mut t2: Vec<(Id, Option<P2>)> = vec![(pts[k], dois)];
        t2.extend((k + 1..pts.len()).map(|i| (pts[i], guarda(i))));

        // em que pedaço está cada ponto preso à curva e cada tangência sem ponto comum
        let eu: &Self = self;
        let lado = |q: P2| eu.spline_param(curva, q) > k as f64;
        let mut mudam: HashSet<Id> = HashSet::new();
        let amostra = eu.spline_pelos_nos(curva, 24);
        for c in &eu.constraints {
            let depois = match c.kind {
                Kind::PointOnCurve(q, x) if x == curva => lado(eu.pos(q)),
                Kind::Tangent(x, y) if (x == curva || y == curva) && eu.spline_contact(curva, if x == curva { y } else { x }).is_none() => {
                    let outra = if x == curva { y } else { x };
                    let folga = |q: P2| eu.folga_ate(outra, q);
                    (0..amostra.len()).min_by(|a, b| folga(amostra[*a]).total_cmp(&folga(amostra[*b]))).is_some_and(|i| i > 24 * k)
                }
                _ => false,
            };
            if depois {
                mudam.insert(c.id);
            }
        }

        self.troca(curva, Curve::Spline { pts: pts[..=k].to_vec() });
        let nova = self.add_curve(al, Curve::Spline { pts: pts[k..].to_vec() }, construction);
        self.spline_tan.retain(|t| t.curve != curva);
        for (alvo, tans) in [(curva, t1), (nova, t2)] {
            for (q, t) in tans {
                self.set_spline_tangent(alvo, q, t);
            }
        }
        self.repassa(curva, nova, &mudam);
        self.add_constraint(al, Kind::Tangent(curva, nova));
        Ok(Dividida { nova, sairam: 0 })
    }

    /// Distância de `q` à reta, ao círculo do arco ou aos pontos da outra curva.
    fn folga_ate(&self, c: Id, q: P2) -> f64 {
        match self.curve(c).map(|k| &k.geom) {
            Some(Curve::Line { a, b }) => {
                let (a, b) = (self.pos(*a), self.pos(*b));
                let d = [b[0] - a[0], b[1] - a[1]];
                (d[0] * (q[1] - a[1]) - d[1] * (q[0] - a[0])).abs() / d[0].hypot(d[1]).max(1e-12)
            }
            Some(Curve::Circle { c: o, .. } | Curve::Arc { c: o, .. }) => (dist(q, self.pos(*o)) - self.radius_of(c).unwrap_or(0.)).abs(),
            Some(Curve::Spline { .. }) => self.spline_pelos_nos(c, 12).into_iter().map(|p| dist(p, q)).fold(f64::MAX, f64::min),
            _ => f64::MAX,
        }
    }
}

#[cfg(test)]
#[path = "sketch_divide_testes.rs"]
mod testes;
