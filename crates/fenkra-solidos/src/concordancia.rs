// SPDX-License-Identifier: LGPL-2.1-or-later
//! Concordância entre duas bordas (B290, B499).
//!
//! Em estações ao longo das bordas nasce uma curva de Bézier que sai de cada lado com a condição pedida
//! para aquele lado: posição (G0), tangente do apoio (G1) ou tangente e curvatura do apoio (G2). Depois as
//! estações são interpoladas pelos polos (`bspline_grade::interpolar`), e não pelos pontos: a primeira
//! fileira de polos fora da borda carrega a tangente, então a face sai tangente ao apoio na borda inteira.
//! Antes a face passava por pontos das seções e o aproximador do kernel decidia a tangente da ponta, com
//! erro de até um grau.

use super::*;
use fenkra_core::bspline_grade::interpolar;
use fenkra_core::ConcordanciaMais;
use geo3d::{add, cross, dist, dot, hermite_polos, mul, sub, unit};

/// Estações ao longo das bordas.
const N: usize = 33;

/// O que um lado impõe em cada estação: a direção de saída e, com G2, a normal e a curvatura do apoio.
struct Lado {
    dir: Vec<V3>,
    curva: Vec<V3>,
}

fn e_fechada(c: &Curve3) -> bool {
    c.closed || dist(c.start(), c.end()) < 1e-6
}

fn estacoes(c: &Curve3, inicio: f64, volta: bool) -> Vec<V3> {
    (0..N)
        .map(|i| {
            let t = i as f64 / (N - 1) as f64;
            let t = if volta { 1. - t } else { t };
            let t = if inicio == 0. { t } else { (t + inicio).rem_euclid(1.) };
            c.at_ratio(t).0
        })
        .collect()
}

/// Tangente da borda na estação `i`.
fn tangente(v: &[V3], i: usize, fechada: bool) -> V3 {
    let (a, b) = match (i, fechada) {
        (0, true) => (N - 2, 1),
        (i, true) if i == N - 1 => (N - 2, 1),
        _ => (i.saturating_sub(1), (i + 1).min(N - 1)),
    };
    unit(sub(v[b], v[a])).unwrap_or([1., 0., 0.])
}

/// Curvatura normal do apoio em `p` na direção `w`, medida para dentro da superfície. Onde o apoio acaba
/// antes da medida, vale zero.
fn curvatura(sh: &Shape, p: V3, w: V3, n: V3, passo: f64) -> f64 {
    let em = |h: f64| -> Option<f64> {
        let d = sub(sh.surface_near(sub(p, mul(w, h))).ok()?.0, p);
        (-dot(d, w) > 0.5 * h).then(|| 2. * dot(d, n) / dot(d, d))
    };
    match (em(passo), em(2. * passo)) {
        // o termo linear do erro some combinando os dois passos
        (Some(a), Some(b)) => 2. * a - b,
        (Some(a), None) => a,
        _ => 0.,
    }
}

/// Direções que saem da borda `v`, no plano tangente do apoio, para o lado de `alvo`.
fn lado(sh: Option<&Shape>, v: &[V3], alvo: &[V3], cont: Continuity, fechada: bool) -> Result<Lado, String> {
    let reta = |i: usize| unit(sub(alvo[i], v[i])).unwrap_or([1., 0., 0.]);
    let Some(sh) = sh.filter(|_| cont != Continuity::G0) else {
        return Ok(Lado { dir: (0..N).map(reta).collect(), curva: vec![[0.; 3]; N] });
    };
    let (mut dir, mut normais) = (Vec::with_capacity(N), Vec::with_capacity(N));
    for i in 0..N {
        let (_, n) = sh.surface_near(v[i]).map_err(|x| x.0)?;
        dir.push(unit(cross(n, tangente(v, i, fechada))).ok_or("borda tangente à normal")?);
        normais.push(n);
    }
    // o sentido é decidido onde não há dúvida (a estação mais alinhada com a outra borda) e segue pelas
    // vizinhas: decidir ponto a ponto dobrava a face quando a ponte era quase perpendicular ao apoio
    let alinhada = |i: usize| dot(dir[i], reta(i));
    let forte = (0..N).max_by(|a, b| alinhada(*a).abs().total_cmp(&alinhada(*b).abs())).unwrap_or(0);
    if alinhada(forte) < 0. {
        dir[forte] = mul(dir[forte], -1.);
    }
    for i in forte + 1..N {
        if dot(dir[i], dir[i - 1]) < 0. {
            dir[i] = mul(dir[i], -1.);
        }
    }
    for i in (0..forte).rev() {
        if dot(dir[i], dir[i + 1]) < 0. {
            dir[i] = mul(dir[i], -1.);
        }
    }
    let curva = (0..N)
        .map(|i| {
            if matches!(cont, Continuity::G2 | Continuity::G3) {
                let passo = (dist(v[i], alvo[i]) * 0.05).clamp(0.05, 5.);
                mul(normais[i], curvatura(sh, v[i], dir[i], normais[i], passo))
            } else {
                [0.; 3]
            }
        })
        .collect();
    Ok(Lado { dir, curva })
}

impl Ctx<'_> {
    /// Concordância entre duas bordas, com a continuidade e a tensão de cada lado.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn blend(&self, id: Id, a: &CurveRef, sa: Option<&SurfRef>, b: &CurveRef, sb: Option<&SurfRef>, cont: Continuity, mais: &ConcordanciaMais, tensoes: [f64; 2], d: u32) -> Result<Shape, String> {
        let conts = [cont, mais.cont2.unwrap_or(cont)];
        for (k, t) in tensoes.iter().enumerate() {
            if conts[k] != Continuity::G0 && *t < 1e-6 {
                return Err(format!("a tensão {} precisa ser maior que zero", k + 1));
            }
        }
        let (ca, cb) = (self.curve(a, d)?, self.curve(b, d)?);
        let (fa, fb) = (e_fechada(&ca), e_fechada(&cb));
        if fa != fb {
            return Err("uma borda é fechada e a outra é aberta: escolha duas abertas ou duas fechadas".into());
        }
        let deslize = if mais.inicio2.trim().is_empty() { 0. } else { ev(&mais.inicio2, &self.vars, "ponto de fechamento")? / 100. };
        if deslize != 0. && !fb {
            return Err("o ponto de fechamento só vale para bordas fechadas: volte a 0".into());
        }
        let pa = estacoes(&ca, 0., false);
        let pb = if fb {
            // começa no ponto mais perto do começo da borda 1 e roda no mesmo sentido dela
            let ini = cb.nearest(pa[0]).0 / cb.length().max(1e-9) + deslize;
            let ini = if ini.abs() < 1e-9 || (ini - 1.).abs() < 1e-9 { 0. } else { ini };
            let soma = |v: &[V3]| v.iter().zip(&pa).map(|(x, y)| dist(*x, *y)).sum::<f64>();
            let (ida, volta) = (estacoes(&cb, ini, false), estacoes(&cb, ini, true));
            if (soma(&volta) < soma(&ida)) != mais.inverter {
                volta
            } else {
                ida
            }
        } else {
            let ida = estacoes(&cb, 0., false);
            let torcida = dist(pa[0], ida[0]) + dist(pa[N - 1], ida[N - 1]) > dist(pa[0], ida[N - 1]) + dist(pa[N - 1], ida[0]);
            if torcida != mais.inverter {
                estacoes(&cb, 0., true)
            } else {
                ida
            }
        };
        let corda: Vec<f64> = (0..N).map(|i| dist(pa[i], pb[i])).collect();
        if corda.iter().any(|c| *c < 1e-6) {
            return Err("as bordas se tocam — a concordância precisa de afastamento".into());
        }
        let forma = |s: Option<&SurfRef>| s.map(|s| self.cut_shape(s, d)).transpose();
        let (sha, shb) = (forma(sa)?, forma(sb)?);
        let (la, lb) = (lado(sha.as_ref(), &pa, &pb, conts[0], fa)?, lado(shb.as_ref(), &pb, &pa, conts[1], fb)?);
        let m = N / 2;
        self.notes.borrow_mut().entry(id).or_default().tensoes = vec![(pa[m], la.dir[m], corda[m]), (pb[m], lb.dir[m], corda[m])];
        if conts == [Continuity::G0; 2] {
            let retas: Vec<Vec<V3>> = pa.iter().zip(&pb).map(|(x, y)| vec![*x, *y]).collect();
            return Shape::loft_surface(&retas, true, false, None).map_err(|x| x.0);
        }
        let curvo = |c: Continuity| matches!(c, Continuity::G2 | Continuity::G3);
        let quintica = conts.iter().any(|c| curvo(*c));
        // no lado G0 a tensão não aparece no painel: a saída vai reta, do tamanho da corda
        let forca = |k: usize, i: usize| corda[i] * if conts[k] == Continuity::G0 { 1. } else { tensoes[k] };
        let secoes: Vec<Vec<V3>> = (0..N)
            .map(|i| {
                let (ta, tb) = (forca(0, i), forca(1, i));
                let (da, db) = (mul(la.dir[i], ta), mul(lb.dir[i], -tb));
                let vao = sub(pb[i], pa[i]);
                // o lado sem curvatura pedida fica com a da cúbica, que é a saída mais solta
                let aa = if curvo(conts[0]) { mul(la.curva[i], ta * ta) } else { sub(mul(vao, 6.), add(mul(da, 4.), mul(db, 2.))) };
                let ab = if curvo(conts[1]) { mul(lb.curva[i], tb * tb) } else { sub(add(mul(da, 2.), mul(db, 4.)), mul(vao, 6.)) };
                hermite_polos(pa[i], da, aa, pb[i], db, ab, quintica)
            })
            .collect();
        // seções em u e estações em v, como as outras superfícies por seções: a normal fica do mesmo lado
        let f = interpolar(&secoes).ok_or("as bordas não dão estações que cheguem para a face")?.transposta();
        Shape::bspline_face(&f.polos, f.n, f.grau, &f.nos[0], &f.nos[1]).map_err(|x| x.0)
    }
}
