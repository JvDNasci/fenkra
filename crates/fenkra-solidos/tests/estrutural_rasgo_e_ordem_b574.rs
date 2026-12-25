// SPDX-License-Identifier: LGPL-2.1-or-later
//! B574: rasgo no tubo de passagem e ordem de montagem do nó escolhida pela pessoa.

use fenkra_core::*;
use fenkra_solidos::{recompute, structural_members, Status};
use std::f64::consts::PI;

fn s(x: &str) -> String {
    x.to_string()
}

fn barra(d: &mut Document, a: [f64; 3], b: [f64; 3], kind: SectionKind, dims: &[&str], corner: CornerMode, fit: FitOptions) -> Id {
    let l = CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(a), b: PointRef::Fixed(b), start: s("0"), end: s("0") }));
    d.add_feature(FeatureKind::StructMember(StructMember {
        paths: vec![l],
        family: s("Tubo"),
        designation: s("teste"),
        kind,
        dims: dims.iter().map(|x| s(x)).collect(),
        anchor: 0,
        angle: s("0"),
        off_x: s("0"),
        off_y: s("0"),
        ext1: s("0"),
        ext2: s("0"),
        corner,
        gap: s("0"),
        joints: vec![],
        material: String::new(),
        mirror: false,
        tube_bend: None,
        fit,
    }))
}

fn volume_de(d: &Document, f: Id) -> f64 {
    structural_members(d).into_iter().filter(|m| m.feature == f).map(|m| m.shape.mass().volume).sum()
}

/// Tubo quadrado 100x5 deitado em X e redondo 40x3 descendo até o eixo dele.
fn te(slot: FitSlot) -> (Document, Id, Id) {
    let mut d = Document::new("rasgo");
    let h = barra(&mut d, [0., 0., 0.], [1000., 0., 0.], SectionKind::TuboQuadrado, &["100", "5"], CornerMode::Nenhum, FitOptions::default());
    let b = barra(&mut d, [500., 0., 500.], [500., 0., 0.], SectionKind::TuboRedondo, &["40", "3"], CornerMode::Encaixe, FitOptions { slot, ..Default::default() });
    (d, h, b)
}

#[test]
fn rasgo_fura_so_a_parede_de_onde_o_tubo_chega() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // tubo que recebe: (100² - 90²) * 1000 = 1 900 000 mm³; o furo tira pi*r² * 5 da parede de cima
    let casos = [(FitSlot::Nenhum, 0.), (FitSlot::Externo, 20.), (FitSlot::Interno, 17.), (FitSlot::ExternoMenosParede, 18.5)];
    for (slot, r) in casos {
        let (d, h, b) = te(slot);
        let res = recompute(&d);
        assert_eq!(res.status[&h], Status::Ok, "{slot:?}: {:?}", res.status[&h]);
        assert_eq!(res.status[&b], Status::Ok, "{slot:?}: {:?}", res.status[&b]);
        let v = volume_de(&d, h);
        assert!((v - (1_900_000. - PI * r * r * 5.)).abs() < 1., "{slot:?}: {v}");
        // o que chega para na face de cima (z = 50): 450 mm de pi*(20² - 17²)
        let vb = volume_de(&d, b);
        assert!((vb - PI * 111. * 450.).abs() < 1., "{slot:?}: {vb}");
    }
}

#[test]
fn opcoes_antigas_abrem_sem_rasgo_e_sem_ordem_e_as_novas_sao_salvas() {
    let antigo: FitOptions = serde_json::from_str(r#"{"cut":"Normal","wall":"Auto","face":"Outer"}"#).expect("arquivo antigo");
    assert_eq!((antigo.slot, antigo.ordem), (FitSlot::Nenhum, 0));
    let novo = FitOptions { slot: FitSlot::Interno, ordem: 3, ..antigo };
    let volta: FitOptions = serde_json::from_str(&serde_json::to_string(&novo).unwrap()).unwrap();
    assert_eq!(volta, novo);
}

/// Canto aparado de dois tubos 40x3: o primeiro em X, o segundo em Y.
fn canto(ordem_do_segundo: u8) -> (Document, Id, Id) {
    let mut d = Document::new("ordem");
    let a = barra(&mut d, [0., 0., 0.], [500., 0., 0.], SectionKind::TuboQuadrado, &["40", "3"], CornerMode::Aparar, FitOptions::default());
    let b = barra(&mut d, [0., 0., 0.], [0., 500., 0.], SectionKind::TuboQuadrado, &["40", "3"], CornerMode::Aparar, FitOptions { ordem: ordem_do_segundo, ..Default::default() });
    (d, a, b)
}

#[test]
fn a_ordem_escolhida_troca_quem_continua_no_canto() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // área 40² - 34² = 444 mm²; quem continua vai até a face de fora (520), o outro para na face (480)
    for (ordem, la, lb) in [(0, 520., 480.), (1, 480., 520.)] {
        let (d, a, b) = canto(ordem);
        let (va, vb) = (volume_de(&d, a), volume_de(&d, b));
        assert!((va - 444. * la).abs() < 1., "ordem {ordem}: {va}");
        assert!((vb - 444. * lb).abs() < 1., "ordem {ordem}: {vb}");
    }
}
