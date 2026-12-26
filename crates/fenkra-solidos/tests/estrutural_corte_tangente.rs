// SPDX-License-Identifier: LGPL-2.1-or-later
//! B629: corte num corpo com tubos tangentes. A booleana corta um sólido por vez; o resultado tem de
//! ser válido e o volume é o que sai de cada tubo.

use fenkra_core::*;
use fenkra_solidos::{recompute, Status};

fn s(x: &str) -> String {
    x.to_string()
}

fn barra(d: &mut Document, a: [f64; 3], b: [f64; 3], kind: SectionKind, dims: &[&str]) {
    let l = CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(a), b: PointRef::Fixed(b), start: s("0"), end: s("0") }));
    d.add_feature(FeatureKind::StructMember(StructMember {
        paths: vec![l],
        family: s("Perfil"),
        designation: s("p"),
        kind,
        dims: dims.iter().map(|x| s(x)).collect(),
        anchor: 0,
        angle: s("0"),
        off_x: s("0"),
        off_y: s("0"),
        ext1: s("0"),
        ext2: s("0"),
        corner: CornerMode::Nenhum,
        gap: s("0"),
        joints: vec![],
        material: String::new(),
        mirror: false,
        tube_bend: None,
        fit: Default::default(),
    }));
}

#[test]
fn corte_em_tubos_tangentes_fica_valido_e_tira_o_volume_certo() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("corte");
    // longarina 100 x 150 x 4,75 em x (z de -75 a 75) e tubo 33,7 x 2,65 em pé, encostado em y = -50
    barra(&mut d, [0., 0., 0.], [1000., 0., 0.], SectionKind::TuboRetangular, &["100", "150", "4.75"]);
    barra(&mut d, [500., -66.85, -40.], [500., -66.85, 900.], SectionKind::TuboRedondo, &["33.7", "2.65"]);
    let mut data = SketchData::default();
    let mut al = || d.alloc();
    data.add_rect(&mut al, [400., -200.], [600., 200.], false);
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    // o recorte entra contra a normal do plano; invertido, tira a metade de cima da longarina
    let corte = d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Cut, extent: Extent::Blind("700".into()), reverse: true, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    let r = recompute(&d);
    assert_eq!(r.status[&corte], Status::Ok, "{:?}", r.status[&corte]);
    // seção da longarina: 100*150 - 90,5*140,5 = 2284,75 mm²; o corte tira a metade de cima em 200 mm.
    // tubo redondo: pi*(16,85² - 14,2²) = 258,498 mm²; dos 940 mm sobram 40 embaixo e 200 no alto.
    let tubo = std::f64::consts::PI * (16.85f64.powi(2) - 14.2f64.powi(2));
    let esperado = 2284.75 * 1000. - 2284.75 / 2. * 200. + tubo * 240.;
    let v: f64 = r.bodies.iter().map(|b| b.mass.volume).sum();
    assert!((v - esperado).abs() < 1., "{v} x {esperado}");
}
