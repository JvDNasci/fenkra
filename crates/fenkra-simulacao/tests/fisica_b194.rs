// SPDX-License-Identifier: LGPL-2.1-or-later
//! B194: frequências, condução e tensão térmica contra a fórmula fechada. A conta à mão fica ao lado.

use fenkra_simulacao::modal::modos;
use fenkra_simulacao::termica::{conduzir, tensao_termica, Campo, Dilatacao, ModeloTermico, Termica};
use fenkra_simulacao::validacao::{caixa, ACO};
use fenkra_simulacao::*;
use std::f64::consts::PI;

const ALFA: Dilatacao = Dilatacao { coeficiente: 1.2e-5, referencia: 20. };

fn viga(fixas: Vec<u32>, tamanho: f64) -> Modelo {
    Modelo { malha: caixa(200., 10., 20.), material: ACO, fixas, cargas: vec![], tamanho }
}

fn perto(nome: &str, v: f64, certo: f64, limite: f64) {
    println!("{nome}: {v:.5} contra {certo:.5} ({:+.2} %)", (v / certo - 1.) * 100.);
    assert!((v / certo - 1.).abs() < limite, "{nome}: {v} contra {certo}");
}

/// Viga em balanço de 200 × 10 × 20 mm. f = β²/2π · √(E/ρ) · r / L², com √(E/ρ) = 5,04754e6 mm/s e
/// r = h/√12: 203,85 Hz no lado de 10, 407,69 no de 20 e, com β = 4,694091, 1277,5 na segunda onda do lado
/// fino. A fórmula não conta o cortante, que baixa a segunda onda perto de 1 %.
#[test]
fn viga_em_balanco() {
    let r = modos(&viga(vec![0], 5.), &[], 3, &Controle::default()).unwrap();
    assert_eq!((r.rigidos, r.modos.len()), (0, 3));
    perto("balanço 1", r.modos[0].hertz, 203.85, 0.01);
    perto("balanço 2", r.modos[1].hertz, 407.69, 0.015);
    perto("balanço 3", r.modos[2].hertz, 1277.5, 0.02);
    // 200·10·20 mm³ · 7,85 g/cm³ = 0,314 kg
    perto("massa", r.massa, 0.314, 1e-6);
    // o primeiro modo balança no lado fino (Y), com o maior movimento, igual a 1, na ponta solta
    let (i, d) = r.modos[0].desloc.iter().enumerate().max_by(|a, b| a.1[1].abs().total_cmp(&b.1[1].abs())).unwrap();
    assert!((d[1].abs() - 1.).abs() < 0.02 && r.pos[i][0] > 199., "{d:?} em {:?}", r.pos[i]);
}

/// Vão de 400 mm pela meia viga: π/2 · √(E/ρ) · r / L² = 143,05 Hz no lado fino e 286,10 no outro.
#[test]
fn viga_biapoiada() {
    let ap = [Apoio { face: 0, eixos: [true, false, false] }, Apoio { face: 1, eixos: [false, true, true] }];
    let r = modos(&viga(vec![], 5.), &ap, 2, &Controle::default()).unwrap();
    assert_eq!(r.rigidos, 0);
    perto("biapoiada 1", r.modos[0].hertz, 143.05, 0.01);
    perto("biapoiada 2", r.modos[1].hertz, 286.10, 0.01);
}

/// Solta no espaço: seis movimentos rígidos e a primeira onda em 22,3733/2π · √(E/ρ) · r / L² = 1297,1 Hz.
#[test]
fn viga_solta_tem_seis_movimentos_rigidos() {
    let r = modos(&viga(vec![], 10.), &[], 1, &Controle::default()).unwrap();
    assert_eq!(r.rigidos, 6);
    perto("solta", r.modos[0].hertz, 1297.1, 0.02);
}

/// Seção quadrada: as duas primeiras frequências são iguais, 203,85 Hz, e nenhuma pode faltar.
#[test]
fn secao_quadrada_da_o_par_de_modos() {
    let m = Modelo { malha: caixa(200., 10., 10.), ..viga(vec![0], 5.) };
    let r = modos(&m, &[], 2, &Controle::default()).unwrap();
    perto("par 1", r.modos[0].hertz, 203.85, 0.01);
    perto("par", r.modos[1].hertz, r.modos[0].hertz, 1e-4);
}

fn em(r: &termica::ResultadoTermico, onde: impl Fn([f32; 3]) -> bool) -> f64 {
    let v: Vec<f64> = r.pos.iter().zip(&r.temp).filter(|(p, _)| onde(**p)).map(|x| f64::from(*x.1)).collect();
    v.iter().sum::<f64>() / v.len() as f64
}

/// Barra de 100 mm, 1 cm², 50 W/(m·K), de 100 a 20 °C: reta de temperatura, 60 °C no meio, e
/// 50 · 1e-4 · 80 / 0,1 = 4 W.
#[test]
fn barra_com_duas_temperaturas() {
    let condicoes = vec![Termica::Temperatura { faces: vec![0], valor: 100. }, Termica::Temperatura { faces: vec![1], valor: 20. }];
    let r = conduzir(&ModeloTermico { malha: caixa(100., 10., 10.), condutividade: 50., condicoes, tamanho: 5. }, &Controle::default()).unwrap();
    perto("meio", em(&r, |p| (p[0] - 50.).abs() < 0.01), 60., 1e-3);
    perto("entra", r.calor[0], 4., 2e-3);
    perto("sai", r.calor[1], -4., 2e-3);
    assert!(r.desequilibrio < 1e-6 && (r.max - 100.).abs() < 0.05 && (r.min - 20.).abs() < 0.05, "{} {} {}", r.desequilibrio, r.min, r.max);
}

/// 4 W entrando por uma ponta e a outra a 20 °C: a quente fica em 20 + 4 · 0,1/(50 · 1e-4) = 100 °C.
#[test]
fn calor_imposto_da_a_temperatura_da_ponta() {
    let condicoes = vec![Termica::Calor { faces: vec![1], watts: 4. }, Termica::Temperatura { faces: vec![0], valor: 20. }];
    let r = conduzir(&ModeloTermico { malha: caixa(100., 10., 10.), condutividade: 50., condicoes, tamanho: 5. }, &Controle::default()).unwrap();
    perto("ponta", em(&r, |p| p[0] > 99.99), 100., 2e-3);
}

/// Parede de 20 mm, 15 W/(m·K), 100 °C contra ar a 20 °C com 25 W/(m²·K), área de 0,01 m²:
/// q = 80/(0,02/15 + 1/25) = 1935,48 W/m², ou 19,3548 W, e a face de fora em 97,419 °C.
#[test]
fn parede_com_conveccao() {
    let condicoes = vec![Termica::Temperatura { faces: vec![0], valor: 100. }, Termica::Conveccao { faces: vec![1], h: 25., ambiente: 20. }];
    let r = conduzir(&ModeloTermico { malha: caixa(20., 100., 100.), condutividade: 15., condicoes, tamanho: 10. }, &Controle::default()).unwrap();
    perto("fora", em(&r, |p| p[0] > 19.99), 97.419, 1e-3);
    perto("calor", r.calor[0], 19.3548, 2e-3);
}

/// Tubo de `n` lados ao longo de Z. Faces: 0 dentro, 1 fora, 2 baixo, 3 cima.
fn tubo(ri: f64, re: f64, l: f64, n: usize) -> MalhaFechada {
    let mut m = MalhaFechada::default();
    for z in [0., l] {
        for r in [ri, re] {
            m.pos.extend((0..n).map(|i| { let a = 2. * PI * i as f64 / n as f64; [r * a.cos(), r * a.sin(), z] }));
        }
    }
    let id = |cima: usize, fora: usize, i: usize| (cima * 2 * n + fora * n + i % n) as u32;
    for i in 0..n {
        for (q, f) in [
            ([id(0, 0, i), id(1, 0, i), id(1, 0, i + 1), id(0, 0, i + 1)], 0),
            ([id(0, 1, i), id(0, 1, i + 1), id(1, 1, i + 1), id(1, 1, i)], 1),
            ([id(0, 0, i), id(0, 0, i + 1), id(0, 1, i + 1), id(0, 1, i)], 2),
            ([id(1, 0, i), id(1, 1, i), id(1, 1, i + 1), id(1, 0, i + 1)], 3),
        ] {
            m.tri.extend([[q[0], q[1], q[2]], [q[0], q[2], q[3]]]);
            m.face.extend([f; 2]);
        }
    }
    m
}

/// Parede curva, com células cortadas: Q = 2π k L ΔT / ln(re/ri) = 2π · 50 · 0,02 · 100 / ln 2 = 906,47 W.
#[test]
fn tubo_segue_a_formula_do_logaritmo() {
    let malha = tubo(10., 20., 20., 96);
    // (400 − 100) · π · 20 = 18 849,6; o polígono de 96 lados tira 0,07 %
    assert!((malha.volume() / 18_849.6 - 1.).abs() < 1e-3, "{}", malha.volume());
    let condicoes = vec![Termica::Temperatura { faces: vec![0], valor: 100. }, Termica::Temperatura { faces: vec![1], valor: 0. }];
    let r = conduzir(&ModeloTermico { malha, condutividade: 50., condicoes, tamanho: 4. }, &Controle::default()).unwrap();
    perto("tubo", r.calor[0], 906.47, 0.03);
}

/// Barra presa em X nas duas pontas, livre nos lados, 100 °C acima: EαΔT = 2e5 · 1,2e-5 · 100 = 240 MPa em
/// toda parte, e o apoio empurra 240 · 100 = 24 000 N. Solta numa ponta: anda 1,2e-5 · 100 · 100 = 0,12 mm
/// e fica sem tensão.
#[test]
fn barra_presa_e_barra_solta() {
    let m = Modelo { malha: caixa(100., 10., 10.), ..viga(vec![], 5.) };
    let so = |face, k: usize| Apoio { face, eixos: [k == 0, k == 1, k == 2] };
    let (t, r) = tensao_termica(&m, &[so(0, 0), so(1, 0), so(2, 1), so(4, 2)], &Campo::Uniforme(120.), ALFA, &Controle::default()).unwrap();
    assert!(t.is_none());
    perto("presa", r.vm_max, 240., 0.005);
    assert!(r.vm.iter().all(|v| (v / 240. - 1.).abs() < 0.01) && r.reacao_total.iter().all(|v| v.abs() < 1.), "{:?}", r.reacao_total);
    let (_, r) = tensao_termica(&m, &[so(0, 0), so(2, 1), so(4, 2)], &Campo::Uniforme(120.), ALFA, &Controle::default()).unwrap();
    let ponta: Vec<f64> = r.pos.iter().zip(&r.desloc).filter(|(p, _)| p[0] > 99.99).map(|x| f64::from(x.1[0])).collect();
    perto("solta", ponta.iter().sum::<f64>() / ponta.len() as f64, 0.12, 1e-3);
    assert!(r.vm_max < 0.5, "{}", r.vm_max);
    // na temperatura em que foi montada não há tensão nenhuma
    let (_, r) = tensao_termica(&m, &[so(0, 0), so(1, 0), so(2, 1), so(4, 2)], &Campo::Uniforme(20.), ALFA, &Controle::default()).unwrap();
    assert_eq!((r.vm_max, r.desequilibrio), (0., 0.));
}

/// De 20 a 120 °C ao longo da barra presa em X: a média sobe 50 °C, então 2e5 · 1,2e-5 · 50 = 120 MPa no meio.
#[test]
fn conducao_e_tensao_em_sequencia() {
    let m = Modelo { malha: caixa(100., 10., 10.), ..viga(vec![], 5.) };
    let so = |face, k: usize| Apoio { face, eixos: [k == 0, k == 1, k == 2] };
    let condicoes = vec![Termica::Temperatura { faces: vec![0], valor: 20. }, Termica::Temperatura { faces: vec![1], valor: 120. }];
    let (t, r) = tensao_termica(&m, &[so(0, 0), so(1, 0), so(2, 1), so(4, 2)], &Campo::Conduzido { condutividade: 50., condicoes }, ALFA, &Controle::default()).unwrap();
    perto("meio", em(&t.unwrap(), |p| (p[0] - 50.).abs() < 0.01), 70., 1e-3);
    let v: Vec<f64> = r.pos.iter().zip(&r.vm).filter(|(p, _)| (p[0] - 50.).abs() < 0.01).map(|x| f64::from(*x.1)).collect();
    perto("tensão", v.iter().sum::<f64>() / v.len() as f64, 120., 0.02);
}

#[test]
fn falta_de_dado_e_cancelamento_dizem_o_motivo() {
    let c = Controle::default();
    let sem = |m: Modelo| modos(&m, &[], 3, &c).unwrap_err();
    assert_eq!(sem(Modelo { material: Material { densidade: 0., ..ACO }, ..viga(vec![0], 10.) }), ErroSim::Incompleto("densidade".into()));
    assert!(matches!(sem(Modelo { material: Material { e: None, ..ACO }, ..viga(vec![0], 10.) }), ErroSim::Incompleto(_)));
    let t = |condicoes, condutividade| conduzir(&ModeloTermico { malha: caixa(10., 10., 10.), condutividade, condicoes, tamanho: 5. }, &Controle::default()).unwrap_err();
    // só calor entrando: a temperatura subiria sem parar
    assert!(matches!(t(vec![Termica::Calor { faces: vec![0], watts: 1. }], 50.), ErroSim::Incompleto(_)));
    assert!(matches!(t(vec![Termica::Temperatura { faces: vec![0], valor: 1. }], 0.), ErroSim::Incompleto(_)));
    assert!(matches!(t(vec![Termica::Temperatura { faces: vec![9], valor: 1. }], 50.), ErroSim::Incompleto(_)));
    c.cancelar();
    assert_eq!(modos(&viga(vec![0], 10.), &[], 1, &c).unwrap_err(), ErroSim::Cancelado);
}
