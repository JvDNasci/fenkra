// SPDX-License-Identifier: LGPL-2.1-or-later
//! B631: chumbadores da placa de base com a reação do pórtico, contra a conta à mão.

use fenkra_core::sketch::Curve;
use fenkra_core::*;
use fenkra_solidos::ligacoes::criar;
use fenkra_solidos::st_portico_doc::CasoPortico;
use fenkra_solidos::st_verifica_ligacao::{memorial, verificar_ligacoes};
use fenkra_solidos::st_verifica_solda::Estado;

/// Pilar 150 × 150 × 5 de 2 m com placa de base (4 chumbadores M16) e uma força no topo.
fn pilar(forca: f64) -> Document {
    pilar_em(forca, false)
}

/// `em_sketch`: o caminho do pilar é uma linha de esboço no plano XZ, como na peça desenhada à mão.
fn pilar_em(forca: f64, em_sketch: bool) -> Document {
    let mut d = Document::new("pilar");
    let l = if em_sketch {
        let mut data = SketchData::default();
        let mut al = || d.alloc();
        let (p, q) = (data.add_point(&mut al, 0., 0.), data.add_point(&mut al, 0., 2000.));
        let c = data.add_curve(&mut al, Curve::Line { a: p, b: q }, false);
        let sketch = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XZ), data }));
        CurveRef::SketchCurve { sketch, curve: c }
    } else {
        CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed([0.; 3]), b: PointRef::Fixed([0., 0., 2000.]), start: "0".into(), end: "0".into() }))
    };
    let membro = d.add_feature(FeatureKind::StructMember(StructMember {
        paths: vec![l],
        family: "Perfil".into(),
        designation: "150x150x5".into(),
        kind: SectionKind::TuboQuadrado,
        dims: vec!["150".into(), "5".into()],
        anchor: 0,
        angle: "0".into(),
        off_x: "0".into(),
        off_y: "0".into(),
        ext1: "0".into(),
        ext2: "0".into(),
        corner: CornerMode::Nenhum,
        gap: "0".into(),
        joints: vec![],
        material: String::new(),
        mirror: false,
        tube_bend: None,
        fit: Default::default(),
    }));
    criar(&mut d, Ligacao::nova(TipoLigacao::PlacaDeBase, PontaRef { membro, trecho: 0, fim: false }, None)).expect("placa de base");
    let mut c = CasoPortico::default();
    c.por_apoio([0.; 3], Some([true; 6]));
    c.por_carga([0., 0., 2000.], [0., 0., forca, 0., 0., 0.]);
    c.gravar(&mut d);
    d
}

#[test]
fn arranque_divide_pelos_quatro_chumbadores() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // M16: Ft,Rd = 0,75 · 201,06 · 400 / 1,35 = 44 680 N
    let rd = 0.75 * std::f64::consts::PI * 64. * 400. / 1.35;
    let v = verificar_ligacoes(&pilar(4000.));
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!(v[0].estado, Estado::Verificada, "{v:?}");
    assert!((v[0].n - 4000.).abs() < 1., "{v:?}");
    assert!((v[0].por_chumbador.unwrap().0 - 1000.).abs() < 1., "{v:?}");
    assert!((v[0].aproveitamento.unwrap() - 1000. / rd).abs() < 1e-4, "{v:?}");
    assert!(memorial(&v).contains("arrancamento do concreto"), "{}", memorial(&v));
    // 200 kN de arranque: 50 kN por chumbador reprova
    let v = verificar_ligacoes(&pilar(200_000.));
    assert_eq!(v[0].estado, Estado::Reprovada, "{v:?}");
    // compressão não traciona chumbador
    let v = verificar_ligacoes(&pilar(-4000.));
    assert_eq!(v[0].por_chumbador.unwrap().0, 0., "{v:?}");
}

/// As quatro placas da plataforma saíam "não verificada: o sketch 'Esboço 31' está inativo ou com erro":
/// a ligação era refeita sem calcular os esboços de onde saem os caminhos.
#[test]
fn placa_de_base_em_pilar_de_esboco_e_verificada() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let v = verificar_ligacoes(&pilar_em(4000., true));
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!(v[0].estado, Estado::Verificada, "{v:?}");
    assert!((v[0].por_chumbador.unwrap().0 - 1000.).abs() < 1., "{v:?}");
}
