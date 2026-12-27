// SPDX-License-Identifier: LGPL-2.1-or-later
use super::*;
use crate::dinamica::{simular, Cenario, Contato, MalhaContato, Massa};
use crate::kin::{Grau, JFrame, JRef};
use crate::NodeKind;

const G: f64 = 9810.;
const RO: f64 = 7.85e-6;
const E_ACO: f64 = 200_000.;

fn aco() -> Material {
    Material { e: Some(E_ACO), nu: 0.29, escoamento: Some(250.), densidade: 7.85 }
}

/// Barra maciça de `a` a `b`, uma face por lado.
fn barra(a: V3, b: V3) -> MalhaFechada {
    let pos = (0..8).map(|i| [if i & 1 > 0 { b[0] } else { a[0] }, if i & 2 > 0 { b[1] } else { a[1] }, if i & 4 > 0 { b[2] } else { a[2] }]).collect();
    let q = [[0u32, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    MalhaFechada { pos, tri: q.iter().flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]).collect(), face: (0..6).flat_map(|f| [f, f]).collect() }
}

fn contato(m: &MalhaFechada) -> MalhaContato {
    MalhaContato { v: m.pos.clone(), t: m.tri.clone() }
}

fn cena(a: V3, b: V3, k: JointKind, o: V3, z: V3) -> (Assembly, Cenario, Id, Id, Id, MalhaFechada) {
    let mut asm = Assembly::new("m");
    let base = asm.add_component("Base", NodeKind::Part { path: "b".into() }, Placement::default(), None);
    asm.node_mut(base).unwrap().fixed = true;
    let p = asm.add_component("Barra", NodeKind::Part { path: "p".into() }, Placement::default(), None);
    let f = JFrame::from_axis(o, z);
    let j = asm.add_joint(k, JRef { comp: base, frame: f }, JRef { comp: p, frame: f });
    let l = sub(b, a);
    let kg = l[0] * l[1] * l[2] * RO;
    let i = |x: f64, y: f64| kg * (x * x + y * y) / 12.;
    let mut ce = Cenario::default();
    ce.massas.insert(p, Massa { kg, centro: [0, 1, 2].map(|k| (a[k] + b[k]) / 2.), inercia: [i(l[1], l[2]), i(l[0], l[2]), i(l[0], l[1]), 0., 0., 0.] });
    (asm, ce, base, p, j, barra(a, b))
}

/// Barra articulada na ponta e solta na horizontal: como a inércia segura parte do peso, o maior momento
/// não fica no apoio, e sim a um terço do vão, com w·L²/27; a reação é um quarto do peso.
#[test]
fn barra_que_cai_tem_o_maior_momento_a_um_terco_do_vao() {
    let (l, b, h) = (400., 20., 10.);
    let (a, ce, _, p, j, m) = cena([0., -b / 2., -h / 2.], [l, b / 2., h / 2.], JointKind::Revolute, [0.; 3], [0., 1., 0.]);
    let r = simular(&a, &ce, 0.001, 1, |_| true).unwrap();
    let i = &r.instantes[0];
    let mo = montar(&a, p, ce.gravidade, &i.lugares[&p], &i.pecas[&p], &m, aco(), 5., 1.).unwrap();
    assert_eq!(mo.apoio, j);
    let t = calcular(mo, &Controle::default()).unwrap();
    let w = RO * b * h * G / 1e3;
    assert!((t.calculo[2] / (w * l / 4.) - 1.).abs() < 0.01, "{:?} contra {}", t.calculo, w * l / 4.);
    assert!(t.erro() < 0.01, "{}", t.erro());
    let sigma = w * l * l / 27. / (b * h * h / 6.);
    assert!((t.resultado.vm_max / sigma - 1.).abs() < 0.04, "{} contra {sigma}", t.resultado.vm_max);
    assert!((t.resultado.onde_vm[0] / l - 1. / 3.).abs() < 0.08, "{:?}", t.resultado.onde_vm);
}

/// Barra que bate de ponta numa parede e para: a freada é igual em todo o comprimento, então a força cresce
/// da ponta livre até a parede e a barra guarda F²·L/(6·E·A). Igualando a ½·m·v², F = v·√(3·m·E·A/L).
#[test]
fn batida_de_ponta_tem_a_forca_da_energia() {
    let (l, s, v) = (200., 10., 500.);
    let (mut a, mut ce, base, p, j, m) = cena([0., 0., 0.], [l, s, s], JointKind::Prismatic, [0., s / 2., s / 2.], [1., 0., 0.]);
    a.node_mut(base).unwrap().fixed = true;
    ce.gravidade = [0.; 3];
    ce.inicio = vec![(j, Grau::Curso, v)];
    ce.contatos = vec![Contato { a: base, b: p, atrito: 0., restituicao: 0. }];
    ce.malhas = [(p, contato(&m)), (base, contato(&barra([l + 1., -50., -50.], [l + 20., 50., 50.])))].into_iter().collect();
    for passo in [5e-4, 1e-4] {
        ce.passo = passo;
        let r = simular(&a, &ce, 0.01, 10, |_| true).unwrap();
        let b = r.batidas[0].as_ref().unwrap();
        let kg = l * s * s * RO;
        assert!((b.energia / (kg * v * v / 2e6) - 1.).abs() < 0.02, "{}", b.energia);
        let mo = montar(&a, p, ce.gravidade, &b.lugares[&p], &b.pecas[&p], &m, aco(), 5., 1.).unwrap();
        let mut t = calcular(mo, &Controle::default()).unwrap();
        let k = escala_da_batida(b, t.resultado.energia);
        multiplicar(&mut t, k);
        // m em t (N·s²/mm)
        let f = v * (3. * kg * 1e-3 * E_ACO * s * s / l).sqrt();
        // os pontos de contato escolhidos não ficam bem centrados na ponta, e a flexão que sobra pesa uns 7 %
        assert!((b.forca * k / f - 1.).abs() < 0.1, "passo {passo}: {} contra {f}", b.forca * k);
        // a força do passo muda com o passo; a do choque, não
        assert!((t.resultado.vm_max / (f / s / s) - 1.).abs() < 0.35, "{} contra {}", t.resultado.vm_max, f / s / s);
    }
}
