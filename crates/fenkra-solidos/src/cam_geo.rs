// SPDX-License-Identifier: LGPL-2.1-or-later
//! Da peça calculada para a bancada CAM (B308): caixa, impressão da forma e geometria das faces e arestas
//! escolhidas, em curvas exatas aplainadas. Referência que não resolve vira erro; nada é escolhido em
//! silêncio no lugar dela.

use crate::geo3d::{any_perp, dist, dot, mul, norm, sub, unit};
use crate::refs::{find_edge, find_face, View};
use crate::{BodyResult, RecomputeResult};
use fenkra_core::cam::{AlvoCam, AlvoGeo, EixoFerramenta, Operacao, TipoOp};
use fenkra_core::Id;
use fenkra_kernel::{EdgeFormula, Mesh, Topology};
use std::f64::consts::{PI, TAU};

type V3 = [f64; 3];

/// Maior distância entre a curva exata e as cordas (mm).
pub const FLECHA: f64 = 0.002;

/// Corpo usinado: o escolhido, ou o primeiro com faces.
pub fn corpo(r: &RecomputeResult, coletor: Option<Id>) -> Option<&BodyResult> {
    match coletor {
        Some(c) => r.bodies.iter().find(|b| b.collector == c),
        None => r.bodies.iter().find(|b| !b.mesh.face_info.is_empty()),
    }
}

fn p3(v: &[f32], i: usize) -> V3 {
    [0, 1, 2].map(|k| f64::from(v[3 * i + k]))
}

/// Aresta `e` como polilinha.
fn aresta(m: &Mesh, e: usize) -> Vec<V3> {
    match m.edge_formula(e) {
        Some(EdgeFormula::Line { a, b }) => vec![a, b],
        Some(EdgeFormula::Conic { c, u, v, t0, t1 }) => {
            let r = norm(u).max(norm(v));
            let passo = 2. * (1. - (FLECHA / r.max(1e-9)).min(0.5)).acos();
            let n = ((t1 - t0).abs() / passo).ceil().max(2.) as usize;
            (0..=n).map(|k| t0 + (t1 - t0) * k as f64 / n as f64).map(|t| [0, 1, 2].map(|i| c[i] + u[i] * t.cos() + v[i] * t.sin())).collect()
        }
        None => {
            let nseg = m.edges.len() / 6;
            let (s0, s1) = (m.edge_ranges[e] as usize, m.edge_ranges.get(e + 1).map_or(nseg, |x| *x as usize));
            let mut l: Vec<V3> = vec![];
            for s in s0..s1.min(nseg) {
                if l.is_empty() {
                    l.push(p3(&m.edges, 2 * s));
                }
                l.push(p3(&m.edges, 2 * s + 1));
            }
            l
        }
    }
}

/// Caixa da peça: extremos das arestas exatas e, nas faces que incham para fora delas, os da malha.
pub fn caixa(b: &BodyResult) -> Option<[V3; 2]> {
    let m = &b.mesh;
    let mut c = [[f64::MAX; 3], [f64::MIN; 3]];
    let mut inclui = |p: V3| (0..3).for_each(|i| (c[0][i], c[1][i]) = (c[0][i].min(p[i]), c[1][i].max(p[i])));
    for e in 0..m.edge_ranges.len() {
        if let Some(EdgeFormula::Conic { c, u, v, t0, t1 }) = m.edge_formula(e) {
            // extremo da cônica em cada eixo: tan t = v/u
            for i in 0..3 {
                let t = v[i].atan2(u[i]);
                for k in -4..=4 {
                    let t = t + f64::from(k) * PI;
                    if t >= t0.min(t1) && t <= t0.max(t1) {
                        inclui([0, 1, 2].map(|i| c[i] + u[i] * t.cos() + v[i] * t.sin()));
                    }
                }
            }
        }
        aresta(m, e).into_iter().for_each(&mut inclui);
    }
    // a malha é f32: a casa do mícron basta e não treme
    for i in 0..m.positions.len() / 3 {
        let p = p3(&m.positions, i);
        inclui(p.map(|x| (x * 1000.).round() / 1000.));
    }
    (c[0][0] <= c[1][0]).then_some(c)
}

/// Texto que muda quando a forma muda: tipo, direção, área e ponto de cada face e os vértices.
pub fn impressao(b: &BodyResult) -> String {
    use std::fmt::Write;
    let q = |x: f64| (x * 1000.).round() as i64;
    let mut s = String::new();
    for f in &b.mesh.face_info {
        let _ = write!(s, "{}:{}:{:?}{:?};", f.kind, q(f.area), f.dir.map(q), f.point.map(q));
    }
    for v in &b.mesh.vertices {
        let _ = write!(s, "{},", q(f64::from(*v)));
    }
    s
}

fn topologia(m: &Mesh) -> Topology {
    Topology { faces: m.face_info.clone(), edge_mids: m.edge_mids.chunks_exact(3).map(|v| [v[0], v[1], v[2]].map(f64::from)).collect(), edge_faces: m.edge_faces.clone() }
}

fn triangulos(m: &Mesh, f: usize) -> &[u32] {
    let fim = m.face_ranges.get(f + 1).map_or(m.indices.len(), |x| *x as usize);
    &m.indices[m.face_ranges[f] as usize..fim]
}

/// Sem chave: a face da malha que passa pelo ponto, se for uma só.
fn face_no_ponto(m: &Mesh, p: V3) -> Option<usize> {
    let perto = |f: usize| triangulos(m, f).chunks_exact(3).map(|t| dist(p, fenkra_malha::bvh::ponto_no_triangulo(p, [0, 1, 2].map(|k| p3(&m.positions, t[k] as usize))))).fold(f64::MAX, f64::min);
    let v: Vec<usize> = (0..m.face_ranges.len()).filter(|f| perto(*f) < 0.05).collect();
    (v.len() == 1).then(|| v[0])
}

/// Geometria de cada alvo, no modelo. O erro diz qual se perdeu.
pub fn resolver(r: &RecomputeResult, alvos: &[AlvoCam]) -> Result<Vec<AlvoGeo>, String> {
    alvos.iter().enumerate().map(|(i, a)| um(r, a).map_err(|e| format!("{}ª: {e}", i + 1))).collect()
}

/// Alvos de uma operação: a de superfície recebe qualquer face, em triângulos; as outras, a forma exata.
pub fn da_operacao(r: &RecomputeResult, o: &Operacao) -> Result<Vec<AlvoGeo>, String> {
    if !matches!(o.tipo, TipoOp::Superficie { .. }) {
        return resolver(r, &o.alvos);
    }
    o.alvos.iter().enumerate().map(|(i, a)| malha_da_face(r, a).map_err(|e| format!("{}ª: {e}", i + 1))).collect()
}

fn malha_da_face(r: &RecomputeResult, a: &AlvoCam) -> Result<AlvoGeo, String> {
    let AlvoCam::Face { coletor, chave, ponto } = a else { return Err("escolha uma face, não uma aresta".into()) };
    let b = corpo(r, Some(*coletor)).ok_or("o corpo não existe mais")?;
    let m = &b.mesh;
    let topo = topologia(m);
    let v = View { topo: &topo, owners: &b.face_owner, roles: &b.face_role };
    let f = match chave {
        Some(k) => find_face(&v, k, Some(*ponto)).ok(),
        None => face_no_ponto(m, *ponto),
    }.ok_or("a face não foi encontrada")?;
    Ok(AlvoGeo::Malha(triangulos(m, f).chunks_exact(3).map(|t| {
        let mut p = [0, 1, 2].map(|k| p3(&m.positions, t[k] as usize));
        // a normal da malha aponta para fora: o triângulo segue o mesmo lado
        let (u, w) = (sub(p[1], p[0]), sub(p[2], p[0]));
        let n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
        if dot(n, p3(&m.normals, t[0] as usize)) < 0. {
            p.swap(1, 2);
        }
        p
    }).collect()))
}

fn um(r: &RecomputeResult, a: &AlvoCam) -> Result<AlvoGeo, String> {
    let (AlvoCam::Face { coletor, .. } | AlvoCam::Aresta { coletor, .. }) = a;
    let b = corpo(r, Some(*coletor)).ok_or("o corpo não existe mais")?;
    let m = &b.mesh;
    let topo = topologia(m);
    let v = View { topo: &topo, owners: &b.face_owner, roles: &b.face_role };
    match a {
        AlvoCam::Face { chave, ponto, .. } => {
            let f = match chave {
                Some(k) => find_face(&v, k, Some(*ponto)).ok(),
                None => face_no_ponto(m, *ponto),
            };
            face(m, f.ok_or("a face não foi encontrada")?)
        }
        AlvoCam::Aresta { chave, ponto, .. } => {
            let e = match chave {
                Some(k) => find_edge(&v, k, Some(*ponto)).ok(),
                None => {
                    let v: Vec<usize> = (0..topo.edge_mids.len()).filter(|e| dist(topo.edge_mids[*e], *ponto) < 0.05).collect();
                    (v.len() == 1).then(|| v[0])
                }
            };
            Ok(AlvoGeo::Aresta(aresta(m, e.ok_or("a aresta não foi encontrada")?)))
        }
    }
}

fn face(m: &Mesh, f: usize) -> Result<AlvoGeo, String> {
    let info = m.face_info.get(f).ok_or("a face não foi encontrada")?;
    match info.kind {
        0 => plana(m, f),
        1 => cilindro(m, f),
        _ => Err("a face não é plana nem cilíndrica".into()),
    }
}

/// Normal para fora do sólido, média das normais da malha.
fn normal_media(m: &Mesh, f: usize) -> Option<V3> {
    let mut n = [0.; 3];
    for i in triangulos(m, f) {
        let q = p3(&m.normals, *i as usize);
        (0..3).for_each(|k| n[k] += q[k]);
    }
    unit(n)
}

fn plana(m: &Mesh, f: usize) -> Result<AlvoGeo, String> {
    let mut normal = m.face_info[f].dir;
    if normal_media(m, f).is_some_and(|n| dot(n, normal) < 0.) {
        normal = mul(normal, -1.);
    }
    // arestas da face; a que tem a face dos dois lados é costura
    let mut soltas: Vec<Vec<V3>> = (0..m.edge_faces.len()).filter(|e| {
        let [a, b] = m.edge_faces[*e];
        (a as usize == f) != (b as usize == f)
    }).map(|e| aresta(m, e)).filter(|l| l.len() > 1).collect();
    let mut aneis = vec![];
    while let Some(mut l) = soltas.pop() {
        // f32 nas curvas sem fórmula: 0,005 fecha sem juntar vértices de verdade
        while dist(l[0], l[l.len() - 1]) > 0.005 || l.len() < 3 {
            let fim = l[l.len() - 1];
            let (k, vira, d) = soltas.iter().enumerate().flat_map(|(k, s)| [(k, false, dist(s[0], fim)), (k, true, dist(s[s.len() - 1], fim))]).min_by(|a, b| a.2.total_cmp(&b.2)).ok_or("o contorno da face não fecha")?;
            if d > 0.005 {
                return Err("o contorno da face não fecha".into());
            }
            let mut s = soltas.swap_remove(k);
            if vira {
                s.reverse();
            }
            l.extend(s.into_iter().skip(1));
        }
        l.pop();
        aneis.push(l);
    }
    if aneis.is_empty() {
        return Err("a face não tem contorno".into());
    }
    Ok(AlvoGeo::Face { normal, aneis })
}

/// Eixo, raio com sinal (positivo = eixo, negativo = furo) e pontos de uma face cilíndrica.
fn medida(m: &Mesh, f: usize) -> Option<(V3, V3, f64, Vec<V3>)> {
    let d = unit(m.face_info[f].dir)?;
    let v: Vec<(V3, V3)> = triangulos(m, f).iter().map(|i| (p3(&m.positions, *i as usize), p3(&m.normals, *i as usize))).collect();
    let (p, n) = *v.first()?;
    // o par de normais mais aberto dá o raio com o menor erro
    let (q, k) = *v.iter().max_by(|a, b| norm(sub(a.1, n)).total_cmp(&norm(sub(b.1, n))))?;
    let (dn, dp) = (sub(k, n), sub(q, p));
    let dp = sub(dp, mul(d, dot(dp, d)));
    let r = dot(dp, dn) / dot(dn, dn).max(1e-12);
    if !r.is_finite() || r.abs() < 1e-6 {
        return None;
    }
    let mut centro = sub(p, mul(n, r));
    let mut raio = r;
    // aresta circular da própria face: centro e raio exatos
    for e in (0..m.edge_faces.len()).filter(|e| m.edge_faces[*e].contains(&(f as u32))) {
        if let Some(EdgeFormula::Conic { c, u, v, .. }) = m.edge_formula(e) {
            let (a, b) = (norm(u), norm(v));
            if (a - b).abs() < 1e-6 && dot(u, d).abs() < 1e-6 * a && dot(v, d).abs() < 1e-6 * a && (a - r.abs()).abs() < 0.01 + 1e-3 * a {
                (centro, raio) = (c, a.copysign(r));
                break;
            }
        }
    }
    Some((d, centro, raio, v.into_iter().map(|x| x.0).collect()))
}

fn cilindro(m: &Mesh, f: usize) -> Result<AlvoGeo, String> {
    let (d, c, r, mut pts) = medida(m, f).ok_or("a face cilíndrica não pôde ser medida")?;
    let (x, y) = { let x = any_perp(d); (x, [d[1] * x[2] - d[2] * x[1], d[2] * x[0] - d[0] * x[2], d[0] * x[1] - d[1] * x[0]]) };
    // maior vão de ângulo sem parede
    let vao = |pts: &[V3]| {
        let mut a: Vec<f64> = pts.iter().map(|p| sub(*p, c)).map(|q| dot(q, y).atan2(dot(q, x))).collect();
        a.sort_by(f64::total_cmp);
        a.windows(2).map(|w| w[1] - w[0]).chain([TAU - (a[a.len() - 1] - a[0])]).fold(0., f64::max)
    };
    // cilindro partido em duas ou mais faces (comum em STEP): junta as vizinhas de mesmo eixo e raio
    let mut faces = vec![f];
    let mut i = 0;
    while i < faces.len() && vao(&pts) > 100_f64.to_radians() {
        for [a, b] in m.edge_faces.iter().copied() {
            let v = if a as usize == faces[i] { b } else if b as usize == faces[i] { a } else { continue } as usize;
            if faces.contains(&v) || m.face_info.get(v).is_none_or(|x| x.kind != 1) {
                continue;
            }
            if let Some((d2, c2, r2, mais)) = medida(m, v) {
                let fora = sub(c2, c);
                if dot(d, d2).abs() > 1. - 1e-6 && (r - r2).abs() < 0.005 && norm(sub(fora, mul(d, dot(fora, d)))) < 0.005 {
                    pts.extend(mais);
                    faces.push(v);
                }
            }
        }
        i += 1;
    }
    if vao(&pts) > 100_f64.to_radians() {
        return Err("a parede cilíndrica não dá a volta".into());
    }
    let (lo, hi) = pts.iter().map(|p| dot(sub(*p, c), d)).fold((f64::MAX, f64::MIN), |(a, b), t| (a.min(t), b.max(t)));
    let em = |t: f64| { let t = (t * 1e4).round() / 1e4; [0, 1, 2].map(|i| c[i] + d[i] * t) };
    Ok(AlvoGeo::Cilindro { a: em(lo), b: em(hi), raio: r.abs(), interno: r < 0. })
}

/// Faces cilíndricas externas cujo eixo tem a direção `d`: ponto do eixo e área de cada uma.
fn redondas(b: &BodyResult, d: V3) -> Vec<(V3, f64)> {
    let m = &b.mesh;
    (0..m.face_info.len()).filter(|f| m.face_info[*f].kind == 1).filter_map(|f| {
        let (e, c, r, _) = medida(m, f)?;
        (r > 0. && dot(e, d).abs() > 1. - 1e-6).then(|| (c, m.face_info[f].area))
    }).collect()
}

/// Ponto do eixo de torneamento na direção `d` (B587): o da maior área de cilindros externos no mesmo
/// eixo. Sem cilindro externo nessa direção não há eixo, e nada é adivinhado.
pub fn eixo_de_torno(b: &BodyResult, d: V3) -> Result<V3, String> {
    let d = unit(d).ok_or("a direção do eixo é nula")?;
    let v = redondas(b, d);
    let junto = |a: V3, c: V3| { let q = sub(a, c); norm(sub(q, mul(d, dot(q, d)))) < 0.01 };
    let area = |c: V3| v.iter().filter(|x| junto(x.0, c)).map(|x| x.1).sum::<f64>();
    v.iter().map(|x| x.0).max_by(|a, b| area(*a).total_cmp(&area(*b))).ok_or_else(|| "não há cilindro externo nesta direção; escolha outro lado para a ponta livre".into())
}

/// Lado sugerido para a ponta livre: a direção com mais área de cilindro externo.
pub fn lado_de_torno(b: &BodyResult) -> Option<EixoFerramenta> {
    let area = |e: EixoFerramenta| redondas(b, e.eixos()[2]).iter().map(|x| x.1).sum::<f64>();
    [EixoFerramenta::ZMais, EixoFerramenta::XMais, EixoFerramenta::YMais].into_iter().filter(|e| area(*e) > 0.).max_by(|a, b| area(*a).total_cmp(&area(*b)))
}

/// Furos da peça com o mesmo raio e a mesma direção do escolhido, ele incluído.
pub fn furos_iguais(r: &RecomputeResult, a: &AlvoCam) -> Vec<AlvoCam> {
    let (Ok(AlvoGeo::Cilindro { a: p, b: q, raio, interno: true }), AlvoCam::Face { coletor, .. }) = (um(r, a), a) else { return vec![] };
    let (Some(b), Some(d)) = (corpo(r, Some(*coletor)), unit(sub(q, p))) else { return vec![] };
    let m = &b.mesh;
    let mut eixos: Vec<V3> = vec![];
    let mut out = vec![];
    for f in 0..m.face_info.len() {
        if m.face_info[f].kind != 1 {
            continue;
        }
        if let Ok(AlvoGeo::Cilindro { a: p2, b: q2, raio: r2, interno: true }) = cilindro(m, f) {
            let reto = unit(sub(q2, p2)).is_some_and(|x| dot(x, d).abs() > 1. - 1e-6);
            // duas metades do mesmo furo contam uma vez
            let meio = [0, 1, 2].map(|i| 0.5 * (p2[i] + q2[i]));
            if reto && (r2 - raio).abs() < 0.005 && !eixos.iter().any(|e| dist(*e, meio) < 0.01) {
                eixos.push(meio);
                out.push(AlvoCam::Face { coletor: *coletor, chave: b.face_key(f), ponto: m.face_info[f].point });
            }
        }
    }
    out
}
