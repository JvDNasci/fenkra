// SPDX-License-Identifier: LGPL-2.1-or-later
//! Filete e chanfro com arco. Os valores esperados saem da geometria do meio disco de raio 10.

use super::*;
use crate::sketch_canto::tests::extruda;
use crate::sketch_canto::{corner_of, em_lote, medida, um_canto};
use crate::sketch_ui::Ent;
use fenkra_core::sketch::Kind;
use std::collections::HashMap;

fn ids() -> impl FnMut() -> Id {
    let mut n = 1000u64;
    move || {
        n += 1;
        Id(n)
    }
}

/// Meio disco de raio 10: reta de (-10, 0) a (10, 0) e o arco por cima, com medida fechada.
fn meio_disco() -> (SketchData, Id, Id, [Id; 2]) {
    let (mut sk, mut al) = (SketchData::default(), ids());
    let c = sk.add_point(&mut al, 0., 0.);
    let a = sk.add_point(&mut al, -10., 0.);
    let b = sk.add_point(&mut al, 10., 0.);
    let l = sk.add_curve(&mut al, Curve::Line { a, b }, false);
    let arco = sk.add_curve(&mut al, Curve::Arc { c, s: b, e: a }, false);
    sk.add_constraint(&mut al, Kind::Fixed(c));
    sk.add_constraint(&mut al, Kind::Horizontal(l));
    sk.add_constraint(&mut al, Kind::PointOnCurve(c, l));
    sk.add_constraint(&mut al, Kind::Radius(arco, "10".into()));
    (sk, l, arco, [a, b])
}

fn perto(sk: &SketchData, x: f64, y: f64) -> bool {
    sk.points.iter().any(|p| (p.x - x).abs() < 1e-6 && (p.y - y).abs() < 1e-6)
}

#[test]
fn filete_entre_linha_e_arco_encosta_nos_dois() {
    let (mut sk, l, arco, [_, b]) = meio_disco();
    let mut al = ids_de(5000);
    assert_eq!(corner_of(&sk, Ent::Cv(l), [9., 0.]), Some(Ok(b)));
    assert_eq!(corner_of(&sk, Ent::Cv(arco), [9.9, 1.]), Some(Ok(b)));
    let c = um_canto(&mut sk, &mut al, b, &Pedido::filete(Some(2.))).unwrap();
    let r = sk.solve(&HashMap::new(), &[]);
    assert!(r.converged && r.dof == 0 && r.redundant == 0, "{r:?}");
    assert!((medida(&sk, c.cota).unwrap() - 2.).abs() < 1e-9);
    // centro a 2 da reta e a 10 - 2 do centro do arco: x = raiz(64 - 4). O toque no arco fica na mesma
    // direção, a 10 do centro
    let x = 60f64.sqrt();
    assert!(perto(&sk, x, 2.) && perto(&sk, x, 0.) && perto(&sk, x * 1.25, 2.5));
    // o ponto em que o filete encontra o arco já é liso
    let emenda = sk.points.iter().find(|p| (p.y - 2.5).abs() < 1e-6).unwrap().id;
    assert_eq!(corner_of(&sk, Ent::Pt(emenda), [0., 0.]), Some(Err(JA_TANGENTES)));
}

#[test]
fn filete_por_fora_do_arco_soma_os_raios() {
    // reta que sai de (10, 0) para a direita e quarto de círculo de raio 10 que sai para cima
    let (mut sk, mut al) = (SketchData::default(), ids());
    let [c, p, q, t] = [[0., 0.], [10., 0.], [30., 0.], [0., 10.]].map(|x| sk.add_point(&mut al, x[0], x[1]));
    sk.add_curve(&mut al, Curve::Line { a: p, b: q }, false);
    sk.add_curve(&mut al, Curve::Arc { c, s: p, e: t }, false);
    um_canto(&mut sk, &mut al, p, &Pedido::filete(Some(2.))).unwrap();
    // centro a 2 da reta e a 10 + 2 do centro do arco: x = raiz(144 - 4)
    let x = 140f64.sqrt();
    assert!(perto(&sk, x, 2.) && perto(&sk, x, 0.) && perto(&sk, x / 1.2, 2. / 1.2));
    assert!(sk.solve(&HashMap::new(), &[]).converged);
}

#[test]
fn chanfro_com_arco_mede_a_corda_e_o_angulo() {
    let (sk, l, _, [_, b]) = meio_disco();
    let (mut g, mut al) = (sk.clone(), ids_de(5000));
    let c = um_canto(&mut g, &mut al, b, &Pedido::chanfro(Some(3.))).unwrap();
    let r = g.solve(&HashMap::new(), &[]);
    assert!(r.converged && r.dof == 0 && r.redundant == 0, "{r:?}");
    assert!((medida(&g, c.cota).unwrap() - 3.).abs() < 1e-9);
    // corda 3 num raio 10: cos = 1 - 9/200, então x = 9,55
    assert!(perto(&g, 7., 0.) && perto(&g, 9.55, (100f64 - 9.55 * 9.55).sqrt()));

    // 3 na reta e 45 graus: (7 + s)^2 + s^2 = 100, s = (raiz(604) - 14) / 4
    let (mut g, mut al) = (sk.clone(), ids_de(6000));
    let pedido = Pedido { modo: ModoChanfro::DistanciaAngulo, angulo: 45., primeira: Some(l), ..Pedido::chanfro(Some(3.)) };
    let c = um_canto(&mut g, &mut al, b, &pedido).unwrap();
    let s = (604f64.sqrt() - 14.) / 4.;
    assert!(perto(&g, 7. + s, s));
    assert!((medida(&g, c.segunda.unwrap()).unwrap() - 45.).abs() < 1e-9);
    assert!(g.solve(&HashMap::new(), &[]).converged);
}

fn ids_de(n: u64) -> impl FnMut() -> Id {
    let mut n = n;
    move || {
        n += 1;
        Id(n)
    }
}

#[test]
fn valor_grande_encolhe_ate_caber_e_o_canto_liso_e_recusado() {
    let (sk, .., [_, b]) = meio_disco();
    let mut g = sk.clone();
    let c = um_canto(&mut g, &mut ids_de(5000), b, &Pedido::filete(Some(500.))).unwrap();
    let r = medida(&g, c.cota).unwrap();
    assert!(r > 2. && r < 10., "{r}");
    // rasgo: as quatro emendas entre reta e arco são lisas
    let (mut sk, mut al) = (SketchData::default(), ids());
    sk.add_slot(&mut al, [0., 0.], [20., 0.], 5.);
    let todas: Vec<Id> = sk.curves.iter().map(|c| c.id).collect();
    assert!(crate::sketch_cadeia::cantos(&sk, &todas).is_empty());
}

#[test]
fn manter_o_canto_guarda_o_ponto_nas_duas_curvas() {
    let (mut sk, l, arco, [_, b]) = meio_disco();
    um_canto(&mut sk, &mut ids_de(5000), b, &Pedido { manter: true, ..Pedido::filete(Some(2.)) }).unwrap();
    for c in [l, arco] {
        assert!(sk.constraints.iter().any(|k| k.kind == Kind::PointOnCurve(b, c)));
    }
    assert!(sk.solve(&HashMap::new(), &[]).converged);
    assert!((sk.pos(b)[0] - 10.).abs() < 1e-6 && sk.pos(b)[1].abs() < 1e-6);
}

#[test]
fn cantos_com_arco_viram_solido() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (sk, l, arco, _) = meio_disco();
    let cantos = crate::sketch_cadeia::cantos(&sk, &[l, arco]);
    assert_eq!(cantos.len(), 2);
    let mut g = sk.clone();
    let (_, sobra) = em_lote(&mut g, &mut ids_de(5000), &cantos, &Pedido::filete(Some(2.)), None).unwrap();
    assert_eq!(sobra, 0);
    assert!(g.solve(&HashMap::new(), &[]).converged);
    // área por Green, trecho a trecho: arco de raio 10 e dois filetes de raio 2 = 154,597447. A
    // largura vai até a borda dos filetes, 2 (raiz(60) + 2)
    let (ok, volume, caixa) = extruda(g, 5.);
    assert!(ok);
    assert!((volume - 154.597_446_88 * 5.).abs() < 1e-2, "{volume}");
    // a caixa vem da malha, que corta o topo dos arcos por dentro: a folga cobre a flecha dela
    assert!((caixa[0] - 2. * (60f64.sqrt() + 2.)).abs() < 0.1 && (caixa[1] - 10.).abs() < 0.1 && (caixa[2] - 5.).abs() < 1e-3, "{caixa:?}");

    // chanfro de 3 num canto: sai o triângulo (7,0) (10,0) (9,55; 2,966) e o segmento de corda 3
    let mut g = sk;
    um_canto(&mut g, &mut ids_de(6000), cantos[0], &Pedido::chanfro(Some(3.))).unwrap();
    assert!(g.solve(&HashMap::new(), &[]).converged);
    let (ok, volume, caixa) = extruda(g, 5.);
    assert!(ok && (volume - 152.404_008_37 * 5.).abs() < 1e-2, "{volume}");
    assert!((caixa[0] - 19.55).abs() < 1e-3, "{caixa:?}");
}
