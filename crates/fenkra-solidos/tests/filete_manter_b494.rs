// SPDX-License-Identifier: LGPL-2.1-or-later
//! B494, "manter recursos": filete de raio 5 na aresta y = 10 do topo de um bloco 40 × 20 × 10, com um
//! furo ou um ressalto de raio 2 centrado a 3 mm da aresta.

use fenkra_core::{BoolOp, Document, EdgeExtra, EdgeMode, EdgeOp, EdgeSel, Extent, Extrude, FeatureKind, Id, OriginPlane, PlaneRef, RefKind, Sketch, SketchData};
use fenkra_core::sketch::Curve;
use fenkra_solidos::{recompute, Status};
use std::f64::consts::PI;

/// Integral, no disco (centro y = 7, raio 2), da altura do topo filetado: z = 5 + √(25 − (y − 5)²)
/// para y > 5 (o disco inteiro está em y ∈ [5, 9]). Soma em fatias finas.
fn integral_no_disco() -> f64 {
    let n = 200_000;
    let h = 4. / n as f64;
    (0..n).map(|i| {
        let y = 5. + (i as f64 + 0.5) * h;
        (5. + (25. - (y - 5.) * (y - 5.)).sqrt()) * 2. * (4. - (y - 7.) * (y - 7.)).sqrt() * h
    }).sum()
}

fn peca(ressalto: bool, manter: bool) -> (Document, Id) {
    let mut d = Document::new("manter");
    let xy = PlaneRef::Origin(OriginPlane::XY);
    let ex = |sketch, op, alto: &str| Extrude { sketch, op, extent: Extent::Blind(alto.into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() };
    let mut sk = SketchData::default();
    sk.add_rect(&mut || d.alloc(), [-20., -10.], [20., 10.], false);
    let s = d.add_feature(FeatureKind::Sketch(Sketch { plane: xy, data: sk }));
    d.add_feature(FeatureKind::Extrude(ex(s, BoolOp::Add, "10")));
    let topo = d.add_geometry(RefKind::OffsetPlane { base: xy, offset: "10".into() });
    let mut sk = SketchData::default();
    let c = sk.add_point(&mut || d.alloc(), 0., 7.);
    sk.add_curve(&mut || d.alloc(), Curve::Circle { c, r: 2. }, false);
    let s = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Datum(topo), data: sk }));
    let e = if ressalto { ex(s, BoolOp::Add, "5") } else { ex(s, BoolOp::Cut, "20") };
    d.add_feature(FeatureKind::Extrude(e));
    let f = d.add_feature(FeatureKind::Fillet(EdgeOp { value: "5".into(), edges: EdgeSel::Edges(vec![[0., 10., 10.]]), mode: EdgeMode::Constant, prop: Default::default(), keys: vec![], extra: EdgeExtra { manter, ..Default::default() } }));
    (d, f)
}

/// Bloco filetado: 8000 menos a sobra do canto (25 − 25π/4) ao longo dos 40 mm.
fn filetado() -> f64 {
    8000. - (25. - 25. * PI / 4.) * 40.
}

#[test]
fn furo_no_caminho_do_filete_continua_furo() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (d, f) = peca(false, true);
    let r = recompute(&d);
    assert!(matches!(r.status[&f], Status::Ok), "{:?}", r.status[&f]);
    let v: f64 = r.bodies.iter().map(|b| b.mass.volume).sum();
    let esperado = filetado() - integral_no_disco();
    assert!((v - esperado).abs() < 0.01, "{v} {esperado}");
}

#[test]
fn ressalto_no_caminho_do_filete_continua_apoiado() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (d, f) = peca(true, true);
    let r = recompute(&d);
    assert!(matches!(r.status[&f], Status::Ok), "{:?}", r.status[&f]);
    let v: f64 = r.bodies.iter().map(|b| b.mass.volume).sum();
    // o material sob o pé volta até z = 10 (π·4·10 menos o que o filete deixou) e o ressalto soma π·4·5
    let esperado = filetado() + (PI * 4. * 10. - integral_no_disco()) + PI * 4. * 5.;
    assert!((v - esperado).abs() < 0.01, "{v} {esperado}");
}

/// B500: sem "manter", se o filete falhar por causa do recurso, a mensagem aponta a opção que resolve
/// (e que os testes acima conferem por volume). Se o kernel conseguir engolir o recurso, não há erro.
#[test]
fn falha_com_recurso_no_caminho_aponta_manter_recursos() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    for ressalto in [false, true] {
        let (d, f) = peca(ressalto, false);
        let r = recompute(&d);
        if let Status::Error(m) = &r.status[&f] {
            assert!(fenkra_solidos::filete_falha::manter_resolve(m), "{m}");
        }
    }
}
