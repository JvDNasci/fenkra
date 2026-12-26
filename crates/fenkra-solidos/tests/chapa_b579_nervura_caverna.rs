// SPDX-License-Identifier: LGPL-2.1-or-later
//! B579: nervura de asa e caverna de fuselagem. Aba em perfil curvo fechado.
//!
//! A web é uma chapa com o contorno de uma spline fechada (aerofólio NACA 2412 de corda 2000 e 1500 mm; oval de
//! fuselagem de 1200 × 900 mm). A aba contorna o perímetro inteiro, por aresta (aba curva, ângulo constante) e
//! por superfície (suporte = superfície que contém o contorno: extrusão da spline, loft entre aerofólios ou
//! entre ovais), para os dois lados da chapa, dobrada e planificada.
//!
//! Cada resultado é conferido contra a conta feita à parte, sem o motor (curva fechada convexa, giro 2π):
//! - web: área do contorno (fórmula do polígono fino) × espessura;
//! - aba dobrada: seção (setor da dobra mais parede, área `A`, momento `Q` na direção para fora) varrida pelo
//!   contorno; pelo teorema de Pappus o volume é `A·L + Q·Φ` (`L` o perímetro, `Φ = 2π`);
//! - aba planificada: faixa de largura `D = ba + comprimento` para fora do contorno: `t·(D·L + D²·Φ/2)`.
//!
//! A integração de volume do kernel (`mass`) erra até 13 % numa face plana limitada por uma spline longa
//! (medido: web da nervura de 1500 mm dava 239 602 mm³ contra 275 962 da malha); por isso os volumes são
//! medidos na malha (teorema da divergência), que não depende dela.

mod common;

use common::*;
use fenkra_core::sketch::Curve;
use fenkra_core::*;
use fenkra_kernel::Shape;
use fenkra_solidos::{final_shape, recompute, Status};
use std::sync::{RwLock, RwLockReadGuard};
use std::time::Instant;

const K: f64 = 0.44;

/// Quem confere tempo roda sozinho (escrita); os outros testes deste arquivo dividem a vez (leitura). Os doze
/// juntos ocupam todos os núcleos, e o tempo medido era o da disputa, não o do comando. Quem já tem a vez não
/// chama `roda` nem `confere`, que pedem a deles.
static VEZ: RwLock<()> = RwLock::new(());

fn divide_a_vez() -> RwLockReadGuard<'static, ()> {
    VEZ.read().unwrap_or_else(|e| e.into_inner())
}

fn f(x: f64) -> String {
    format!("{x}")
}

/// Contorno NACA 2412 de corda `c`, bordo de fuga agudo: do bordo de fuga pelo extradorso até o bordo
/// de ataque e de volta pelo intradorso, `n` pontos por lado, espaçamento em cosseno.
pub fn naca2412(c: f64, n: usize) -> Vec<[f64; 2]> {
    let (m, p, tt) = (0.02, 0.4, 0.12);
    let yt = |x: f64| 5. * tt * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3) - 0.1036 * x.powi(4));
    let yc = |x: f64| if x < p { m / (p * p) * (2. * p * x - x * x) } else { m / ((1. - p) * (1. - p)) * ((1. - 2. * p) + 2. * p * x - x * x) };
    let dyc = |x: f64| if x < p { 2. * m / (p * p) * (p - x) } else { 2. * m / ((1. - p) * (1. - p)) * (p - x) };
    let xs: Vec<f64> = (0..=n).map(|i| (1. - (std::f64::consts::PI * i as f64 / n as f64).cos()) / 2.).collect();
    let pt = |x: f64, up: f64| {
        let th = dyc(x).atan();
        [(x - up * yt(x) * th.sin()) * c, (yc(x) + up * yt(x) * th.cos()) * c]
    };
    let mut v: Vec<[f64; 2]> = xs.iter().rev().map(|x| pt(*x, 1.)).collect();
    v.extend(xs.iter().skip(1).take(n - 1).map(|x| pt(*x, -1.)));
    v
}

/// Contorno de nervura NACA 2412: perfil cortado em 97 % da corda (a nervura termina na longarina traseira ou
/// na faixa do bordo de fuga) e fechado por uma ponta elíptica lisa, sem canto vivo. Começa no bordo de ataque,
/// sobe pelo extradorso e volta pelo intradorso.
pub fn naca2412_rombo(c: f64, n: usize) -> Vec<[f64; 2]> {
    let (m, p, tt, xc) = (0.02, 0.4, 0.12, 0.97);
    let yt = |x: f64| 5. * tt * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3) - 0.1036 * x.powi(4));
    let yc = |x: f64| if x < p { m / (p * p) * (2. * p * x - x * x) } else { m / ((1. - p) * (1. - p)) * ((1. - 2. * p) + 2. * p * x - x * x) };
    let dyc = |x: f64| if x < p { 2. * m / (p * p) * (p - x) } else { 2. * m / ((1. - p) * (1. - p)) * (p - x) };
    let xs: Vec<f64> = (0..=n).map(|i| xc * (1. - (std::f64::consts::PI * i as f64 / n as f64).cos()) / 2.).collect();
    let pt = |x: f64, up: f64| {
        let th = dyc(x).atan();
        [(x - up * yt(x) * th.sin()) * c, (yc(x) + up * yt(x) * th.cos()) * c]
    };
    let mut v: Vec<[f64; 2]> = xs.iter().map(|x| pt(*x, 1.)).collect();
    // ponta elíptica entre os dois lados do perfil em xc: semieixo vertical = meia espessura, horizontal 1,2 vezes isso
    let (u, l) = (pt(xc, 1.), pt(xc, -1.));
    let (cx, cy, h) = ((u[0] + l[0]) / 2., (u[1] + l[1]) / 2., (u[1] - l[1]).abs() / 2.);
    for g in [60f64, 30., 0., -30., -60.] {
        v.push([cx + 1.2 * h * g.to_radians().cos(), cy + h * g.to_radians().sin()]);
    }
    v.extend(xs.iter().rev().take(n).map(|x| pt(*x, -1.)));
    v
}

/// Elipse de semieixos `a` (x) e `b` (y), `n` pontos.
pub fn oval(a: f64, b: f64, n: usize) -> Vec<[f64; 2]> {
    (0..n)
        .map(|i| {
            let t = std::f64::consts::TAU * i as f64 / n as f64;
            [a * t.cos(), b * t.sin()]
        })
        .collect()
}

/// Combinação linear de dois contornos de mesma contagem de pontos (`u` de 0 a 1), com deslocamento em x.
fn mistura(a: &[[f64; 2]], b: &[[f64; 2]], dx: f64, u: f64) -> Vec<[f64; 2]> {
    a.iter().zip(b).map(|(p, q)| [p[0] * (1. - u) + (q[0] + dx) * u, p[1] * (1. - u) + q[1] * u]).collect()
}

/// Sketch com uma spline fechada pelos pontos (a ponta repete o primeiro ponto).
pub fn sk_spline_fechada(d: &mut Document, plane: PlaneRef, pts: &[[f64; 2]]) -> Id {
    let mut data = SketchData::default();
    let mut al = || d.alloc();
    let mut ids: Vec<Id> = pts.iter().map(|p| data.add_point(&mut al, p[0], p[1])).collect();
    ids.push(ids[0]);
    data.add_curve(&mut al, Curve::Spline { pts: ids }, false);
    d.add_feature(FeatureKind::Sketch(Sketch { plane, data }))
}

#[derive(Clone, Debug)]
pub enum Suporte {
    /// extrusão da própria spline do contorno (o suporte passa exatamente pela borda da web)
    Extrusao,
    /// loft entre dois contornos fechados em z = 0 e z = `z1` (a web fica numa estação do meio)
    Loft { a: Vec<[f64; 2]>, b: Vec<[f64; 2]>, z1: f64 },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Via {
    Superficie,
    Aresta,
}

#[derive(Clone, Debug)]
pub struct Caso {
    pub nome: String,
    pub pts: Vec<[f64; 2]>,
    /// altura do plano da web
    pub z0: f64,
    pub t: f64,
    pub r: f64,
    pub len: f64,
    pub via: Via,
    pub flip: bool,
    pub suporte: Suporte,
    pub flat: bool,
}

impl Caso {
    pub fn dev(&self) -> f64 {
        std::f64::consts::FRAC_PI_2 * (self.r + K * self.t) + self.len
    }
}

fn pts3(p: &[[f64; 2]], z: f64) -> Vec<PointRef> {
    p.iter().map(|q| PointRef::Fixed([q[0], q[1], z])).collect()
}

/// Os pontos da aresta de cima da web, como o app os guarda: a polilinha da aresta do B-rep, com o ponto
/// médio que o kernel dá à aresta no meio da lista (o comando acha a aresta pelo elemento do meio e leva a
/// cadeia inteira pelo quanto ele andou).
pub fn aresta_da_web(d: &Document, z: f64) -> Vec<[f64; 3]> {
    let forma = final_shape(d).expect("forma da web");
    let topo = forma.topology().expect("topologia");
    let mut melhor: (Vec<[f64; 3]>, [f64; 3]) = (vec![], [0.; 3]);
    for m in &topo.edge_mids {
        if let Ok(e) = forma.edge_at(*m) {
            if e.len() > melhor.0.len() && e.iter().all(|q| (q[2] - z).abs() < 1e-6) {
                melhor = (e, *m);
            }
        }
    }
    let (mut e, m) = melhor;
    assert!(e.len() > 8, "a aresta de cima da web não foi lida");
    // aresta fechada: gira a lista para o ponto médio do kernel ficar no meio
    let fechada = e[0] == e[e.len() - 1] || (e[0][0] - e[e.len() - 1][0]).hypot(e[0][1] - e[e.len() - 1][1]) < 1e-6;
    if fechada {
        e.pop();
        if e.len() % 2 == 1 {
            e.remove(e.len() / 4);
        }
        let n = e.len();
        let j = (0..n).min_by(|a, b| dist3(e[*a], m).total_cmp(&dist3(e[*b], m))).unwrap();
        e.rotate_left((j + n / 2) % n);
        e.push(e[0]);
        let meio = e.len() / 2;
        e[meio] = m;
    }
    e
}

fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

pub fn monta(k: &Caso) -> (Document, Id) {
    let mut d = Document::new("nervura");
    d.sheet = Some(SheetParams { thickness: f(k.t), radius: f(k.r), k: f(K), flat: k.flat, ..Default::default() });
    let plano = if k.z0 == 0. { PlaneRef::Origin(OriginPlane::XY) } else { PlaneRef::Datum(d.add_geometry(RefKind::OffsetPlane { base: PlaneRef::Origin(OriginPlane::XY), offset: f(k.z0) })) };
    let sk = sk_spline_fechada(&mut d, plano, &k.pts);
    d.add_feature(FeatureKind::SmWall(SmWall { sketch: sk, reverse: false, offset: String::new(), mid: false, surface: None }));
    let ztopo = k.z0 + k.t;
    match k.via {
        Via::Aresta => {
            let edge = aresta_da_web(&d, ztopo);
            let aba = d.add_feature(FeatureKind::SmCurveFlange(SmCurveFlange { edge, length: f(k.len), flip: k.flip, angle: "90".into(), radius: None, side: 0, edge_key: None, so_aresta: false, reta: None }));
            (d, aba)
        }
        Via::Superficie => {
            let s = match &k.suporte {
                Suporte::Extrusao => {
                    let curva = d.add_geometry(RefKind::Spline { points: pts3(&k.pts, k.z0), closed: true, tangents: vec![] });
                    let ext = (k.pts.iter().map(|p| p[0].abs().max(p[1].abs())).fold(0., f64::max) * 2.).max(100.);
                    d.add_geometry(RefKind::SurfExtrude { curve: CurveRef::Ref(curva), dir: AxisRef::Origin(OriginAxis::Z), length: f(ext), length2: f(ext), until: None, until2: None, mais: vec![] })
                }
                Suporte::Loft { a, b, z1 } => {
                    let ca = d.add_geometry(RefKind::Spline { points: pts3(a, 0.), closed: true, tangents: vec![] });
                    let cb = d.add_geometry(RefKind::Spline { points: pts3(b, *z1), closed: true, tangents: vec![] });
                    d.add_geometry(RefKind::SurfLoft { sections: vec![CurveRef::Ref(ca), CurveRef::Ref(cb)], guide: None, ruled: true, closed: false, opts: Default::default() })
                }
            };
            // o ponto da face base: o centro do contorno (o primeiro ponto cai na borda)
            let c = k.pts.iter().fold([0., 0.], |a, p| [a[0] + p[0] / k.pts.len() as f64, a[1] + p[1] / k.pts.len() as f64]);
            let aba = d.add_feature(FeatureKind::SmSurfFlange(SmSurfFlange { support: SurfRef::Ref(s), face: [c[0], c[1], ztopo], length: f(k.len), radius: None, flip: k.flip, keep_base: false, mode: 0, angle: "90".into(), limites: Default::default(), side: 0, inv_lado: false }));
            (d, aba)
        }
    }
}

/// Volume pela malha (teorema da divergência nos triângulos).
pub fn volume_da_malha(forma: &Shape, deflexao: f64) -> f64 {
    let m = forma.mesh(deflexao).expect("malha");
    let p = |i: u32| {
        let k = i as usize * 3;
        [m.positions[k] as f64, m.positions[k + 1] as f64, m.positions[k + 2] as f64]
    };
    let mut v = 0.;
    for t in m.indices.chunks_exact(3) {
        let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
        v += a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0]);
    }
    v / 6.
}

/// Caixa dos vértices de uma malha fina.
pub fn caixa_fina(forma: &Shape, deflexao: f64) -> ([f64; 3], [f64; 3]) {
    let m = forma.mesh(deflexao).expect("malha");
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in m.positions.chunks_exact(3) {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i] as f64);
            hi[i] = hi[i].max(p[i] as f64);
        }
    }
    (lo, hi)
}

/// Área e perímetro de um contorno fechado (polígono).
pub fn area_e_perimetro(p: &[[f64; 2]]) -> (f64, f64) {
    let (mut a, mut l) = (0., 0.);
    for i in 0..p.len() {
        let (u, v) = (p[i], p[(i + 1) % p.len()]);
        a += u[0] * v[1] - v[0] * u[1];
        l += (v[0] - u[0]).hypot(v[1] - u[1]);
    }
    (a.abs() / 2., l)
}

/// Volumes teóricos de aba de 90° num contorno fechado convexo (giro 2π): web, total dobrada, total planificada.
pub fn teoria(cont: &[[f64; 2]], t: f64, r: f64, len: f64) -> (f64, f64, f64) {
    teoria_no_angulo(cont, t, r, len, 90.)
}

/// `teoria` com o ângulo da aba em graus. Num suporte por loft a aba segue a inclinação dele: na fuselagem de 1200 para
/// 800 em 3000 mm a parede inclina atan(200 / 3000) = 3,8°, e a aba para baixo sai com 86,2°. Só isso tira 0,74 % do
/// volume da aba na conta de 90°.
pub fn teoria_no_angulo(cont: &[[f64; 2]], t: f64, r: f64, len: f64, ang: f64) -> (f64, f64, f64) {
    let (area, l) = area_e_perimetro(cont);
    let a = ang.to_radians();
    let dev = a * (r + K * t) + len;
    let sec = a * t * (r + t / 2.) + len * t;
    let q = ((r + t).powi(3) - r.powi(3)) / 3. * (1. - a.cos()) + len * t * ((r + t / 2.) * a.sin() + len / 2. * a.cos());
    let phi = std::f64::consts::TAU;
    let web = area * t;
    (web, web + sec * l + q * phi, web + t * (dev * l + dev * dev * phi / 2.))
}

pub struct Medida {
    pub status: Status,
    pub volume: f64,
    pub lo: [f64; 3],
    pub hi: [f64; 3],
    pub segundos: f64,
    /// ângulo da aba que o comando usou (o do suporte, nem sempre 90°)
    pub ang: f64,
}

/// Monta, recalcula e confere o que vale para todo caso: status sem erro (aviso só de conformação), um corpo
/// só, forma válida e não vazia. Devolve a medição.
pub fn roda(k: &Caso) -> Medida {
    let _vez = divide_a_vez();
    mede(k)
}

/// Como `confere`, sem nenhum outro teste do arquivo ao mesmo tempo.
fn confere_sozinho(k: &Caso, cont: &[[f64; 2]], tol: f64) -> Medida {
    let m = {
        let _vez = VEZ.write().unwrap_or_else(|e| e.into_inner());
        mede(k)
    };
    confere_medida(k, cont, tol, m)
}

fn mede(k: &Caso) -> Medida {
    let (d, aba) = monta(k);
    let t0 = Instant::now();
    let r = recompute(&d);
    let segundos = t0.elapsed().as_secs_f64();
    let estado = if k.flat { "planificada" } else { "dobrada" };
    let ang = r.conformacoes.iter().find(|(id, _)| *id == aba).map_or(90., |(_, a)| a.aba.ang);
    let status = r.status[&aba].clone();
    match &status {
        Status::Ok => {}
        Status::Warning(m) => assert!(m.contains("conformação") || m.contains("canto vivo"), "{}: {estado}: aviso inesperado: {m}", k.nome),
        outro => panic!("{}: {estado}: {outro:?}", k.nome),
    }
    assert_eq!(r.bodies.len(), 1, "{}: {estado}: um corpo só", k.nome);
    let forma = final_shape(&d).expect("forma final");
    assert!(forma.is_valid(), "{}: {estado}: forma inválida", k.nome);
    let defl: f64 = std::env::var("FENKRA_DEFL").ok().and_then(|v| v.parse().ok()).unwrap_or(0.05);
    let volume = volume_da_malha(&forma, defl);
    let (lo, hi) = caixa_fina(&forma, 0.05);
    Medida { status, volume, lo, hi, segundos, ang }
}

/// Confere a medição contra a teoria e escreve a linha da tabela.
fn confere(k: &Caso, cont: &[[f64; 2]], tol: f64) -> Medida {
    confere_medida(k, cont, tol, roda(k))
}

fn confere_medida(k: &Caso, cont: &[[f64; 2]], tol: f64, m: Medida) -> Medida {
    let (web, dobrada, plana) = teoria_no_angulo(cont, k.t, k.r, k.len, m.ang);
    let teorico = if k.flat { plana } else { dobrada };
    let erro = (m.volume - teorico) / (teorico - web);
    let aviso = matches!(m.status, Status::Warning(_));
    println!(
        "| {} | {} | {} | {} | {:.0} | {:.0} | {:+.2} % | {:.1} s | {} |",
        k.nome,
        if k.via == Via::Aresta { "aresta" } else { "superfície" },
        if k.flip { "baixo" } else { "cima" },
        if k.flat { "planificada" } else { "dobrada" },
        m.volume,
        teorico,
        erro * 100.,
        m.segundos,
        if aviso { "aviso" } else { "ok" }
    );
    assert!(erro.abs() < tol, "{} ({}): volume {:.0} contra {:.0} (erro de {:.2} % do volume da aba)", k.nome, if k.flat { "planificada" } else { "dobrada" }, m.volume, teorico, erro * 100.);
    // caixa em z: a web de t e a aba que sobe (ou desce) r·(1 − cos a) + comprimento·sen a; com a > 90° a ponta mais
    // alta é a da face de fora, t·|cos a| acima. Com 90° dá t + r + comprimento
    let (sen, cos) = m.ang.to_radians().sin_cos();
    let extensao_z = if k.flat { k.t } else { k.t + k.r * (1. - cos) + k.len * sen + k.t * (-cos).max(0.) };
    assert!((m.hi[2] - m.lo[2] - extensao_z).abs() < 0.3, "{}: caixa em z {:.2} contra {:.2}", k.nome, m.hi[2] - m.lo[2], extensao_z);
    // caixa em x e y: a do contorno mais o quanto a aba avança para fora (r + t dobrada; D planificada)
    let fora = if k.flat { k.dev() } else if cos > 0. { (k.r + k.t) * sen + k.len * cos } else { k.r + k.t };
    let (cx0, _) = cont.iter().fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p[0]), a.1.max(p[0])));
    let (cy0, cy1) = cont.iter().fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p[1]), a.1.max(p[1])));
    assert!((m.lo[0] - (cx0 - fora)).abs() < 1.5, "{}: x mínimo {:.2} contra {:.2}", k.nome, m.lo[0], cx0 - fora);
    assert!((m.lo[1] - (cy0 - fora)).abs() < 1.5 && (m.hi[1] - (cy1 + fora)).abs() < 1.5, "{}: y {:.2}..{:.2} contra {:.2}..{:.2}", k.nome, m.lo[1], m.hi[1], cy0 - fora, cy1 + fora);
    m
}

fn caso(nome: &str, pts: Vec<[f64; 2]>, t: f64, len: f64, via: Via, flip: bool, flat: bool) -> Caso {
    Caso { nome: nome.into(), pts, z0: 0., t, r: t, len, via, flip, suporte: Suporte::Extrusao, flat }
}

/// Nervura planificada: chapa de 1 mm com aba de 8 mm para cima; chapa de 2 mm com aba de 25 mm para baixo; por
/// aresta e por superfície, nas duas cordas. A faixa é o anel da conformação (borda livre deslocada de `D`).
#[test]
fn nervura_naca_planificada_aresta_e_superficie() {
    if !kernel_disponivel() {
        return;
    }
    let (c2000, c1500) = (naca2412_rombo(2000., 2000), naca2412_rombo(1500., 2000));
    for (via, flip) in [(Via::Aresta, false), (Via::Aresta, true), (Via::Superficie, false), (Via::Superficie, true)] {
        let (t, len) = if flip { (2., 25.) } else { (1., 8.) };
        confere(&caso(&format!("NACA 2412, corda 2000, t {t}, aba {len}"), naca2412_rombo(2000., 60), t, len, via.clone(), flip, true), &c2000, 0.06);
    }
    for via in [Via::Aresta, Via::Superficie] {
        confere(&caso("NACA 2412, corda 1500, t 1.5, aba 15", naca2412_rombo(1500., 60), 1.5, 15., via, false, true), &c1500, 0.06);
    }
}

/// Nervura dobrada (aba para cima, aresta). A varredura leva uns 8 s; a união com a web (spline de 139 pontos) era
/// a booleana geral, de 100 a 500 s e às vezes recusada, e agora é a costura das arestas livres (alguns segundos).
#[test]
fn nervura_naca_dobrada_aresta() {
    if !kernel_disponivel() {
        return;
    }
    let cont = naca2412_rombo(2000., 2000);
    confere(&caso("NACA 2412, corda 2000, t 1, aba 8", naca2412_rombo(2000., 60), 1., 8., Via::Aresta, false, false), &cont, 0.06);
}

/// A nervura dobrada sai da costura das arestas (sem booleana geral): o corpo resultante é um sólido válido e de
/// um corpo só, aceita um furo que atravessa a borda da chapa e a dobra, e um no meio da chapa, longe de tudo. O corte
/// junta as faces do mesmo plano; com um cotovelo de 0,6° entre dois trechos do caminho da dobra, a aba se sobrepunha
/// 0,02 mm no topo e qualquer corte, em qualquer lugar, saía inválido.
#[test]
fn nervura_dobrada_costurada_aceita_furo_na_borda() {
    if !kernel_disponivel() {
        return;
    }
    use fenkra_kernel::{Bool, HoleShape};
    let _vez = divide_a_vez();
    let k = caso("NACA 2412, corda 2000, t 1, aba 8", naca2412_rombo(2000., 60), 1., 8., Via::Aresta, false, false);
    let (d, _) = monta(&k);
    let forma = final_shape(&d).expect("forma final");
    assert!(forma.is_valid());
    let v0 = volume_da_malha(&forma, 0.05);
    let longe = Shape::hole_tool([300., 0., -5.], [0., 0., 1.], 8., 30., HoleShape::Simple).expect("ferramenta de furo");
    let furada = forma.boolean(&longe, Bool::Cut).expect("o furo no meio da chapa");
    assert!(furada.is_valid(), "o furo longe da borda deixou a forma inválida");
    // π · 4² · 1 = 50,27 mm³
    let tirado = v0 - volume_da_malha(&furada, 0.05);
    assert!((tirado - 50.27).abs() < 2., "o furo no meio tirou {tirado:.2} mm³");
    // o furo de 8 mm no bordo de ataque (x = 4: corta a chapa, a dobra e a parede) até passar da aba
    let furo = Shape::hole_tool([4., 0., -5.], [0., 0., 1.], 8., 30., HoleShape::Simple).expect("ferramenta de furo");
    let t0 = Instant::now();
    let furada = forma.boolean(&furo, Bool::Cut).expect("o furo na borda costurada");
    let seg = t0.elapsed().as_secs_f64();
    assert!(furada.is_valid(), "forma com furo inválida");
    let v1 = volume_da_malha(&furada, 0.05);
    let tirado = v0 - v1;
    // o cilindro de 8 mm tira no máximo a chapa (1), o raio de dobra e a parede (até t + r + 8 = 10): menos que 500 mm³
    assert!(tirado > 5. && tirado < 500., "o furo tirou {tirado:.1} mm³");
    println!("furo na borda costurada: tirou {tirado:.1} mm³ em {seg:.1} s");
    assert!(seg < 60., "o furo na forma costurada levou {seg:.1} s");
}

#[test]
fn caverna_oval_1200_por_900_aresta_e_superficie() {
    if !kernel_disponivel() {
        return;
    }
    let cont = oval(600., 450., 4000);
    for via in [Via::Aresta, Via::Superficie] {
        for flip in [false, true] {
            for flat in [false, true] {
                confere(&caso("oval 1200 x 900, t 1.2, aba 12", oval(600., 450., 96), 1.2, 12., via.clone(), flip, flat), &cont, 0.06);
            }
        }
    }
}

/// Asa enflechada: loft entre o aerofólio de corda 2000 e o de corda 1500 (envergadura 4000, recuo 600); a
/// nervura fica na estação 1500, e o suporte da aba é a superfície do loft.
#[test]
fn nervura_na_asa_enflechada_suporte_loft() {
    if !kernel_disponivel() {
        return;
    }
    let (a, b) = (naca2412_rombo(2000., 60), naca2412_rombo(1500., 60));
    let u = 1500. / 4000.;
    let estacao = mistura(&a, &b, 600., u);
    // o mesmo contorno fino da estação, para a teoria
    let cont = mistura(&naca2412_rombo(2000., 2000), &naca2412_rombo(1500., 2000), 600., u);
    for flat in [true] {
        let mut k = caso("asa enflechada 2000 -> 1500, estação 1500", estacao.clone(), 1.5, 15., Via::Superficie, false, flat);
        k.z0 = 1500.;
        k.suporte = Suporte::Loft { a: a.clone(), b: b.iter().map(|p| [p[0] + 600., p[1]]).collect(), z1: 4000. };
        confere(&k, &cont, 0.08);
    }
}

/// B589: asa enflechada dobrada (suporte = loft). A web é a seção do loft, e a borda dela e o caminho da dobra se
/// afastam até 0,08 mm: a costura com essa folga era recusada e a união caía na booleana geral (209 s, −4,09 % do
/// volume da aba). A chapa refeita com as arestas da própria aba divide a mesma aresta com ela.
#[test]
fn nervura_na_asa_enflechada_dobrada_suporte_loft() {
    if !kernel_disponivel() {
        return;
    }
    let (a, b) = (naca2412_rombo(2000., 60), naca2412_rombo(1500., 60));
    let u = 1500. / 4000.;
    let estacao = mistura(&a, &b, 600., u);
    let cont = mistura(&naca2412_rombo(2000., 2000), &naca2412_rombo(1500., 2000), 600., u);
    let mut k = caso("asa enflechada 2000 -> 1500, estação 1500", estacao, 1.5, 15., Via::Superficie, false, false);
    k.z0 = 1500.;
    k.suporte = Suporte::Loft { a, b: b.iter().map(|p| [p[0] + 600., p[1]]).collect(), z1: 4000. };
    let m = confere_sozinho(&k, &cont, 0.01);
    assert!(m.segundos < 20., "a dobra levou {:.1} s", m.segundos);
}

/// Fuselagem por loft com a aba para baixo (flip). Eram dois problemas. O volume: a aba segue o suporte e sai com 86,2°,
/// mas a conta era de 90°, que tem 0,74 % a mais; dos −1,19 % medidos sobram −0,45 %, o de sempre nas ovais. O tempo (80 s):
/// a borda da web e a dobra se afastam 0,076 mm, a costura era recusada e a união caía na booleana geral; a chapa refeita
/// com as arestas da aba (B589) dispensa as duas.
#[test]
fn caverna_na_fuselagem_loft_aba_para_baixo() {
    if !kernel_disponivel() {
        return;
    }
    let (a, b) = (oval(600., 450., 96), oval(400., 300., 96));
    let estacao = mistura(&a, &b, 0., 0.5);
    let cont = mistura(&oval(600., 450., 4000), &oval(400., 300., 4000), 0., 0.5);
    let mut k = caso("fuselagem 1200x900 -> 800x600, estação 1500", estacao, 1.2, 12., Via::Superficie, true, false);
    k.z0 = 1500.;
    k.suporte = Suporte::Loft { a, b, z1: 3000. };
    let m = confere_sozinho(&k, &cont, 0.01);
    assert!((m.ang - 86.6).abs() < 0.7, "a aba segue o suporte: entre 90° − atan(200/3000) e 90° − atan(150/3000), veio {:.2}°", m.ang);
    assert!(m.segundos < 30., "a dobra levou {:.1} s", m.segundos);
}

/// Fuselagem de dupla curvatura: loft entre ovais de 1200 × 900 e 800 × 600 em 3000 mm; a caverna fica na estação 1500.
#[test]
fn caverna_na_fuselagem_loft_de_ovais() {
    if !kernel_disponivel() {
        return;
    }
    let (a, b) = (oval(600., 450., 96), oval(400., 300., 96));
    let estacao = mistura(&a, &b, 0., 0.5);
    let cont = mistura(&oval(600., 450., 4000), &oval(400., 300., 4000), 0., 0.5);
    for flip in [false] {
        for flat in [false, true] {
            let mut k = caso("fuselagem 1200x900 -> 800x600, estação 1500", estacao.clone(), 1.2, 12., Via::Superficie, flip, flat);
            k.z0 = 1500.;
            k.suporte = Suporte::Loft { a: a.clone(), b: b.clone(), z1: 3000. };
            confere(&k, &cont, 0.08);
        }
    }
}

/// O nariz do aerofólio (raio de uns 24 mm) pede conformação além do limite: aviso com o trecho, o valor e o
/// comprimento de aba que cabe, nunca erro; e a oval grande, com aba baixa, fica dentro do limite.
#[test]
fn aviso_de_conformacao_no_nariz_e_no_bordo_de_fuga() {
    if !kernel_disponivel() {
        return;
    }
    let nervura = roda(&caso("nariz", naca2412_rombo(1500., 60), 1.5, 15., Via::Aresta, false, true));
    let Status::Warning(m) = &nervura.status else { panic!("esperava aviso de conformação, veio {:?}", nervura.status) };
    assert!(m.contains("enruga") && m.contains("alívio") && m.contains("aba nesse trecho"), "{m}");
    let oval_grande = roda(&caso("oval", oval(600., 450., 96), 1.2, 8., Via::Aresta, false, true));
    assert_eq!(oval_grande.status, Status::Ok, "{:?}", oval_grande.status);
}

/// B579: o recálculo entrega a deformação ponto a ponto (o que o app pinta no mapa de deformação): a nervura
/// de aerofólio planificada tem o nariz que enruga (falha) e o dorso que está bom (ok), com a borda convexa
/// contraindo e o ventre levemente côncavo esticando; a oval grande com aba baixa não tem ponto em falha.
#[test]
fn recalculo_entrega_a_deformacao_ponto_a_ponto() {
    if !kernel_disponivel() {
        return;
    }
    use fenkra_solidos::chapa_hidro::{Regime, Risco};
    let _vez = divide_a_vez();
    let (d, aba) = monta(&caso("nariz", naca2412_rombo(1500., 60), 1.5, 15., Via::Aresta, false, true));
    let r = recompute(&d);
    let (_, a) = r.conformacoes.iter().find(|(id, _)| *id == aba).expect("a aba entrega a análise");
    assert!(a.pontos.len() > 100, "pontos da linha de dobra: {}", a.pontos.len());
    let n = |risco: Risco| a.pontos.iter().filter(|p| p.risco == risco).count();
    assert!(n(Risco::Falha) > 0, "o nariz de raio pequeno enruga");
    assert!(n(Risco::Ok) > 0, "o dorso do perfil está dentro do limite");
    // o nariz e o dorso são convexos (a borda contrai e a chapa engrossa); o ventre do perfil tem um trecho
    // levemente côncavo (estica e afina), então os dois regimes aparecem
    assert!(a.pontos.iter().any(|p| p.regime == Regime::Contracao && p.esp > 1.), "contração engrossa a borda");
    assert!(a.pontos.iter().filter(|p| p.regime == Regime::Estiramento).all(|p| p.esp < 1.), "estiramento afina a borda");
    // a mesma análise que gera o aviso
    assert!(matches!(r.status[&aba], Status::Warning(_)));
    // aba baixa na oval grande: sem trecho em falha
    let (d, aba) = monta(&caso("oval", oval(600., 450., 96), 1.2, 8., Via::Aresta, false, true));
    let r = recompute(&d);
    let (_, a) = r.conformacoes.iter().find(|(id, _)| *id == aba).expect("a aba entrega a análise");
    assert!(a.pontos.iter().all(|p| p.risco != Risco::Falha));
}

/// Grava a nervura dobrada (aba para cima) em `FENKRA_GRAVAR_DOC=<arquivo.fkp>`, para a captura do mapa de
/// deformação: `FENKRA_ABRIR=<arquivo.fkp> FENKRA_DEMO_DEFORMACAO=1 FENKRA_DEMO_FOTO=<png> FENKRA_DEMO_FOTO_ESPERA=60`.
/// `FENKRA_GRAVAR_CORDA=<mm>` troca a corda (padrão 2000; com 300 a aba de 12 mm e a chapa de 1,5 mm aparecem na captura).
#[test]
#[ignore = "só grava o documento da captura"]
fn grava_a_nervura_dobrada_para_a_captura() {
    let Ok(destino) = std::env::var("FENKRA_GRAVAR_DOC") else { return };
    let corda: f64 = std::env::var("FENKRA_GRAVAR_CORDA").ok().and_then(|v| v.parse().ok()).unwrap_or(2000.);
    let (t, len) = if corda < 1000. { (1.5, 12.) } else { (1., 8.) };
    let (d, _) = monta(&caso(&format!("NACA 2412, corda {corda}, t {t}, aba {len}"), naca2412_rombo(corda, 60), t, len, Via::Aresta, false, false));
    std::fs::write(destino, d.to_json()).expect("gravar o documento");
}

/// Bordo de fuga agudo de verdade (spline fechada que se fecha num canto de 14°, como no perfil de papel): a aba
/// ou sai válida, ou dá erro que diz onde o perfil fecha demais e o que fazer; nunca corpo vazio ou inválido
/// com status Ok.
#[test]
fn bordo_de_fuga_agudo_sai_valido_ou_explica_o_trecho() {
    if !kernel_disponivel() {
        return;
    }
    let _vez = divide_a_vez();
    for flat in [false, true] {
        let k = caso("NACA 2412 agudo, corda 1500", naca2412(1500., 60), 1.5, 15., Via::Aresta, false, flat);
        let (d, aba) = monta(&k);
        let r = recompute(&d);
        match &r.status[&aba] {
            Status::Error(m) => {
                assert!(m.contains("canto vivo") || m.contains("raio de curvatura"), "erro sem dizer o trecho: {m}");
                println!("bordo agudo ({}): {m}", if flat { "planificada" } else { "dobrada" });
            }
            outro => {
                let forma = final_shape(&d).expect("forma");
                assert!(forma.is_valid(), "status {outro:?} com forma inválida");
                let (web, dobrada, plana) = teoria(&naca2412(1500., 2000), 1.5, 1.5, 15.);
                let v = volume_da_malha(&forma, 0.02);
                assert!(v > web + 0.5 * ((if flat { plana } else { dobrada }) - web), "status {outro:?} mas sem a aba: {v:.0} contra {web:.0}");
            }
        }
    }
}

