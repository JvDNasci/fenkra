// SPDX-License-Identifier: LGPL-2.1-or-later
//! B195: a suíte que a tela roda, conferida aqui com a referência escrita em número, e o apoio parcial.

use fenkra_simulacao::validacao::{caixa, placa_furada, Caso, ACO};
use fenkra_simulacao::*;

#[test]
fn malhas_dos_casos_fecham() {
    assert!((caixa(200., 10., 20.).volume() - 40_000.).abs() < 1e-6);
    // (200·100 − π·25)·4 = 79 685,8; o furo de 192 lados tira 0,02 % a menos
    assert!((placa_furada(200., 100., 4., 5., 192).volume() - 79_685.84).abs() < 1.);
}

/// Referências à mão: barra 0,05; balanço 2 + 0,0156 e 150; biapoiada 2,5 + 0,0156 e 300; placa 303,2;
/// colunas 20 528,7 e 41 926 N; tira que descola 0,20736 mm.
/// B194: balanço 203,85 Hz; biapoiada 143,05 Hz; barra 4 W; parede 97,419 °C; barra presa 240 MPa.
#[test]
fn todos_os_casos_ficam_no_limite() {
    let refs = [0.05, 2.0156, 150., 2.5156, 300., 303.2, 20_528.7, 41_926., 0.20736, 203.85, 143.05, 4., 97.419, 240.];
    assert_eq!(refs.len(), Caso::TODOS.len());
    for (c, r) in Caso::TODOS.into_iter().zip(refs) {
        assert!((c.referencia() / r - 1.).abs() < 1e-3, "{c:?}: {}", c.referencia());
        let m = c.rodar(&Controle::default()).unwrap();
        println!("{c:?}: referência {r}, calculado {:.5}, erro {:+.2} %, {:.2} s", m.calculado, m.erro * 100., m.segundos);
        assert!(m.aceito, "{c:?}: {m:?}");
        assert!((m.erro - (m.calculado / c.referencia() - 1.)).abs() < 1e-12);
    }
}

/// Meia viga biapoiada com 1 MPa em 200 × 10 mm: 2000 N, todos no apoio da ponta. O plano de simetria só
/// reage em X, e o binário dele fecha o momento.
#[test]
fn apoio_parcial_so_reage_nas_direcoes_presas() {
    let m = Modelo { malha: caixa(200., 10., 20.), material: ACO, fixas: vec![], cargas: vec![Carga::Pressao { faces: vec![5], valor: 1. }], tamanho: 10. };
    let ap = [Apoio { face: 0, eixos: [true, false, false] }, Apoio { face: 1, eixos: [false, true, true] }];
    let r = Interno.com_apoios(&m, &ap, &Controle::default()).unwrap();
    assert!((r.reacao_total[2] - 2000.).abs() < 0.01, "{:?}", r.reacao_total);
    assert!(r.reacao_total[0].abs() < 0.01 && r.desequilibrio < 1e-6, "{:?} {}", r.reacao_total, r.desequilibrio);
    // a ponta apoiada gira: embaixo ela anda para fora e em cima para dentro
    let ux = |z: f32| r.pos.iter().zip(&r.desloc).filter(|(p, _)| p[0] > 199.99 && (p[2] - z).abs() < 0.01).map(|x| x.1[0]).sum::<f32>();
    assert!(ux(0.) > 0. && ux(20.) < 0.);
}

#[test]
fn sem_apoio_nenhum_e_cancelado_dizem_o_motivo() {
    let m = Modelo { malha: caixa(10., 10., 10.), material: ACO, fixas: vec![], cargas: vec![Carga::Pressao { faces: vec![5], valor: 1. }], tamanho: 5. };
    assert!(matches!(Interno.com_apoios(&m, &[], &Controle::default()), Err(ErroSim::Incompleto(_))));
    let c = Controle::default();
    c.cancelar();
    assert_eq!(Caso::BarraPuxada.rodar(&c), Err(ErroSim::Cancelado));
}
