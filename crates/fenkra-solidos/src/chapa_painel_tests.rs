// SPDX-License-Identifier: LGPL-2.1-or-later
//! B625: nervura em trapézio com cinco furos flangeados de diâmetros diferentes e três passagens de
//! reforçador, dobrada e planificada, com as medidas feitas à mão. Chapa de 1 mm, raio 2, fator K 0,44.

use super::*;
use fenkra_core::alivio_serie::SerieAlivio;
use fenkra_core::sketch::Curve;
use std::f64::consts::PI;

fn s(x: &str) -> String {
    x.to_string()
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
    d.add_feature(FeatureKind::SmFlangedHole(SmFlangedHole { sketch: eixo, diameter: s("8"), height: s("2"), flip: false, points: vec![], standard: String::new(), serie: Some(SerieAlivio { n: s("5"), margem: s("3"), ..Default::default() }) }));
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

/// Volume à mão. Cada furo tira `π/4·d²` da chapa de 1 mm e põe o colar de 2 de altura e 1 de parede,
/// `2π·(d + 1)`: junto, `π/4·(d² − 8·(d + 1))`, igual nos dois estados. Cada passagem tira da alma 20 × 12
/// mais 3/4 de círculo Ø4 em cada canto, e da aba 20 mm de largura.
fn volume(alta: f64, soma: f64, plana: bool) -> f64 {
    let dobra = if plana { PI / 2. * 2.44 } else { PI / 4. * 5. };
    let aba = dobra + 20.;
    let borda = 300. + (300f64.powi(2) + (alta - 60.).powi(2)).sqrt();
    300. * (alta + 60.) / 2. + aba * borda - PI / 4. * soma - 3. * (240. + 2. * 0.75 * PI * 4. + 20. * aba)
}

#[test]
fn nervura_com_cinco_furos_e_tres_passagens_segue_o_perfil_e_planifica() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // furos em x = 30, 90, 150, 210 e 270, com metade da altura da alma ali
    // alma de 100: d = 48, 44, 40, 36, 32; Σd² = 8160, Σ(d + 1) = 205; 8160 − 8·205 = 6520
    // alma de 120: a metade da altura em x = 30 é 57, mas o centro está a 30 da borda x = 0: com 3 de margem e 1
    // de colar cabem 2·(30 − 3 − 1) = 52
    // d = 52, 51, 45, 39, 33; Σd² = 9940, Σ(d + 1) = 225; 9940 − 8·225 = 8140
    for (alta, soma) in [(100., 6520.), (120., 8140.)] {
        let mut d = nervura(alta);
        let (v, lo, hi) = mede(&d);
        let e = volume(alta, soma, false);
        assert!((v - e).abs() < 12., "alma de {alta}, dobrada: {v}, esperado {e}");
        // colar de 2 para baixo; aba até 1 + 2 + 20 = 23
        assert!((lo[2] + 2.).abs() < 0.05 && (hi[2] - 23.).abs() < 0.05, "{lo:?} {hi:?}");

        d.sheet.as_mut().unwrap().flat = true;
        let (v, lo, hi) = mede(&d);
        let e = volume(alta, soma, true);
        assert!((v - e).abs() < 3., "alma de {alta}, planificada: {v}, esperado {e}");
        // a chapa de 1 mm, com o colar de 2 que o furo flangeado mantém na planificada
        assert!((lo[2] + 2.).abs() < 0.05 && (hi[2] - 1.).abs() < 0.05, "{lo:?} {hi:?}");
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
