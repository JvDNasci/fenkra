// SPDX-License-Identifier: LGPL-2.1-or-later
//! Linha do tempo e caminho da câmera, com as contas à mão.

use fenkra_render::filme::{self, Pose};
use fenkra_render::linha::*;
use fenkra_render::Vec3;

fn t(inicio: f32, fim: f32, de: f32, ate: f32) -> Trecho {
    Trecho { inicio, fim, de, ate, suave: false }
}

/// Explodir de 1 s a 2 s, segurar, montar de 3 s a 5 s: 0 no começo, metade em 1,5 s, cheia em 2,5 s,
/// três quartos em 3,5 s e zero no fim. A ordem da lista não muda nada.
#[test]
fn explodir_segurar_e_montar() {
    let mut f = vec![t(3., 5., 1., 0.), t(1., 2., 0., 1.)];
    for _ in 0..2 {
        for (s, v) in [(0., 0.), (1.5, 0.5), (2.5, 1.), (3.5, 0.75), (5., 0.), (9., 0.)] {
            assert!((valor(&f, s).unwrap() - v).abs() < 1e-6, "{s}");
        }
        f.reverse();
    }
    assert_eq!(valor(&[], 1.), None);
    // sem duração, salta no instante; suave passa pela metade no meio
    assert_eq!((t(2., 2., 0., 9.).valor(1.9), t(2., 2., 0., 9.).valor(2.)), (0., 9.));
    assert_eq!(Trecho { suave: true, ..t(0., 4., 0., 90.) }.valor(2.), 45.);
}

/// Meia volta de 0 a 2 s e outra de 2 a 4 s somam uma volta: 90° em 1 s, 270° em 3 s, 360° no fim.
#[test]
fn giros_se_somam_e_a_volta_fecha() {
    let f = [t(0., 2., 0., 180.), t(2., 4., 0., 180.)];
    assert_eq!([1., 3., 4.].map(|s| soma(&f, s)), [90., 270., 360.]);
    let base = Pose { alvo: Vec3::ZERO, giro: 0.4, inclinacao: 0.3, distancia: 100. };
    assert!(mesma_pose(&base, &filme::giro(base, soma(&f, 4.), 1.)));
    assert!(!mesma_pose(&base, &filme::giro(base, soma(&f, 3.), 1.)));
}

/// O caminho passa pelos pontos marcados (em 0, 1/2 e 1 para três pontos) e vai pelo giro mais curto:
/// de 170° para −170° são 20° para a frente, com 180° perto do meio.
#[test]
fn caminho_passa_pelos_pontos() {
    let p = |x: f32, graus: f32, d: f32| Pose { alvo: Vec3::X * x, giro: graus.to_radians(), inclinacao: 0.2, distancia: d };
    let v = [p(0., 170., 100.), p(10., -170., 50.), p(40., -100., 80.)];
    for (k, q) in v.iter().enumerate() {
        assert!(mesma_pose(&caminho(&v, k as f32 / 2.).unwrap(), q), "{k}");
    }
    // dois pontos: a curva vira reta com começo e fim suaves, e o meio é a média
    let m = caminho(&v[..2], 0.5).unwrap();
    assert!((m.giro.to_degrees() - 180.).abs() < 0.01 && (m.alvo.x - 5.).abs() < 1e-4 && (m.distancia - 75.).abs() < 1e-3, "{m:?}");
    // sem salto entre quadros vizinhos e sem sair das distâncias marcadas
    let quadros: Vec<Pose> = (0..=200).map(|i| caminho(&v, i as f32 / 200.).unwrap()).collect();
    assert!(quadros.windows(2).all(|w| (w[1].olho() - w[0].olho()).length() < 3.));
    assert!(quadros.iter().all(|q| (50. ..=100.).contains(&q.distancia)));
    assert_eq!(caminho(&v[..1], 0.7), Some(v[0]));
    assert_eq!(caminho(&[], 0.7), None);
}
