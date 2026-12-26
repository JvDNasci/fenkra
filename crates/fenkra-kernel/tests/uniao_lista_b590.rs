// SPDX-License-Identifier: LGPL-2.1-or-later
//! B590: a união em lista vale a união de uma em uma, e `dividir` vale o comum e o corte do mesmo par.

use fenkra_kernel::*;
use std::time::Instant;

fn caixa(o: [f64; 3], l: [f64; 3]) -> Shape {
    Shape::box_tool(o, [1., 0., 0.], [0., 0., 1.], l).unwrap()
}

/// Barras de 100 × 2 × 5 cruzadas, `n` em cada sentido, a cada 10 mm.
fn grelha(n: usize) -> Vec<Shape> {
    (0..n)
        .flat_map(|i| {
            let d = 4. + 10. * i as f64;
            [caixa([0., d, 0.], [100., 2., 5.]), caixa([d, 0., 0.], [2., 100., 5.])]
        })
        .collect()
}

fn em_serie(partes: &[Shape]) -> Shape {
    partes[1..].iter().fold(partes[0].clone(), |s, b| s.boolean(b, Bool::Fuse).unwrap())
}

fn confere_caixa(s: &Shape, lo: [f64; 3], hi: [f64; 3]) {
    let (a, b) = s.bbox().unwrap();
    for i in 0..3 {
        assert!((a[i] - lo[i]).abs() < 0.01 && (b[i] - hi[i]).abs() < 0.01, "caixa {a:?} a {b:?}, esperada {lo:?} a {hi:?}");
    }
}

#[test]
fn unir_em_lista_vale_a_uniao_de_uma_em_uma() {
    if !AVAILABLE {
        return;
    }
    assert!(Shape::unir(&[]).unwrap().is_null());
    let uma = caixa([0., 0., 0.], [10., 10., 10.]);
    assert!((Shape::unir(std::slice::from_ref(&uma)).unwrap().mass().volume - 1000.).abs() < 1e-6);
    // 4 + 4 barras de 100 × 2 × 5 = 8000 mm³, menos 16 cruzamentos de 2 × 2 × 5 = 320 mm³
    let barras = grelha(4);
    let lista = Shape::unir(&barras).unwrap();
    assert!(lista.is_valid());
    assert!((lista.mass().volume - 7680.).abs() < 1e-3, "{}", lista.mass().volume);
    confere_caixa(&lista, [0., 0., 0.], [100., 100., 5.]);
    assert_eq!(lista.face_count(), em_serie(&barras).face_count(), "as faces coplanares se juntam do mesmo jeito");
}

#[test]
fn dividir_vale_o_comum_e_o_corte() {
    if !AVAILABLE {
        return;
    }
    let bloco = caixa([0., 0., 0.], [40., 30., 10.]);
    // a segunda ferramenta são duas caixas que se sobrepõem: 10 + 10 − 5 = 15 mm de comprimento
    let duas = caixa([5., 5., -1.], [10., 10., 12.]).compound(&caixa([10., 5., -1.], [10., 10., 12.]));
    // dentro: 20 × 30 × 10 = 6000 e 15 × 10 × 10 = 1500; o bloco tem 12000
    for (nome, tool, v) in [("meio", caixa([20., -5., -5.], [50., 50., 50.]), 6000.), ("duas caixas", duas, 1500.)] {
        let (dentro, fora) = bloco.dividir(&tool).unwrap();
        assert!((dentro.mass().volume - v).abs() < 1e-3, "{nome}: dentro {}", dentro.mass().volume);
        assert!((fora.mass().volume - (12000. - v)).abs() < 1e-3, "{nome}: fora {}", fora.mass().volume);
        assert!(dentro.is_valid() && fora.is_valid(), "{nome}");
        for (parte, op) in [(&dentro, Bool::Common), (&fora, Bool::Cut)] {
            assert_eq!(parte.face_types().unwrap(), bloco.boolean(&tool, op).unwrap().face_types().unwrap(), "{nome}: {op:?}");
        }
    }
    // mesmas faces na mesma ordem: a etiqueta de cada face vem do índice. Dentro fica a caixa de x 20 a 40
    let meio = caixa([20., -5., -5.], [50., 50., 50.]);
    let (dentro, _) = bloco.dividir(&meio).unwrap();
    let antes = bloco.boolean(&meio, Bool::Common).unwrap();
    for p in [[20., 15., 5.], [40., 15., 5.], [30., 0., 5.], [30., 30., 5.], [30., 15., 0.], [30., 15., 10.]] {
        let i = dentro.face_index(p, 1e-3).unwrap();
        assert!(i.is_some(), "não há face em {p:?}");
        assert_eq!(i, antes.face_index(p, 1e-3).unwrap(), "face em {p:?}");
    }
    // sem cruzar: nada dentro, tudo fora
    let (dentro, fora) = bloco.dividir(&caixa([100., 0., 0.], [5., 5., 5.])).unwrap();
    assert!(dentro.mass().volume.abs() < 1e-9);
    assert!((fora.mass().volume - 12000.).abs() < 1e-3);
}

/// Medida de antes e depois; roda com `--release -- --ignored --nocapture`.
#[test]
#[ignore = "medida de tempo"]
fn tempo_da_lista_e_do_par() {
    if !AVAILABLE {
        return;
    }
    for n in [4, 7, 10] {
        let barras = grelha(n);
        let t = Instant::now();
        let a = em_serie(&barras);
        let serie = t.elapsed();
        let t = Instant::now();
        let b = Shape::unir(&barras).unwrap();
        let lista = t.elapsed();
        assert!((a.mass().volume - b.mass().volume).abs() < 1e-3);
        let corte = caixa([-1., -1., -1.], [52., 102., 7.]);
        let t = Instant::now();
        let _ = (b.boolean(&corte, Bool::Common).unwrap(), b.boolean(&corte, Bool::Cut).unwrap());
        let duas = t.elapsed();
        let t = Instant::now();
        let _ = b.dividir(&corte).unwrap();
        println!("{} barras: em série {serie:?}, em lista {lista:?}; comum e corte {duas:?}, dividir {:?}", 2 * n, t.elapsed());
    }
}
