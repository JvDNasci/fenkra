// SPDX-License-Identifier: LGPL-2.1-or-later
use crate::sketch::{Curve, Kind, SketchData};
use crate::Id;
use std::collections::HashMap;

fn al() -> impl FnMut() -> Id {
    let mut n = 100;
    move || {
        n += 1;
        Id(n)
    }
}

/// Retângulo cotado embaixo e à direita, com um círculo solto ao lado que nada tem com o conflito.
fn ret() -> (SketchData, [Id; 4], [Id; 2], impl FnMut() -> Id) {
    let mut a = al();
    let mut s = SketchData::default();
    let (p, l) = s.add_rect(&mut a, [0., 0.], [80., 40.], false);
    s.add_constraint(&mut a, Kind::Fixed(p[0]));
    let d1 = s.add_constraint(&mut a, Kind::Length(l[0], "80".into()));
    let d2 = s.add_constraint(&mut a, Kind::Length(l[1], "40".into()));
    let c = s.add_point(&mut a, 200., 0.);
    let k = s.add_curve(&mut a, Curve::Circle { c, r: 5. }, false);
    s.add_constraint(&mut a, Kind::Diameter(k, "10".into()));
    (s, l, [d1, d2], a)
}

#[test]
fn cota_repetida_aponta_so_quem_diz_a_mesma_coisa() {
    let vars = HashMap::new();
    for (valor, oque) in [("80", "sobra"), ("95", "conflita")] {
        let (mut s, l, [d1, d2], mut a) = ret();
        let nova = s.add_constraint(&mut a, Kind::Length(l[2], valor.into()));
        assert!(s.nao_cabe(nova, &vars), "{oque}");
        let q = s.quem_sobra(nova, &vars);
        assert!(q.contains(&d1) && !q.contains(&d2), "{oque}: {q:?}");
        let diametro = s.constraints.iter().find(|c| matches!(c.kind, Kind::Diameter(..))).unwrap().id;
        assert!(!q.contains(&diametro));
        // tirar a apontada resolve de verdade
        s.constraints.retain(|c| c.id != d1);
        let r = s.solve(&vars, &[]);
        assert!(r.converged && r.redundant == 0);
        assert_eq!(s.measure(&Kind::Length(l[0], String::new())).map(|v| v.round().to_string()), Some(valor.to_string()));
    }
}

#[test]
fn restricao_geometrica_que_sobra_tambem_e_explicada() {
    let vars = HashMap::new();
    let (mut s, l, _, mut a) = ret();
    let nova = s.add_constraint(&mut a, Kind::Parallel(l[0], l[2]));
    let q = s.quem_sobra(nova, &vars);
    assert_eq!(q.len(), 2, "as duas horizontais: {q:?}");
    assert!(q.iter().all(|c| matches!(s.constraints.iter().find(|k| k.id == *c).unwrap().kind, Kind::Horizontal(_))));
}

#[test]
fn cota_que_cabe_nao_tem_ninguem_sobrando() {
    let (mut s, _, _, mut a) = ret();
    let c = s.points.last().unwrap().id;
    let p0 = s.points[0].id;
    let nova = s.add_constraint(&mut a, Kind::DistanceX(p0, c, "210".into()));
    assert!(!s.nao_cabe(nova, &HashMap::new()) && s.quem_sobra(nova, &HashMap::new()).is_empty());
}
