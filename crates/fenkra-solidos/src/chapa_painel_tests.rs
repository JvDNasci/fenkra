// SPDX-License-Identifier: LGPL-2.1-or-later
//! B625: nervura em trapézio com cinco furos flangeados de diâmetros diferentes e três passagens de
//! reforçador, dobrada e planificada, com as medidas feitas à mão. Chapa de 1 mm, raio 2, fator K 0,44.

use super::*;
use fenkra_core::sketch::Curve;
use std::f64::consts::PI;

fn s(x: &str) -> String {
    x.to_string()
}

/// Alma: (0,0), (300,0), (300,60), (0, `alta`).
fn trapezio(alta: f64) -> Vec<Trecho> {
    let p = [[0., 0.], [300., 0.], [300., 60.], [0., alta]];
    (0..4).map(|i| (p[i], p[(i + 1) % 4])).collect()
}

/// Com 100 de um lado e 60 do outro, a altura em x é 100 − 40·x/300. Cinco furos em 300 mm caem em
/// x = 30, 90, 150, 210 e 270: alturas 96, 88, 80, 72 e 64; com margem 25, Ø 46, 38, 30, 22 e 14.
#[test]
fn diametro_segue_a_altura_da_alma() {
    let f = repartir(&trapezio(100.), [0., 30.], [300., 30.], 5, 25., None, 1.).unwrap();
    for (x, (cx, d)) in f.iter().zip([(30., 46.), (90., 38.), (150., 30.), (210., 22.), (270., 14.)]) {
        assert!((x.centro[0] - cx).abs() < 1e-9 && (x.diametro - d).abs() < 1e-9, "{x:?}");
        // no meio da altura: a margem é a mesma em cima e embaixo
        assert!((x.centro[1] - (d + 50.) / 2.).abs() < 1e-9, "{x:?}");
    }
    let f = repartir(&trapezio(100.), [0., 30.], [300., 30.], 5, 25., Some(30.), 1.).unwrap();
    assert_eq!(f.iter().map(|x| x.diametro.round()).collect::<Vec<_>>(), vec![30., 30., 30., 22., 14.]);
}

#[test]
fn serie_que_nao_cabe_diz_o_que_mudar() {
    let c = trapezio(100.);
    let erro = |r: Result<Vec<FuroDaSerie>, String>| r.unwrap_err();
    assert!(erro(repartir(&c, [0., 30.], [300., 30.], 5, 40., None, 1.)).contains("diminua a margem"));
    assert!(erro(repartir(&c, [0., 30.], [300., 30.], 12, 5., None, 1.)).contains("se encostam"));
    assert!(erro(repartir(&c, [0., 30.], [600., 30.], 5, 25., None, 1.)).contains("fora da alma"));
    // colar alto demais para o furo: 14² − 4·15·4 é negativo
    assert!(pre_furo(14., 1., 4.).is_none());
    // Ø 14 com colar de 2: √(196 − 120) = 8,718
    assert!((pre_furo(14., 1., 2.).unwrap() - 8.718).abs() < 1e-3);
}

fn esboco(d: &mut Document, monta: impl FnOnce(&mut SketchData, &mut dyn FnMut() -> Id)) -> Id {
    let mut n = 8_200_000u64 + d.features.len() as u64 * 1000;
    let mut al = || {
        n += 1;
        Id(n)
    };
    let mut data = SketchData::default();
    monta(&mut data, &mut al);
    d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }))
}

fn nervura(alta: f64) -> Document {
    let mut d = Document::new("nervura");
    d.sheet = Some(SheetParams { thickness: s("1"), radius: s("2"), k: s("0.44"), flat: false, ..Default::default() });
    let alma = esboco(&mut d, |k, mut al| {
        let p: Vec<Id> = [[0., 0.], [300., 0.], [300., 60.], [0., alta]].iter().map(|q| k.add_point(&mut al, q[0], q[1])).collect();
        for i in 0..4 {
            k.add_curve(&mut al, Curve::Line { a: p[i], b: p[(i + 1) % 4] }, false);
        }
    });
    d.add_feature(FeatureKind::SmWall(SmWall { sketch: alma, reverse: false, offset: String::new(), mid: false, surface: None }));
    for e in [[150., 0., 1.], [150., (alta + 60.) / 2., 1.]] {
        d.add_feature(FeatureKind::SmFlange(SmFlange { edge: e, length: s("20"), angle: s("90"), radius: None, off1: s("0"), off2: s("0"), flip: false, relief: None, relief_kind: 0, side: 0, miter: false, min_gap: true, edge_key: None }));
    }
    let eixo = esboco(&mut d, |k, mut al| {
        let (a, b) = (k.add_point(&mut al, 0., 30.), k.add_point(&mut al, 300., 30.));
        k.add_curve(&mut al, Curve::Line { a, b }, false);
    });
    d.add_feature(FeatureKind::SmFlangedHole(SmFlangedHole { sketch: eixo, diameter: s("8"), height: s("2"), flip: false, points: vec![], standard: String::new(), serie: Some(SerieFlangeada { quantidade: s("5"), margem: s("25"), maximo: String::new() }) }));
    let pontos = esboco(&mut d, |k, mut al| {
        for x in [60., 120., 180.] {
            let p = k.add_point(&mut al, x, 0.);
            k.add_curve(&mut al, Curve::Point { p }, false);
        }
    });
    d.add_feature(FeatureKind::SmCut(SmCut { sketch: pontos, mode: 3, offset: String::new(), draft: s("5"), height: s("4"), flip: false, normal_face: false, passagem: Some(PassagemReforcador { largura: s("20"), altura: s("12"), alivio: s("4") }) }));
    d
}

fn mede(d: &Document) -> (f64, [f64; 3], [f64; 3]) {
    let r = recompute(d);
    for f in &d.features {
        assert!(matches!(r.status[&f.id], Status::Ok), "{}: {:?}", f.name, r.status[&f.id]);
    }
    assert_eq!(r.bodies.len(), 1);
    let forma = final_shape(d).expect("corpo");
    assert!(forma.is_valid());
    let (lo, hi) = forma.bbox().unwrap();
    (r.bodies[0].mass.volume, lo, hi)
}

/// Volume à mão. O furo com colar tira, nos dois estados, o volume do pré-furo, `π/4·Σd0²`, com
/// `d0² = d² − 8·(d + 1)`. Cada passagem tira da alma 20 × 12 mais 3/4 de círculo Ø4 em cada canto, e da
/// aba 20 mm de largura.
fn volume(alta: f64, soma_d0: f64, plana: bool) -> f64 {
    let dobra = if plana { PI / 2. * 2.44 } else { PI / 4. * 5. };
    let aba = dobra + 20.;
    let borda = 300. + (300f64.powi(2) + (alta - 60.).powi(2)).sqrt();
    300. * (alta + 60.) / 2. + aba * borda - PI / 4. * soma_d0 - 3. * (240. + 2. * 0.75 * PI * 4. + 20. * aba)
}

#[test]
fn nervura_com_cinco_furos_e_tres_passagens_segue_o_perfil_e_planifica() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // alma de 100: d = 46, 38, 30, 22, 14; Σd0² = 1740 + 1132 + 652 + 300 + 76 = 3900
    // alma de 120: d = 64, 52, 40, 28, 16; Σd0² = 3576 + 2280 + 1272 + 552 + 120 = 7800
    for (alta, soma_d0) in [(100., 3900.), (120., 7800.)] {
        let mut d = nervura(alta);
        let (v, lo, hi) = mede(&d);
        let e = volume(alta, soma_d0, false);
        assert!((v - e).abs() < 12., "alma de {alta}, dobrada: {v}, esperado {e}");
        // colar de 2 para baixo; aba até 1 + 2 + 20 = 23
        assert!((lo[2] + 2.).abs() < 0.05 && (hi[2] - 23.).abs() < 0.05, "{lo:?} {hi:?}");

        d.sheet.as_mut().unwrap().flat = true;
        let (v, lo, hi) = mede(&d);
        let e = volume(alta, soma_d0, true);
        assert!((v - e).abs() < 3., "alma de {alta}, planificada: {v}, esperado {e}");
        assert!(lo[2].abs() < 0.01 && (hi[2] - 1.).abs() < 0.01, "a planificada é uma chapa de 1 mm: {lo:?} {hi:?}");
        assert!((lo[1] + PI / 2. * 2.44 + 20.).abs() < 0.05, "{lo:?}");
    }
}

#[test]
fn passagem_que_nao_cabe_da_erro_e_nao_mexe_na_chapa() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = nervura(100.);
    let id = d.features.last().unwrap().id;
    if let FeatureKind::SmCut(c) = &mut d.feature_mut(id).unwrap().kind {
        c.passagem.as_mut().unwrap().largura = s("130");
    }
    match &recompute(&d).status[&id] {
        Status::Error(m) => assert!(m.contains("não cabe"), "{m}"),
        o => panic!("esperava erro, veio {o:?}"),
    }
}

#[test]
fn serie_e_passagem_sobrevivem_a_salvar_e_arquivo_antigo_abre() {
    let d = nervura(100.);
    let volta: Document = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
    assert_eq!(volta.features, d.features);
    let h: SmFlangedHole = serde_json::from_str(r#"{"sketch":1,"diameter":"8","height":"4","flip":false}"#).unwrap();
    assert!(h.serie.is_none());
    let c: SmCut = serde_json::from_str(r#"{"sketch":1,"mode":0,"offset":"","draft":"5","height":"4","flip":false}"#).unwrap();
    assert!(c.passagem.is_none());
}
