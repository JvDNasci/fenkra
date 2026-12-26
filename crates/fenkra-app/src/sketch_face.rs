// SPDX-License-Identifier: LGPL-2.1-or-later
//! Converter com uma face: todas as bordas dela entram no sketch de uma vez (contorno e furos).
//!
//! Cada borda nasce com o seu próprio vínculo de aresta, o mesmo que o clique na aresta cria. Assim o
//! recálculo não precisa saber que vieram juntas, e uma delas pode ser solta ou virar construção sem
//! mexer nas outras.

use crate::sketch_ext::{aresta, uv_of, External};
use fenkra_core::sketch::LinkSrc;
use fenkra_core::SketchData;
use fenkra_kernel::Frame;
use fenkra_solidos::RecomputeResult;

pub const DE_PE: &str = "Esta face está de pé em relação ao plano do sketch e viraria só uma linha: use Interseção, ou converta as arestas";
pub const SEM_BORDA: &str = "Esta face não tem borda para converter: use Interseção";
pub const JA_TROUXE: &str = "As bordas desta face já estão no sketch";

/// Área da face e área da sombra dela no plano, pela malha.
fn areas(r: &RecomputeResult, body: usize, face: usize, f: &Frame) -> Option<(f64, f64)> {
    let m = &r.bodies.get(body)?.mesh;
    let s0 = *m.face_ranges.get(face)? as usize;
    let s1 = m.face_ranges.get(face + 1).map_or(m.indices.len(), |x| *x as usize);
    let p = |i: u32| [0, 1, 2].map(|k| f64::from(m.positions[i as usize * 3 + k]));
    let (mut area, mut sombra) = (0., 0.);
    for t in m.indices.get(s0..s1)?.chunks_exact(3) {
        let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
        let n = fenkra_kernel::cross([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
        area += (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() / 2.;
        sombra += (n[0] * f.normal[0] + n[1] * f.normal[1] + n[2] * f.normal[2]).abs() / 2.;
    }
    Some((area, sombra))
}

/// As bordas da face que ainda não estão no sketch.
pub fn bordas(r: &RecomputeResult, sk: &SketchData, body: usize, face: usize, f: &Frame) -> Result<Vec<External>, &'static str> {
    let (area, sombra) = areas(r, body, face, f).ok_or(SEM_BORDA)?;
    if sombra <= area * 1e-3 {
        return Err(DE_PE);
    }
    let m = &r.bodies.get(body).ok_or(SEM_BORDA)?.mesh;
    let (mut novas, mut repetidas) = (vec![], 0);
    for (e, [p, q]) in m.edge_faces.iter().enumerate() {
        // a costura de um cilindro tem a mesma face dos dois lados: não é borda
        if p == q || (*p != face as u32 && *q != face as u32) {
            continue;
        }
        let Some(mid) = m.edge_mids.get(e * 3..e * 3 + 3) else { continue };
        let x = aresta(r, body, e, [mid[0], mid[1], mid[2]]);
        // aresta perpendicular ao plano (ou degenerada) vira um ponto, e ponto não fecha contorno
        let uv: Vec<[f64; 2]> = x.pts.iter().map(|q| uv_of(f, *q)).collect();
        let Some(a) = uv.first() else { continue };
        if uv.iter().all(|b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6) {
            continue;
        }
        if sk.links.iter().any(|l| !l.intersect && mesma(&l.source, &x.src)) {
            repetidas += 1;
        } else {
            novas.push(x);
        }
    }
    match (novas.is_empty(), repetidas) {
        (true, 0) => Err(SEM_BORDA),
        (true, _) => Err(JA_TROUXE),
        _ => Ok(novas),
    }
}

fn mesma(a: &LinkSrc, b: &LinkSrc) -> bool {
    matches!((a, b), (LinkSrc::Edge { mid: x }, LinkSrc::Edge { mid: y }) if (0..3).all(|i| (x[i] - y[i]).abs() < 1e-4))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fenkra_core::sketch::{Curve, LinkPolicy};
    use fenkra_core::*;
    use fenkra_solidos::{recompute, Status};

    const XY: Frame = Frame { origin: [0., 0., 0.], x: [1., 0., 0.], normal: [0., 0., 1.] };

    fn ids(mut n: u64) -> impl FnMut() -> Id {
        move || {
            n += 1;
            Id(n)
        }
    }

    /// Chapa de 80 × 50 × 20 com um furo de raio 12 no meio.
    fn chapa() -> Document {
        let (mut d, mut al) = (SketchData::default(), ids(9_800_000));
        d.add_rect(&mut al, [-40., -25.], [40., 25.], false);
        let c = d.add_point(&mut al, 0., 0.);
        d.add_curve(&mut al, Curve::Circle { c, r: 12. }, false);
        let mut doc = Document::new("chapa");
        let sketch = doc.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: d }));
        doc.add_feature(FeatureKind::Extrude(Extrude { sketch, op: BoolOp::Add, extent: Extent::Blind("20".into()), reverse: false, taper: "0".into(), thin: None, thin_side: 0, dir: None, ends: Default::default() }));
        doc
    }

    fn face(r: &RecomputeResult, serve: impl Fn(&fenkra_kernel::FaceInfo) -> bool) -> usize {
        r.bodies[0].mesh.face_info.iter().position(serve).expect("face")
    }

    /// A tampa de cima, em z = 20: 80 × 50 menos o furo, 3547,611 mm².
    fn tampa(r: &RecomputeResult) -> usize {
        face(r, |i| i.dir[2].abs() > 0.9 && (i.point[2] - 20.).abs() < 1e-6 && (i.area - 3547.611).abs() < 0.01)
    }

    #[test]
    fn a_face_de_cima_traz_o_contorno_e_o_furo_e_da_um_perfil() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let r = recompute(&chapa());
        let cima = tampa(&r);
        let (mut sk, mut al) = (SketchData { link_policy: LinkPolicy::Instantaneo, ..Default::default() }, ids(100));
        let v = bordas(&r, &sk, 0, cima, &XY).unwrap();
        assert_eq!(v.len(), 5, "quatro lados e o furo");
        for x in v {
            x.add_to(&mut sk, &mut al, &XY, false, false).unwrap();
        }
        let (lacos, abertas) = sk.loops();
        assert_eq!((lacos.len(), abertas), (2, 0), "contorno e furo fechados");
        // (80 × 50 − π 12²) × 10 = 40000 − 4523,893 = 35476,107
        let (ok, v, caixa) = crate::sketch_canto::tests::extruda(sk, 10.);
        assert!(ok && (v - 35476.107).abs() < 0.01, "{v}");
        assert!((caixa[0] - 80.).abs() < 1e-3 && (caixa[1] - 50.).abs() < 1e-3 && (caixa[2] - 10.).abs() < 1e-3, "{caixa:?}");
    }

    #[test]
    fn o_vinculo_de_cada_borda_vale_no_recalculo_e_a_face_nao_entra_duas_vezes() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let mut doc = chapa();
        let r = recompute(&doc);
        let cima = tampa(&r);
        let (mut sk, mut al) = (SketchData::default(), ids(100));
        for x in bordas(&r, &sk, 0, cima, &XY).unwrap() {
            x.add_to(&mut sk, &mut al, &XY, false, false).unwrap();
        }
        assert_eq!(sk.links.len(), 5);
        assert_eq!(bordas(&r, &sk, 0, cima, &XY).err(), Some(JA_TROUXE));
        let id = doc.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: sk }));
        let r = recompute(&doc);
        assert!(!matches!(r.status.get(&id), None | Some(Status::Error(_))), "{:?}", r.status.get(&id));
        assert!(r.sketches.iter().find(|v| v.feature == id).unwrap().link_quebrados.is_empty());
    }

    #[test]
    fn face_de_pe_e_recusada_com_o_motivo() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let r = recompute(&chapa());
        let lado = face(&r, |i| i.dir[0].abs() > 0.9 && (i.point[0].abs() - 40.).abs() < 1e-6);
        assert_eq!(bordas(&r, &SketchData::default(), 0, lado, &XY).err(), Some(DE_PE));
    }
}
