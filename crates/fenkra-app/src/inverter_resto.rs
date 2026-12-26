// SPDX-License-Identifier: LGPL-2.1-or-later
//! B562: o inverter dos comandos cujo sentido não é uma caixa própria. Em uns ele é o sinal de um
//! valor (distância, ângulo, altura), em outros a troca das duas pontas (início e fim da linha, os dois
//! comprimentos do cilindro). `inverter` chama daqui, então o botão do painel e a seta do 3D seguem
//! mexendo no mesmo campo. As setas destes comandos ficam no fim do arquivo.

use crate::handles::{axis_pos, mesh_center, plane_of, sketch_center};
use crate::inverter::Controle;
use crate::sup3d::{zerado, SetaDeLado};
use fenkra_core::expr::{negar, sinal_negativo};
use fenkra_core::recurso_plastico::RecursoPlastico;
use fenkra_core::*;
use fenkra_solidos::RecomputeResult;
use glam::Vec3;

fn v3(p: [f64; 3]) -> Vec3 {
    Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32)
}

/// Troca o sinal sem transformar zero em "-0".
fn oposto(e: &str) -> String {
    if zerado(e) {
        "0".into()
    } else {
        negar(e)
    }
}

fn numero(e: &str) -> Option<f64> {
    e.trim().replace(',', ".").parse().ok()
}

/// Um trecho de `inicio` a `fim` medido do ponto de partida. Igual para os dois lados não tem sentido
/// a inverter.
fn trecho_simetrico(inicio: &str, fim: &str) -> bool {
    match (numero(inicio), numero(fim)) {
        (Some(a), Some(b)) => (a + b).abs() < 1e-9,
        _ => oposto(inicio) == fim.trim(),
    }
}

/// O trecho está do lado negativo da direção?
fn trecho_invertido(inicio: &str, fim: &str) -> bool {
    match (numero(inicio), numero(fim)) {
        (Some(a), Some(b)) => a + b < 0.,
        _ if zerado(fim) => sinal_negativo(inicio),
        _ => sinal_negativo(fim),
    }
}

/// O cilindro guarda dois comprimentos positivos: `end` no sentido da direção e `start` no oposto.
fn cilindro_invertido(start: &str, end: &str) -> bool {
    match (numero(start), numero(end)) {
        (Some(a), Some(b)) => a > b,
        _ => zerado(end),
    }
}

/// O valor cujo sinal é o sentido do elemento.
fn valor_ref(k: &RefKind) -> Option<(&String, &'static str)> {
    Some(match k {
        RefKind::OffsetPlane { offset, .. } => (offset, "Lado do plano"),
        RefKind::AnglePlane { angle, .. } => (angle, "Sentido do giro"),
        RefKind::PointOffset { dist, .. } => (dist, "Sentido do deslocamento"),
        RefKind::Helix { height, .. } => (height, "Sentido da hélice"),
        RefKind::GeoTransform { xf: GeoXform::Translate { dist, .. }, .. } => (dist, "Sentido do deslocamento"),
        RefKind::GeoTransform { xf: GeoXform::Rotate { angle, .. }, .. } => (angle, "Sentido do giro"),
        _ => return None,
    })
}

fn valor_ref_mut(k: &mut RefKind) -> Option<&mut String> {
    Some(match k {
        RefKind::OffsetPlane { offset, .. } => offset,
        RefKind::AnglePlane { angle, .. } => angle,
        RefKind::PointOffset { dist, .. } => dist,
        RefKind::Helix { height, .. } => height,
        RefKind::GeoTransform { xf: GeoXform::Translate { dist, .. }, .. } => dist,
        RefKind::GeoTransform { xf: GeoXform::Rotate { angle, .. }, .. } => angle,
        _ => return None,
    })
}

pub fn controles_ref(k: &RefKind) -> Vec<Controle> {
    let um = |rotulo| vec![Controle { campo: 0, rotulo }];
    if let Some((_, rotulo)) = valor_ref(k) {
        return um(rotulo);
    }
    match k {
        // por um ponto escolhido não há ponta de onde medir
        RefKind::PlaneNormalCurve { point: None, .. } | RefKind::PointOnCurve { .. } => um("Ponta de onde se mede"),
        RefKind::LineDir { start, end, .. } | RefKind::LineAngle { start, end, .. } | RefKind::LineNormalSurface { start, end, .. } if !trecho_simetrico(start, end) => um("Sentido da linha"),
        RefKind::SurfCylinder { start, end, .. } if start.trim() != end.trim() => um("Sentido do cilindro"),
        _ => vec![],
    }
}

pub fn estado_ref(k: &RefKind) -> bool {
    if let Some((v, _)) = valor_ref(k) {
        return sinal_negativo(v);
    }
    match k {
        RefKind::PlaneNormalCurve { reverse, .. } | RefKind::PointOnCurve { reverse, .. } => *reverse,
        RefKind::LineDir { start, end, .. } | RefKind::LineAngle { start, end, .. } | RefKind::LineNormalSurface { start, end, .. } => trecho_invertido(start, end),
        RefKind::SurfCylinder { start, end, .. } => cilindro_invertido(start, end),
        _ => false,
    }
}

pub fn alternar_ref(k: &mut RefKind) {
    if let Some(v) = valor_ref_mut(k) {
        *v = oposto(v);
        return;
    }
    match k {
        RefKind::PlaneNormalCurve { reverse, .. } | RefKind::PointOnCurve { reverse, .. } => *reverse = !*reverse,
        // o trecho de `start` a `end` vira o espelho dele pelo ponto de partida
        RefKind::LineDir { start, end, .. } | RefKind::LineAngle { start, end, .. } | RefKind::LineNormalSurface { start, end, .. } => {
            let (a, b) = (oposto(end), oposto(start));
            (*start, *end) = (a, b);
        }
        RefKind::SurfCylinder { start, end, .. } => std::mem::swap(start, end),
        _ => {}
    }
}

/// Mover e girar o corpo: o sentido é o sinal da distância ou do ângulo.
pub fn valor_mover(m: &mut MoveBody) -> Option<&mut String> {
    match &mut m.xf {
        BodyXf::Translate { dist, .. } => Some(dist),
        BodyXf::Rotate { angle, .. } => Some(angle),
        BodyXf::Symmetry { .. } | BodyXf::Affinity { .. } => None,
    }
}

pub fn alternar_mover(m: &mut MoveBody) {
    if let Some(v) = valor_mover(m) {
        *v = oposto(v);
    }
}

pub fn mover_invertido(m: &MoveBody) -> bool {
    valor_mover(&mut m.clone()).is_some_and(|v| sinal_negativo(v))
}

pub fn reverso_do_plastico(p: &mut RecursoPlastico) -> &mut bool {
    match p {
        RecursoPlastico::Boss(x) => &mut x.reverse,
        RecursoPlastico::Snap(x) => &mut x.reverse,
        RecursoPlastico::Grelha(x) => &mut x.reverse,
        RecursoPlastico::Lip(x) => &mut x.reverse,
    }
}

// ---------------------------------------------------------------- setas do 3D

fn com_sinal(d: Vec3, invertido: bool) -> Vec3 {
    if invertido {
        -d
    } else {
        d
    }
}

/// Tangente do giro positivo em `p` em volta do eixo.
fn giro(p: Vec3, o: Vec3, d: Vec3) -> Option<Vec3> {
    d.try_normalize()?.cross(p - o).try_normalize()
}

/// Onde está o elemento `id` (ponto, plano, curva ou superfície).
fn lugar(r: &RecomputeResult, id: Id) -> Option<Vec3> {
    if let Some(p) = r.points.iter().find(|x| x.id == id) {
        return Some(v3(p.p));
    }
    if let Some(p) = r.planes.iter().find(|x| x.id == Some(id)) {
        return Some(v3(p.frame.origin));
    }
    if let Some(c) = r.curves.iter().find(|x| x.id == id) {
        return (!c.pts.is_empty()).then(|| c.pts.iter().fold(Vec3::ZERO, |a, p| a + v3(*p)) / c.pts.len() as f32);
    }
    r.surfaces.iter().find(|x| x.id == id).map(|x| mesh_center(&x.mesh))
}

/// A seta de inverter dos elementos deste arquivo. O plano deslocado não entra: ele já tem o "⇄" dele no
/// 3D (`handles::inverter_plano`), que troca o mesmo sinal.
pub fn setas_ref(doc: &Document, r: &RecomputeResult, id: Id, k: &RefKind) -> Vec<SetaDeLado> {
    let Some(c) = controles_ref(k).first().copied() else { return vec![] };
    let inv = estado_ref(k);
    let ponto = |p: &PointRef| crate::picking::point_pos(r, p).map(v3);
    let eixo = |a: &AxisRef| axis_pos(r, doc, a).and_then(|(o, d)| Some((o, d.try_normalize()?)));
    let achada: Option<(Vec3, Vec3)> = (|| match k {
        RefKind::AnglePlane { base, axis, .. } => {
            // o plano gira em volta do eixo: a seta sai de um ponto do plano base ao lado do eixo
            let (_, n) = plane_of(r, base)?;
            let (o, d) = eixo(axis)?;
            let p = o + n.cross(d).try_normalize()? * 20.;
            Some((p, com_sinal(giro(p, o, d)?, inv)))
        }
        RefKind::PointOffset { point, dir, .. } => Some((ponto(point)?, com_sinal(eixo(dir)?.1, inv))),
        RefKind::Helix { origin, axis, .. } => Some((ponto(origin)?, com_sinal(eixo(axis)?.1, inv))),
        RefKind::SurfCylinder { point, dir, .. } => Some((ponto(point)?, com_sinal(eixo(dir)?.1, inv))),
        RefKind::GeoTransform { source, xf, .. } => {
            let p = lugar(r, *source)?;
            match xf {
                GeoXform::Translate { dir, .. } => Some((p, com_sinal(eixo(dir)?.1, inv))),
                GeoXform::Rotate { axis, .. } => {
                    let (o, d) = eixo(axis)?;
                    Some((p, com_sinal(giro(p, o, d)?, inv)))
                }
                _ => None,
            }
        }
        RefKind::LineDir { point, .. } | RefKind::LineAngle { point, .. } | RefKind::LineNormalSurface { point, .. } => {
            // do pé do ponto na linha para o meio dela
            let l = r.curves.iter().find(|x| x.id == id)?;
            let (a, b) = (v3(*l.pts.first()?), v3(*l.pts.last()?));
            let d = (b - a).try_normalize()?;
            let pe = a + d * (ponto(point)? - a).dot(d);
            Some((pe, ((a + b) * 0.5 - pe).try_normalize()?))
        }
        RefKind::PlaneNormalCurve { curve, .. } | RefKind::PointOnCurve { curve, .. } => {
            // da ponta de onde se mede, para dentro da curva
            let mut p = crate::picking::curve_pts(r, curve)?;
            if inv {
                p.reverse();
            }
            let (a, b) = (v3(*p.first()?), v3(*p.get(1)?));
            Some((a, (b - a).try_normalize()?))
        }
        _ => None,
    })();
    achada.map(|(base, dir)| SetaDeLado { campo: c.campo, base, dir, rotulo: c.rotulo }).into_iter().collect()
}

/// A seta dos comandos de `features` que não tinham uma: base e direção para onde o comando vai.
pub fn seta_feature(doc: &Document, r: &RecomputeResult, f: &Feature) -> Option<(Vec3, Vec3)> {
    let corpo = || r.bodies.iter().find(|x| x.collector == f.target);
    let media = |ps: &[[f64; 3]]| (!ps.is_empty()).then(|| ps.iter().fold(Vec3::ZERO, |a, p| a + v3(*p)) / ps.len() as f32);
    match &f.kind {
        FeatureKind::Draft(d) => {
            let (o, n) = plane_of(r, &d.neutral)?;
            Some((d.faces.first().map_or(o, |p| v3(*p)), com_sinal(n.try_normalize()?, d.reverse)))
        }
        FeatureKind::Shell(s) => {
            // a parede cresce da pele para dentro do corpo, ou para fora dele
            let m = &corpo()?.mesh;
            let c = mesh_center(m);
            let base = match s.faces.first() {
                Some(p) => v3(*p),
                None => crate::sup3d::perto_na_malha(m, c)?.0,
            };
            Some((base, com_sinal((c - base).try_normalize()?, s.outward)))
        }
        FeatureKind::Stiffener(s) => {
            let (c, n) = sketch_center(r, s.sketch)?;
            Some((c, com_sinal(-n, s.reverse)))
        }
        FeatureKind::SmStamp(s) => {
            let (c, n) = sketch_center(r, s.sketch)?;
            Some((c, com_sinal(-n, s.flip)))
        }
        FeatureKind::SmCut(s) => {
            let (c, n) = sketch_center(r, s.sketch)?;
            Some((c, com_sinal(-n, s.flip)))
        }
        FeatureKind::SmFlangedHole(h) => {
            if h.points.is_empty() {
                let (c, n) = sketch_center(r, h.sketch)?;
                return Some((c, com_sinal(-n, h.flip)));
            }
            // o colar criado diz o lado: do centro dos furos para o centro das faces novas
            let b = media(&h.points)?;
            Some((b, (crate::handles::owned_center(r, f.target, f.id)? - b).try_normalize()?))
        }
        FeatureKind::SmLoftFlange(l) => {
            // a espessura cresce do perfil para dentro dele, ou para fora
            let (c, _) = sketch_center(r, l.a)?;
            let p = Vec3::from(*r.perfil(l.a)?.lines.first()?);
            Some((p, com_sinal((c - p).try_normalize()?, l.flip)))
        }
        FeatureKind::Plastico(p) => {
            if let RecursoPlastico::Grelha(g) = p {
                // a seta de arraste dela muda o passo; o corte entra contra a normal do plano
                let (c, n) = sketch_center(r, g.sketch)?;
                return Some((c, com_sinal(-n, g.reverse)));
            }
            crate::plastico_rec_ui::seta(r, p).and_then(|(b, d, _, _)| Some((b, d.try_normalize()?)))
        }
        FeatureKind::MoveBody(m) => {
            let c = mesh_center(&corpo()?.mesh);
            let inv = mover_invertido(m);
            match &m.xf {
                BodyXf::Translate { dir, .. } => Some((c, com_sinal(axis_pos(r, doc, dir)?.1.try_normalize()?, inv))),
                BodyXf::Rotate { axis, .. } => {
                    let (o, d) = axis_pos(r, doc, axis)?;
                    Some((c, com_sinal(giro(c, o, d)?, inv)))
                }
                _ => None,
            }
        }
        FeatureKind::StructLigacao(l) => seta_da_dobradica(doc, r, f.id, l),
        _ => None,
    }
}

/// A dobradiça fica numa das duas faces do par de montantes: a normal dessa face, para fora.
fn seta_da_dobradica(doc: &Document, r: &RecomputeResult, id: Id, l: &fenkra_core::ligacao::Ligacao) -> Option<(Vec3, Vec3)> {
    let linha = |p: &fenkra_core::ligacao::PontaRef| -> Option<(Vec3, Vec3)> {
        let FeatureKind::StructMember(m) = &doc.feature(p.membro)?.kind else { return None };
        let pts = crate::picking::curve_pts(r, m.paths.get(p.trecho as usize).or(m.paths.first())?)?;
        Some((v3(*pts.first()?), v3(*pts.last()?)))
    };
    let (a, b) = (linha(&l.a)?, linha(l.b.as_ref()?)?);
    let z = (a.1 - a.0).try_normalize()?;
    let entre = b.0 - a.0;
    let u = (entre - z * entre.dot(z)).try_normalize()?;
    let n = z.cross(u).try_normalize()?;
    // o centro das peças da dobradiça, em qualquer corpo
    let mut soma = (Vec3::ZERO, 0usize);
    for c in &r.bodies {
        if let Some(p) = crate::handles::owned_center(r, c.collector, id) {
            soma = (soma.0 + p, soma.1 + 1);
        }
    }
    let centro = (soma.1 > 0).then(|| soma.0 / soma.1 as f32)?;
    let s = (centro - (a.0 + b.0) * 0.5).dot(n);
    (s.abs() > 1e-4).then_some((centro, if s > 0. { n } else { -n }))
}
