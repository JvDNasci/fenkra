// SPDX-License-Identifier: LGPL-2.1-or-later
//! B562: o sinal do ângulo ou do espaçamento é o sentido do comando. "⇄ Inverter direção" troca o sinal,
//! e o sólido tem de sair espelhado, com o mesmo volume.

mod common;

use common::*;
use fenkra_core::*;
use fenkra_solidos::recompute;
use std::f64::consts::PI;

fn s(x: &str) -> String {
    x.to_string()
}

fn perto(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 0.3)
}

/// Perfil x de 5 a 10, y de 0 a 20, girando 90° em torno de Y: volume = π (10² − 5²) 20 / 4 = 1178,1.
/// O giro positivo leva +X para −Z (caixa z de −10 a 0); invertido, z de 0 a 10.
#[test]
fn revolucao_invertida_vai_para_o_outro_lado() {
    if !kernel_disponivel() {
        return;
    }
    let esperado = PI * 75. * 20. / 4.;
    for (angulo, z) in [("90", [-10., 0.]), ("-90", [0., 10.])] {
        let mut d = Document::new("revolução invertida");
        let sk = sk_rect(&mut d, PlaneRef::Origin(OriginPlane::XY), [5., 0.], [10., 20.]);
        d.add_feature(FeatureKind::Revolve(Revolve { end: None, sketch: sk, axis: AxisRef::Origin(OriginAxis::Y), angle: s(angulo), symmetric: false, op: BoolOp::Add, thin: None, thin_side: 0, angle2: None, regioes: vec![] }));
        let r = recompute(&d);
        assert_eq!(problema_de_status(&d, &r), None);
        let v = volume_total(&r);
        assert!((v - esperado).abs() < 0.01 * esperado, "{angulo}: volume {v}");
        let (lo, hi) = caixa_da_malha(&r);
        assert!(perto(lo, [0., 0., z[0]]) && perto(hi, [10., 20., z[1]]), "{angulo}: caixa {lo:?} {hi:?}");
        // salvar e abrir guarda o sentido
        let de_novo = Document::from_json(&d.to_json()).unwrap();
        assert!((volume_total(&recompute(&de_novo)) - v).abs() < 1e-6);
    }
}

/// Bloco 10 x 10 x 5 (500 mm³) repetido 3 vezes a cada 30 mm em X: 1500 mm³, x de 0 a 70; invertido,
/// x de −60 a 10.
#[test]
fn padrao_linear_invertido_vai_para_o_outro_lado() {
    if !kernel_disponivel() {
        return;
    }
    for (passo, x) in [("30", [0., 70.]), ("-30", [-60., 10.])] {
        let mut d = Document::new("padrão invertido");
        let sk = sk_rect(&mut d, PlaneRef::Origin(OriginPlane::XY), [0., 0.], [10., 10.]);
        let bloco = d.add_feature(ext(sk, BoolOp::Add, "5"));
        d.add_feature(FeatureKind::Pattern(Pattern {
            kind: PatternKind::Linear { dir: AxisRef::Origin(OriginAxis::X), count: s("3"), spacing: s(passo), dir2: None, count2: s("1"), spacing2: s("0"), total: false },
            sources: vec![bloco],
            skip: Default::default(),
        }));
        let r = recompute(&d);
        assert_eq!(problema_de_status(&d, &r), None);
        let v = volume_total(&r);
        assert!((v - 1500.).abs() < 1., "{passo}: volume {v}");
        let (lo, hi) = caixa_da_malha(&r);
        assert!(perto(lo, [x[0], 0., 0.]) && perto(hi, [x[1], 10., 5.]), "{passo}: caixa {lo:?} {hi:?}");
    }
}
