// SPDX-License-Identifier: LGPL-2.1-or-later
//! B574 (molde do rasgo e da boca de lobo) e B176 (AK do tubo redondo e IK dos rasgos no NC1).
//!
//! Tubo que recebe: Ø60 x 3 deitado em X, de 0 a 1000. O que chega: Ø40 x 3, no meio, vindo de cima.
//! Com R = 30, r = 20 e o ângulo α entre os eixos, a pele externa do que recebe cruza a do que chega em
//!   lado = r·sen φ,  h = √(R² − lado²),  x = (r·cos φ + h·cos α) / sen α,  arco = R·asen(lado / R).

use fenkra_core::*;
use fenkra_solidos::st_dobra_corte::Camada;
use fenkra_solidos::st_encaixe::{ModoParede, Opcoes};
use fenkra_solidos::st_encaixe_doc::encaixes_da_estrutura;
use fenkra_solidos::st_molde::{molde_da_ponta, moldes, rasgos_da_estrutura};
use fenkra_solidos::{recompute, st_dobra_saida, st_dstv, Status};
use std::f64::consts::PI;

fn s(x: &str) -> String {
    x.to_string()
}

fn barra(d: &mut Document, a: [f64; 3], b: [f64; 3], kind: SectionKind, dims: &[&str], corner: CornerMode, fit: FitOptions) -> Id {
    let l = CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(a), b: PointRef::Fixed(b), start: s("0"), end: s("0") }));
    d.add_feature(FeatureKind::StructMember(StructMember {
        paths: vec![l],
        family: s("Tubo"),
        designation: dims.join("x"),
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

/// O tubo que chega sobe do nó (500, 0, 0) a `graus` do eixo do que recebe.
fn te(graus: f64, kind: SectionKind, dims: &[&str]) -> (Document, Id, Id) {
    let mut d = Document::new("molde");
    let h = barra(&mut d, [0.; 3], [1000., 0., 0.], SectionKind::TuboRedondo, &["60", "3"], CornerMode::Nenhum, FitOptions::default());
    let a = graus.to_radians();
    let longe = [500. + 400. * a.cos(), 0., 400. * a.sin()];
    let b = barra(&mut d, longe, [500., 0., 0.], kind, dims, CornerMode::Encaixe, FitOptions { slot: FitSlot::Externo, ..Default::default() });
    (d, h, b)
}

#[test]
fn contorno_do_rasgo_segue_a_intersecao_dos_cilindros() {
    let (raio, r) = (30f64, 20f64);
    for graus in [90f64, 60., 120.] {
        let (d, h, _) = te(graus, SectionKind::TuboRedondo, &["40", "3"]);
        let t = rasgos_da_estrutura(&d);
        assert_eq!(t.len(), 1, "{graus}: {t:?}");
        assert_eq!((t[0].feature, t[0].contornos.len(), t[0].avisos.len()), (h, 1, 0));
        let c = &t[0].contornos[0];
        let (sa, ca) = graus.to_radians().sin_cos();
        let (lo, hi) = c.limites();
        let meio = (lo[1] + hi[1]) / 2.;
        for p in &c.pontos {
            let lado = raio * ((p[1] - meio) / raio).sin();
            let alt = (raio * raio - lado * lado).sqrt();
            let rcos = (p[0] - 500.) * sa - alt * ca;
            // o ponto refeito tem de cair no círculo do tubo que chega
            assert!((rcos.hypot(lado) - r).abs() < 1e-6, "{graus}: {p:?} dá raio {}", rcos.hypot(lado));
        }
        // largura do rasgo no arco: 2·R·asen(r/R) = 60·asen(2/3) = 43,784
        assert!((hi[1] - lo[1] - 60. * (2f64 / 3.).asin()).abs() < 1e-6, "{lo:?} {hi:?}");
        if graus == 90. {
            // a 90° o comprimento do rasgo é o próprio diâmetro
            assert!((lo[0] - 480.).abs() < 1e-6 && (hi[0] - 520.).abs() < 1e-6);
        }
    }
}

#[test]
fn boca_de_lobo_segue_a_mesma_formula() {
    let (raio, r) = (30f64, 20f64);
    let opc = Opcoes { modo: ModoParede::Externa, ..Default::default() };
    for graus in [90f64, 60.] {
        let (d, _, b) = te(graus, SectionKind::TuboRedondo, &["40", "3"]);
        let v = encaixes_da_estrutura(&d, &opc);
        let m = v.iter().find(|m| m.feature == b).unwrap();
        let p = m.ponta2.as_ref().unwrap();
        let (sa, ca) = graus.to_radians().sin_cos();
        // λ = (√(R² − r²·sen²φ) + r·cos φ·cos α) / sen α; o φ sai do ponto 3D, no plano dos eixos
        for q in &p.corte.pontos {
            let w = [q.p3[0] - 500., q.p3[1], q.p3[2]];
            let rcos = w[0] * sa - w[2] * ca;
            let esperado = ((raio * raio - w[1] * w[1]).sqrt() + rcos * ca) / sa;
            assert!((rcos.hypot(w[1]) - r).abs() < 1e-6, "{q:?}");
            assert!((q.lambda - esperado).abs() < 1e-6, "{graus}: {} contra {esperado}", q.lambda);
        }
        if graus == 90. {
            // extremos: 30 no topo da pele e √(900 − 400) = 22,3607 nos lados
            assert!((p.corte.lambda_max() - 30.).abs() < 1e-6 && (p.corte.lambda_min() - 500f64.sqrt()).abs() < 1e-6);
            let papel = molde_da_ponta("x", &p.corte).unwrap();
            let folha = papel.tracos.iter().find(|t| t.camada == Camada::Contorno && t.fechado).unwrap();
            // borda reta a 30 + 25 do nó e papel do tamanho do perímetro π·40
            assert!((folha.pts[1][0] - 55.).abs() < 1e-6 && (folha.pts[2][1] - PI * 40.).abs() < 1e-6, "{folha:?}");
        }
    }
}

#[test]
fn molde_do_rasgo_abre_do_lado_oposto_e_sai_em_dxf() {
    let (d, ..) = te(90., SectionKind::TuboRedondo, &["40", "3"]);
    let t = rasgos_da_estrutura(&d);
    let m = t[0].molde(0).unwrap();
    let folha = m.tracos.iter().find(|t| t.camada == Camada::Contorno && t.fechado).unwrap();
    let corte: Vec<_> = m.tracos.iter().filter(|t| t.camada == Camada::Corte).collect();
    assert_eq!(corte.len(), 1);
    assert!(corte[0].fechado);
    // folha de 480 − 25 a 520 + 25, com o rasgo no meio de π·60 = 188,496
    assert!((folha.pts[0][0] - 455.).abs() < 1e-6 && (folha.pts[1][0] - 545.).abs() < 1e-6);
    assert!((folha.pts[2][1] - folha.pts[1][1] - PI * 60.).abs() < 1e-6);
    assert!(corte[0].pts.iter().all(|p| p[1] > folha.pts[0][1] + 60. && p[1] < folha.pts[2][1] - 60.));
    // um molde de rasgo e um de ponta, com nomes diferentes
    let todos = moldes(&d);
    assert_eq!(todos.len(), 2, "{:?}", todos.iter().map(|m| &m.0).collect::<Vec<_>>());
    assert_ne!(todos[0].0, todos[1].0);
    assert!(st_dobra_saida::dxf(&todos[0].1).contains("CORTE"));
}

#[test]
fn rasgo_maior_que_o_tubo_diz_o_motivo() {
    let (d, ..) = te(90., SectionKind::TuboRedondo, &["80", "3"]);
    let t = rasgos_da_estrutura(&d);
    assert!(t[0].contornos.is_empty() && t[0].avisos[0].contains("mais largo"), "{:?}", t[0].avisos);
}

#[test]
fn nc1_do_tubo_redondo_leva_ak_da_ponta_e_furo_ou_ik_do_rasgo() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // (ângulo, seção, espera IK?)
    let casos: [(f64, SectionKind, &[&str], bool); 3] = [(90., SectionKind::TuboRedondo, &["40", "3"], false), (60., SectionKind::TuboRedondo, &["40", "3"], true), (90., SectionKind::TuboQuadrado, &["30", "2"], true)];
    for (graus, kind, dims, ik) in casos {
        let (d, h, b) = te(graus, kind, dims);
        let r = recompute(&d);
        assert_eq!(r.status[&h], Status::Ok, "{:?}", r.status[&h]);
        assert_eq!(r.status[&b], Status::Ok, "{:?}", r.status[&b]);
        let pecas = st_dstv::pecas_nc(&d);
        let recebe = pecas.iter().find(|p| p.dims[0] == 60.).unwrap();
        let texto = st_dstv::nc1(recebe, "p", "d");
        assert!(recebe.faltas.is_empty(), "{graus}: {:?}", recebe.faltas);
        assert_eq!((recebe.entalhes.len(), recebe.furos.len()), if ik { (1, 0) } else { (0, 1) }, "{graus}");
        assert_eq!(texto.contains("\nIK\n"), ik);
        assert_eq!(texto.contains("Experimental"), ik);
        if ik {
            let (face, pts) = &recebe.entalhes[0];
            assert_eq!(*face, 'v');
            assert_eq!(pts.first(), pts.last());
            // horário: área com sinal negativa
            let area: f64 = pts.windows(2).map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1]).sum::<f64>() / 2.;
            assert!(area < 0., "{area}");
            // o tubo chega por cima: no meio, y = R·π = 94,248 a partir da geratriz de baixo
            let (a, c) = pts.iter().fold((f64::MAX, f64::MIN), |(a, c), p| (a.min(p[1]), c.max(p[1])));
            assert!(((a + c) / 2. - 30. * PI).abs() < 0.05, "{a} {c}");
        }
        if kind == SectionKind::TuboRedondo && graus == 90. {
            let chega = pecas.iter().find(|p| p.dims[0] == 40.).unwrap();
            assert!(chega.faltas.is_empty(), "{:?}", chega.faltas);
            let (face, pts) = &chega.contornos[0];
            assert_eq!(*face, 'v');
            assert_eq!(pts.first(), pts.last());
            // 400 do nó: a ponta mais comprida para a 30 do eixo ou menos; nenhuma passa de √500 = 22,36
            let x = pts.iter().map(|p| p[0]).fold(f64::MIN, f64::max);
            assert!(x > 370. && x < 400. - 500f64.sqrt() + 0.05, "{x}");
            let y = pts.iter().map(|p| p[1]).fold(f64::MIN, f64::max);
            assert!((y - 40. * PI).abs() < 0.01, "{y}");
            // anti-horário no contorno externo
            assert!(pts.windows(2).map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1]).sum::<f64>() > 0.);
        }
    }
}

/// B176: o AK segue a pele externa do tubo que chega. r = 20 (externo) entrando a 90° em R = 30: a ponta
/// vai de λ = R = 30 até λ = √(R² − r²) = 22,3607, recuo máximo R − √(R² − r²) = 7,6393. O nó está a 400
/// do início, então o fim do contorno vai de x = 370 a x = 377,64 (pela parede interna, r = 17, pararia em
/// 400 − √(900 − 289) = 375,28).
#[test]
fn ak_do_tubo_redondo_segue_a_pele_externa() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (d, ..) = te(90., SectionKind::TuboRedondo, &["40", "3"]);
    let pecas = st_dstv::pecas_nc(&d);
    let chega = pecas.iter().find(|p| p.dims[0] == 40.).unwrap();
    let (_, pts) = &chega.contornos[0];
    let fim: Vec<f64> = pts.iter().map(|p| p[0]).filter(|x| *x > 200.).collect();
    let (a, b) = fim.iter().fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
    assert!((a - 370.).abs() < 0.02, "{a}");
    assert!((b - (400. - 500f64.sqrt())).abs() < 0.02, "{b}");
    assert!((b - a - (30. - 500f64.sqrt())).abs() < 0.02, "{a} {b}");
}
