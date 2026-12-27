// SPDX-License-Identifier: LGPL-2.1-or-later
//! Cargas de peça de mecanismo (B675): pino no furo, momento puro e inércia de peça que gira, contra a conta à mão.

use fenkra_simulacao::validacao::{caixa, placa_furada};
use fenkra_simulacao::{Carga, Controle, Interno, MalhaFechada, Material, Modelo, Resolvedor, Resultado};

const ACO: Material = Material { e: Some(2e5), nu: 0.3, escoamento: Some(250.), densidade: 7.85 };

fn roda(malha: MalhaFechada, fixas: Vec<u32>, cargas: Vec<Carga>, tamanho: f64) -> Resultado {
    Interno.resolver(&Modelo { malha, material: ACO, fixas, cargas, tamanho }, &Controle::default()).unwrap()
}

fn perto(a: f64, b: f64, tol: f64, o: &str) {
    assert!((a - b).abs() <= tol * b.abs().max(1e-9), "{o}: {a} e {b}");
}

/// Tensão média de von Mises na seção x, no meio da altura e da largura.
fn em_x(r: &Resultado, x: f64, faixa: f64) -> Vec<f64> {
    r.pos.iter().zip(&r.vm).filter(|(p, _)| (p[0] as f64 - x).abs() < faixa).map(|v| *v.1 as f64).collect()
}

/// O pino puxa a placa em +x: a reação é a força inteira, sem sobra de lado, e a pressão fica no lado +x.
#[test]
fn pino_no_furo_passa_a_forca_e_aperta_so_um_lado() {
    let f = [3000., 400., 0.];
    let r = roda(placa_furada(120., 60., 8., 8., 64), vec![0], vec![Carga::Mancal { faces: vec![6], vetor: f }], 4.);
    for (k, f) in f.iter().enumerate() {
        assert!((r.reacao_total[k] + f).abs() < 6., "{:?}", r.reacao_total);
    }
    assert!(r.desequilibrio < 1e-5);
    let puro = |mancal: bool| {
        let vetor = [3000., 0., 0.];
        let c = if mancal { Carga::Mancal { faces: vec![6], vetor } } else { Carga::Forca { faces: vec![6], vetor } };
        roda(placa_furada(120., 60., 8., 8., 64), vec![0], vec![c], 4.)
    };
    // do lado de lá do furo, a carga de pino comprime a borda; a uniforme quase não
    let borda = |r: &Resultado| r.pos.iter().zip(&r.vm).filter(|(p, _)| (p[0] - 8.).abs() < 0.3 && p[1].abs() < 1.5).map(|x| *x.1 as f64).fold(0., f64::max);
    assert!(borda(&puro(true)) > 1.3 * borda(&puro(false)));
}

/// Momento puro M na ponta de uma viga 200 × 10 × 20: σ = M c / I = 1e5·10/6666,67 = 150 MPa em todo o vão,
/// e a flecha é M L² / 2 E I = 1e5·4e4/(2·2e5·6666,67) = 1,5 mm.
#[test]
fn momento_puro_na_ponta_da_a_flexao_da_viga() {
    let r = roda(caixa(200., 10., 20.), vec![0], vec![Carga::Momento { faces: vec![1], vetor: [0., 1e5, 0.] }], 5.);
    assert!(r.reacao_total.iter().all(|x| x.abs() < 0.01), "{:?}", r.reacao_total);
    let s = r.pos.iter().zip(&r.vm).filter(|(p, _)| (p[0] - 100.).abs() < 0.01 && p[2] > 19.99).map(|x| *x.1 as f64).fold(0., f64::max);
    perto(s, 150., 0.02, "tensão");
    let w = r.pos.iter().zip(&r.desloc).filter(|(p, _)| p[0] > 199.99).map(|x| x.1[2].abs() as f64).fold(0., f64::max);
    perto(w, 1.5, 0.02, "flecha");
}

/// Barra girando a 300 rad/s em torno de uma ponta: N(x) = ρ A ω² (L² − x²)/2, então no engaste
/// σ = 7,85e-9·9e4·200²/2 = 14,13 MPa e no meio 10,60 MPa. Freando a 2e4 rad/s² em y, a cortante no engaste é
/// ρ A α L²/2 = 7,85e-9·200·2e4·2e4 = 628 N.
#[test]
fn barra_que_gira_sente_a_centrifuga_e_a_freada() {
    let g = |v: f64, a: f64| vec![Carga::Rotacao { centro: [0., 5., 10.], velocidade: [0., 0., v], aceleracao: [0., 0., a] }];
    let r = roda(caixa(200., 10., 20.), vec![0], g(300., 0.), 5.);
    perto(r.carga_total[0], 14.13 * 200., 0.002, "centrífuga");
    let m = em_x(&r, 100., 0.01);
    perto(m.iter().sum::<f64>() / m.len() as f64, 10.6, 0.01, "tensão no meio");
    let r = roda(caixa(200., 10., 20.), vec![0], g(0., 2e4), 5.);
    // a inércia empurra ao contrário da aceleração
    perto(-r.carga_total[1], 628., 0.002, "freada");
}
