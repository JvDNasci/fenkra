// SPDX-License-Identifier: LGPL-2.1-or-later
//! ADR 0157: o perfil, a linha ou o ponto de um comando pode vir de qualquer geometria.
//!
//! O campo `sketch: Id` dos comandos aponta para um esboço, para um domínio ou para qualquer elemento
//! de `references` (`RefKind`): aresta copiada, curva 3D, interseção de plano com face ou corpo,
//! projeção, contorno de face, eixo, face plana e ponto. `Ctx::sketch` é a porta única: quando o Id não
//! é de um esboço, este arquivo calcula a referência no ponto da linha do tempo em que o comando está
//! e devolve o mesmo `EvalSketch` que um esboço daria. Por isso a entrada é associativa: mudou o
//! modelo antes do comando, a entrada sai de novo.
//!
//! O que cada origem preenche:
//!
//! | Origem | `loops` | `open` e `lines` | `points` |
//! |---|---|---|---|
//! | curva fechada e plana | sim | não | o centro, se for círculo |
//! | curva aberta e plana, ou reta | não | sim | não |
//! | face plana | contorno de fora e furos | não | não |
//! | ponto | não | não | sim |
//!
//! Uma reta sozinha não define plano. O plano sai da origem dela: a face em que ela está, o plano da
//! interseção ou da projeção, o esboço de onde veio; sem nada disso, o plano mais deitado que a contém.

use super::*;
use fenkra_kernel::{Loop2, Seg2};
use geo3d::V3;

/// Ids das linhas de uma entrada com mais de um trecho (só no cálculo, nunca no documento).
const ID_TRECHO: u64 = 1 << 52;

fn no_plano(fr: &Frame, p: V3) -> [f64; 2] {
    let d = geo3d::sub(p, fr.origin);
    [geo3d::dot(d, fr.x), geo3d::dot(d, fr.y())]
}

/// Todos os pontos sobre a corda? (interseções do kernel vêm amostradas até nas retas)
fn colinear(p: &[[f64; 2]]) -> bool {
    let (a, b) = (p[0], p[p.len() - 1]);
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let c = dx.hypot(dy);
    c > 1e-9 && p.iter().all(|q| ((q[0] - a[0]) * dy - (q[1] - a[1]) * dx).abs() / c < 1e-7 * c.max(1.))
}

/// B559: com a curva exata, cada trecho vira o segmento exato do perfil. `None` = algum trecho não
/// tem forma exata no plano.
fn segmentos_exatos(c: &Curve3, fr: &Frame) -> Option<Vec<Seg2>> {
    let uv = |p: V3| no_plano(fr, p);
    let mesma_normal = |n: V3| geo3d::dot(geo3d::unit(n).unwrap_or([0.; 3]), fr.normal) > 1. - 1e-9;
    let fora = |p: V3| geo3d::dot(geo3d::sub(p, fr.origin), fr.normal).abs() > 1e-6;
    c.exata
        .as_ref()?
        .0
        .iter()
        .map(|t| match t {
            geo3d::Trecho3::Reta(a, b) if !fora(*a) && !fora(*b) => Some(Seg2::Line(uv(*a), uv(*b))),
            geo3d::Trecho3::Arco(a, m, b) if ![a, m, b].iter().any(|p| fora(**p)) => Some(Seg2::Arc(uv(*a), uv(*m), uv(*b))),
            geo3d::Trecho3::Circulo { centro, normal, raio, .. } if !fora(*centro) && geo3d::dot(*normal, fr.normal).abs() > 1. - 1e-9 => Some(Seg2::Circle(uv(*centro), *raio)),
            geo3d::Trecho3::Interpolada { pts, fechada: false } if !pts.iter().any(|p| fora(*p)) => Some(Seg2::Spline(pts.iter().map(|p| uv(*p)).collect())),
            geo3d::Trecho3::Elipse { centro, normal, maior, menor, t0, t1 } if !fora(*centro) && mesma_normal(*normal) => {
                Some(Seg2::Ellipse(uv(*centro), [geo3d::dot(*maior, fr.x), geo3d::dot(*maior, fr.y())], *menor, *t0, *t1))
            }
            _ => None,
        })
        .collect()
}

/// Segmentos pela polilinha: trechos suaves viram spline (sem facetar), cantos vivos ficam retos.
fn segmentos_amostrados(p: &[[f64; 2]], fechada: bool) -> Vec<Seg2> {
    let mut segs = vec![];
    for run in fenkra_core::sketch::smooth_runs(p, fechada) {
        let q: Vec<[f64; 2]> = run.iter().map(|i| p[*i]).collect();
        if q.len() < 2 {
            continue;
        }
        if colinear(&q) {
            segs.push(Seg2::Line(q[0], q[q.len() - 1]));
        } else if q.len() >= 4 {
            segs.push(Seg2::Spline(q));
        } else {
            segs.extend(q.windows(2).map(|w| Seg2::Line(w[0], w[1])));
        }
    }
    segs
}

/// Curva fechada como laço do perfil: círculo exato, trechos exatos ou, sem eles, a amostra.
fn laco(nome: &str, c: &Curve3, fr: &Frame) -> Result<Loop2, String> {
    if let Some(s) = segmentos_exatos(c, fr) {
        return Ok(s);
    }
    if let Some((ctr, _, r)) = c.circle.filter(|_| c.closed) {
        return Ok(vec![Seg2::Circle(no_plano(fr, ctr), r)]);
    }
    let mut pts = c.pts.clone();
    if pts.len() > 2 && geo3d::dist(pts[0], *pts.last().unwrap()) < 1e-6 {
        pts.pop();
    }
    pts.dedup_by(|a, b| geo3d::dist(*a, *b) < 1e-9);
    if pts.len() < 3 {
        return Err(format!("'{nome}' tem pontos de menos para um perfil"));
    }
    let p: Vec<[f64; 2]> = pts.iter().map(|q| no_plano(fr, *q)).collect();
    Ok(segmentos_amostrados(&p, true))
}

impl Ctx<'_> {
    /// Uma referência no lugar do esboço (ver a tabela no topo do arquivo).
    pub(crate) fn perfil_de_referencia(&self, id: Id) -> Result<(Frame, Arc<EvalSketch>), String> {
        let nome = self.doc.name_of(id);
        let (fr, mut es) = match self.geo(id, 1)? {
            Geo::Curve(c) if c.closed || (c.pts.len() > 2 && geo3d::dist(c.start(), c.end()) < 1e-6) => {
                let fr = c.plane().map_err(|e| format!("'{nome}' não serve de perfil: {e} — escolha um sketch ou uma curva plana"))?;
                let centro = c.circle.map(|x| x.0).or_else(|| match c.exata.as_ref().map(|e| e.0.as_slice()) {
                    Some([geo3d::Trecho3::Circulo { centro, .. }]) => Some(*centro),
                    _ => None,
                });
                let es = EvalSketch {
                    loops: vec![laco(&nome, &c, &fr)?],
                    points: centro.map(|p| no_plano(&fr, p)).into_iter().collect(),
                    viz: vec![(false, c.pts.iter().map(|p| no_plano(&fr, *p)).collect())],
                    ..Default::default()
                };
                (fr, es)
            }
            Geo::Curve(c) => self.linha_de_referencia(id, &nome, &c)?,
            Geo::Surface(sh) => self.contorno_de_face(&nome, &sh)?,
            Geo::Point(p) => {
                let fr = geo3d::frame_from(p, self.normal_no_ponto(p), None)?;
                (fr, EvalSketch { points: vec![[0., 0.]], viz: vec![(false, vec![[0., 0.]])], ..Default::default() })
            }
            Geo::Plane(_) => return Err(format!("'{nome}' é um plano inteiro, sem contorno: use a interseção dele com uma face ou com o corpo, ou escolha um sketch")),
        };
        if es.cadeias.is_empty() {
            es.cadeias = es.loops.clone();
        }
        Ok((fr, Arc::new(es)))
    }

    /// Curva aberta: cadeia para dobra, aba por perfil, parede fina, reforço e trajetória.
    fn linha_de_referencia(&self, id: Id, nome: &str, c: &Curve3) -> Result<(Frame, EvalSketch), String> {
        let guia = self.normal_da_origem(id, geo3d::lerp(c.start(), c.end(), 0.5), 0);
        let reta = c.is_straight();
        let fr = if reta {
            let d = geo3d::unit(geo3d::sub(c.end(), c.start())).ok_or_else(|| format!("'{nome}' tem comprimento zero"))?;
            // a primeira direção que não corre ao longo da própria reta
            let n = guia
                .into_iter()
                .chain([[0., 0., 1.], [0., 1., 0.]])
                .find_map(|g| {
                    let t = geo3d::sub(g, geo3d::mul(d, geo3d::dot(g, d)));
                    (geo3d::norm(t) > 1e-3).then(|| geo3d::unit(t)).flatten()
                })
                .ok_or_else(|| format!("'{nome}' não define um plano: escolha uma linha sobre uma face"))?;
            geo3d::frame_from(c.start(), n, Some(d))?
        } else {
            let mut fr = c.plane().map_err(|e| format!("'{nome}' não serve de perfil: {e} — projete a curva num plano ou escolha uma curva plana"))?;
            // o lado do plano de ajuste é arbitrário: segue a face de origem ou, sem ela, o lado positivo
            let contra = match guia.map(|g| geo3d::dot(g, fr.normal)).filter(|x| x.abs() > 1e-3) {
                Some(x) => x < 0.,
                None => fr.normal.iter().copied().fold(0_f64, |m, x| if x.abs() > m.abs() + 1e-9 { x } else { m }) < 0.,
            };
            if contra {
                fr.normal = geo3d::mul(fr.normal, -1.);
            }
            fr
        };
        let mut p: Vec<[f64; 2]> = if reta { vec![no_plano(&fr, c.start()), no_plano(&fr, c.end())] } else { c.pts.iter().map(|q| no_plano(&fr, *q)).collect() };
        p.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9);
        let segs = if reta { vec![Seg2::Line(p[0], p[1])] } else { segmentos_exatos(c, &fr).unwrap_or_else(|| segmentos_amostrados(&p, false)) };
        let mut lines = HashMap::new();
        for (i, s) in segs.iter().enumerate() {
            if let Seg2::Line(a, b) = s {
                lines.insert(if i == 0 { id } else { Id(ID_TRECHO + i as u64) }, (*a, *b));
            }
        }
        let es = EvalSketch {
            open: vec![p.clone()],
            lines,
            curves: HashMap::from([(id, p.clone())]),
            viz: vec![(false, p)],
            cadeias: vec![segs],
            ..Default::default()
        };
        Ok((fr, es))
    }

    /// Face plana (ou faces no mesmo plano): o contorno de fora e os furos são os laços do perfil.
    fn contorno_de_face(&self, nome: &str, sh: &Shape) -> Result<(Frame, EvalSketch), String> {
        let k = |e: KernelError| e.0;
        let topo = sh.topology().map_err(k)?;
        let f0 = *topo.faces.first().ok_or_else(|| format!("'{nome}' não tem face"))?;
        let (o, n) = sh.surface_near(f0.point).map_err(k)?;
        let n = geo3d::unit(n).ok_or("normal da face nula")?;
        let no_mesmo_plano = topo.faces.iter().all(|f| f.kind == 0 && geo3d::dot(geo3d::unit(f.dir).unwrap_or([0.; 3]), n).abs() > 1. - 1e-6 && geo3d::dot(geo3d::sub(f.point, o), n).abs() < 1e-4);
        if !no_mesmo_plano {
            return Err(format!("'{nome}' não é uma face plana: o contorno dela não fica num plano só. Use a interseção com um plano ou projete a borda"));
        }
        let fr = geo3d::frame_from(o, n, None)?;
        let bordas: Vec<Curve3> = sh.free_edges().map_err(k)?.into_iter().map(|e| Curve3::poly(e, false)).collect::<Result<_, _>>()?;
        let mut usada = vec![false; bordas.len()];
        let mut es = EvalSketch::default();
        for i in 0..bordas.len() {
            if usada[i] {
                continue;
            }
            let cadeia = geo3d::chain_indices(&bordas, i, 1e-3);
            for j in &cadeia {
                usada[*j] = true;
            }
            let c = join_curves(cadeia.iter().map(|j| com_aresta_exata(sh, bordas[*j].clone())).collect())?;
            if !(c.closed || geo3d::dist(c.start(), c.end()) < 1e-3) {
                return Err(format!("o contorno de '{nome}' não fecha"));
            }
            es.loops.push(laco(nome, &c, &fr)?);
            es.viz.push((false, c.pts.iter().map(|p| no_plano(&fr, *p)).collect()));
        }
        if es.loops.is_empty() {
            return Err(format!("'{nome}' não tem contorno"));
        }
        Ok((fr, es))
    }

    /// Normal da face ou do plano de onde a curva veio, perto de `p`. A face manda: a linha tirada de
    /// uma face vale como desenhada nela.
    fn normal_da_origem(&self, id: Id, p: V3, prof: u32) -> Option<V3> {
        if prof > 8 {
            return None;
        }
        match &self.doc.reference(id)?.kind {
            RefKind::CurveProject { plane, .. } => self.plane(plane, prof + 1).ok().map(|f| f.normal),
            RefKind::CurveProjectSurf { surface, .. } => self.surf_at(surface, p, prof + 1).ok().map(|x| x.1),
            RefKind::CurveIntersect { a, b, .. } => {
                let face = [a, b].into_iter().find(|s| matches!(s, SurfRef::Face { .. }));
                let plano = [a, b].into_iter().find(|s| matches!(s, SurfRef::Plane(_)));
                face.or(plano).and_then(|s| self.surf_at(s, p, prof + 1).ok()).map(|x| x.1)
            }
            RefKind::CurveCopy { curve, .. } => match curve {
                CurveRef::SketchLine { sketch, .. } | CurveRef::SketchCurve { sketch, .. } => self.sketch(self.doc.sketch_dono(*sketch)).ok().map(|x| x.0.normal),
                CurveRef::Ref(x) => self.normal_da_origem(*x, p, prof + 1),
                _ => None,
            },
            _ => None,
        }
    }

    /// Normal para fora do corpo que tem `p` na pele; longe de tudo, Z.
    fn normal_no_ponto(&self, p: V3) -> V3 {
        // na ordem dos ids: dois corpos que se tocam dão sempre a mesma resposta
        let mut corpos: Vec<(&Id, &Body)> = self.bodies.iter().collect();
        corpos.sort_by_key(|(id, _)| id.0);
        corpos.iter().filter_map(|(_, b)| b.0.surface_near(p).ok()).find(|(q, _)| geo3d::dist(*q, p) < 1e-3).map_or([0., 0., 1.], |x| x.1)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn amostra_de_reta_vira_uma_reta_so() {
        // lado de baixo amostrado em 5 pontos, os outros três só com as pontas
        let p = [[0., 0.], [2.5, 0.], [5., 0.], [7.5, 0.], [10., 0.], [10., 4.], [0., 4.]];
        let s = segmentos_amostrados(&p, true);
        assert_eq!(s.len(), 4, "{s:?}");
        assert!(s.iter().all(|x| matches!(x, Seg2::Line(..))), "{s:?}");
    }

    #[test]
    fn amostra_de_arco_vira_spline() {
        let p: Vec<[f64; 2]> = (0..=12).map(|i| (i as f64 * std::f64::consts::PI / 12.).sin_cos()).map(|(s, c)| [10. * c, 10. * s]).collect();
        assert!(matches!(segmentos_amostrados(&p, false).as_slice(), [Seg2::Spline(_)]));
    }
}
