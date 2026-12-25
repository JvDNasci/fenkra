// SPDX-License-Identifier: LGPL-2.1-or-later
//! B308: a geometria que a bancada CAM lê da peça, com referência estável.

mod common;

use common::*;
use fenkra_core::cam::{AlvoCam, AlvoGeo};
use fenkra_core::*;
use fenkra_solidos::cam_geo::{caixa, corpo, impressao, resolver};
use fenkra_solidos::{recompute, RecomputeResult};

const XY: PlaneRef = PlaneRef::Origin(OriginPlane::XY);

/// Placa 60 × 40 × `h` com furo passante de `d` no centro (30, 20).
fn placa(h: &str, d: &str) -> (Document, Id) {
    let mut doc = Document::new("placa");
    let sk = sk_rect(&mut doc, XY, [0., 0.], [60., 40.]);
    let e = doc.add_feature(ext(sk, BoolOp::Add, h));
    let p = sk_pontos(&mut doc, XY, &[[30., 20.]]);
    // o sketch está na face de baixo: o furo entra na placa no sentido inverso
    let mut f = furo_passante(p, d);
    if let FeatureKind::Hole(h) = &mut f {
        h.reverse = true;
    }
    doc.add_feature(f);
    (doc, e)
}

fn face_em(r: &RecomputeResult, quer: impl Fn(&fenkra_kernel::FaceInfo) -> bool) -> AlvoCam {
    let b = corpo(r, None).unwrap();
    let f = b.mesh.face_info.iter().position(quer).unwrap();
    AlvoCam::Face { coletor: b.collector, chave: b.face_key(f), ponto: b.mesh.face_info[f].point }
}

#[test]
fn topo_furo_e_aresta_saem_exatos_e_seguem_a_peca() {
    if !kernel_disponivel() {
        return;
    }
    let (doc, e) = placa("10", "8");
    let r = recompute(&doc);
    assert!(problema_de_status(&doc, &r).is_none(), "{:?}", problema_de_status(&doc, &r));
    let topo = face_em(&r, |f| f.kind == 0 && f.dir[2].abs() > 0.9 && f.point[2] > 9.);
    let furo = face_em(&r, |f| f.kind == 1);
    let g = resolver(&r, &[topo.clone(), furo.clone()]).unwrap();
    let AlvoGeo::Face { normal, aneis } = &g[0] else { panic!() };
    assert!((normal[2] - 1.).abs() < 1e-9 && aneis.len() == 2);
    let redondo = aneis.iter().find(|a| a.len() > 8).unwrap();
    assert!(redondo.iter().all(|p| ((p[0] - 30.).hypot(p[1] - 20.) - 4.).abs() < 1e-6 && (p[2] - 10.).abs() < 1e-6));
    let AlvoGeo::Cilindro { a, b, raio, interno } = &g[1] else { panic!() };
    assert!(*interno && (raio - 4.).abs() < 1e-6 && ((a[2] - b[2]).abs() - 10.).abs() < 1e-3);
    assert!((a[0] - 30.).abs() < 1e-6 && (a[1] - 20.).abs() < 1e-6);
    let c = caixa(corpo(&r, None).unwrap()).unwrap();
    assert!((0..3).all(|i| c[0][i].abs() < 1e-6 && (c[1][i] - [60., 40., 10.][i]).abs() < 1e-6), "{c:?}");

    // a peça engrossa e o furo cresce: a mesma referência acha a face nova, e a impressão muda
    let (mut doc2, _) = placa("10", "10");
    if let Some(FeatureKind::Extrude(x)) = doc2.feature_mut(e).map(|f| &mut f.kind) {
        x.extent = Extent::Blind("14".into());
    }
    let r2 = recompute(&doc2);
    let g2 = resolver(&r2, &[topo, furo]).unwrap();
    let AlvoGeo::Face { aneis, .. } = &g2[0] else { panic!() };
    assert!((aneis[0][0][2] - 14.).abs() < 1e-6);
    assert!(matches!(&g2[1], AlvoGeo::Cilindro { raio, .. } if (raio - 5.).abs() < 1e-6));
    assert_ne!(impressao(corpo(&r, None).unwrap()), impressao(corpo(&r2, None).unwrap()));
    assert_eq!(impressao(corpo(&r, None).unwrap()), impressao(corpo(&recompute(&doc), None).unwrap()));
}

#[test]
fn referencia_perdida_e_erro_e_nao_troca_de_face() {
    if !kernel_disponivel() {
        return;
    }
    let (doc, _) = placa("10", "8");
    let r = recompute(&doc);
    let furo = face_em(&r, |f| f.kind == 1);
    let mut sem = doc.clone();
    sem.features.pop();
    assert!(resolver(&recompute(&sem), std::slice::from_ref(&furo)).is_err());
    // sem chave vale o ponto clicado; no ar não há face
    let AlvoCam::Face { coletor, .. } = furo else { panic!() };
    let em = |p| AlvoCam::Face { coletor, chave: None, ponto: p };
    assert!(matches!(&resolver(&r, &[em([5., 5., 10.])]).unwrap()[0], AlvoGeo::Face { .. }));
    assert!(resolver(&r, &[em([5., 5., 12.])]).is_err());
    assert!(resolver(&r, &[em([0., 5., 10.])]).is_err(), "na quina há duas faces");
}
