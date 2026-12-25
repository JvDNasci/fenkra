// SPDX-License-Identifier: LGPL-2.1-or-later
//! B621: a boca do escareado encosta na face curva em dois pontos (na direção do eixo do cilindro a
//! face é reta). A ferramenta montada por uniões às vezes não cortava, ou deixava um sólido inválido.

use fenkra_kernel::*;
use std::f64::consts::PI;

fn tubo(r: f64, esp: f64, h: f64) -> Shape {
    let f = Frame { origin: [0.; 3], x: [1., 0., 0.], normal: [0., 0., 1.] };
    let c = |r: f64| Shape::face(&f, &[vec![Seg2::Circle([0., 0.], r)]]).unwrap().extrude([0., 0., 1.], h, 0.).unwrap();
    c(r).boolean(&c(r - esp), Bool::Cut).unwrap()
}

/// Rebite de 3/32 com cabeça de 100°, um furo de cada vez, espalhados pela volta e pela altura.
#[test]
fn um_furo_escareado_em_cilindro_sempre_corta() {
    if !AVAILABLE {
        return;
    }
    const N: usize = 60;
    let boca = HoleShape::Countersink { diameter: 4.547, angle: 100. };
    let mut ruins = vec![];
    for (r, h) in [(30., 200.), (100., 300.), (250., 1500.), (500., 2600.)] {
        let t = tubo(r, 1.2, h);
        let faces = t.face_count();
        // 45° é a costura que o comando de furo usa em face curva; em 0°, 2 de cada 240 saem inválidos
        for costura in [45.] {
            for i in 0..N {
                let a = (7.3 * i as f64 + 1.).to_radians();
                let p = [r * a.cos(), r * a.sin(), h * (0.03 + 0.94 * i as f64 / N as f64)];
                let f = Shape::hole_tool_costura(p, [-a.cos(), -a.sin(), 0.], 2.435, 3., boca, 0., 0., costura).unwrap();
                let c = t.boolean(&f, Bool::Cut).unwrap();
                // cada furo soma um cilindro e um cone, e nada mais
                if c.face_count() != faces + 2 || !c.is_valid() {
                    ruins.push((r, costura, i, c.face_count() as i64 - faces as i64, c.is_valid()));
                }
            }
        }
    }
    println!("ruins de {}: {ruins:?}", N * 4);
    assert!(ruins.is_empty(), "{ruins:?}");
}

/// A forma continua a de sempre: passante e cego com ponta, contra a conta à mão.
#[test]
fn volume_do_escareado_em_chapa_plana() {
    if !AVAILABLE {
        return;
    }
    let bloco = Shape::box_tool([-20., -20., 0.], [1., 0., 0.], [0., 0., 1.], [40., 40., 10.]).unwrap();
    // Ø6, boca Ø12 a 90°: cone de altura (12 − 6)/2/tan 45° = 3, volume π·3/3·(9 + 18 + 36) = 63π
    let cone = 63. * PI;
    let boca = HoleShape::Countersink { diameter: 12., angle: 90. };
    // passante: cone e 7 mm de corpo. Cego de 6 com ponta de 90°: cone, 3 mm de corpo e ponta π·9·3/3
    for (prof, ponta, tirado) in [(12., 0., cone + PI * 9. * 7.), (6., 90., cone + PI * 9. * 3. + PI * 9.)] {
        for costura in [0., 45.] {
            let f = Shape::hole_tool_costura([0., 0., 10.], [0., 0., -1.], 6., prof, boca, ponta, 0., costura).unwrap();
            let v = 16000. - bloco.boolean(&f, Bool::Cut).unwrap().mass().volume;
            assert!((v - tirado).abs() < 1e-3, "prof {prof}, costura {costura}: {v} contra {tirado}");
        }
    }
}
