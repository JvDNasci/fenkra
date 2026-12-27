// SPDX-License-Identifier: LGPL-2.1-or-later
use super::*;
use crate::kin::{analyze, levar_a, measure, Grau};
use std::collections::HashMap;

fn receita(barras: &[f64]) -> Receita {
    Receita { nome: "teste".into(), barras: barras.to_vec(), torcao: 0., s2: 0., s4: 0., ramo: true, inicio: [None; 2], medidas: Medidas::para(barras), prefixo: String::new() }
}

fn giro_de(a: &Assembly, j: Id) -> f64 {
    let pl: HashMap<Id, Placement> = a.nodes.iter().map(|n| (n.id, n.placement)).collect();
    measure(a.joints.iter().find(|x| x.id == j).unwrap(), &pl).unwrap().0
}

fn junta(f: &Feito, nome: &str) -> Id {
    f.juntas.iter().find(|x| x.0 == nome).unwrap().1
}

/// Leva o motor em passos e compara a saída com a fórmula.
fn segue_a_formula(r: &Receita) {
    let q = r.quatro().unwrap();
    let mut f = criar(r).unwrap();
    assert_eq!(analyze(&f.asm).0, f.graus, "{:?}", r.barras);
    let (motor, saida) = (junta(&f, "motor"), junta(&f, "saida"));
    let zero = q.em(f.inicio[0], r.ramo).unwrap().saida;
    for g in (1..24).map(|i| i as f64 * 15.) {
        let rep = levar_a(&mut f.asm, motor, Grau::Giro, g);
        assert!(rep.converged, "{g}: {rep:?}");
        let certo = (q.em(f.inicio[0] + g.to_radians(), r.ramo).unwrap().saida - zero).to_degrees();
        let d = (giro_de(&f.asm, saida) - certo + 540.).rem_euclid(360.) - 180.;
        assert!(d.abs() < 1e-3, "{g}: {d}");
    }
}

#[test]
fn plano_e_isostatico_e_segue_a_formula() {
    let r = receita(&[40., 120., 80., 100.]);
    segue_a_formula(&r);
    segue_a_formula(&Receita { ramo: false, ..r.clone() });
    segue_a_formula(&Receita { medidas: Medidas { em_pe: false, ..r.medidas.clone() }, ..r });
}

#[test]
fn eixos_cruzados_seguem_a_formula() {
    let r = Receita { torcao: 90f64.to_radians(), s2: 20., s4: 40., ..receita(&[30., 160., 70., 120.]) };
    let q = r.quatro().unwrap();
    assert!(q.volta(true, 72).inteira, "o exemplo tem de dar a volta");
    segue_a_formula(&r);
}

#[test]
fn cinco_barras_tem_dois_graus() {
    let r = receita(&[40., 90., 90., 40., 60.]);
    let f = criar(&r).unwrap();
    assert_eq!((analyze(&f.asm).0, f.graus), (2, 2));
    assert_eq!(f.pecas.len(), 6);
}

/// A coluna da base fica longe das barras em toda a volta.
#[test]
fn coluna_fica_fora_do_caminho() {
    let q = Quatro::plano([40., 120., 80., 100.]);
    let todas: Vec<Vec<[f64; 2]>> = q.curva(true, 360).iter().flatten().map(|p| vec![[0., 0.], [p.a[0], p.a[1]], [p.b[0], p.b[1]], [100., 0.]]).collect();
    let c = coluna_livre(&todas, 100., 16.).unwrap();
    assert!(todas.iter().all(|t| t.windows(2).all(|s| a_reta(c, s[0], s[1]) > 17.)), "{c:?}");
}

/// Dois mecanismos na mesma montagem: cada um no seu grupo, com as juntas ligadas às peças dele.
#[test]
fn inserir_duas_vezes_nao_mistura() {
    let f = criar(&receita(&[40., 120., 80., 100.])).unwrap();
    let mut a = Assembly::new("t");
    let (g1, j1) = inserir(&mut a, &f, |p| p.into());
    let (g2, j2) = inserir(&mut a, &f, |p| format!("b_{p}"));
    assert!(g1 != g2 && j1.len() == 4 && j2.len() == 4 && a.joints.len() == 8);
    let pai = |j: Id| {
        let x = a.joints.iter().find(|x| x.id == j).unwrap();
        [x.a.comp, x.b.comp].map(|c| a.node(c).unwrap().parent)
    };
    assert!(j1.iter().all(|j| pai(j.1) == [Some(g1); 2]) && j2.iter().all(|j| pai(j.1) == [Some(g2); 2]));
    assert_eq!(analyze(&a).0, 2);
    // a base e os dois pinos presos nela, em cada mecanismo
    assert_eq!(a.nodes.iter().filter(|n| n.fixed).count(), 6);
}

#[test]
fn distancia_entre_segmentos() {
    let d = entre_segmentos([0., 0., 0.], [10., 0., 0.], [5., -5., 3.], [5., 5., 3.]);
    assert!((d - 3.).abs() < 1e-12);
    // paralelos e deslocados: a distância é entre as pontas
    let d = entre_segmentos([0., 0., 0.], [10., 0., 0.], [13., 4., 0.], [20., 4., 0.]);
    assert!((d - 5.).abs() < 1e-12);
    assert!((entre_segmentos([1., 0., 0.], [1., 0., 0.], [1., 2., 0.], [1., 2., 0.]) - 2.).abs() < 1e-12);
}

#[test]
fn medidas_que_nao_cabem_dizem_o_que_mudar() {
    let mut r = receita(&[40., 120., 80., 100.]);
    r.medidas.pino = 15.;
    assert!(criar(&r).err().unwrap().contains("pino"));
    assert!(criar(&receita(&[40., 10., 20., 100.])).err().unwrap().contains("não se alcançam"));
    assert!(criar(&receita(&[40., 120.])).is_err());
}

/// Os pinos andam presos às barras. O arredondamento da orientação deles dobrava a cada solução, e
/// depois de umas 35 posições o mecanismo explodia.
#[test]
fn tres_voltas_com_pinos_presos_nao_desmontam() {
    let r = Receita { torcao: 90f64.to_radians(), s2: 20., s4: 40., ..receita(&[30., 160., 70., 120.]) };
    let f = criar(&r).unwrap();
    let (mut a, motor) = (f.asm.clone(), junta(&f, "motor"));
    assert!(!a.rigid.is_empty());
    for k in 1..=216 {
        let v = 5. * k as f64;
        let rep = levar_a(&mut a, motor, Grau::Giro, v);
        assert!(rep.converged && rep.residual < 1e-6, "{v}°: {:?}", rep.residual);
    }
    for n in &a.nodes {
        for (i, u) in n.placement.rot.iter().enumerate() {
            for (j, w) in n.placement.rot.iter().enumerate() {
                assert!((dot(*u, *w) - if i == j { 1. } else { 0. }).abs() < 1e-12, "{}", n.name);
            }
        }
    }
}
