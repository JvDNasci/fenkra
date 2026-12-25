// SPDX-License-Identifier: LGPL-2.1-or-later
//! B493: regiões fechadas de um esboço com mais de um contorno.
//!
//! Como funciona no kernel: cada contorno fechado vira uma face plana. As faces são repartidas com as
//! booleanas 2D do kernel (comum e corte entre faces coplanares): o que cada par tem em comum e o que
//! sobra de cada lado viram pedaços separados, cada um sabendo quais contornos o envolvem. Essa lista
//! (pelas curvas do esboço) mais um ponto interno identificam a região quando o esboço muda. A extrusão
//! usa a união das faces escolhidas como perfil.

use super::*;
use fenkra_core::RegiaoEsboco;
use fenkra_kernel::{Loop2, Seg2};

/// Acima disto o custo das booleanas (quadrático) deixa de valer a pena para uma lista na tela.
const MAX_CONTORNOS: usize = 32;
const AREA_MINIMA: f64 = 1e-7;

/// Uma região calculada.
pub struct Regiao {
    pub face: Shape,
    pub area: f64,
    pub id: RegiaoEsboco,
    /// curvas de cada contorno que a envolve
    pub contornos: Vec<Vec<Id>>,
}

/// Região pronta para a tela: malha e contorno em coordenadas do mundo.
#[derive(Clone, Debug, PartialEq)]
pub struct RegiaoViz {
    pub id: RegiaoEsboco,
    pub area: f64,
    pub triangulos: Vec<[f32; 3]>,
    /// pares de pontos (segmentos)
    pub contorno: Vec<[f32; 3]>,
    /// curvas de cada contorno que a envolve
    pub contornos: Vec<Vec<Id>>,
}

fn seg_no_meio(s: &Seg2) -> Vec<[f64; 2]> {
    match s {
        Seg2::Line(a, b) => vec![[(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.]],
        Seg2::Arc(_, m, _) => vec![*m],
        Seg2::Circle(c, r) => vec![[c[0] + r, c[1]], [c[0], c[1] + r]],
        Seg2::Spline(p) if p.len() > 2 => vec![p[p.len() / 2]],
        Seg2::Spline(p) => vec![[(p[0][0] + p[p.len() - 1][0]) / 2., (p[0][1] + p[p.len() - 1][1]) / 2.]],
        Seg2::Ellipse(c, m, r, t0, t1) => {
            let t = (t0 + t1) / 2.;
            let a = (m[0] * m[0] + m[1] * m[1]).sqrt().max(1e-12);
            let u = [m[0] / a, m[1] / a];
            vec![[c[0] + u[0] * a * t.cos() - u[1] * r * t.sin(), c[1] + u[1] * a * t.cos() + u[0] * r * t.sin()]]
        }
    }
}

fn dist_polilinha(p: [f64; 2], l: &[[f64; 2]]) -> f64 {
    l.windows(2)
        .map(|w| {
            let (a, b) = (w[0], w[1]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy).max(1e-18)).clamp(0., 1.);
            ((p[0] - a[0] - t * dx).powi(2) + (p[1] - a[1] - t * dy).powi(2)).sqrt()
        })
        .fold(f64::MAX, f64::min)
}

/// Curvas do esboço (não de construção) que formam o contorno.
fn curvas_do_contorno(l: &Loop2, sk: &EvalSketch) -> Vec<Id> {
    let mut ids: Vec<Id> = l
        .iter()
        .flat_map(seg_no_meio)
        .filter_map(|p| {
            sk.curves
                .iter()
                .filter(|(id, _)| !sk.cons.contains(id))
                .map(|(id, c)| (dist_polilinha(p, c), *id))
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1 .0.cmp(&b.1 .0)))
                .map(|x| x.1)
        })
        .collect();
    ids.sort_by_key(|i| i.0);
    ids.dedup();
    ids
}

fn pedacos(s: &Shape) -> Vec<Shape> {
    (0..s.face_count()).filter_map(|i| s.nth_face(i).ok()).filter(|f| f.mass().area > AREA_MINIMA).collect()
}

/// Centro do maior triângulo da face, nas coordenadas do plano.
fn ponto_interno(face: &Shape, frame: &Frame) -> Option<[f64; 2]> {
    let m = face.mesh(0.01).ok()?;
    let p = |k: u32| [0, 1, 2].map(|i| m.positions[k as usize * 3 + i] as f64);
    let t = m.indices.chunks_exact(3).max_by(|a, b| {
        let area = |t: &[u32]| {
            let c = fenkra_kernel::cross(geo3d::sub(p(t[1]), p(t[0])), geo3d::sub(p(t[2]), p(t[0])));
            geo3d::dot(c, c)
        };
        area(a).total_cmp(&area(b))
    })?;
    let c = [0, 1, 2].map(|i| (p(t[0])[i] + p(t[1])[i] + p(t[2])[i]) / 3.);
    let d = geo3d::sub(c, frame.origin);
    Some([geo3d::dot(d, frame.x), geo3d::dot(d, fenkra_kernel::cross(frame.normal, frame.x))])
}

/// As caixas envolventes não se encostam: não há nada em comum.
fn longe(a: &Shape, b: &Shape) -> bool {
    let (Some((amin, amax)), Some((bmin, bmax))) = (a.bbox(), b.bbox()) else { return false };
    (0..3).any(|i| amin[i] > bmax[i] || bmin[i] > amax[i])
}

/// Reparte os contornos fechados do esboço em regiões que não se sobrepõem.
pub fn calcular(frame: &Frame, sk: &EvalSketch) -> Result<Vec<Regiao>, String> {
    let k = |e: KernelError| e.0;
    if sk.loops.len() > MAX_CONTORNOS {
        return Err(format!("o sketch tem contornos demais para separar em regiões (o limite é {MAX_CONTORNOS})"));
    }
    let mut partes: Vec<(Shape, Vec<usize>)> = vec![];
    for (i, l) in sk.loops.iter().enumerate() {
        let face = Shape::face(frame, std::slice::from_ref(l)).map_err(k)?;
        let mut resto = face.clone();
        let mut novas = vec![];
        for (r, dentro) in partes {
            // furos espalhados numa chapa: sem este atalho seriam centenas de booleanas por recálculo
            if longe(&r, &face) {
                novas.push((r, dentro));
                continue;
            }
            let comum = pedacos(&r.boolean(&face, Bool::Common).map_err(k)?);
            if comum.is_empty() {
                novas.push((r, dentro));
                continue;
            }
            resto = resto.boolean(&r, Bool::Cut).map_err(k)?;
            novas.extend(pedacos(&r.boolean(&face, Bool::Cut).map_err(k)?).into_iter().map(|p| (p, dentro.clone())));
            let mut com = dentro.clone();
            com.push(i);
            novas.extend(comum.into_iter().map(|p| (p, com.clone())));
        }
        novas.extend(pedacos(&resto).into_iter().map(|p| (p, vec![i])));
        partes = novas;
    }
    let curvas: Vec<Vec<Id>> = sk.loops.iter().map(|l| curvas_do_contorno(l, sk)).collect();
    Ok(partes
        .into_iter()
        .filter_map(|(face, dentro)| {
            let mut ids: Vec<Id> = dentro.iter().flat_map(|i| curvas[*i].iter().copied()).collect();
            ids.sort_by_key(|i| i.0);
            ids.dedup();
            let ponto = ponto_interno(&face, frame)?;
            let area = face.mass().area;
            let contornos = dentro.iter().map(|i| curvas[*i].clone()).collect();
            Some(Regiao { face, area, id: RegiaoEsboco { ponto, curvas: ids }, contornos })
        })
        .collect())
}

/// O ponto do plano cai dentro da malha da face?
fn contem(face: &Shape, frame: &Frame, q: [f64; 2]) -> bool {
    let Ok(m) = face.mesh(0.01) else { return false };
    let y = fenkra_kernel::cross(frame.normal, frame.x);
    let p = |k: u32| {
        let d = geo3d::sub([0, 1, 2].map(|i| m.positions[k as usize * 3 + i] as f64), frame.origin);
        [geo3d::dot(d, frame.x), geo3d::dot(d, y)]
    };
    m.indices.chunks_exact(3).any(|t| {
        let lado = |a: [f64; 2], b: [f64; 2]| (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
        let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
        let s = [lado(a, b), lado(b, c), lado(c, a)];
        s.iter().all(|v| *v >= -1e-9) || s.iter().all(|v| *v <= 1e-9)
    })
}

/// Regiões que podem ser a escolhida, pelas curvas: as envolvidas pelo mesmo conjunto ou, se nenhuma,
/// aquelas cujo contorno só ganhou curvas (o arco de um filete, o pedaço de uma linha dividida). Todas
/// as curvas gravadas precisam continuar lá, e todo contorno precisa ter alguma delas: contorno que
/// sumiu ou que passou a cobrir a região é outra região, e quem escolheu tem de decidir de novo.
pub fn candidatas(regioes: &[(&RegiaoEsboco, &[Vec<Id>])], escolha: &RegiaoEsboco) -> Vec<usize> {
    let quais = |f: &dyn Fn(&RegiaoEsboco, &[Vec<Id>]) -> bool| -> Vec<usize> { regioes.iter().enumerate().filter(|(_, (id, c))| f(id, c)).map(|(i, _)| i).collect() };
    let iguais = quais(&|id, _| id.curvas == escolha.curvas);
    if !iguais.is_empty() || escolha.curvas.is_empty() {
        return iguais;
    }
    quais(&|id, contornos| escolha.curvas.iter().all(|c| id.curvas.contains(c)) && contornos.iter().all(|c| c.iter().any(|x| escolha.curvas.contains(x))))
}

/// Qual região calculada corresponde à escolha gravada. Vale primeiro o conjunto de curvas que a
/// envolvem; o ponto desempata (e é o único critério de quem só informou o ponto, pela linha de comando).
pub fn achar(regioes: &[Regiao], frame: &Frame, escolha: &RegiaoEsboco) -> Option<usize> {
    if escolha.curvas.is_empty() {
        return regioes.iter().position(|r| contem(&r.face, frame, escolha.ponto));
    }
    let lista: Vec<(&RegiaoEsboco, &[Vec<Id>])> = regioes.iter().map(|r| (&r.id, r.contornos.as_slice())).collect();
    let iguais = candidatas(&lista, escolha);
    match iguais.len() {
        0 => None,
        1 => Some(iguais[0]),
        _ => iguais.iter().copied().find(|i| contem(&regioes[*i].face, frame, escolha.ponto)).or_else(|| {
            let d = |i: &usize| {
                let p = regioes[*i].id.ponto;
                (p[0] - escolha.ponto[0]).powi(2) + (p[1] - escolha.ponto[1]).powi(2)
            };
            iguais.iter().copied().min_by(|a, b| d(a).total_cmp(&d(b)))
        }),
    }
}

/// Regiões para a tela: só quando há o que escolher (dois contornos ou mais).
fn para_exibir(frame: &Frame, sk: &EvalSketch) -> Vec<RegiaoViz> {
    if sk.loops.len() < 2 {
        return vec![];
    }
    let Ok(regioes) = calcular(frame, sk) else { return vec![] };
    regioes
        .into_iter()
        .filter_map(|r| {
            let m = r.face.mesh(0.02).ok()?;
            let p = |k: usize| [m.positions[k * 3], m.positions[k * 3 + 1], m.positions[k * 3 + 2]];
            let triangulos = m.indices.iter().map(|k| p(*k as usize)).collect();
            let contorno = m.edges.chunks_exact(6).flat_map(|s| [[s[0], s[1], s[2]], [s[3], s[4], s[5]]]).collect();
            Some(RegiaoViz { id: r.id, area: r.area, triangulos, contorno, contornos: r.contornos })
        })
        .collect()
}

/// [`para_exibir`] guardado no cache: só refaz quando os contornos, o plano ou as curvas mudam.
/// A chave leva "regiões" para não se confundir com a da sombra do mesmo sketch.
pub(crate) fn com_memoria(cache: &mut Cache, vivos: &mut std::collections::HashSet<(Id, u64)>, id: Id, frame: &Frame, sk: &EvalSketch) -> Vec<RegiaoViz> {
    if sk.loops.len() < 2 {
        return vec![];
    }
    let mut curvas: Vec<u64> = sk.curves.keys().filter(|c| !sk.cons.contains(c)).map(|c| c.0).collect();
    curvas.sort_unstable();
    let chave = (id, hash_of(&[&format!("regiões{:?}{:?}{curvas:?}", sk.loops, (frame.origin, frame.x, frame.normal))], 0));
    vivos.insert(chave);
    cache.regioes.entry(chave).or_insert_with(|| para_exibir(frame, sk)).clone()
}

impl Ctx<'_> {
    /// Perfil formado pelas regiões escolhidas (unidas), com parede fina se pedida.
    pub(crate) fn face_das_regioes(&self, frame: &Frame, sk: &EvalSketch, escolhas: &[RegiaoEsboco], thin: Option<&String>) -> Result<Shape, String> {
        let k = |e: KernelError| e.0;
        if sk.loops.is_empty() {
            return Err("escolher regiões pede um sketch com contorno fechado".into());
        }
        let regioes = calcular(frame, sk)?;
        let mut indices = vec![];
        for e in escolhas {
            let i = achar(&regioes, frame, e).ok_or("uma região escolhida não existe mais no sketch: escolha as regiões de novo")?;
            if !indices.contains(&i) {
                indices.push(i);
            }
        }
        let mut face = regioes[indices[0]].face.clone();
        for i in &indices[1..] {
            face = face.boolean(&regioes[*i].face, Bool::Fuse).map_err(k)?;
        }
        if let Some(t) = thin {
            face = face.thin(ev(t, &self.vars, "espessura da parede")?).map_err(k)?;
        }
        Ok(face)
    }
}
