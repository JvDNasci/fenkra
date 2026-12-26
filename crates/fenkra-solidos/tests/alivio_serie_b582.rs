// SPDX-License-Identifier: LGPL-2.1-or-later
//! Furos de alívio em série na alma de uma nervura que afina (B582, ADR 0151).
use fenkra_core::alivio_serie::SerieAlivio;
use fenkra_core::{Document, FeatureKind, Id, OriginPlane, PlaneRef, SheetParams, Sketch, SketchData, SmFlange, SmFlangedHole, SmWall};
use fenkra_solidos::{recompute, Status};
use std::f64::consts::PI;

fn s(x: &str) -> String {
    x.to_string()
}

/// Alma de 1 mm no plano XY, de 300 de comprimento, com altura de 100 a 60.
fn alma() -> Document {
    let mut d = Document::new("nervura");
    d.sheet = Some(SheetParams { thickness: s("1"), radius: s("1"), k: s("0.44"), flat: false, ..Default::default() });
    let mut data = SketchData::default();
    let mut n = 5_000_000u64;
    let mut al = || {
        n += 1;
        Id(n)
    };
    let p = [[0., -50.], [300., -30.], [300., 30.], [0., 50.]].map(|q: [f64; 2]| data.add_point(&mut al, q[0], q[1]));
    for i in 0..4 {
        data.add_curve(&mut al, fenkra_core::sketch::Curve::Line { a: p[i], b: p[(i + 1) % 4] }, false);
    }
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    d.add_feature(FeatureKind::SmWall(SmWall { sketch: sk, reverse: false, offset: String::new(), mid: false, surface: None }));
    d
}

fn com_serie(serie: SerieAlivio) -> Document {
    let mut d = alma();
    d.add_feature(FeatureKind::SmFlangedHole(SmFlangedHole { sketch: Id(u64::MAX - 14), diameter: s("8"), height: s("4"), flip: false, points: vec![[20., 0., 1.]], standard: String::new(), serie: Some(serie) }));
    d
}

#[test]
fn tres_furos_com_colar_volume_e_caixa() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = com_serie(SerieAlivio { n: s("3"), ..Default::default() });
    let r = recompute(&d);
    for f in &d.features {
        assert_eq!(r.status[&f.id], Status::Ok, "{}: {:?}", f.name, r.status[&f.id]);
    }
    // alma: (100 + 60)/2 × 300 × 1 = 24000. Furos de 46,5, 40 e 33 (metade da altura em x = 50, 150 e 250).
    // Cada um tira π·D²/4 × 1 e põe um colar de 1 mm de parede e 4 de altura: π·((D/2+1)² − (D/2)²)·4 = 4π(D+1)
    let quer = |ds: &[f64]| 24000. + ds.iter().map(|d| 4. * PI * (d + 1.) - PI * d * d / 4.).sum::<f64>();
    let v = r.bodies[0].mass.volume;
    let q = quer(&[46.5, 40., 33.]);
    assert!((v / q - 1.).abs() < 1e-3, "{v} contra {q}");
    // o colar sai do outro lado da face clicada: z de −4 a 1
    let z: Vec<f32> = r.bodies[0].mesh.positions.chunks_exact(3).map(|p| p[2]).collect();
    let (a, b) = z.iter().fold((f32::MAX, f32::MIN), |(a, b), z| (a.min(*z), b.max(*z)));
    assert!((a + 4.).abs() < 0.01 && (b - 1.).abs() < 0.01, "z de {a} a {b}");

    // salvar e abrir devolve a regra, e o arquivo sem ela não ganha campo
    let j = d.to_json();
    assert_eq!(Document::from_json(&j).unwrap().features, d.features);
    let FeatureKind::SmFlangedHole(h) = &mut d.features.last_mut().unwrap().kind else { panic!() };
    h.serie = None;
    assert!(!serde_json::to_string(h).unwrap().contains("serie"));
}

/// Com uma aba no lado de baixo, a planificada junta alma e aba numa face só: os furos têm de ser os mesmos.
#[test]
fn planificada_tem_os_mesmos_furos() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = alma();
    // aba de 20 na ponta x = 0, a 90° para cima; a alma acaba onde a dobra começa
    d.add_feature(FeatureKind::SmFlange(SmFlange { edge: [0., 0., 1.], length: s("20"), angle: s("90"), radius: None, off1: s("0"), off2: s("0"), flip: false, relief: None, relief_kind: 0, side: 0, miter: false, min_gap: true, edge_key: None }));
    let tira = |d: &Document, com: bool| {
        let mut d = d.clone();
        if com {
            d.add_feature(FeatureKind::SmFlangedHole(SmFlangedHole { sketch: Id(u64::MAX - 14), diameter: s("8"), height: s("4"), flip: false, points: vec![[60., 0., 1.]], standard: String::new(), serie: Some(SerieAlivio { n: s("3"), ..Default::default() }) }));
        }
        let r = recompute(&d);
        for f in &d.features {
            assert_eq!(r.status[&f.id], Status::Ok, "{}: {:?}", f.name, r.status[&f.id]);
        }
        r.bodies[0].mass.volume
    };
    // o que os furos mudam no volume não depende do estado da chapa
    let dobrada = tira(&d, true) - tira(&d, false);
    d.sheet.as_mut().unwrap().flat = true;
    let mut com = d.clone();
    com.add_feature(FeatureKind::SmFlangedHole(SmFlangedHole { sketch: Id(u64::MAX - 14), diameter: s("8"), height: s("4"), flip: false, points: vec![[60., 0., 1.]], standard: String::new(), serie: Some(SerieAlivio { n: s("3"), ..Default::default() }) }));
    com.features.last_mut().unwrap().flat_space = false;
    let r = recompute(&com);
    let f = com.features.last().unwrap();
    assert_eq!(r.status[&f.id], Status::Ok, "{:?}", r.status[&f.id]);
    let plana = r.bodies[0].mass.volume - tira(&d, false);
    assert!((dobrada - plana).abs() < 0.5, "dobrada {dobrada}, plana {plana}");
}

#[test]
fn erro_diz_o_que_mudar_e_furo_pequeno_vira_aviso() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let ultimo = |d: &Document| recompute(d).status[&d.features.last().unwrap().id].clone();
    let e = ultimo(&com_serie(SerieAlivio { n: s("6"), ..Default::default() }));
    assert!(format!("{e:?}").contains("diminua a quantidade"), "{e:?}");
    // na ponta fina só cabem 33 mm: com mínimo de 35, dois furos e um aviso
    let e = ultimo(&com_serie(SerieAlivio { n: s("3"), d_min: s("35"), ..Default::default() }));
    assert!(e != Status::Ok && format!("{e:?}").contains("1 lugar"), "{e:?}");
}
