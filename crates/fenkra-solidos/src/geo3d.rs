// SPDX-License-Identifier: LGPL-2.1-or-later
//! Geometria 3D de referência: pontos, curvas (como polilinhas densas, com dados analíticos
//! quando existem) e planos construídos a partir deles. Tudo em Rust, sem o kernel.

pub use fenkra_kernel::cross;
pub use fenkra_kernel::{Curva3, Trecho3};
use fenkra_core::spline::Hermite;
use fenkra_kernel::Frame;
use std::f64::consts::{PI, TAU};

pub type V3 = [f64; 3];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn mul(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}
pub fn dist(a: V3, b: V3) -> f64 {
    norm(sub(a, b))
}
pub fn lerp(a: V3, b: V3, t: f64) -> V3 {
    add(a, mul(sub(b, a), t))
}
pub fn unit(a: V3) -> Option<V3> {
    let n = norm(a);
    (n > 1e-12).then(|| mul(a, 1. / n))
}
/// Gira `v` em torno do eixo unitário `k` (Rodrigues).
pub fn rotate(v: V3, k: V3, a: f64) -> V3 {
    let (c, s) = (a.cos(), a.sin());
    let kv = cross(k, v);
    let kd = dot(k, v);
    [0, 1, 2].map(|i| v[i] * c + kv[i] * s + k[i] * kd * (1. - c))
}

/// Direção perpendicular qualquer (estável).
pub fn any_perp(n: V3) -> V3 {
    let h = if n[0].abs() < 0.9 { [1., 0., 0.] } else { [0., 1., 0.] };
    unit(sub(h, mul(n, dot(h, n)))).unwrap_or([0., 1., 0.])
}

/// Sistema do plano a partir da origem e da normal; o X segue `hint` projetado no plano.
pub fn frame_from(origin: V3, normal: V3, hint: Option<V3>) -> Result<Frame, String> {
    let n = unit(normal).ok_or("normal nula: os elementos não definem um plano")?;
    let x = hint.and_then(|h| unit(sub(h, mul(n, dot(h, n))))).unwrap_or_else(|| {
        // X global quando possível (planos "de pé" usam o X da Origem como as vistas)
        let gx = [1., 0., 0.];
        unit(sub(gx, mul(n, dot(gx, n)))).unwrap_or_else(|| any_perp(n))
    });
    Ok(Frame { origin, x, normal: n })
}

/// Curva avaliada. B559: `exata` é a geometria de verdade (reta, arco, círculo, B-spline, spline pelos
/// pontos, aresta do modelo) e é ela que vai ao kernel; `pts` é a polilinha densa para desenhar, medir
/// e escolher. Curva sem forma exata conhecida (`exata = None`) vai ao kernel como polilinha.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve3 {
    pub pts: Vec<V3>,
    pub closed: bool,
    /// (centro, normal, raio) quando a curva é um círculo/arco
    pub circle: Option<(V3, V3, f64)>,
    /// geometria exata (B559)
    pub exata: Option<Curva3>,
}

impl Curve3 {
    pub fn poly(pts: Vec<V3>, closed: bool) -> Result<Curve3, String> {
        if pts.len() < 2 {
            return Err("curva com menos de dois pontos".into());
        }
        let mut pts = pts;
        if closed && dist(pts[0], *pts.last().unwrap()) > 1e-9 {
            pts.push(pts[0]);
        }
        Ok(Curve3 { pts, closed, circle: None, exata: None })
    }
    pub fn line(a: V3, b: V3) -> Result<Curve3, String> {
        if dist(a, b) < 1e-9 {
            return Err("linha de comprimento zero (pontos coincidentes)".into());
        }
        Ok(Curve3::poly(vec![a, b], false)?.com_exata(Curva3(vec![Trecho3::Reta(a, b)])))
    }
    /// Polilinha de retas de verdade: cada vértice é um canto vivo (G0).
    pub fn retas(pts: Vec<V3>, closed: bool) -> Result<Curve3, String> {
        let c = Curve3::poly(pts, closed)?;
        let e = Curva3::retas(&c.pts);
        Ok(if e.vazia() { c } else { c.com_exata(e) })
    }
    /// A mesma curva com a geometria exata dada.
    pub fn com_exata(mut self, e: Curva3) -> Curve3 {
        self.exata = (!e.vazia()).then_some(e);
        self
    }
    /// O que vai ao kernel: a curva exata, ou a polilinha quando não há forma exata.
    pub fn kernel(&self) -> Curva3 {
        self.exata.clone().unwrap_or_else(|| Curva3::pontos(&self.pts))
    }
    /// A curva transformada (polilinha e curva exata juntas).
    pub fn transformada(&self, x: &fenkra_kernel::Xform) -> Curve3 {
        let f = |p: V3| fenkra_kernel::curva::xform_ponto(x, p);
        Curve3 {
            pts: self.pts.iter().map(|p| f(*p)).collect(),
            closed: self.closed,
            circle: self.circle.map(|(c, n, r)| {
                let c2 = f(c);
                let n2 = sub(f(add(c, n)), c2);
                (c2, unit(n2).unwrap_or(n), r * norm(n2))
            }),
            exata: self.exata.as_ref().map(|e| e.transformada(x)),
        }
    }
    /// Percorre ao contrário (polilinha e curva exata juntas).
    pub fn reverse(&mut self) {
        self.pts.reverse();
        if let Some(e) = &self.exata {
            self.exata = Some(e.invertida());
        }
    }
    pub fn start(&self) -> V3 {
        self.pts[0]
    }
    pub fn end(&self) -> V3 {
        *self.pts.last().unwrap()
    }
    pub fn length(&self) -> f64 {
        self.pts.windows(2).map(|w| dist(w[0], w[1])).sum()
    }
    pub fn is_straight(&self) -> bool {
        let (a, b) = (self.start(), self.end());
        let Some(d) = unit(sub(b, a)) else { return false };
        let tol = 1e-6 * self.length().max(1.);
        self.pts.iter().all(|p| norm(cross(sub(*p, a), d)) < tol)
    }
    /// Ponto e tangente unitária a uma distância `s` do início (limitada à curva).
    pub fn at_dist(&self, s: f64) -> (V3, V3) {
        let mut acc = 0.;
        let n = self.pts.len();
        for i in 0..n - 1 {
            let (a, b) = (self.pts[i], self.pts[i + 1]);
            let l = dist(a, b);
            if acc + l >= s || i == n - 2 {
                let t = if l > 1e-12 { ((s - acc) / l).clamp(0., 1.) } else { 0. };
                return (lerp(a, b, t), self.tangent_seg(i));
            }
            acc += l;
        }
        (self.end(), self.tangent_seg(n - 2))
    }
    fn tangent_seg(&self, i: usize) -> V3 {
        // média dos segmentos vizinhos suaviza a tangente da polilinha
        let d = |j: usize| unit(sub(self.pts[j + 1], self.pts[j])).unwrap_or([1., 0., 0.]);
        d(i)
    }
    pub fn at_ratio(&self, t: f64) -> (V3, V3) {
        self.at_dist(t * self.length())
    }
    /// Distância ao longo da curva do ponto mais próximo de `p`, e o ponto.
    pub fn nearest(&self, p: V3) -> (f64, V3) {
        let mut best = (f64::MAX, 0., self.start());
        let mut acc = 0.;
        for w in self.pts.windows(2) {
            let (a, b) = (w[0], w[1]);
            let ab = sub(b, a);
            let l2 = dot(ab, ab).max(1e-24);
            let t = (dot(sub(p, a), ab) / l2).clamp(0., 1.);
            let q = lerp(a, b, t);
            let d = dist(p, q);
            if d < best.0 {
                best = (d, acc + t * l2.sqrt(), q);
            }
            acc += l2.sqrt();
        }
        (best.1, best.2)
    }
    /// Tangente unitária na ponta, apontando para fora da curva.
    pub fn end_tangent(&self, at_end: bool) -> V3 {
        let n = self.pts.len();
        if at_end {
            unit(sub(self.pts[n - 1], self.pts[n - 2])).unwrap_or([1., 0., 0.])
        } else {
            unit(sub(self.pts[0], self.pts[1])).unwrap_or([1., 0., 0.])
        }
    }
    /// Tangente na ponta, para fora, corrigida para polilinha amostrada de curva lisa. A corda do
    /// último trecho de um arco desvia meio ângulo do trecho da tangente verdadeira (10° num arco
    /// de raio 5 da malha de tela, além da folga de 5° da cadeia tangente); extrapolar meio passo
    /// com o trecho anterior cancela esse erro, e na reta dá o mesmo que a corda.
    pub fn end_tangent_smooth(&self, at_end: bool) -> V3 {
        let n = self.pts.len();
        let t2 = self.end_tangent(at_end);
        if n < 3 || self.closed {
            return t2;
        }
        let (a, b) = if at_end { (self.pts[n - 3], self.pts[n - 2]) } else { (self.pts[2], self.pts[1]) };
        let Some(t1) = unit(sub(b, a)) else { return t2 };
        unit(sub(mul(t2, 1.5), mul(t1, 0.5))).unwrap_or(t2)
    }
    /// Vetor curvatura (d²p/ds²) aproximado na ponta.
    pub fn end_curvature(&self, at_end: bool) -> V3 {
        let n = self.pts.len();
        if n < 3 || self.circle.is_none() && self.is_straight() {
            return [0.; 3];
        }
        let (p0, p1, p2) = if at_end { (self.pts[n - 3], self.pts[n - 2], self.pts[n - 1]) } else { (self.pts[2], self.pts[1], self.pts[0]) };
        let (h1, h2) = (dist(p0, p1).max(1e-12), dist(p1, p2).max(1e-12));
        let d1 = mul(sub(p1, p0), 1. / h1);
        let d2 = mul(sub(p2, p1), 1. / h2);
        mul(sub(d2, d1), 2. / (h1 + h2))
    }
    /// Terceira derivada (d³p/ds³) aproximada na ponta, no sentido para fora da curva.
    pub fn end_jerk(&self, at_end: bool) -> V3 {
        let n = self.pts.len();
        if n < 4 || self.circle.is_none() && self.is_straight() {
            return [0.; 3];
        }
        let p: [V3; 4] = if at_end { [self.pts[n - 4], self.pts[n - 3], self.pts[n - 2], self.pts[n - 1]] } else { [self.pts[3], self.pts[2], self.pts[1], self.pts[0]] };
        let h = (dist(p[0], p[1]) + dist(p[1], p[2]) + dist(p[2], p[3])) / 3.;
        if h < 1e-12 {
            return [0.; 3];
        }
        [0, 1, 2].map(|k| (p[3][k] - 3. * p[2][k] + 3. * p[1][k] - p[0][k]) / (h * h * h))
    }
    /// Plano que contém a curva (ajuste), se ela for planar.
    pub fn plane(&self) -> Result<Frame, String> {
        if let Some((c, n, _)) = self.circle {
            return frame_from(c, n, Some(sub(self.start(), c)));
        }
        if self.is_straight() {
            return Err("a curva é reta: não define um plano sozinha".into());
        }
        let (f, dev) = fit_plane(&self.pts)?;
        let size = self.length().max(1.);
        if dev > 1e-4 * size + 1e-6 {
            return Err(format!("a curva não é planar (desvio {:.3} mm)", dev));
        }
        Ok(f)
    }
}

/// Plano de melhor ajuste (mínimos quadrados) e o maior desvio dos pontos.
pub fn fit_plane(pts: &[V3]) -> Result<(Frame, f64), String> {
    if pts.len() < 3 {
        return Err("são precisos pelo menos três pontos".into());
    }
    let n = pts.len() as f64;
    let c = mul(pts.iter().fold([0.; 3], |a, p| add(a, *p)), 1. / n);
    let mut m = [[0.; 3]; 3];
    for p in pts {
        let d = sub(*p, c);
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += d[i] * d[j];
            }
        }
    }
    let (vals, vecs) = jacobi(m);
    let mut idx = [0, 1, 2];
    idx.sort_by(|a, b| vals[*a].total_cmp(&vals[*b]));
    if vals[idx[1]] < 1e-12 {
        return Err("os pontos estão alinhados: não definem um plano".into());
    }
    let normal = [vecs[0][idx[0]], vecs[1][idx[0]], vecs[2][idx[0]]];
    let major = [vecs[0][idx[2]], vecs[1][idx[2]], vecs[2][idx[2]]];
    let f = frame_from(c, normal, Some(major))?;
    let dev = pts.iter().map(|p| dot(sub(*p, c), f.normal).abs()).fold(0., f64::max);
    Ok((f, dev))
}

/// Autovalores/autovetores de matriz simétrica 3×3 (Jacobi). Vetores nas colunas.
fn jacobi(mut a: [[f64; 3]; 3]) -> ([f64; 3], [[f64; 3]; 3]) {
    let mut v = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    for _ in 0..50 {
        let (mut p, mut q, mut big) = (0, 1, 0.);
        for i in 0..3 {
            for j in i + 1..3 {
                if a[i][j].abs() > big {
                    big = a[i][j].abs();
                    p = i;
                    q = j;
                }
            }
        }
        if big < 1e-15 {
            break;
        }
        let th = 0.5 * (2. * a[p][q]).atan2(a[q][q] - a[p][p]);
        let (c, s) = (th.cos(), th.sin());
        for k in 0..3 {
            let (akp, akq) = (a[k][p], a[k][q]);
            a[k][p] = c * akp - s * akq;
            a[k][q] = s * akp + c * akq;
        }
        for k in 0..3 {
            let (apk, aqk) = (a[p][k], a[q][k]);
            a[p][k] = c * apk - s * aqk;
            a[q][k] = s * apk + c * aqk;
        }
        for k in 0..3 {
            let (vkp, vkq) = (v[k][p], v[k][q]);
            v[k][p] = c * vkp - s * vkq;
            v[k][q] = s * vkp + c * vkq;
        }
    }
    ([a[0][0], a[1][1], a[2][2]], v)
}

/// Círculo pelos três pontos: (centro, normal, raio).
pub fn circle3(a: V3, b: V3, c: V3) -> Result<(V3, V3, f64), String> {
    let (ab, ac) = (sub(b, a), sub(c, a));
    let n = cross(ab, ac);
    let n2 = dot(n, n);
    if n2 < 1e-18 {
        return Err("os três pontos estão alinhados".into());
    }
    let t = add(mul(cross(n, ab), dot(ac, ac)), mul(cross(ac, n), dot(ab, ab)));
    let ctr = add(a, mul(t, 1. / (2. * n2)));
    Ok((ctr, unit(n).unwrap(), dist(ctr, a)))
}

/// Círculo que melhor descreve a polilinha (centro, normal, raio), se ela for circular.
pub fn fit_circle(c: &Curve3) -> Result<(V3, V3, f64), String> {
    if let Some(ci) = c.circle {
        return Ok(ci);
    }
    let n = c.pts.len();
    if n < 3 {
        return Err("a curva não é um círculo nem um arco".into());
    }
    let (ctr, nn, r) = circle3(c.pts[0], c.pts[n / 3], c.pts[(2 * n) / 3])?;
    let ok = c.pts.iter().all(|p| (dist(*p, ctr) - r).abs() < 1e-3 * r.max(1.));
    if !ok {
        return Err("a curva não é um círculo nem um arco".into());
    }
    Ok((ctr, nn, r))
}

/// Mesmo círculo a partir dos pontos de uma aresta; reta ou forma livre devolve `None`.
pub fn circle_fit(pts: &[V3]) -> Option<(V3, V3, f64)> {
    fit_circle(&Curve3::poly(pts.to_vec(), false).ok()?).ok()
}

/// Arco de `a0` a `a1` (rad) no plano (centro, x, y).
pub fn arc_pts(ctr: V3, x: V3, y: V3, r: f64, a0: f64, a1: f64) -> Vec<V3> {
    let n = (((a1 - a0).abs() / TAU) * 128.).ceil().max(8.) as usize;
    (0..=n)
        .map(|i| {
            let t = a0 + (a1 - a0) * i as f64 / n as f64;
            add(ctr, add(mul(x, r * t.cos()), mul(y, r * t.sin())))
        })
        .collect()
}

pub fn circle_curve(ctr: V3, f: &Frame, r: f64, a0: f64, a1: f64) -> Result<Curve3, String> {
    if r <= 0. {
        return Err("raio precisa ser positivo".into());
    }
    let full = (a1 - a0).abs() >= TAU - 1e-9;
    let pts = arc_pts(ctr, f.x, f.y(), r, a0, if full { a0 + TAU } else { a1 });
    let ponto = |t: f64| add(ctr, add(mul(f.x, r * t.cos()), mul(f.y(), r * t.sin())));
    let exata = if full {
        Trecho3::Circulo { centro: ctr, normal: f.normal, x: sub(ponto(a0), ctr), raio: r }
    } else {
        Trecho3::Arco(ponto(a0), ponto((a0 + a1) / 2.), ponto(a1))
    };
    let mut c = Curve3::poly(pts, full)?.com_exata(Curva3(vec![exata]));
    c.circle = Some((ctr, f.normal, r));
    Ok(c)
}

/// Círculo ou arco (do 1º ao 3º passando pelo 2º) por três pontos.
pub fn circle3_curve(a: V3, b: V3, c: V3, full: bool) -> Result<Curve3, String> {
    let (ctr, n, r) = circle3(a, b, c)?;
    let f = frame_from(ctr, n, Some(sub(a, ctr)))?;
    let ang = |p: V3| {
        let d = sub(p, ctr);
        let t = dot(d, f.y()).atan2(dot(d, f.x));
        if t < 0. { t + TAU } else { t }
    };
    if full {
        return circle_curve(ctr, &f, r, 0., TAU);
    }
    // a normal vem de (b−a)×(c−a): o sentido anti-horário passa por b antes de c
    let (tb, tc) = (ang(b), ang(c));
    let end = if tb < tc { tc } else { tc + TAU };
    circle_curve(ctr, &f, r, 0., end)
}

/// Ponto `i` da spline, com os vizinhos que faltam nas pontas.
fn vizinho(pts: &[V3], closed: bool, i: isize) -> V3 {
    let n = pts.len();
    if closed {
        pts[i.rem_euclid(n as isize) as usize]
    } else if i < 0 {
        // ponta: reflete para tangente natural
        sub(mul(pts[0], 2.), pts[1])
    } else if i as usize >= n {
        sub(mul(pts[n - 1], 2.), pts[n - 2])
    } else {
        pts[i as usize]
    }
}

/// Distância de parâmetro entre dois pontos na Catmull-Rom centrípeta.
fn passo_centripeto(a: V3, b: V3) -> f64 {
    dist(a, b).sqrt().max(1e-9)
}

/// Derivada que a spline tem no ponto `i`, em relação ao parâmetro centrípeto: é a mesma nos dois
/// trechos que se encontram ali, porque a curva é C1 nesse parâmetro.
pub fn tangente_natural(pts: &[V3], closed: bool, i: usize) -> V3 {
    // B559: a derivada da spline única no ponto (parâmetro pelo comprimento das cordas)
    if let Some(h) = Hermite::interpolada(pts, closed) {
        if let Some(m) = h.m.get(i) {
            return *m;
        }
    }
    let k = i as isize;
    let (a, b, c) = (vizinho(pts, closed, k - 1), pts[i], vizinho(pts, closed, k + 1));
    let (h0, h1) = (passo_centripeto(a, b), passo_centripeto(b, c));
    add(sub(mul(sub(b, a), 1. / h0), mul(sub(c, a), 1. / (h0 + h1))), mul(sub(c, b), 1. / h1))
}

/// Spline por pontos com tangentes fixadas. Cada trecho da Catmull-Rom é uma cúbica de Hermite entre as
/// derivadas naturais dos dois pontos; a tangente fixada só troca a derivada daquele ponto, e por isso
/// fixar na direção natural com tensão 1 não muda a forma.
pub fn spline_tan(pts: &[V3], closed: bool, tan: &[Option<fenkra_core::SplineTan>]) -> Result<Curve3, String> {
    if tan.iter().all(Option::is_none) {
        return spline(pts, closed);
    }
    if pts.len() < 2 {
        return Err("a spline precisa de pelo menos dois pontos".into());
    }
    // B559: a curva natural é a spline única (C2 pelo comprimento das cordas); fixar a tangente troca só
    // a derivada daquele ponto (direção dada, módulo da natural vezes a tensão). Fixar na direção
    // natural com tensão 1 não muda a forma. Vai ao kernel como B-spline exata (sem amostrar).
    if let Some(h) = Hermite::interpolada(pts, closed) {
        let k = h.p.len();
        let fixas: Vec<Option<V3>> = (0..k)
            .map(|i| {
                let j = if closed && i == k - 1 { 0 } else { i };
                tan.get(j).copied().flatten().map(|t| mul(unit(t.dir).unwrap_or([1., 0., 0.]), norm(h.m[i]).max(1e-9) * t.tension))
            })
            .collect();
        let h = h.com_derivadas(&fixas);
        let b = h.bspline();
        let c = Curve3::poly(h.amostra(24), closed)?;
        return Ok(c.com_exata(Curva3(vec![Trecho3::BSpline { grau: b.grau as u32, polos: b.polos, pesos: vec![], nos: b.nos }])));
    }
    let n = pts.len();
    let derivada = |i: usize| {
        let m = tangente_natural(pts, closed, i);
        match tan.get(i).copied().flatten() {
            Some(t) => mul(unit(t.dir).unwrap_or([1., 0., 0.]), norm(m).max(1e-9) * t.tension),
            None => m,
        }
    };
    let mut out = vec![];
    for s in 0..if closed { n } else { n - 1 } {
        let (i, j) = (s, (s + 1) % n);
        let h = passo_centripeto(pts[i], pts[j]);
        let (m0, m1) = (mul(derivada(i), h), mul(derivada(j), h));
        for k in 0..24 {
            let t = k as f64 / 24.;
            let (t2, t3) = (t * t, t * t * t);
            let (h00, h10, h01, h11) = (2. * t3 - 3. * t2 + 1., t3 - 2. * t2 + t, -2. * t3 + 3. * t2, t3 - t2);
            out.push(add(add(mul(pts[i], h00), mul(m0, h10)), add(mul(pts[j], h01), mul(m1, h11))));
        }
    }
    out.push(if closed { pts[0] } else { pts[n - 1] });
    Curve3::poly(out, closed)
}

/// Spline pelos pontos (B559): a mesma interpolação do kernel e do sketch (`fenkra_core::spline`). A
/// polilinha é a amostra dessa curva e o kernel recebe os pontos para interpolar igual.
pub fn spline(pts: &[V3], closed: bool) -> Result<Curve3, String> {
    if pts.len() < 2 {
        return Err("a spline precisa de pelo menos dois pontos".into());
    }
    if pts.len() == 2 {
        return Curve3::line(pts[0], pts[1]);
    }
    let h = Hermite::interpolada(pts, closed).ok_or("a spline precisa de pelos menos dois pontos distintos")?;
    let c = Curve3::poly(h.amostra(24), closed)?;
    if closed {
        // fechada: a cúbica C2 periódica vai como B-spline pronta (a interpolação periódica do kernel
        // não é a C2 periódica pelo comprimento das cordas: sai torta numa curva simétrica)
        let b = h.bspline();
        return Ok(c.com_exata(Curva3(vec![Trecho3::BSpline { grau: 3, polos: b.polos, pesos: vec![], nos: b.nos }])));
    }
    Ok(c.com_exata(Curva3(vec![Trecho3::Interpolada { pts: pts.to_vec(), fechada: false }])))
}

/// A Catmull-Rom centrípeta de antes do B559, guardada só para comparação nos testes.
#[cfg(test)]
pub fn spline_catmull(pts: &[V3], closed: bool) -> Result<Curve3, String> {
    if pts.len() < 2 {
        return Err("a spline precisa de pelo menos dois pontos".into());
    }
    if pts.len() == 2 {
        return Curve3::line(pts[0], pts[1]);
    }
    let n = pts.len();
    let get = |i: isize| vizinho(pts, closed, i);
    let spans = if closed { n } else { n - 1 };
    let mut out = vec![];
    for s in 0..spans as isize {
        let (p0, p1, p2, p3) = (get(s - 1), get(s), get(s + 1), get(s + 2));
        let kt = |a: V3, b: V3| dist(a, b).sqrt().max(1e-9);
        let t0 = 0.;
        let t1 = t0 + kt(p0, p1);
        let t2 = t1 + kt(p1, p2);
        let t3 = t2 + kt(p2, p3);
        let steps = 24;
        for k in 0..steps {
            let t = t1 + (t2 - t1) * k as f64 / steps as f64;
            let a1 = add(mul(p0, (t1 - t) / (t1 - t0)), mul(p1, (t - t0) / (t1 - t0)));
            let a2 = add(mul(p1, (t2 - t) / (t2 - t1)), mul(p2, (t - t1) / (t2 - t1)));
            let a3 = add(mul(p2, (t3 - t) / (t3 - t2)), mul(p3, (t - t2) / (t3 - t2)));
            let b1 = add(mul(a1, (t2 - t) / (t2 - t0)), mul(a2, (t - t0) / (t2 - t0)));
            let b2 = add(mul(a2, (t3 - t) / (t3 - t1)), mul(a3, (t - t1) / (t3 - t1)));
            out.push(add(mul(b1, (t2 - t) / (t2 - t1)), mul(b2, (t - t1) / (t2 - t1))));
        }
    }
    out.push(if closed { pts[0] } else { pts[n - 1] });
    Curve3::poly(out, closed)
}

/// Hermite cúbica (G1) ou quíntica (G2) entre dois pontos.
pub fn hermite(p0: V3, d0: V3, a0: V3, p1: V3, d1: V3, a1: V3, quintic: bool) -> Vec<V3> {
    let n = 64;
    (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            let (t2, t3) = (t * t, t * t * t);
            if quintic {
                let (t4, t5) = (t3 * t, t3 * t2);
                let h0 = 1. - 10. * t3 + 15. * t4 - 6. * t5;
                let h1 = t - 6. * t3 + 8. * t4 - 3. * t5;
                let h2 = 0.5 * t2 - 1.5 * t3 + 1.5 * t4 - 0.5 * t5;
                let h3 = 0.5 * t3 - t4 + 0.5 * t5;
                let h4 = -4. * t3 + 7. * t4 - 3. * t5;
                let h5 = 10. * t3 - 15. * t4 + 6. * t5;
                [0, 1, 2].map(|k| h0 * p0[k] + h1 * d0[k] + h2 * a0[k] + h3 * a1[k] + h4 * d1[k] + h5 * p1[k])
            } else {
                let h00 = 2. * t3 - 3. * t2 + 1.;
                let h10 = t3 - 2. * t2 + t;
                let h01 = -2. * t3 + 3. * t2;
                let h11 = t3 - t2;
                [0, 1, 2].map(|k| h00 * p0[k] + h10 * d0[k] + h01 * p1[k] + h11 * d1[k])
            }
        })
        .collect()
}

/// Polos de Bézier da Hermite cúbica (grau 3) ou quíntica (grau 5) de `hermite` (B559).
pub fn hermite_polos(p0: V3, d0: V3, a0: V3, p1: V3, d1: V3, a1: V3, quintic: bool) -> Vec<V3> {
    if quintic {
        vec![
            p0,
            add(p0, mul(d0, 0.2)),
            add(add(p0, mul(d0, 0.4)), mul(a0, 0.05)),
            add(sub(p1, mul(d1, 0.4)), mul(a1, 0.05)),
            sub(p1, mul(d1, 0.2)),
            p1,
        ]
    } else {
        vec![p0, add(p0, mul(d0, 1. / 3.)), sub(p1, mul(d1, 1. / 3.)), p1]
    }
}

/// Polos de Bézier (grau 7) da Hermite de `hermite7`: da base de potências para a de Bernstein,
/// b_i = Σ_{j≤i} C(i,j)/C(7,j)·c_j.
pub fn hermite7_polos(p0: V3, d0: V3, a0: V3, j0: V3, p1: V3, d1: V3, a1: V3, j1: V3) -> Vec<V3> {
    let coef = hermite7_coef(p0, d0, a0, j0, p1, d1, a1, j1);
    let c = |n: usize, k: usize| -> f64 { (0..k).fold(1., |acc, i| acc * (n - i) as f64 / (i + 1) as f64) };
    (0..8).map(|i| [0, 1, 2].map(|k| (0..=i).map(|j| c(i, j) / c(7, j) * coef[k][j]).sum())).collect()
}

fn hermite7_coef(p0: V3, d0: V3, a0: V3, j0: V3, p1: V3, d1: V3, a1: V3, j1: V3) -> [[f64; 8]; 3] {
    let m = [[1., 1., 1., 1.], [4., 5., 6., 7.], [12., 20., 30., 42.], [24., 60., 120., 210.]];
    let mut coef = [[0.; 8]; 3];
    for k in 0..3 {
        let c = [p0[k], d0[k], a0[k] / 2., j0[k] / 6.];
        let rhs = [
            p1[k] - (c[0] + c[1] + c[2] + c[3]),
            d1[k] - (c[1] + 2. * c[2] + 3. * c[3]),
            a1[k] - (2. * c[2] + 6. * c[3]),
            j1[k] - 6. * c[3],
        ];
        let x = solve4(m, rhs);
        coef[k] = [c[0], c[1], c[2], c[3], x[0], x[1], x[2], x[3]];
    }
    coef
}

/// Hermite de grau 7: posição, 1ª, 2ª e 3ª derivadas nas duas pontas (continuidade G3).
pub fn hermite7(p0: V3, d0: V3, a0: V3, j0: V3, p1: V3, d1: V3, a1: V3, j1: V3) -> Vec<V3> {
    // c0..c3 saem da ponta inicial; c4..c7 resolvem as quatro condições da ponta final
    let m = [[1., 1., 1., 1.], [4., 5., 6., 7.], [12., 20., 30., 42.], [24., 60., 120., 210.]];
    let mut coef = [[0.; 8]; 3];
    for k in 0..3 {
        let c = [p0[k], d0[k], a0[k] / 2., j0[k] / 6.];
        let rhs = [
            p1[k] - (c[0] + c[1] + c[2] + c[3]),
            d1[k] - (c[1] + 2. * c[2] + 3. * c[3]),
            a1[k] - (2. * c[2] + 6. * c[3]),
            j1[k] - 6. * c[3],
        ];
        let x = solve4(m, rhs);
        coef[k] = [c[0], c[1], c[2], c[3], x[0], x[1], x[2], x[3]];
    }
    let n = 64;
    (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            [0, 1, 2].map(|k| coef[k].iter().rev().fold(0., |acc, c| acc * t + c))
        })
        .collect()
}

fn solve4(mut a: [[f64; 4]; 4], mut b: [f64; 4]) -> [f64; 4] {
    for i in 0..4 {
        let p = (i..4).max_by(|x, y| a[*x][i].abs().total_cmp(&a[*y][i].abs())).unwrap();
        a.swap(i, p);
        b.swap(i, p);
        for r in i + 1..4 {
            let f = a[r][i] / a[i][i];
            for c in i..4 {
                a[r][c] -= f * a[i][c];
            }
            b[r] -= f * b[i];
        }
    }
    let mut x = [0.; 4];
    for i in (0..4).rev() {
        x[i] = (b[i] - (i + 1..4).map(|c| a[i][c] * x[c]).sum::<f64>()) / a[i][i];
    }
    x
}

/// Hélice: origem e eixo, raio inicial, passo, altura, conicidade (graus), sentido.
pub fn helix(origin: V3, axis: V3, r: f64, pitch: f64, height: f64, taper_deg: f64, left: bool) -> Result<Curve3, String> {
    if r <= 0. || pitch <= 0. || height <= 0. {
        return Err("raio, passo e altura precisam ser positivos".into());
    }
    let ax = unit(axis).ok_or("eixo nulo")?;
    let x = any_perp(ax);
    let y = cross(ax, x);
    let turns = height / pitch;
    let n = ((turns * 64.).ceil() as usize).clamp(16, 20000);
    let tan = taper_deg.to_radians().tan();
    let sgn = if left { -1. } else { 1. };
    let pts = (0..=n)
        .map(|i| {
            let s = i as f64 / n as f64;
            let h = s * height;
            let a = sgn * s * turns * TAU;
            let rr = r + h * tan;
            add(origin, add(mul(ax, h), add(mul(x, rr * a.cos()), mul(y, rr * a.sin()))))
        })
        .collect();
    Curve3::poly(pts, false)
}

pub fn spiral(ctr: V3, f: &Frame, r0: f64, r1: f64, turns: f64) -> Result<Curve3, String> {
    if turns <= 0. {
        return Err("número de voltas precisa ser positivo".into());
    }
    let n = ((turns * 96.).ceil() as usize).clamp(16, 20000);
    let pts = (0..=n)
        .map(|i| {
            let s = i as f64 / n as f64;
            let a = s * turns * TAU;
            let r = r0 + (r1 - r0) * s;
            add(ctr, add(mul(f.x, r * a.cos()), mul(f.y(), r * a.sin())))
        })
        .collect();
    Curve3::poly(pts, false)
}

/// Cônica no plano: elipse (a, b), parábola (y = x²/4a, |x| ≤ extent), hipérbole (ramo direito, |y| ≤ extent).
pub fn conic(ctr: V3, f: &Frame, kind: fenkra_core::ConicKind, a: f64, b: f64, extent: f64) -> Result<Curve3, String> {
    use fenkra_core::ConicKind::*;
    if a <= 0. || (b <= 0. && kind != Parabola) {
        return Err("parâmetros a e b precisam ser positivos".into());
    }
    let p2 = |u: f64, v: f64| add(ctr, add(mul(f.x, u), mul(f.y(), v)));
    let n = 128;
    let (pts, closed) = match kind {
        Elipse => ((0..=n).map(|i| {
            let t = i as f64 / n as f64 * TAU;
            p2(a * t.cos(), b * t.sin())
        }).collect(), true),
        Parabola => {
            if extent <= 0. {
                return Err("extensão precisa ser positiva".into());
            }
            ((0..=n).map(|i| {
                let x = -extent + 2. * extent * i as f64 / n as f64;
                p2(x, x * x / (4. * a))
            }).collect(), false)
        }
        Hiperbole => {
            if extent <= 0. {
                return Err("extensão precisa ser positiva".into());
            }
            let tm = (extent / b).asinh();
            ((0..=n).map(|i| {
                let t = -tm + 2. * tm * i as f64 / n as f64;
                p2(a * t.cosh(), b * t.sinh())
            }).collect(), false)
        }
    };
    let c = Curve3::poly(pts, closed)?;
    // B559: elipse e parábola têm forma exata (a parábola é uma Bézier quadrática)
    Ok(match kind {
        Elipse => c.com_exata(Curva3(vec![Trecho3::Elipse { centro: ctr, normal: f.normal, maior: mul(f.x, a), menor: b, t0: 0., t1: TAU }])),
        Parabola => {
            let h = extent * extent / (4. * a);
            let polos = vec![p2(-extent, h), p2(0., -h), p2(extent, h)];
            c.com_exata(Curva3(vec![Trecho3::BSpline { grau: 2, polos, pesos: vec![], nos: vec![0., 0., 0., 1., 1., 1.] }]))
        }
        Hiperbole => c,
    })
}

/// Concordância entre duas linhas (só o arco): (curva, ponto de tangência em a, em b).
pub fn corner(a: &Curve3, b: &Curve3, r: f64) -> Result<Curve3, String> {
    if r <= 0. {
        return Err("raio precisa ser positivo".into());
    }
    if !a.is_straight() || !b.is_straight() {
        return corner_curves(a, b, r);
    }
    let (pa, da) = (a.start(), unit(sub(a.end(), a.start())).unwrap());
    let (pb, db) = (b.start(), unit(sub(b.end(), b.start())).unwrap());
    // ponto mais próximo entre as retas (vértice)
    let w = sub(pa, pb);
    let (bb, d, e) = (dot(da, db), dot(da, w), dot(db, w));
    let den = 1. - bb * bb;
    if den.abs() < 1e-9 {
        return Err("as linhas são paralelas".into());
    }
    let s = (bb * e - d) / den;
    let t = (e - bb * d) / den;
    let (qa, qb) = (add(pa, mul(da, s)), add(pb, mul(db, t)));
    if dist(qa, qb) > 1e-4 * (a.length() + b.length()) + 1e-6 {
        return Err("as linhas não são coplanares".into());
    }
    let v = lerp(qa, qb, 0.5);
    // ramos: do vértice para o lado onde fica a maior parte de cada linha
    let side = |c: &Curve3, dd: V3| {
        let far = if dist(c.start(), v) > dist(c.end(), v) { c.start() } else { c.end() };
        if dot(sub(far, v), dd) >= 0. { dd } else { mul(dd, -1.) }
    };
    let (u1, u2) = (side(a, da), side(b, db));
    let th = dot(u1, u2).clamp(-1., 1.).acos();
    if th < 1e-6 || (PI - th) < 1e-6 {
        return Err("as linhas são colineares".into());
    }
    let tl = r / (th / 2.).tan();
    let bis = unit(add(u1, u2)).ok_or("bissetriz indefinida")?;
    let ctr = add(v, mul(bis, r / (th / 2.).sin()));
    let t1 = add(v, mul(u1, tl));
    let n = unit(cross(u1, u2)).ok_or("linhas colineares")?;
    let x = unit(sub(t1, ctr)).unwrap();
    let y = cross(n, x);
    let sweep = PI - th;
    // o arco vai de t1 até t2 girando em torno de n; verifica o sentido
    let t2 = add(v, mul(u2, tl));
    let end_dir = unit(sub(t2, ctr)).unwrap();
    let sgn = if dot(cross(x, end_dir), n) >= 0. { 1. } else { -1. };
    let pts = arc_pts(ctr, x, mul(y, sgn), r, 0., sweep);
    let arco = Trecho3::Arco(pts[0], pts[pts.len() / 2], *pts.last().unwrap());
    let mut c = Curve3::poly(pts, false)?.com_exata(Curva3(vec![arco]));
    c.circle = Some((ctr, mul(n, sgn), r));
    Ok(c)
}

/// Canto entre duas curvas coplanares quaisquer (linha, spline, arco): o centro está onde as
/// curvas deslocadas de `r` se cruzam; fica a solução mais perto do encontro das curvas.
fn corner_curves(a: &Curve3, b: &Curve3, r: f64) -> Result<Curve3, String> {
    let mut all = a.pts.clone();
    all.extend(b.pts.iter().copied());
    let (f, dev) = fit_plane(&all).map_err(|_| "as curvas estão alinhadas numa reta: não há canto".to_string())?;
    let size = a.length() + b.length();
    if dev > 1e-4 * size + 1e-6 {
        return Err("as curvas não são coplanares".into());
    }
    let y = f.y();
    let uv = |p: V3| {
        let d = sub(p, f.origin);
        [dot(d, f.x), dot(d, y)]
    };
    let to3 = |q: [f64; 2]| add(f.origin, add(mul(f.x, q[0]), mul(y, q[1])));
    let pa: Vec<[f64; 2]> = a.pts.iter().map(|p| uv(*p)).collect();
    let pb: Vec<[f64; 2]> = b.pts.iter().map(|p| uv(*p)).collect();
    // segmentos deslocados de um lado (s = ±1)
    let offs = |p: &[[f64; 2]], s: f64| -> Vec<([f64; 2], [f64; 2])> {
        p.windows(2)
            .filter_map(|w| {
                let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
                let l = (d[0] * d[0] + d[1] * d[1]).sqrt();
                (l > 1e-12).then(|| {
                    let n = [-d[1] / l * s * r, d[0] / l * s * r];
                    ([w[0][0] + n[0], w[0][1] + n[1]], [w[1][0] + n[0], w[1][1] + n[1]])
                })
            })
            .collect()
    };
    let seg_x = |p: ([f64; 2], [f64; 2]), q: ([f64; 2], [f64; 2])| -> Option<[f64; 2]> {
        let (r1, r2) = ([p.1[0] - p.0[0], p.1[1] - p.0[1]], [q.1[0] - q.0[0], q.1[1] - q.0[1]]);
        let den = r1[0] * r2[1] - r1[1] * r2[0];
        if den.abs() < 1e-14 {
            return None;
        }
        let w = [q.0[0] - p.0[0], q.0[1] - p.0[1]];
        let t = (w[0] * r2[1] - w[1] * r2[0]) / den;
        let u = (w[0] * r1[1] - w[1] * r1[0]) / den;
        (-1e-9..=1. + 1e-9).contains(&t).then_some(())?;
        (-1e-9..=1. + 1e-9).contains(&u).then(|| [p.0[0] + r1[0] * t, p.0[1] + r1[1] * t])
    };
    let foot = |p: &[[f64; 2]], c: [f64; 2]| -> ([f64; 2], f64) {
        let mut best = (p[0], f64::MAX);
        for w in p.windows(2) {
            let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
            let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-24);
            let t = (((c[0] - w[0][0]) * d[0] + (c[1] - w[0][1]) * d[1]) / l2).clamp(0., 1.);
            let q = [w[0][0] + d[0] * t, w[0][1] + d[1] * t];
            let dd = ((q[0] - c[0]).powi(2) + (q[1] - c[1]).powi(2)).sqrt();
            if dd < best.1 {
                best = (q, dd);
            }
        }
        best
    };
    // encontro das curvas (ou o par de pontos mais próximo)
    let meet = {
        let mut best = (pa[0], f64::MAX);
        for q in &pb {
            let (fq, d) = foot(&pa, *q);
            if d < best.1 {
                best = (fq, d);
            }
        }
        for q in &pa {
            let (fq, d) = foot(&pb, *q);
            if d < best.1 {
                best = (fq, d);
            }
        }
        best.0
    };
    let mut cand: Option<([f64; 2], f64)> = None;
    for sa in [1., -1.] {
        for sb in [1., -1.] {
            let (oa, ob) = (offs(&pa, sa), offs(&pb, sb));
            for p in &oa {
                for q in &ob {
                    if let Some(c) = seg_x(*p, *q) {
                        // o centro precisa ficar a r das duas curvas (não só dos deslocamentos)
                        let (da, db) = (foot(&pa, c).1, foot(&pb, c).1);
                        if (da - r).abs() > 1e-3 * r + 1e-6 || (db - r).abs() > 1e-3 * r + 1e-6 {
                            continue;
                        }
                        let dm = ((c[0] - meet[0]).powi(2) + (c[1] - meet[1]).powi(2)).sqrt();
                        if cand.is_none_or(|(_, b)| dm < b) {
                            cand = Some((c, dm));
                        }
                    }
                }
            }
        }
    }
    let (c2, _) = cand.ok_or("não cabe um canto com esse raio entre as curvas")?;
    let (ta, tb) = (foot(&pa, c2).0, foot(&pb, c2).0);
    let ctr = to3(c2);
    let x = unit(sub(to3(ta), ctr)).ok_or("canto degenerado")?;
    let e = unit(sub(to3(tb), ctr)).ok_or("canto degenerado")?;
    let sweep = dot(x, e).clamp(-1., 1.).acos();
    let sgn = if dot(cross(x, e), f.normal) >= 0. { 1. } else { -1. };
    let yy = mul(cross(f.normal, x), sgn);
    let mut out = Curve3::poly(arc_pts(ctr, x, yy, r, 0., sweep), false)?;
    out.circle = Some((ctr, mul(f.normal, sgn), r));
    Ok(out)
}

/// Pontos onde a tangente da curva planar é paralela a `dir`: extremos da projeção na perpendicular.
pub fn tangent_points(c: &Curve3, dir: V3) -> Result<[V3; 2], String> {
    let f = c.plane()?;
    let d = unit(sub(dir, mul(f.normal, dot(dir, f.normal)))).ok_or("a direção é perpendicular ao plano da curva")?;
    let perp = cross(f.normal, d);
    let mut lo = (f64::MAX, c.start());
    let mut hi = (f64::MIN, c.start());
    for p in &c.pts {
        let k = dot(*p, perp);
        if k > hi.0 {
            hi = (k, *p);
        }
        if k < lo.0 {
            lo = (k, *p);
        }
    }
    Ok([hi.1, lo.1])
}

/// Quantas soluções a varredura explícita tem: o círculo por três guias e a cônica têm dois arcos; o
/// círculo por raio, quatro centros possíveis.
pub fn solucoes_da_varredura(k: &fenkra_core::SweepKind) -> usize {
    use fenkra_core::SweepKind as K;
    match k {
        K::Circle3 { .. } | K::Conic { .. } | K::ConicGuides { .. } => 2,
        K::CircleRadius { .. } => 4,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plano_medio_e_circulo() {
        let pts = [[0., 0., 1.], [10., 0., 1.], [10., 10., 1.], [0., 10., 1.]];
        let (f, dev) = fit_plane(&pts).unwrap();
        assert!(dev < 1e-9 && f.normal[2].abs() > 0.999);
        let c = circle3_curve([10., 0., 0.], [0., 10., 0.], [-10., 0., 0.], true).unwrap();
        let (ctr, _, r) = fit_circle(&c).unwrap();
        assert!(norm(ctr) < 1e-9 && (r - 10.).abs() < 1e-9);
        assert!((c.length() - TAU * 10.).abs() < 0.1);
    }

    #[test]
    fn canto_entre_linhas() {
        let a = Curve3::line([0., 0., 0.], [20., 0., 0.]).unwrap();
        let b = Curve3::line([0., 0., 0.], [0., 20., 0.]).unwrap();
        let c = corner(&a, &b, 5.).unwrap();
        let (ctr, _, r) = c.circle.unwrap();
        assert!((r - 5.).abs() < 1e-9 && dist(ctr, [5., 5., 0.]) < 1e-9);
        assert!(dist(c.start(), [5., 0., 0.]) < 1e-6 && dist(c.end(), [0., 5., 0.]) < 1e-6);
    }

    #[test]
    fn spline_passa_pelos_pontos_e_helice() {
        let p = [[0., 0., 0.], [10., 5., 0.], [20., 0., 3.], [30., 8., 0.]];
        let s = spline(&p, false).unwrap();
        for q in p {
            assert!(s.pts.iter().any(|x| dist(*x, q) < 1e-9));
        }
        let h = helix([0.; 3], [0., 0., 1.], 5., 2., 10., 0., false).unwrap();
        assert!((h.end()[2] - 10.).abs() < 1e-9 && (dist(h.end(), [0., 0., 10.]) - 5.).abs() < 1e-6);
    }
}

/// Aplica a transformação a um ponto.
pub fn xform_point(x: &fenkra_kernel::Xform, p: V3) -> V3 {
    use fenkra_kernel::Xform as X;
    match *x {
        X::Translate(d) => add(p, d),
        X::Rotate(o, k, a) => add(o, rotate(sub(p, o), unit(k).unwrap_or([0., 0., 1.]), a.to_radians())),
        X::Mirror(o, n) => {
            let n = unit(n).unwrap_or([0., 0., 1.]);
            sub(p, mul(n, 2. * dot(sub(p, o), n)))
        }
        X::Scale(o, k) => add(o, mul(sub(p, o), k)),
        X::Rigida { de, eixo, graus, para } => add(para, rotate(sub(p, de), unit(eixo).unwrap_or([0., 0., 1.]), graus.to_radians())),
    }
}

/// Aplica a transformação a uma direção (sem translação nem escala).
pub fn xform_dir(x: &fenkra_kernel::Xform, v: V3) -> V3 {
    use fenkra_kernel::Xform as X;
    match *x {
        X::Translate(_) | X::Scale(..) => v,
        X::Rotate(_, k, a) | X::Rigida { eixo: k, graus: a, .. } => rotate(v, unit(k).unwrap_or([0., 0., 1.]), a.to_radians()),
        X::Mirror(_, n) => {
            let n = unit(n).unwrap_or([0., 0., 1.]);
            sub(v, mul(n, 2. * dot(v, n)))
        }
    }
}

/// Folga entre duas pontas do contorno.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap {
    pub a: V3,
    pub b: V3,
    pub d: f64,
    /// a tolerância fecha esta folga
    pub closed: bool,
}

/// Como um conjunto de curvas se fecha: é o que o preenchimento mostra no 3D.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContourReport {
    /// grupos de curvas ligadas pelas pontas
    pub loops: usize,
    /// pontas que nenhuma outra toca dentro da tolerância
    pub open_ends: Vec<V3>,
    pub gaps: Vec<Gap>,
    pub max_gap: f64,
    /// pares de pontas (curva, é o fim?) que a tolerância fecha
    pairs: Vec<((usize, bool), (usize, bool))>,
}

/// Casa as pontas das curvas, da dupla mais próxima para a mais distante. Curva fechada não tem ponta.
pub fn contour_report(cs: &[Curve3], tol: f64) -> ContourReport {
    let closed = |c: &Curve3| c.closed || dist(c.start(), c.end()) < 1e-9;
    let mut ends = vec![];
    for (i, c) in cs.iter().enumerate().filter(|(_, c)| !closed(c)) {
        ends.push((i, false, c.start()));
        ends.push((i, true, c.end()));
    }
    let mut cand = vec![];
    for x in 0..ends.len() {
        for y in x + 1..ends.len() {
            cand.push((dist(ends[x].2, ends[y].2), x, y));
        }
    }
    cand.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut used = vec![false; ends.len()];
    let mut up: Vec<usize> = (0..cs.len()).collect();
    fn root(up: &mut [usize], x: usize) -> usize {
        if up[x] != x {
            up[x] = root(up, up[x]);
        }
        up[x]
    }
    let mut rep = ContourReport::default();
    for (d, x, y) in cand {
        if used[x] || used[y] {
            continue;
        }
        used[x] = true;
        used[y] = true;
        let ok = d <= tol;
        rep.max_gap = rep.max_gap.max(d);
        if d > 1e-9 {
            rep.gaps.push(Gap { a: ends[x].2, b: ends[y].2, d, closed: ok });
        }
        if ok {
            rep.pairs.push(((ends[x].0, ends[x].1), (ends[y].0, ends[y].1)));
            let (a, b) = (root(&mut up, ends[x].0), root(&mut up, ends[y].0));
            up[a] = b;
        } else {
            rep.open_ends.push(ends[x].2);
            rep.open_ends.push(ends[y].2);
        }
    }
    rep.open_ends.extend(ends.iter().zip(&used).filter(|(_, u)| !**u).map(|(e, _)| e.2));
    rep.loops = (0..cs.len()).filter(|i| root(&mut up, *i) == *i).count();
    rep
}

/// Leva as pontas que a tolerância fechou para o meio da folga: o contorno passa a fechar exato.
pub fn snap_contour(cs: &mut [Curve3], rep: &ContourReport) {
    let tip = |c: &Curve3, at_end: bool| if at_end { c.end() } else { c.start() };
    for ((i, ie), (j, je)) in &rep.pairs {
        let m = lerp(tip(&cs[*i], *ie), tip(&cs[*j], *je), 0.5);
        for (k, at_end) in [(*i, *ie), (*j, *je)] {
            let n = cs[k].pts.len();
            let q = cs[k].pts[if at_end { n - 1 } else { 0 }];
            // a ponta exata não acompanha o ajuste: com folga de verdade, a curva vai como polilinha
            if dist(q, m) > 1e-7 {
                cs[k].exata = None;
            }
            cs[k].pts[if at_end { n - 1 } else { 0 }] = m;
        }
    }
}

/// Índices das curvas ligadas à curva `start` pelas pontas (seleção em cadeia), em ordem crescente.
pub fn chain_indices(cs: &[Curve3], start: usize, tol: f64) -> Vec<usize> {
    let mut seen = vec![false; cs.len()];
    let mut todo = vec![start];
    seen[start] = true;
    while let Some(i) = todo.pop() {
        for j in 0..cs.len() {
            let touch = [cs[i].start(), cs[i].end()].iter().any(|p| dist(*p, cs[j].start()) <= tol || dist(*p, cs[j].end()) <= tol);
            if !seen[j] && touch {
                seen[j] = true;
                todo.push(j);
            }
        }
    }
    (0..cs.len()).filter(|i| seen[*i]).collect()
}

/// Como `chain_indices`, mas só passa de uma curva à seguinte onde a tangente continua. A folga de
/// 5 graus cobre o erro de ler a tangente na corda de uma polilinha amostrada.
pub fn tangent_chain(cs: &[Curve3], start: usize, tol: f64) -> Vec<usize> {
    let mut seen = vec![false; cs.len()];
    let mut todo = vec![start];
    seen[start] = true;
    while let Some(i) = todo.pop() {
        for at_end in [false, true] {
            let tip = if at_end { cs[i].end() } else { cs[i].start() };
            let out = cs[i].end_tangent_smooth(at_end);
            for j in 0..cs.len() {
                for nb_end in [false, true] {
                    let other = if nb_end { cs[j].end() } else { cs[j].start() };
                    if !seen[j] && dist(tip, other) <= tol && dot(out, mul(cs[j].end_tangent_smooth(nb_end), -1.)) > 0.9962 {
                        seen[j] = true;
                        todo.push(j);
                    }
                }
            }
        }
    }
    (0..cs.len()).filter(|i| seen[*i]).collect()
}

/// Polilinhas das arestas de uma malha, na ordem de `edge_ranges`. Aresta degenerada (ponta de
/// esfera, por exemplo) vira `None`, para os índices continuarem batendo com os da malha.
pub fn mesh_edge_curves(m: &fenkra_kernel::Mesh) -> Vec<Option<Curve3>> {
    let nseg = m.edges.len() / 6;
    (0..m.edge_ranges.len())
        .map(|e| {
            let s0 = m.edge_ranges[e] as usize;
            let s1 = m.edge_ranges.get(e + 1).map_or(nseg, |x| *x as usize);
            let mut pl: Vec<V3> = vec![];
            for g in m.edges.chunks_exact(6).take(s1).skip(s0) {
                if pl.is_empty() {
                    pl.push([g[0] as f64, g[1] as f64, g[2] as f64]);
                }
                pl.push([g[3] as f64, g[4] as f64, g[5] as f64]);
            }
            let len: f64 = pl.windows(2).map(|w| dist(w[0], w[1])).sum();
            if len < 1e-6 {
                return None;
            }
            let closed = pl.len() > 2 && dist(pl[0], *pl.last().unwrap()) < 1e-6;
            Curve3::poly(pl, closed).ok()
        })
        .collect()
}

/// Cadeia de arestas que a propagação alcança a partir de `start` (B21). Nenhuma = só ela; ponto e
/// completo = tudo o que se liga pelas pontas; tangente = só onde não há canto vivo. Erro quando
/// a cadeia se ramifica num vértice, porque aí ela não vira uma curva só.
pub fn edge_chain(cs: &[Curve3], start: usize, prop: fenkra_core::Propagation, tol: f64) -> Result<Vec<usize>, String> {
    use fenkra_core::Propagation as P;
    let set = match prop {
        P::Nenhuma => vec![start],
        P::Ponto | P::Completo => chain_indices(cs, start, tol),
        P::Tangente => tangent_chain(cs, start, tol),
    };
    // cada ponta pode encostar em no máximo uma outra aresta da cadeia
    for &i in &set {
        if cs[i].closed {
            continue;
        }
        for tip in [cs[i].start(), cs[i].end()] {
            let n = set.iter().filter(|&&j| j != i).filter(|&&j| dist(tip, cs[j].start()) <= tol || dist(tip, cs[j].end()) <= tol).count();
            if n > 1 {
                return Err(format!("a propagação alcançou {} arestas que se ramificam num vértice: elas não formam uma curva só; use tangente ou nenhuma", set.len()));
            }
        }
    }
    Ok(set)
}

/// Reamostra a curva em `n` pontos igualmente espaçados pelo comprimento.
pub fn resample(c: &Curve3, n: usize) -> Vec<V3> {
    (0..n).map(|i| c.at_ratio(i as f64 / (n - 1).max(1) as f64).0).collect()
}

/// B559: tangente unitária no começo de um trecho exato, no sentido do percurso.
pub fn tangente_inicio(t: &Trecho3) -> Option<V3> {
    match t {
        Trecho3::Reta(a, b) => unit(sub(*b, *a)),
        Trecho3::Arco(a, m, b) => {
            let (c, n, _) = circle3(*a, *m, *b).ok()?;
            unit(cross(n, sub(*a, c)))
        }
        Trecho3::Circulo { normal, x, .. } => unit(cross(*normal, *x)),
        Trecho3::Elipse { normal, maior, menor, t0, .. } => {
            let y = mul(cross(unit(*normal)?, unit(*maior)?), *menor);
            unit(add(mul(*maior, -t0.sin()), mul(y, t0.cos())))
        }
        Trecho3::BSpline { polos, .. } => polos.iter().skip(1).find(|p| dist(**p, polos[0]) > 1e-12).and_then(|p| unit(sub(*p, polos[0]))),
        Trecho3::Interpolada { pts, fechada } => Hermite::interpolada(pts, *fechada).and_then(|h| unit(h.m[0])),
        Trecho3::Pontos(p) => p.iter().skip(1).find(|q| dist(**q, p[0]) > 1e-12).and_then(|q| unit(sub(*q, p[0]))),
    }
}

/// Tangente unitária no fim de um trecho exato, no sentido do percurso.
pub fn tangente_fim(t: &Trecho3) -> Option<V3> {
    tangente_inicio(&t.invertido()).map(|v| mul(v, -1.))
}

/// A curva exata é G1: cada trecho começa na direção em que o anterior termina (sem canto vivo).
pub fn curva_g1(c: &Curva3, tol_rad: f64) -> bool {
    c.0.windows(2).all(|w| match (tangente_fim(&w[0]), tangente_inicio(&w[1])) {
        (Some(a), Some(b)) => dot(a, b).clamp(-1., 1.).acos() <= tol_rad,
        _ => false,
    })
}

// ---------------------------------------------------------------- ADR 0107, onda 2: junção na hora

/// Uma curva de um campo de lista depois da junção na hora: a curva (a cadeia exata, quando houve
/// junção) e os índices dos itens do campo que ela representa, em ordem.
#[derive(Clone, Debug)]
pub struct CurvaDoCampo {
    pub curva: Curve3,
    pub itens: Vec<usize>,
}

/// O que a junção na hora apurou: as curvas que vão ao kernel, os avisos (pontas que não se tocam) e
/// as notas (continuidade de cada junção).
#[derive(Clone, Debug, Default)]
pub struct JuncaoDoCampo {
    pub curvas: Vec<CurvaDoCampo>,
    pub avisos: Vec<String>,
    pub notas: Vec<String>,
}

/// Tolerância de encadeamento da junção: a mesma de `join_curves` (1e-4 do tamanho, no mínimo 1e-3 mm).
pub fn tol_juncao(cs: &[Curve3]) -> f64 {
    let size = cs.iter().map(|c| c.length()).sum::<f64>().max(1.);
    (1e-4 * size).max(1e-3)
}

/// Maior folga de um grupo: para cada curva, a ponta mais próxima de outra curva; a folga do grupo é a
/// pior delas (a curva mais afastada das outras).
fn folga_do_grupo(cs: &[Curve3]) -> f64 {
    let pontas = |c: &Curve3| [c.start(), c.end()];
    (0..cs.len())
        .map(|i| {
            (0..cs.len())
                .filter(|j| *j != i)
                .flat_map(|j| {
                    let (a, b) = (pontas(&cs[i]), pontas(&cs[j]));
                    a.into_iter().flat_map(move |p| b.into_iter().map(move |q| dist(p, q)))
                })
                .fold(f64::MAX, f64::min)
        })
        .fold(0., f64::max)
}

/// Junção na hora (ADR 0107, decisão do usuário 1): cada grupo gravado no campo do comando
/// (`DadosCampo::juncoes`) vira **uma** curva, a cadeia exata dos itens (trechos encadeados pela
/// função `juntar`, que é `join_curves`); o item fora de grupo segue sozinho. A ordem de saída é a do
/// primeiro item de cada curva.
///
/// Tolerante a lista que mudou fora da caixa: índice que não existe mais é ignorado, item repetido em
/// dois grupos fica no primeiro, e grupo que sobra com menos de dois itens não junta nada. Grupo cujas
/// pontas não se tocam na tolerância vira aviso e os itens seguem separados (nada some em silêncio).
pub fn juntar_no_campo(cs: Vec<Curve3>, juncoes: &[Vec<usize>], juntar: impl Fn(Vec<Curve3>) -> Result<Curve3, String>) -> JuncaoDoCampo {
    let n = cs.len();
    let mut dono: Vec<Option<usize>> = vec![None; n];
    let mut grupos: Vec<Vec<usize>> = vec![];
    let mut out = JuncaoDoCampo::default();
    let mut fora = 0;
    for g in juncoes {
        let mut m: Vec<usize> = vec![];
        for i in g {
            if *i >= n {
                fora += 1;
            } else if dono[*i].is_none() && !m.contains(i) {
                m.push(*i);
            }
        }
        m.sort_unstable();
        if m.len() >= 2 {
            for i in &m {
                dono[*i] = Some(grupos.len());
            }
            grupos.push(m);
        }
    }
    if fora > 0 {
        out.notas.push(format!("{fora} item(ns) de junção não existem mais na lista e foram ignorados"));
    }
    let tol = tol_juncao(&cs);
    let mut feito = vec![false; grupos.len()];
    for i in 0..n {
        match dono[i] {
            None => out.curvas.push(CurvaDoCampo { curva: cs[i].clone(), itens: vec![i] }),
            Some(g) if feito[g] => {}
            Some(g) => {
                feito[g] = true;
                let membros = &grupos[g];
                let pecas: Vec<Curve3> = membros.iter().map(|k| cs[*k].clone()).collect();
                let rotulo = membros.iter().map(|k| (k + 1).to_string()).collect::<Vec<_>>().join(", ");
                match juntar(pecas.clone()) {
                    Ok(c) => {
                        let cont = match &c.exata {
                            Some(e) if curva_g1(e, 5f64.to_radians()) => "tangente (G1)",
                            Some(_) => "com canto vivo (G0)",
                            None => "como polilinha (sem forma exata)",
                        };
                        out.notas.push(format!("junção dos itens {rotulo}: uma curva só, {cont}"));
                        out.curvas.push(CurvaDoCampo { curva: c, itens: membros.clone() });
                    }
                    Err(_) => {
                        out.avisos.push(format!("junção dos itens {rotulo}: as pontas não se tocam (folga {:.3} mm, tolerância {:.3} mm); os itens seguem separados", folga_do_grupo(&pecas), tol));
                        for (k, c) in membros.iter().zip(pecas) {
                            out.curvas.push(CurvaDoCampo { curva: c, itens: vec![*k] });
                        }
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod juncao_tests {
    use super::*;

    fn juntar(cs: Vec<Curve3>) -> Result<Curve3, String> {
        crate::join_curves(cs)
    }

    #[test]
    fn grupo_vira_uma_curva_e_o_resto_segue_sozinho() {
        let a = Curve3::line([0., 0., 0.], [10., 0., 0.]).unwrap();
        let b = Curve3::line([10., 0., 0.], [20., 0., 0.]).unwrap();
        let c = Curve3::line([0., 5., 0.], [0., 15., 0.]).unwrap();
        let j = juntar_no_campo(vec![a, c, b], &[vec![0, 2]], juntar);
        assert_eq!(j.curvas.len(), 2);
        assert_eq!(j.curvas[0].itens, vec![0, 2]);
        assert!((j.curvas[0].curva.length() - 20.).abs() < 1e-9);
        assert_eq!(j.curvas[0].curva.exata.as_ref().map(|e| e.0.len()), Some(2), "dois trechos exatos encadeados");
        assert_eq!(j.curvas[1].itens, vec![1]);
        assert!(j.avisos.is_empty());
        assert!(j.notas[0].contains("G1"), "{:?}", j.notas);
    }

    #[test]
    fn indice_fora_da_lista_e_tolerado() {
        let a = Curve3::line([0., 0., 0.], [10., 0., 0.]).unwrap();
        let b = Curve3::line([10., 0., 0.], [10., 10., 0.]).unwrap();
        // o item 7 saiu da lista fora da caixa; o grupo {0, 7} desfaz, {0, 1} vale
        let j = juntar_no_campo(vec![a.clone(), b.clone()], &[vec![0, 7], vec![0, 1]], juntar);
        assert_eq!(j.curvas.len(), 1);
        assert!(j.notas.iter().any(|n| n.contains("G0")), "canto vivo: {:?}", j.notas);
        assert!(j.notas.iter().any(|n| n.contains("não existem mais")));
        let j = juntar_no_campo(vec![a, b], &[vec![3, 9]], juntar);
        assert_eq!(j.curvas.len(), 2, "grupo todo fora da lista não junta nada");
    }

    #[test]
    fn pontas_afastadas_dao_aviso_e_nao_somem() {
        let a = Curve3::line([0., 0., 0.], [10., 0., 0.]).unwrap();
        let b = Curve3::line([12., 0., 0.], [20., 0., 0.]).unwrap();
        let j = juntar_no_campo(vec![a, b], &[vec![0, 1]], juntar);
        assert_eq!(j.curvas.len(), 2, "os itens seguem separados");
        assert_eq!(j.avisos.len(), 1);
        assert!(j.avisos[0].contains("2.000 mm"), "{}", j.avisos[0]);
    }
}
