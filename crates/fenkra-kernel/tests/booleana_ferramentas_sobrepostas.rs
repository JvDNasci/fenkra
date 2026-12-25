// SPDX-License-Identifier: LGPL-2.1-or-later
//! Ferramenta com vários corpos que se sobrepõem (padrão com passo menor que o furo): o resultado tem
//! de ser o da união das cópias, conferido contra o volume calculado à mão.

use fenkra_kernel::*;

const R: f64 = 5.;
const H: f64 = 10.;

fn cilindro(x: f64, z0: f64, h: f64) -> Shape {
    let f = Frame { origin: [0., 0., z0], x: [1., 0., 0.], normal: [0., 0., 1.] };
    Shape::face(&f, &[vec![Seg2::Circle([x, 0.], R)]]).unwrap().extrude([0., 0., 1.], h, 0.).unwrap()
}

/// `n` círculos em linha, passo `p` entre R e 2R: só vizinhos se cruzam.
fn area_uniao(n: usize, p: f64) -> f64 {
    let lente = 2. * R * R * (p / (2. * R)).acos() - p / 2. * (4. * R * R - p * p).sqrt();
    n as f64 * std::f64::consts::PI * R * R - (n - 1) as f64 * lente
}

fn copias(n: usize, p: f64, z0: f64, h: f64) -> Shape {
    (1..n).fold(cilindro(0., z0, h), |s, i| s.compound(&cilindro(i as f64 * p, z0, h)))
}

#[test]
fn copias_sobrepostas_valem_a_uniao() {
    if !AVAILABLE {
        return;
    }
    let bloco = Shape::box_tool([-20., -20., 0.], [1., 0., 0.], [0., 0., 1.], [100., 40., H]).unwrap();
    let vb = 100. * 40. * H;
    let mut erros = vec![];
    for (n, p) in [(2, 6.), (3, 7.), (6, 8.)] {
        let a = area_uniao(n, p);
        let casos = [
            ("corte", Bool::Cut, copias(n, p, -1., H + 2.), vb - a * H),
            ("soma", Bool::Fuse, copias(n, p, H - 1., 6.), vb + a * 5.),
            ("comum", Bool::Common, copias(n, p, -1., H + 2.), a * H),
        ];
        for (nome, op, ferramenta, v) in casos {
            for marcada in [false, true] {
                let r = if marcada { bloco.boolean_tagged(&ferramenta, op, &[0; 6]).map(|r| r.0) } else { bloco.boolean(&ferramenta, op) };
                match r {
                    Err(e) => erros.push(format!("{nome} n={n} marcada={marcada}: {}", e.0)),
                    Ok(s) => {
                        let m = s.mass().volume;
                        if (m - v).abs() > 1e-4 * v || !s.is_valid() {
                            erros.push(format!("{nome} n={n} marcada={marcada}: volume {m:.2}, devia ser {v:.2}, válido {}", s.is_valid()));
                        }
                    }
                }
            }
        }
    }
    assert!(erros.is_empty(), "\n{}", erros.join("\n"));
}
