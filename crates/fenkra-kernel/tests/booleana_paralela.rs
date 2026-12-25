// SPDX-License-Identifier: LGPL-2.1-or-later
//! Booleana em vários fios: o resultado precisa ser o mesmo de um fio só, na mesma ordem de faces e
//! arestas, porque a nomeação das faces depende dessa ordem.
//!
//! A chave vale para o processo inteiro; por isso há um teste só aqui, mais a medição (ignorada):
//! `cargo test -p fenkra-kernel --test booleana_paralela -- --ignored --nocapture`

use fenkra_kernel::*;
use std::time::Instant;

const Z: Frame = Frame { origin: [0.; 3], x: [1., 0., 0.], normal: [0., 0., 1.] };

fn caixa(o: [f64; 3], l: [f64; 3]) -> Shape {
    Shape::box_tool(o, [1., 0., 0.], [0., 0., 1.], l).unwrap()
}

/// n x n cilindros num corpo só.
fn pinos(n: usize, passo: f64, r: f64, h: f64) -> Shape {
    let lacos: Vec<Loop2> = (0..n * n).map(|i| vec![Seg2::Circle([(i % n) as f64 * passo, (i / n) as f64 * passo], r)]).collect();
    let mut s = Shape::empty();
    for l in lacos {
        let c = Shape::face(&Z, &[l]).unwrap().extrude([0., 0., 1.], h, h).unwrap();
        s = if s.is_null() { c } else { s.compound(&c) };
    }
    s
}

/// Sólido de lado curvo: loft liso entre seções de spline, espessado.
fn casca_curva(fase: f64, n: usize, m: usize) -> Shape {
    let secoes: Vec<Vec<[f64; 3]>> = (0..n)
        .map(|j| {
            let y = j as f64 * 200. / (n - 1) as f64;
            (0..m).map(|i| {
                let x = i as f64 * 220. / (m - 1) as f64;
                [x, y, 14. * (x / 35. + fase).sin() * (1. + 0.3 * (y / 40.).cos())]
            }).collect()
        })
        .collect();
    Shape::loft_surface(&secoes, false, false, None).unwrap().thicken(1.5, 0.).unwrap()
}

type Caso = (&'static str, Shape, Shape, Bool);

/// `n`: furos por lado; `s` e `m`: seções e pontos por seção das cascas curvas.
fn casos(n: usize, s: usize, m: usize) -> Vec<Caso> {
    let lado = n as f64 * 12.;
    vec![
        ("chapa furada", caixa([-6., -6., 0.], [lado, lado, 5.]), pinos(n, 12., 4., 10.), Bool::Cut),
        ("chapa com pinos", caixa([-6., -6., 0.], [lado, lado, 5.]), pinos(n, 12., 4., 10.), Bool::Fuse),
        ("cascas curvas cruzadas", casca_curva(0., s, m), casca_curva(1.6, s, m), Bool::Fuse),
        ("casca menos casca", casca_curva(0., s, m), casca_curva(1.6, s, m), Bool::Cut),
        ("casca e bloco", casca_curva(0., s, m), caixa([30., 30., -50.], [120., 100., 100.]), Bool::Common),
    ]
}

fn roda(c: &Caso) -> (KResult<(Shape, Vec<i32>, Vec<i32>)>, f64) {
    // cópia profunda: a booleana pode subir a tolerância das entradas, e o segundo modo herdaria isso
    let (a, b) = (Shape::de_bin(&c.1.para_bin().unwrap()).unwrap(), Shape::de_bin(&c.2.para_bin().unwrap()).unwrap());
    let tags: Vec<i32> = (0..a.face_count() as i32).collect();
    let t = Instant::now();
    let r = a.boolean_tagged_src(&b, c.3, &tags);
    (r, t.elapsed().as_secs_f64())
}

/// Compara com o modo de um fio; `Err` diz o que mudou.
fn igual(um: &(Shape, Vec<i32>, Vec<i32>), v: &(Shape, Vec<i32>, Vec<i32>)) -> Result<(), String> {
    if um.1 != v.1 || um.2 != v.2 {
        return Err("a origem das faces mudou de ordem".into());
    }
    let (ta, tb) = (um.0.topology().unwrap(), v.0.topology().unwrap());
    if ta.edge_faces != tb.edge_faces {
        return Err(format!("arestas: {} e {}", ta.edge_faces.len(), tb.edge_faces.len()));
    }
    for (p, q) in ta.edge_mids.iter().zip(&tb.edge_mids) {
        if (0..3).any(|k| (p[k] - q[k]).abs() > 1e-6) {
            return Err(format!("aresta em {p:?} foi para {q:?}"));
        }
    }
    let (ma, mb) = (um.0.mass(), v.0.mass());
    if (ma.volume - mb.volume).abs() > 1e-9 * ma.volume.abs() || (ma.area - mb.area).abs() > 1e-9 * ma.area {
        return Err(format!("volume {} e {}", ma.volume, mb.volume));
    }
    if um.0.is_valid() != v.0.is_valid() {
        return Err("validade diferente".into());
    }
    Ok(())
}

#[test]
fn varios_fios_dao_o_mesmo_resultado_de_um() {
    if !AVAILABLE {
        return;
    }
    for c in casos(6, 3, 6) {
        definir_booleana_paralela(false);
        let um = roda(&c).0.unwrap_or_else(|e| panic!("{}: {e:?}", c.0));
        definir_booleana_paralela(true);
        for vez in 0..5 {
            let v = roda(&c).0.unwrap_or_else(|e| panic!("{} em paralelo: {e:?}", c.0));
            igual(&um, &v).unwrap_or_else(|e| panic!("{} (vez {vez}): {e}", c.0));
        }
    }
    // booleanas ao mesmo tempo em threads diferentes, dividindo o pool com o malhador
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                for c in casos(4, 3, 6) {
                    let r = roda(&c).0.unwrap_or_else(|e| panic!("{} concorrente: {e:?}", c.0));
                    assert!(!r.0.mesh(0.5).unwrap().indices.is_empty(), "{}", c.0);
                }
            });
        }
    });
    definir_booleana_paralela(true);
}

#[test]
#[ignore = "medição"]
fn medir() {
    for c in casos(20, 5, 12) {
        let mut t = [f64::MAX; 2];
        let mut saida = vec![];
        for vez in 0..4 {
            let par = vez % 2 == 1;
            definir_booleana_paralela(par);
            let (r, s) = roda(&c);
            t[par as usize] = t[par as usize].min(s);
            saida.push(r.unwrap());
        }
        println!("{:<24} 1 fio {:7.3} s | {} fios {:7.3} s | {:.2}x | {:?}", c.0, t[0], fios_malhador(), t[1], t[0] / t[1], igual(&saida[0], &saida[1]));
    }
    definir_booleana_paralela(true);
}
