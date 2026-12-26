// SPDX-License-Identifier: LGPL-2.1-or-later
//! B154: curva e superfície por polos no recálculo, contra pontos calculados à mão.

use fenkra_core::polos::{self, ControleCurva, GradePolos};
use fenkra_core::*;
use fenkra_kernel::Shape;
use fenkra_solidos::{recompute, surface_brep, Status};

fn fixos(p: &[[f64; 3]]) -> Vec<PointRef> {
    p.iter().map(|q| PointRef::Fixed(*q)).collect()
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

fn tipo(d: &mut Document, id: Id) -> &mut RefKind {
    &mut d.references.iter_mut().find(|r| r.id == id).unwrap().kind
}

/// Ponto da curva desenhada mais perto de `p`.
fn folga_da_curva(d: &Document, id: Id, p: [f64; 3]) -> f64 {
    let r = recompute(d);
    assert_eq!(r.status[&id], Status::Ok, "{:?}", r.status[&id]);
    r.curves.iter().find(|c| c.id == id).unwrap().pts.iter().map(|q| dist(*q, p)).fold(f64::MAX, f64::min)
}

/// Distância de `p` à face exata do kernel.
fn folga_da_superficie(d: &Document, id: Id, p: [f64; 3]) -> f64 {
    let r = recompute(d);
    assert_eq!(r.status[&id], Status::Ok, "{:?}", r.status[&id]);
    let s = Shape::from_brep(&surface_brep(d, id).expect("superfície")).unwrap();
    dist(s.surface_near(p).unwrap().0, p)
}

#[test]
fn arrastar_polo_e_peso_mudam_a_curva() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // parábola: o meio fica em (P0 + 2·w·P1 + P2) / (2 + 2·w)
    let mut d = Document::new("curva");
    let c = ControleCurva { grau: 2, ..Default::default() };
    let id = d.add_geometry(RefKind::SplineControl { points: fixos(&[[0., 0., 0.], [10., 20., 0.], [20., 0., 0.]]), closed: false, nurbs: Some(c) });
    assert!(folga_da_curva(&d, id, [10., 10., 0.]) < 1e-9);
    // polo do meio a 40 mm: o meio vai a 20 mm
    let RefKind::SplineControl { points, .. } = tipo(&mut d, id) else { panic!() };
    points[1] = PointRef::Fixed([10., 40., 0.]);
    assert!(folga_da_curva(&d, id, [10., 20., 0.]) < 1e-9);
    // peso 3: 40·6/8 = 30 mm
    let RefKind::SplineControl { nurbs: Some(c), .. } = tipo(&mut d, id) else { panic!() };
    polos::definir_peso(&mut c.pesos, 3, 1, 3.);
    assert!(folga_da_curva(&d, id, [10., 30., 0.]) < 1e-9);
    // salvar e abrir
    let aberto = Document::from_json(&d.to_json()).unwrap();
    assert_eq!(aberto.reference(id).unwrap().kind, d.reference(id).unwrap().kind);
    // a curva racional chega exata ao kernel: a extrusão passa pelo mesmo ponto
    let f = d.add_geometry(RefKind::SurfExtrude { curve: CurveRef::Ref(id), dir: AxisRef::Origin(OriginAxis::Z), length: "10".into(), length2: "0".into(), until: None, until2: None, mais: vec![] });
    assert!(folga_da_superficie(&d, f, [10., 30., 5.]) < 1e-6);
}

#[test]
fn arquivo_antigo_da_spline_de_controle_abre_igual() {
    let mut d = Document::new("antigo");
    let id = d.add_geometry(RefKind::SplineControl { points: fixos(&[[0.; 3], [10., 10., 0.], [20., 0., 5.]]), closed: false, nurbs: None });
    let js = d.to_json();
    assert!(!js.contains("nurbs"), "sem controle próprio o arquivo é o de sempre");
    assert_eq!(Document::from_json(&js).unwrap().reference(id).unwrap().kind, d.reference(id).unwrap().kind);
}

/// Folha de 20 × 20 mm, grau 2 nas duas direções, com o polo do meio a `z`.
fn folha(d: &mut Document, z: f64) -> Id {
    let mut p: Vec<[f64; 3]> = (0..3).flat_map(|i| (0..3).map(move |j| [f64::from(i) * 10., f64::from(j) * 10., 0.])).collect();
    p[4][2] = z;
    d.add_geometry(RefKind::SurfPolos { points: fixos(&p), grade: GradePolos { n: [3, 3], grau: [2, 2], pesos: vec![], nos: Default::default() } })
}

#[test]
fn arrastar_polo_e_peso_mudam_a_superficie() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("sup");
    let id = folha(&mut d, 0.);
    // plana: área 20 × 20 = 400 mm²
    let r = recompute(&d);
    assert_eq!(r.status[&id], Status::Ok);
    let s = Shape::from_brep(&surface_brep(&d, id).unwrap()).unwrap();
    assert!((s.mass().area - 400.).abs() < 1e-6, "{}", s.mass().area);
    // polo do meio a 40 mm: no centro ele vale 1/4, então o centro sobe 10 mm
    let RefKind::SurfPolos { points, .. } = tipo(&mut d, id) else { panic!() };
    points[4] = PointRef::Fixed([10., 10., 40.]);
    assert!(folga_da_superficie(&d, id, [10., 10., 10.]) < 1e-6);
    // peso 3: 40·(3/4)/(3/4 + 3/4) = 20 mm
    let RefKind::SurfPolos { grade, .. } = tipo(&mut d, id) else { panic!() };
    polos::definir_peso(&mut grade.pesos, 9, 4, 3.);
    assert!(folga_da_superficie(&d, id, [10., 10., 20.]) < 1e-6);
    // a caixa segue os cantos: 0 a 20 em x e y, base em z = 0
    let s = Shape::from_brep(&surface_brep(&d, id).unwrap()).unwrap();
    let (lo, hi) = s.bbox().unwrap();
    assert!(lo[0].abs() < 1e-3 && (hi[0] - 20.).abs() < 1e-3 && lo[2].abs() < 1e-3 && hi[2] > 20. - 1e-3, "{lo:?} {hi:?}");
    let aberto = Document::from_json(&d.to_json()).unwrap();
    assert_eq!(aberto.reference(id).unwrap().kind, d.reference(id).unwrap().kind);
    assert!(folga_da_superficie(&aberto, id, [10., 10., 20.]) < 1e-6);
}

#[test]
fn inserir_fileira_mantem_a_superficie_e_ela_engrossa() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("fileira");
    let id = folha(&mut d, 8.);
    let RefKind::SurfPolos { points, grade } = tipo(&mut d, id) else { panic!() };
    let p: Vec<[f64; 3]> = points.iter().map(|q| if let PointRef::Fixed(x) = q { *x } else { panic!() }).collect();
    let (q, g) = polos::inserir_na_superficie(&p, grade, 0).unwrap();
    (*points, *grade) = (fixos(&q), g);
    // centro: 8/4 = 2 mm, como antes de inserir
    assert!(folga_da_superficie(&d, id, [10., 10., 2.]) < 1e-6);
    // a superfície serve aos outros comandos: engrossar 1 mm dá perto de área × 1
    let area = Shape::from_brep(&surface_brep(&d, id).unwrap()).unwrap().mass().area;
    let f = d.add_feature(FeatureKind::ThickSurface(ThickSurface { surface: SurfRef::Ref(id), t1: "1".into(), t2: "0".into(), op: BoolOp::Add, simetrico: false, dir: None }));
    let r = recompute(&d);
    assert_eq!(r.status[&f], Status::Ok, "{:?}", r.status[&f]);
    let v = fenkra_solidos::final_shape(&d).unwrap().mass().volume;
    assert!((v - area).abs() < 0.1 * area, "{v} contra {area}");
}

#[test]
fn grau_alto_demais_diz_quantos_polos_faltam() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("erro");
    let id = folha(&mut d, 0.);
    let RefKind::SurfPolos { grade, .. } = tipo(&mut d, id) else { panic!() };
    grade.grau = [5, 2];
    let r = recompute(&d);
    assert!(matches!(&r.status[&id], Status::Error(m) if m.contains("6 polos")), "{:?}", r.status[&id]);
}
