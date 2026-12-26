// SPDX-License-Identifier: LGPL-2.1-or-later
//! B32: filete e chanfro num canto em que pelo menos um dos lados é arco.
//!
//! Entre duas linhas o recuo sai do ângulo do canto (`sketch_canto`). Com arco não há ângulo único: o
//! centro do filete está à mesma distância dos dois lados, ou seja, onde se cruzam as paralelas deles
//! a uma distância igual ao raio, pelo lado de dentro do canto. A paralela de uma linha é outra linha;
//! a de um arco é um círculo de mesmo centro, com o raio menor ou maior conforme o lado.
//!
//! No chanfro a distância é reta, do canto ao começo do corte. No arco ela é a corda, porque é o que se
//! mede numa peça, e é o que a cota mostra.

use crate::sketch_canto::{ModoChanfro, Pedido};
use crate::sketch_relimita::{circulo_circulo, reta_circulo};
use crate::sketch_ui::d2;
use fenkra_core::sketch::{Curve, SketchData};
use fenkra_core::Id;
use std::f64::consts::TAU;

type P = [f64; 2];

pub(crate) const JA_TANGENTES: &str = "essas curvas já são tangentes nesse ponto: não há canto";
const NAO_CABE: &str = "este canto não comporta esse valor";

fn menos(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn vetorial(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn escalar(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

/// Lado do canto, percorrido a partir dele.
#[derive(Clone, Copy, Debug)]
enum Lado {
    /// direção unitária e comprimento
    Reta { u: P, l: f64 },
    /// `giro`: +1 se o arco sai do canto no sentido anti-horário; `varre` em radianos
    Arco { c: P, r: f64, giro: f64, varre: f64 },
}

impl Lado {
    fn de(sk: &SketchData, curva: Id, canto: Id) -> Option<Self> {
        let p = sk.pos(canto);
        match sk.curve(curva)?.geom {
            Curve::Line { a, b } => {
                let q = sk.pos(if a == canto { b } else { a });
                let l = d2(p, q);
                (l > 1e-9).then(|| Lado::Reta { u: [(q[0] - p[0]) / l, (q[1] - p[1]) / l], l })
            }
            Curve::Arc { c, s, e } => {
                let (o, r) = (sk.pos(c), d2(p, sk.pos(c)));
                let ang = |q: Id| (sk.pos(q)[1] - o[1]).atan2(sk.pos(q)[0] - o[0]);
                let varre = (ang(e) - ang(s)).rem_euclid(TAU);
                (r > 1e-9 && varre > 1e-9).then_some(Lado::Arco { c: o, r, giro: if s == canto { 1. } else { -1. }, varre })
            }
            _ => None,
        }
    }

    fn comprimento(&self) -> f64 {
        match self {
            Lado::Reta { l, .. } => *l,
            Lado::Arco { r, varre, .. } => r * varre,
        }
    }

    /// Direção em que o lado sai do canto `p`.
    fn saida(&self, p: P) -> P {
        match self {
            Lado::Reta { u, .. } => *u,
            Lado::Arco { c, r, giro, .. } => [-(p[1] - c[1]) / r * giro, (p[0] - c[0]) / r * giro],
        }
    }

    /// Quanto se anda do canto `p` até o ponto `q` do lado. Para trás dá um valor que não cabe.
    fn andar(&self, p: P, q: P) -> f64 {
        match self {
            Lado::Reta { u, .. } => escalar(menos(q, p), *u),
            Lado::Arco { c, r, giro, .. } => {
                let ang = |x: P| (x[1] - c[1]).atan2(x[0] - c[0]);
                r * (giro * (ang(q) - ang(p))).rem_euclid(TAU)
            }
        }
    }

    /// Ponto do lado a `d` do canto, em linha reta. No arco, `d` é a corda.
    fn a_distancia(&self, p: P, d: f64) -> Option<P> {
        match self {
            Lado::Reta { u, .. } => Some([p[0] + u[0] * d, p[1] + u[1] * d]),
            Lado::Arco { c, r, giro, .. } => {
                let k = d / (2. * r);
                (k <= 1.).then(|| {
                    let (sn, cs) = (giro * 2. * k.asin()).sin_cos();
                    let v = menos(p, *c);
                    [c[0] + v[0] * cs - v[1] * sn, c[1] + v[0] * sn + v[1] * cs]
                })
            }
        }
    }
}

/// O canto pronto para as contas. `dentro`: +1 se o lado de dentro fica à esquerda do primeiro lado.
struct Geo {
    p: P,
    lados: [Lado; 2],
    dentro: f64,
}

impl Geo {
    fn de(sk: &SketchData, canto: Id, curvas: [Id; 2]) -> Result<Self, &'static str> {
        let p = sk.pos(canto);
        let (Some(a), Some(b)) = (Lado::de(sk, curvas[0], canto), Lado::de(sk, curvas[1], canto)) else { return Err(crate::sketch_canto::NAO_E_CANTO) };
        let k = vetorial(a.saida(p), b.saida(p));
        if k.abs() < 1e-3 {
            return Err(JA_TANGENTES);
        }
        Ok(Geo { p, lados: [a, b], dentro: k.signum() })
    }

    /// Cabe quando os dois pontos ficam depois do canto e sobra pelo menos um décimo de cada lado.
    fn cabe(&self, t: [P; 2], fracao: f64) -> bool {
        (0..2).all(|i| {
            let s = self.lados[i].andar(self.p, t[i]);
            s > 1e-9 && s <= fracao * self.lados[i].comprimento()
        })
    }

    /// Centro do filete de raio `r` e os pontos em que ele toca os lados.
    fn filete(&self, r: f64) -> Option<(P, [P; 2])> {
        // normal para dentro em cada lado, no canto
        let normal = |i: usize| {
            let (u, k) = (self.lados[i].saida(self.p), if i == 0 { self.dentro } else { -self.dentro });
            [-u[1] * k, u[0] * k]
        };
        // paralela do lado: dois pontos de uma reta, ou centro e raio
        let paralela = |i: usize| {
            let n = normal(i);
            match self.lados[i] {
                Lado::Reta { u, .. } => {
                    let a = [self.p[0] + n[0] * r, self.p[1] + n[1] * r];
                    Some(Err((a, [a[0] + u[0], a[1] + u[1]])))
                }
                Lado::Arco { c, r: raio, .. } => {
                    let novo = if escalar(n, menos(c, self.p)) > 0. { raio - r } else { raio + r };
                    (novo > 1e-9).then_some(Ok((c, novo)))
                }
            }
        };
        let cruz = match (paralela(0)?, paralela(1)?) {
            (Ok((c, a)), Ok((d, b))) => circulo_circulo(c, a, d, b),
            (Ok((c, k)), Err((a, b))) | (Err((a, b)), Ok((c, k))) => reta_circulo(a, b, c, k),
            // duas linhas têm caminho próprio, em `sketch_canto`
            (Err(_), Err(_)) => return None,
        };
        // crescendo o raio a partir de zero, o centro sai do canto: vale o cruzamento mais perto dele
        let o = cruz.into_iter().min_by(|a, b| d2(*a, self.p).total_cmp(&d2(*b, self.p)))?;
        let toque = |i: usize| match self.lados[i] {
            Lado::Reta { u, .. } => {
                let s = escalar(menos(o, self.p), u);
                [self.p[0] + u[0] * s, self.p[1] + u[1] * s]
            }
            Lado::Arco { c, r: raio, .. } => {
                let l = d2(o, c).max(1e-12);
                [c[0] + (o[0] - c[0]) * raio / l, c[1] + (o[1] - c[1]) * raio / l]
            }
        };
        Some((o, [toque(0), toque(1)]))
    }

    /// Pontas do corte do chanfro, com a primeira a `d` do canto.
    fn corte(&self, d: f64, pedido: &Pedido) -> Option<[P; 2]> {
        let a = self.lados[0].a_distancia(self.p, d)?;
        let b = match pedido.modo {
            ModoChanfro::Iguais => self.lados[1].a_distancia(self.p, d)?,
            ModoChanfro::DuasDistancias => self.lados[1].a_distancia(self.p, pedido.segundo.filter(|t| *t > 0.).unwrap_or(d))?,
            ModoChanfro::DistanciaAngulo => {
                // do começo do corte para o canto, girado do ângulo pedido para dentro
                let v = menos(self.p, a);
                let (sn, cs) = (-self.dentro * pedido.angulo.to_radians()).sin_cos();
                let w = [v[0] * cs - v[1] * sn, v[0] * sn + v[1] * cs];
                let fim = [a[0] + w[0], a[1] + w[1]];
                let cruz = match self.lados[1] {
                    Lado::Reta { u, .. } => {
                        let k = vetorial(w, u);
                        if k.abs() < 1e-12 {
                            return None;
                        }
                        let s = vetorial(w, menos(a, self.p)) / k;
                        vec![[self.p[0] + u[0] * s, self.p[1] + u[1] * s]]
                    }
                    Lado::Arco { c, r, .. } => reta_circulo(a, fim, c, r),
                };
                // só o que está à frente do corte
                cruz.into_iter().filter(|q| escalar(menos(*q, a), w) > 1e-9).min_by(|x, y| self.lados[1].andar(self.p, *x).total_cmp(&self.lados[1].andar(self.p, *y)))?
            }
        };
        Some([a, b])
    }
}

/// O valor pedido se couber; senão, o maior que cabe. `serve` responde por um valor.
fn que_cabe(quer: f64, serve: impl Fn(f64) -> bool) -> Option<f64> {
    if serve(quer) {
        return Some(quer);
    }
    let (mut a, mut b) = (0., quer);
    for _ in 0..60 {
        let m = (a + b) / 2.;
        if serve(m) {
            a = m;
        } else {
            b = m;
        }
    }
    (a > 1e-9).then_some(a)
}

/// O canto já é liso: as duas curvas saem dele na mesma direção.
pub(crate) fn tangentes(sk: &SketchData, canto: Id, curvas: [Id; 2]) -> bool {
    matches!(Geo::de(sk, canto, curvas), Err(JA_TANGENTES))
}

/// O que as contas entregam ao `sketch_canto`, que cria a geometria e as restrições.
pub(crate) struct Resultado {
    /// ponta nova de cada lado, na ordem das curvas
    pub pontas: [P; 2],
    /// raio do filete ou primeira distância do chanfro
    pub medida: f64,
    /// centro do filete
    pub centro: P,
    /// o arco do filete vai da primeira ponta à segunda no sentido anti-horário
    pub anti_horario: bool,
}

pub(crate) fn filete(sk: &SketchData, canto: Id, curvas: [Id; 2], pedido: &Pedido) -> Result<Resultado, &'static str> {
    let g = Geo::de(sk, canto, curvas)?;
    let menor = g.lados[0].comprimento().min(g.lados[1].comprimento());
    let serve = |r: f64, fracao: f64| g.filete(r).is_some_and(|(_, t)| g.cabe(t, fracao));
    let r = match pedido.valor.filter(|r| *r > 0.) {
        Some(r) => que_cabe(r, |r| serve(r, 0.9)),
        // sem valor: o que recua até três décimos do lado menor
        None => que_cabe(menor, |r| serve(r, 0.3)),
    }
    .ok_or(NAO_CABE)?;
    let (centro, pontas) = g.filete(r).ok_or(NAO_CABE)?;
    Ok(Resultado { pontas, medida: r, centro, anti_horario: g.dentro < 0. })
}

pub(crate) fn chanfro(sk: &SketchData, canto: Id, curvas: [Id; 2], pedido: &Pedido) -> Result<Resultado, &'static str> {
    let g = Geo::de(sk, canto, curvas)?;
    if pedido.modo == ModoChanfro::DistanciaAngulo && !(0.1..179.9).contains(&pedido.angulo) {
        return Err("esse ângulo não fecha o corte neste canto");
    }
    let menor = g.lados[0].comprimento().min(g.lados[1].comprimento());
    let quer = pedido.valor.filter(|d| *d > 0.).unwrap_or(0.3 * menor);
    let d = que_cabe(quer, |d| g.corte(d, pedido).is_some_and(|t| g.cabe(t, 0.9))).ok_or(match pedido.modo {
        ModoChanfro::DistanciaAngulo => "esse ângulo não fecha o corte neste canto",
        _ => NAO_CABE,
    })?;
    let pontas = g.corte(d, pedido).ok_or(NAO_CABE)?;
    Ok(Resultado { pontas, medida: d, centro: g.p, anti_horario: true })
}

/// Medida das cotas do chanfro: distância do canto a cada ponta.
pub(crate) fn recuos(r: &Resultado, canto: P) -> [f64; 2] {
    r.pontas.map(|t| d2(t, canto))
}

#[cfg(test)]
#[path = "sketch_canto_arco_testes.rs"]
mod testes;
