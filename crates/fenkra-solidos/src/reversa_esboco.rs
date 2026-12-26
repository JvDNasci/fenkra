// SPDX-License-Identifier: LGPL-2.1-or-later
//! Seção da malha para o esboço (B158): o corte por um plano vira retas, arcos, círculos ou uma curva
//! pelos pontos, dentro de uma tolerância, com o desvio medido.

use crate::geo3d::V3;
use crate::malha_primitivas::circulo2d;
use fenkra_core::sketch::{Curve, SketchData};
use fenkra_core::{Document, FeatureKind, Id, PlaneRef, Sketch};
use fenkra_kernel::Frame;
use fenkra_malha::{secao, Malha};

type P2 = [f64; 2];

/// Maior volta de um lado do corte que ainda se lê como arco, em graus: um sextavado tem 60.
const LADO_DO_ARCO: f64 = 40.;
/// Linha com mais trechos que isto não é feita de retas e arcos.
const TRECHOS: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Forma {
    /// ponto e direção
    Reta(P2, P2),
    Arco(P2, f64),
}

#[derive(Clone, Copy, Debug)]
struct Trecho {
    forma: Forma,
    de: usize,
    ate: usize,
}

fn d2(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn vetorial(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn erro(f: &Forma, p: P2) -> f64 {
    match f {
        Forma::Reta(o, d) => vetorial(*d, [p[0] - o[0], p[1] - o[1]]).abs(),
        Forma::Arco(c, r) => (d2(p, *c) - r).abs(),
    }
}

fn reta(p: &[P2]) -> Forma {
    let n = p.len() as f64;
    let o = p.iter().fold([0.; 2], |s, q| [s[0] + q[0] / n, s[1] + q[1] / n]);
    let (mut xx, mut xy, mut yy) = (0., 0., 0.);
    for q in p {
        let (x, y) = (q[0] - o[0], q[1] - o[1]);
        xx += x * x;
        xy += x * y;
        yy += y * y;
    }
    let (s, c) = (0.5 * (2. * xy).atan2(xx - yy)).sin_cos();
    // no sentido do percurso
    let k = if (p[p.len() - 1][0] - p[0][0]) * c + (p[p.len() - 1][1] - p[0][1]) * s < 0. { -1. } else { 1. };
    Forma::Reta(o, [k * c, k * s])
}

fn arco(p: &[P2]) -> Option<Forma> {
    if p.len() < 5 {
        return None;
    }
    let o = p[0];
    let q: Vec<P2> = p.iter().map(|a| [a[0] - o[0], a[1] - o[1]]).collect();
    let (c, r) = circulo2d(&q)?;
    let f = Forma::Arco([c[0] + o[0], c[1] + o[1]], r);
    // lado comprido demais é aresta de polígono, não corda de arco
    let corda = 2. * r * (LADO_DO_ARCO / 2.).to_radians().sin();
    p.windows(2).all(|w| d2(w[0], w[1]) <= corda).then_some(f)
}

fn serve(f: &Forma, p: &[P2], tol: f64) -> bool {
    p.iter().all(|q| erro(f, *q) <= tol)
}

/// Até onde uma forma aguenta a partir de `i`.
fn alcance(p: &[P2], i: usize, minimo: usize, tol: f64, f: impl Fn(&[P2]) -> Option<Forma>) -> Option<(usize, Forma)> {
    let mut melhor = None;
    for j in i + minimo..p.len() {
        match f(&p[i..=j]).filter(|x| serve(x, &p[i..=j], tol)) {
            Some(x) => melhor = Some((j, x)),
            None => break,
        }
    }
    melhor
}

fn cruzar(a: (P2, P2), b: (P2, P2)) -> Option<P2> {
    let k = vetorial(a.1, b.1);
    (k.abs() > 0.05).then(|| {
        let t = vetorial([b.0[0] - a.0[0], b.0[1] - a.0[1]], b.1) / k;
        [a.0[0] + t * a.1[0], a.0[1] + t * a.1[1]]
    })
}

/// Pontos que bastam para a linha não sair da tolerância.
fn simplificar(p: &[P2], tol: f64) -> Vec<P2> {
    let mut fica = vec![false; p.len()];
    fica[0] = true;
    fica[p.len() - 1] = true;
    let mut pilha = vec![(0, p.len() - 1)];
    while let Some((i, j)) = pilha.pop() {
        if j <= i + 1 {
            continue;
        }
        let (a, b) = (p[i], p[j]);
        let c = d2(a, b);
        let dist = |q: P2| if c < 1e-12 { d2(q, a) } else { vetorial([b[0] - a[0], b[1] - a[1]], [q[0] - a[0], q[1] - a[1]]).abs() / c };
        let Some(k) = (i + 1..j).max_by(|x, y| dist(p[*x]).total_cmp(&dist(p[*y]))) else { continue };
        if dist(p[k]) > tol {
            fica[k] = true;
            pilha.push((i, k));
            pilha.push((k, j));
        }
    }
    p.iter().zip(&fica).filter(|x| *x.1).map(|x| *x.0).collect()
}

/// O que a seção virou.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Resumo {
    pub linhas: usize,
    pub retas: usize,
    pub arcos: usize,
    pub circulos: usize,
    pub curvas: usize,
    /// contornos que ficaram abertos
    pub abertas: usize,
    /// maior distância entre os pontos do corte e as curvas do esboço, em mm; na curva pelos pontos é a
    /// tolerância usada para escolher os pontos
    pub maximo: f64,
}

/// Separa a linha em trechos de reta e arco. `None` quando ela não é feita disso.
fn trechos(p: &[P2], tol: f64) -> Option<Vec<Trecho>> {
    let mut v: Vec<Trecho> = vec![];
    let mut i = 0;
    while i + 1 < p.len() {
        let (jr, r) = alcance(p, i, 1, tol, |q| Some(reta(q)))?;
        // o arco só vale quando vai bem mais longe que a reta
        let a = alcance(p, i, 4, tol, arco).filter(|(ja, _)| (ja - i) * 2 >= (jr - i) * 3);
        let (j, forma) = a.unwrap_or((jr, r));
        v.push(Trecho { forma, de: i, ate: j });
        i = j;
        if v.len() > TRECHOS {
            return None;
        }
    }
    Some(v)
}

/// Contorno sem retas nem arcos: uma curva pelos pontos que bastam. A fechada vai em duas curvas com as
/// pontas em comum.
fn organica(s: &mut SketchData, al: &mut impl FnMut() -> Id, p: &[P2], fechada: bool, tol: f64, r: &mut Resumo) {
    let q = simplificar(p, tol);
    let quantos = if fechada { q.len() - 1 } else { q.len() };
    let mut ids: Vec<Id> = q[..quantos].iter().map(|a| s.add_point(al, a[0], a[1])).collect();
    if fechada {
        ids.push(ids[0]);
    }
    let meio = if fechada && ids.len() > 4 { ids.len() / 2 } else { ids.len() - 1 };
    for parte in [&ids[..=meio], &ids[meio..]] {
        match parte {
            [] | [_] => {}
            [a, b] => {
                s.add_curve(al, Curve::Line { a: *a, b: *b }, false);
                r.retas += 1;
            }
            _ => {
                s.add_curve(al, Curve::Spline { pts: parte.to_vec() }, false);
                r.curvas += 1;
            }
        }
    }
    r.maximo = r.maximo.max(tol);
}

/// Desenha uma linha do corte no esboço.
fn desenhar(s: &mut SketchData, al: &mut impl FnMut() -> Id, linha: &[P2], fechada: bool, tol: f64, r: &mut Resumo) {
    r.linhas += 1;
    r.abertas += usize::from(!fechada);
    if fechada && linha.len() >= 8 {
        let mut volta = linha.to_vec();
        volta.push(linha[0]);
        if let Some(f @ Forma::Arco(c, raio)) = arco(&volta).filter(|f| serve(f, linha, tol)) {
            let c = s.add_point(al, c[0], c[1]);
            s.add_curve(al, Curve::Circle { c, r: raio }, false);
            r.circulos += 1;
            r.maximo = linha.iter().map(|q| erro(&f, *q)).fold(r.maximo, f64::max);
            return;
        }
    }
    // o corte perto de um vértice faz pontos quase repetidos, que só atrapalham
    let mut p: Vec<P2> = vec![linha[0]];
    for q in &linha[1..] {
        if d2(*q, p[p.len() - 1]) > 0.5 * tol {
            p.push(*q);
        }
    }
    if p.len() < 3 {
        p = linha.to_vec();
    }
    if fechada {
        // começa na quina mais viva
        let n = p.len();
        let virada = |i: usize| {
            let (a, b, c) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
            vetorial(u, v).atan2(u[0] * v[0] + u[1] * v[1]).abs()
        };
        let k = (0..n).max_by(|a, b| virada(*a).total_cmp(&virada(*b))).unwrap_or(0);
        p.rotate_left(k);
        p.push(p[0]);
    }
    let mut ts = trechos(&p, tol);
    // o último trecho começa numa quina de verdade: recomeçar dali não parte um lado em dois
    if let Some(k) = ts.as_ref().filter(|t| fechada && t.len() > 1).map(|t| t[t.len() - 1].de) {
        p.pop();
        p.rotate_left(k);
        p.push(p[0]);
        ts = trechos(&p, tol);
    }
    let ts = ts.filter(|t| (t.len() <= 8 || t.len() * 3 <= p.len()) && !(fechada && t.len() == 1));
    let Some(mut ts) = ts else {
        organica(s, al, &p, fechada, tol, r);
        return;
    };
    // canto comido pelo ruído: um lado só entre duas retas que se cruzam ali perto
    let mut i = 1;
    while i + 1 < ts.len() {
        let (a, t, b) = (ts[i - 1], ts[i], ts[i + 1]);
        if let (true, Forma::Reta(o1, d1), Forma::Reta(o2, d2_)) = (t.ate - t.de == 1, a.forma, b.forma) {
            let lado = d2(p[t.de], p[t.ate]);
            if lado < 0.2 * d2(p[a.de], p[a.ate]).min(d2(p[b.de], p[b.ate])) && cruzar((o1, d1), (o2, d2_)).is_some_and(|x| d2(x, p[t.de]) <= 3. * lado) {
                ts.remove(i);
                continue;
            }
        }
        i += 1;
    }
    // emendas: duas retas se encontram no cruzamento delas; o resto, no ponto do corte
    let emenda = |a: &Trecho, b: &Trecho, onde: P2| -> P2 {
        let passo = d2(p[a.ate - 1], p[a.ate]).max(5. * tol);
        match (a.forma, b.forma) {
            (Forma::Reta(o1, d1), Forma::Reta(o2, d2_)) => cruzar((o1, d1), (o2, d2_)).filter(|x| d2(*x, onde) <= 3. * passo).unwrap_or(onde),
            (Forma::Reta(o, d), _) | (_, Forma::Reta(o, d)) => {
                let t = (onde[0] - o[0]) * d[0] + (onde[1] - o[1]) * d[1];
                [o[0] + t * d[0], o[1] + t * d[1]]
            }
            _ => onde,
        }
    };
    let n = ts.len();
    let mut juntas: Vec<P2> = vec![];
    for (k, t) in ts.iter().enumerate() {
        juntas.push(match k {
            0 if fechada && n > 1 => emenda(&ts[n - 1], t, p[0]),
            0 => p[0],
            _ => emenda(&ts[k - 1], t, p[t.de]),
        });
    }
    let mut ids: Vec<Id> = juntas.iter().map(|q| s.add_point(al, q[0], q[1])).collect();
    if fechada && n > 1 {
        ids.push(ids[0]);
        juntas.push(juntas[0]);
    } else {
        let q = p[p.len() - 1];
        juntas.push(q);
        ids.push(s.add_point(al, q[0], q[1]));
    }
    for (k, t) in ts.iter().enumerate() {
        let (a, b) = (juntas[k], juntas[k + 1]);
        let corda = d2(a, b);
        let usados = &p[t.de..=t.ate];
        let f = match t.forma {
            Forma::Arco(c, _) if corda > 1e-9 => {
                // o centro vai para a mediatriz das pontas: os dois raios ficam iguais
                let (m, u) = ([(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.], [(b[0] - a[0]) / corda, (b[1] - a[1]) / corda]);
                let t0 = (c[0] - m[0]) * u[0] + (c[1] - m[1]) * u[1];
                let c = [c[0] - t0 * u[0], c[1] - t0 * u[1]];
                let giro: f64 = usados.windows(2).map(|w| vetorial([w[0][0] - c[0], w[0][1] - c[1]], [w[1][0] - c[0], w[1][1] - c[1]])).sum();
                let ic = s.add_point(al, c[0], c[1]);
                let (i0, i1) = if giro > 0. { (ids[k], ids[k + 1]) } else { (ids[k + 1], ids[k]) };
                s.add_curve(al, Curve::Arc { c: ic, s: i0, e: i1 }, false);
                r.arcos += 1;
                Forma::Arco(c, d2(c, a))
            }
            _ => {
                s.add_curve(al, Curve::Line { a: ids[k], b: ids[k + 1] }, false);
                r.retas += 1;
                Forma::Reta(a, [(b[0] - a[0]) / corda.max(1e-12), (b[1] - a[1]) / corda.max(1e-12)])
            }
        };
        r.maximo = usados.iter().map(|q| erro(&f, *q)).fold(r.maximo, f64::max);
    }
}

/// Corta a malha pelo plano e cria o esboço nele. `quadro` é o plano já resolvido, no mesmo sistema da
/// malha. Devolve o comando do esboço e o que saiu.
pub fn secao_para_esboco(doc: &mut Document, m: &Malha, plano: PlaneRef, quadro: &Frame, tol: f64) -> Result<(Id, Resumo), String> {
    if !(tol > 0. && tol.is_finite()) {
        return Err("a tolerância da seção precisa ser maior que zero".into());
    }
    let linhas = secao::cortar(m, quadro.origin, quadro.normal).map_err(|e| e.to_string())?;
    let (x, y) = (quadro.x, quadro.y());
    let uv = |p: &V3| -> P2 {
        let d = [0, 1, 2].map(|i| p[i] - quadro.origin[i]);
        [d[0] * x[0] + d[1] * x[1] + d[2] * x[2], d[0] * y[0] + d[1] * y[1] + d[2] * y[2]]
    };
    let mut data = SketchData::default();
    let mut r = Resumo::default();
    {
        let mut al = || doc.alloc();
        for l in &linhas {
            let p: Vec<P2> = l.pts.iter().map(uv).collect();
            // corte que só raspa a malha deixa migalhas menores que a tolerância
            let (lo, hi) = p.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(a, b), q| ([a[0].min(q[0]), a[1].min(q[1])], [b[0].max(q[0]), b[1].max(q[1])]));
            if d2(lo, hi) > 2. * tol {
                desenhar(&mut data, &mut al, &p, l.fechada, tol, &mut r);
            }
        }
    }
    if r.linhas == 0 {
        return Err("a seção é menor que a tolerância: diminua a tolerância".into());
    }
    Ok((doc.add_feature(FeatureKind::Sketch(Sketch { plane: plano, data })), r))
}
