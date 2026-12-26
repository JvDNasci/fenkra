// SPDX-License-Identifier: LGPL-2.1-or-later
//! Curar no modo Suavizar (B535): troca as faces de um casco aberto por uma face só, sem arestas
//! internas. A face nova passa pelo contorno do casco e por pontos do miolo; o maior afastamento medido
//! contra a malha original tem de caber na tolerância pedida, senão o comando recusa e diz o valor.

use super::*;
use crate::forma_brep::{dist_malha, poucos};
use geo3d::dist;

/// Pontos do miolo que a face nova persegue: mais que isso deixa o preenchimento lento e ondulado.
const GUIAS: usize = 80;
/// Pontos em que o afastamento é medido.
const MEDIDAS: usize = 400;

/// Divide um contorno fechado sem cantos em quatro trechos: o preenchimento não aceita um lado só.
fn em_quatro(mut lp: Vec<V3>) -> Vec<Vec<V3>> {
    if dist(lp[0], lp[lp.len() - 1]) > 1e-6 {
        lp.push(lp[0]);
    }
    let n = lp.len() - 1;
    (0..4).map(|k| lp[k * n / 4..=(k + 1) * n / 4].to_vec()).filter(|v| v.len() > 1).collect()
}

/// Pontos espalhados pela malha, inclusive no meio dos triângulos grandes: uma face plana só tem vértices
/// na borda, e medir só neles esconderia um canto vivo no meio do casco.
fn espalhar(m: &Mesh, passo: f64) -> Vec<V3> {
    let v = |i: u32| -> V3 { [0, 1, 2].map(|k| m.positions[3 * i as usize + k] as f64) };
    let mut out = vec![];
    for t in m.indices.chunks_exact(3) {
        let (a, b, c) = (v(t[0]), v(t[1]), v(t[2]));
        let lado = dist(a, b).max(dist(b, c)).max(dist(c, a));
        let n = ((lado / passo).ceil() as usize).clamp(1, 40);
        for i in 0..=n {
            for j in 0..=n - i {
                let (x, y) = (i as f64 / n as f64, j as f64 / n as f64);
                out.push([0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * x + (c[k] - a[k]) * y));
            }
        }
    }
    out
}

pub(super) fn suavizar(sh: &Shape, tol: f64) -> Result<Shape, String> {
    if tol.is_nan() || tol <= 0. {
        return Err("a tolerância precisa ser maior que zero: é o quanto a face lisa pode se afastar da original".into());
    }
    // casco fechado não tem contorno, e o kernel responde com erro em vez de lista vazia
    let contornos = sh.boundary().map_err(|x| {
        if x.0.contains("é fechada") {
            "suavizar pede uma superfície aberta, e esta é fechada: extraia antes as faces que devem virar uma só".into()
        } else {
            x.0
        }
    })?;
    match contornos.len() {
        1 => {}
        n => return Err(format!("suavizar pede uma superfície com um contorno só, e esta tem {n}: feche os furos com Preencher ou extraia as faces antes")),
    }
    let mut curvas = bordas_livres(sh)?;
    if curvas.len() == 1 {
        curvas = em_quatro(curvas.remove(0));
    }
    let grossa = sh.mesh(1.).map_err(|x| x.0)?;
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in grossa.positions.chunks_exact(3) {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k] as f64);
            hi[k] = hi[k].max(p[k] as f64);
        }
    }
    let tamanho = dist(lo, hi);
    let flecha = (tol / 4.).clamp(tamanho * 1e-4, tamanho * 1e-2);
    let todos = espalhar(&sh.mesh(flecha).map_err(|x| x.0)?, tamanho / 25.);
    // perto da borda a curva já manda: ponto quase em cima dela só faz a face ondular
    let folga = tamanho * 0.02;
    let bordas = curvas.iter().map(|c| Curve3::poly(c.clone(), false)).collect::<Result<Vec<_>, _>>()?;
    // afastados entre si: ponto repetido deixa o preenchimento sem solução
    let mut guias: Vec<V3> = vec![];
    for p in &todos {
        if guias.iter().all(|q| dist(*p, *q) > tamanho * 0.1) && bordas.iter().all(|b| dist(b.nearest(*p).1, *p) > folga) {
            guias.push(*p);
        }
    }
    if guias.len() > GUIAS {
        guias = poucos(&guias, GUIAS);
    }
    let (face, ..) = Shape::fill_surface_x(&curvas, &vec![0; curvas.len()], &vec![1.; curvas.len()], sh, &guias).map_err(|x| x.0)?;
    let nova = face.mesh(flecha).map_err(|x| x.0)?;
    if nova.indices.is_empty() {
        return Err("a face lisa saiu vazia: confira se o contorno não se cruza".into());
    }
    let desvio = poucos(&todos, MEDIDAS).iter().map(|p| dist_malha(&nova, *p)).fold(0., f64::max);
    // a própria malha tem o erro da flecha, dos dois lados
    if desvio > tol + 2. * flecha {
        return Err(format!("a face lisa se afasta {desvio:.3} mm da original, e a tolerância é {tol} mm: aumente a tolerância, ou extraia só as faces lisas entre si se houver um canto vivo no meio"));
    }
    Ok(face)
}
