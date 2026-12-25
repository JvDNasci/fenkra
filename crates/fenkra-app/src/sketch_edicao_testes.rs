// SPDX-License-Identifier: LGPL-2.1-or-later
//! B573: as ferramentas de edição pelo `overlay` de verdade, com os eventos crus do mouse. A conta de
//! cada uma está nos testes do seu arquivo; aqui se prova que o clique chega até ela.

use super::primeiro_clique_testes::{ids, Bancada};
use super::*;

fn linha(sk: &mut SketchData, al: &mut impl FnMut() -> Id, a: [f64; 2], b: [f64; 2]) -> Id {
    let (p, q) = (sk.add_point(al, a[0], a[1]), sk.add_point(al, b[0], b[1]));
    sk.add_curve(al, Curve::Line { a: p, b: q }, false)
}

fn pontas(sk: &SketchData, l: Id) -> [[f64; 2]; 2] {
    let (a, b) = line_ends(sk, l).expect("linha");
    [sk.pos(a), sk.pos(b)]
}

#[test]
fn aparar_e_estender_pelo_clique() {
    let (mut sk, mut al) = (SketchData::default(), ids());
    let h = linha(&mut sk, &mut al, [-50., -20.], [50., -20.]);
    for x in [-15., 15.] {
        linha(&mut sk, &mut al, [x, -40.], [x, -5.]);
    }
    let curta = linha(&mut sk, &mut al, [-40., 20.], [0., 20.]);
    linha(&mut sk, &mut al, [40., 5.], [40., 35.]);
    let mut b = Bancada::nova(sk);
    b.ferramenta(Tool::Trim, true);
    b.clique([0., -20.]);
    // a horizontal fica de -50 a -15 e nasce o pedaço de 15 a 50, na mesma reta
    assert_eq!(b.formas().len(), 6);
    assert!((pontas(b.sk(), h)[1][0] + 15.).abs() < 1e-6);
    assert!(b.sk().constraints.iter().any(|k| matches!(k.kind, Kind::Colinear(x, _) if x == h)));
    b.ferramenta(Tool::Extend, true);
    b.clique([-6., 20.]);
    assert!((pontas(b.sk(), curta)[1][0] - 40.).abs() < 1e-6, "chega à parede em x = 40");
    let r = &b.edit().report;
    assert!(r.converged && r.redundant == 0, "{r:?}");
}

#[test]
fn espelhar_escolhe_a_curva_e_depois_a_linha() {
    let (mut sk, mut al) = (SketchData::default(), ids());
    let c = sk.add_point(&mut al, 30., 20.);
    let k = sk.add_curve(&mut al, Curve::Circle { c, r: 8. }, false);
    let eixo = linha(&mut sk, &mut al, [-10., -35.], [-10., 35.]);
    let mut b = Bancada::nova(sk);
    b.ferramenta(Tool::Mirror, true);
    b.clique([38., 20.]);
    b.clique([-10., -15.]);
    let copia = b.formas().iter().map(|f| f.0).find(|f| *f != k && *f != eixo).expect("círculo espelhado");
    let Curve::Circle { c: q, r } = b.sk().curve(copia).unwrap().geom else { panic!("a cópia é um círculo") };
    // 30 está a 40 do eixo em x = −10: o espelho cai em −50
    let q = b.sk().pos(q);
    assert!((q[0] + 50.).abs() < 1e-6 && (q[1] - 20.).abs() < 1e-6 && (r - 8.).abs() < 1e-6, "{q:?} {r}");
    assert!(b.tem(&Kind::Equal(k, copia)));
    assert!(b.edit().sel.is_empty(), "nada fica aceso depois");
}

#[test]
fn offset_filete_e_mover_pelo_clique() {
    let (mut sk, mut al) = (SketchData::default(), ids());
    let c = sk.add_point(&mut al, 25., 20.);
    let k = sk.add_curve(&mut al, Curve::Circle { c, r: 8. }, false);
    let (p, q, r) = (sk.add_point(&mut al, -50., -30.), sk.add_point(&mut al, -20., -30.), sk.add_point(&mut al, -50., 0.));
    let base = sk.add_curve(&mut al, Curve::Line { a: p, b: q }, false);
    sk.add_curve(&mut al, Curve::Line { a: p, b: r }, false);
    let solta = linha(&mut sk, &mut al, [10., -30.], [40., -20.]);
    let mut b = Bancada::nova(sk);
    b.ferramenta(Tool::Offset, true);
    b.clique([33., 20.]);
    b.clique([40., 20.]);
    let raios: Vec<f64> = b.formas().iter().filter_map(|f| if let Curve::Circle { r, .. } = f.1 { Some(r) } else { None }).collect();
    assert_eq!(raios.len(), 2);
    assert!((raios[1] - 15.).abs() < 0.5 && b.sk().radius_of(k) == Some(8.), "{raios:?}");
    b.edit().dim_edit = None;

    b.ferramenta(Tool::Fillet, true);
    b.clique([-41., -30.]);
    let arcos = b.formas().iter().filter(|f| matches!(f.1, Curve::Arc { .. })).count();
    assert_eq!(arcos, 1, "o canto mais perto do clique");
    assert!(pontas(b.sk(), base)[0][0] > -50., "a linha encurtou");
    b.edit().dim_edit = None;

    b.ferramenta(Tool::Move, false);
    let antes = pontas(b.sk(), solta);
    b.clique([17.5, -27.5]);
    b.clique([0., -45.]);
    b.clique([0., -55.]);
    let depois = pontas(b.sk(), solta);
    for i in 0..2 {
        let d = [depois[i][0] - antes[i][0], depois[i][1] - antes[i][1]];
        assert!(d[0].abs() < 1. && (d[1] + 10.).abs() < 1., "as duas pontas andam juntas: {d:?}");
    }
}

#[test]
fn arco_de_tres_pontos_na_mesma_reta_nao_deixa_resto() {
    let mut b = Bancada::nova(SketchData::default());
    let antes = b.sk().points.len();
    b.ferramenta(Tool::Arc3, true);
    for x in [-40., -10., 35.] {
        b.clique([x, 22.]);
    }
    assert!(b.formas().is_empty());
    assert_eq!(b.sk().points.len(), antes, "nenhum ponto solto");
}
