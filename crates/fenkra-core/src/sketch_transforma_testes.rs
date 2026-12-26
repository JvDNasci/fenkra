// SPDX-License-Identifier: LGPL-2.1-or-later
use super::*;

fn al() -> impl FnMut() -> Id {
    let mut n = 100;
    move || {
        n += 1;
        Id(n)
    }
}

/// Retângulo 80 por 40 com o canto preso na origem e cotado.
fn ret() -> (SketchData, [Id; 4], [Id; 4]) {
    let mut a = al();
    let mut s = SketchData::default();
    let (p, l) = s.add_rect(&mut a, [0., 0.], [80., 40.], false);
    s.add_constraint(&mut a, Kind::Fixed(p[0]));
    s.add_constraint(&mut a, Kind::Length(l[0], "80".into()));
    s.add_constraint(&mut a, Kind::Length(l[1], "lado".into()));
    (s, p, l)
}
fn vars() -> Vars {
    Vars::from([("lado".into(), 40.)])
}

#[test]
fn girar_guarda_a_forma_e_deixa_um_angulo_editavel() {
    let (mut s, p, l) = ret();
    let t = s.girar(&l, [0., 0.], 30., &vars()).unwrap();
    assert_eq!(t, Transformado { reescritas: 4, retiradas: 0 });
    let r = s.solve(&vars(), &[]);
    assert!(r.converged && r.dof == 0 && r.redundant == 0, "{r:?}");
    let q = s.pos(p[1]);
    assert!((q[0] - 80. * 30f64.to_radians().cos()).abs() < 1e-6 && (q[1] - 40.).abs() < 1e-6, "{q:?}");
    // o ângulo é uma cota: mudar para 90 põe o lado de pé
    let k = s.constraints.iter_mut().find(|c| matches!(c.kind, Kind::LineAngle(..))).unwrap();
    *k.kind.value_mut().unwrap() = "90".into();
    assert!(s.solve(&vars(), &[]).converged);
    assert!(s.pos(p[1])[0].abs() < 1e-6 && (s.pos(p[1])[1] - 80.).abs() < 1e-6);
}

#[test]
fn girar_90_troca_horizontal_por_vertical() {
    let (mut s, p, l) = ret();
    s.girar(&l, [0., 0.], 90., &vars()).unwrap();
    assert!(matches!(s.constraints[0].kind, Kind::Vertical(x) if x == l[0]));
    assert!(s.solve(&vars(), &[]).converged);
    assert!((s.pos(p[1])[1] - 80.).abs() < 1e-6);
}

#[test]
fn escalar_multiplica_as_cotas_e_guarda_a_expressao() {
    let (mut s, p, l) = ret();
    let t = s.escalar(&l, [0., 0.], 1.5, &vars()).unwrap();
    assert_eq!(t, Transformado { reescritas: 2, retiradas: 0 });
    let r = s.solve(&vars(), &[]);
    assert!(r.converged && r.dof == 0, "{r:?}");
    let q = s.pos(p[2]);
    assert!((q[0] - 120.).abs() < 1e-6 && (q[1] - 60.).abs() < 1e-6, "{q:?}");
    assert!(s.exprs_mut().any(|e| e == "(lado) * 1.5"));
}

#[test]
fn ponto_preso_fora_do_centro_recusa_e_o_que_liga_ao_resto_sai() {
    let (mut s, _, l) = ret();
    let antes = s.clone();
    assert_eq!(s.girar(&l, [10., 0.], 30., &vars()), Err(PRESO));
    assert_eq!(s, antes, "a recusa não muda nada");
    let mut a = {
        let mut n = 500;
        move || {
            n += 1;
            Id(n)
        }
    };
    let c = s.add_point(&mut a, 20., 20.);
    let furo = s.add_curve(&mut a, Curve::Circle { c, r: 5. }, false);
    s.add_constraint(&mut a, Kind::PointLineDistance(c, l[0], "20".into()));
    s.add_constraint(&mut a, Kind::Diameter(furo, "10".into()));
    let t = s.escalar(&[furo], [0., 0.], 2., &vars()).unwrap();
    assert_eq!(t, Transformado { reescritas: 1, retiradas: 1 });
    assert_eq!(s.radius_of(furo), Some(10.));
}

#[test]
fn padrao_inteiro_escala_junto() {
    let mut a = al();
    let mut s = SketchData::default();
    let c = s.add_point(&mut a, 10., 0.);
    let f = s.add_curve(&mut a, Curve::Circle { c, r: 2. }, false);
    let tipo = TipoPadrao::Linear { direcao: None, angulo: "0".into(), passo: "10".into(), total: false, n2: "1".into(), passo2: String::new() };
    s.add_padrao(&mut a, tipo, &[f], "3", &vars()).unwrap();
    let todas: Vec<Id> = s.curves.iter().map(|c| c.id).collect();
    assert_eq!(s.girar(&todas[1..], [0., 0.], 10., &vars()), Err(COPIA));
    s.escalar(&todas, [0., 0.], 2., &vars()).unwrap();
    s.girar(&todas, [0., 0.], 90., &vars()).unwrap();
    s.solve(&vars(), &[]);
    let Curve::Circle { c, r } = s.curve(todas[2]).unwrap().geom else { unreachable!() };
    assert!(s.pos(c)[0].abs() < 1e-6 && (s.pos(c)[1] - 60.).abs() < 1e-6 && r == 4., "{:?} {r}", s.pos(c));
}

#[test]
fn elipse_cotada_pelos_eixos() {
    let mut a = al();
    let mut s = SketchData::default();
    let e = s.add_elipse(&mut a, [5., 5.], [30., 5.], 10., false);
    let r = s.solve(&vars(), &[]);
    assert_eq!((r.dof, r.redundant), (5, 0), "centro, giro e dois comprimentos");
    s.add_constraint(&mut a, Kind::Horizontal(e.maior));
    s.add_constraint(&mut a, Kind::Length(e.maior, "80".into()));
    s.add_constraint(&mut a, Kind::Length(e.menor, "50".into()));
    let Curve::Ellipse { c, .. } = s.curve(e.curva).unwrap().geom else { unreachable!() };
    s.add_constraint(&mut a, Kind::Fixed(c));
    let r = s.solve(&vars(), &[]);
    assert!(r.converged && r.dof == 0, "{r:?}");
    let forma = |s: &SketchData| match s.curve(e.curva).unwrap().geom {
        Curve::Ellipse { major, minor, .. } => (major[0].hypot(major[1]), minor),
        _ => unreachable!(),
    };
    let (m, n) = forma(&s);
    assert!((m - 40.).abs() < 1e-6 && (n - 25.).abs() < 1e-6);
    // o eixo "menor" cotado maior: o kernel recebe o maior primeiro
    let k = s.constraints.iter_mut().find(|c| matches!(c.kind, Kind::Length(l, _) if l == e.menor)).unwrap();
    *k.kind.value_mut().unwrap() = "100".into();
    s.solve(&vars(), &[]);
    let (m, n) = forma(&s);
    assert!((m - 50.).abs() < 1e-6 && (n - 40.).abs() < 1e-6);

    // ponto sobre a elipse e reta tangente
    let p = s.add_point(&mut a, 60., 40.);
    s.add_constraint(&mut a, Kind::PointOnCurve(p, e.curva));
    let q1 = s.add_point(&mut a, -60., 70.);
    let q2 = s.add_point(&mut a, 60., 75.);
    let t = s.add_curve(&mut a, Curve::Line { a: q1, b: q2 }, false);
    s.add_constraint(&mut a, Kind::Horizontal(t));
    s.add_constraint(&mut a, Kind::Tangent(t, e.curva));
    assert!(s.solve(&vars(), &[]).converged);
    let d = s.pos(p);
    assert!((((d[0] - 5.) / 40.).powi(2) + ((d[1] - 5.) / 50.).powi(2) - 1.).abs() < 1e-6, "{d:?}");
    assert!((s.pos(q1)[1] - 55.).abs() < 1e-6, "{:?}", s.pos(q1));

    s.remove_curve(e.menor);
    assert!(s.elipses.is_empty() && s.curves.iter().all(|c| c.id == t), "a elipse sai com os eixos");
}

#[test]
fn colineares_seguem_juntas() {
    let mut a = al();
    let mut s = SketchData::default();
    let p: Vec<Id> = [[0., 0.], [10., 0.], [20., 3.], [30., -2.]].iter().map(|q| s.add_point(&mut a, q[0], q[1])).collect();
    let l1 = s.add_curve(&mut a, Curve::Line { a: p[0], b: p[1] }, false);
    let l2 = s.add_curve(&mut a, Curve::Line { a: p[2], b: p[3] }, false);
    s.add_constraint(&mut a, Kind::Colinear(l1, l2));
    let na_reta = |s: &SketchData| {
        let q: Vec<P2> = p.iter().map(|x| s.pos(*x)).collect();
        let u = [q[1][0] - q[0][0], q[1][1] - q[0][1]];
        [2, 3].iter().all(|i| ((q[*i][0] - q[0][0]) * u[1] - (q[*i][1] - q[0][1]) * u[0]).abs() / u[0].hypot(u[1]) < 1e-6)
    };
    let r = s.solve(&vars(), &[]);
    assert!(r.converged && r.dof == 6 && na_reta(&s), "{r:?}");
    // arrasta uma ponta da primeira: a segunda acompanha
    let q = s.point_mut(p[1]).unwrap();
    (q.x, q.y) = (12., 8.);
    assert!(s.solve(&vars(), &[p[0], p[1]]).converged && na_reta(&s));
    assert!((s.pos(p[1])[1] - 8.).abs() < 1e-9 && s.pos(p[2])[1] > 1.);

    // com ponta comum só falta uma condição, e nada sobra
    let r5 = s.add_point(&mut a, 40., 9.);
    let l3 = s.add_curve(&mut a, Curve::Line { a: p[1], b: r5 }, false);
    s.add_constraint(&mut a, Kind::Colinear(l1, l3));
    let r = s.solve(&vars(), &[]);
    assert!(r.converged && r.redundant == 0, "{r:?}");
}

/// Elipse parada de semieixos 20 e 10 na origem, e um círculo de raio `r` com o centro no eixo x.
fn circulo_e_elipse(x: f64, r: f64) -> f64 {
    let mut a = al();
    let mut s = SketchData::default();
    let e = s.add_elipse(&mut a, [0., 0.], [20., 0.], 10., false);
    let presos: Vec<Id> = s.points.iter().map(|p| p.id).collect();
    for p in &presos {
        s.add_constraint(&mut a, Kind::Fixed(*p));
    }
    let c = s.add_point(&mut a, x, 0.);
    let k = s.add_curve(&mut a, Curve::Circle { c, r }, false);
    s.add_constraint(&mut a, Kind::HorizontalPts(presos[0], c));
    s.add_constraint(&mut a, Kind::Radius(k, r.to_string()));
    s.add_constraint(&mut a, Kind::Tangent(k, e.curva));
    let q = s.solve(&vars(), &[]);
    assert!(q.converged && q.dof == 0, "{q:?}");
    s.pos(c)[0]
}

#[test]
fn circulo_tangente_a_elipse_por_fora_por_dentro_e_em_volta() {
    // por fora, encosta em (20, 0): 20 + 5
    assert!((circulo_e_elipse(27., 5.) - 25.).abs() < 1e-6);
    // por dentro, com o centro perto do meio: a distância à elipse é 10 raiz(1 - x²/300) e vale 8 em
    // x = raiz(300) . 0,6
    assert!((circulo_e_elipse(9., 8.) - 300f64.sqrt() * 0.6).abs() < 1e-6);
    // em volta, encosta em (-20, 0): 30 - 20
    assert!((circulo_e_elipse(11., 30.) - 10.).abs() < 1e-6);
}

#[test]
fn tangencia_na_ponta_da_elipse_aparada_usa_a_direcao() {
    let mut a = al();
    let mut s = SketchData::default();
    let e = s.add_elipse(&mut a, [0., 0.], [20., 0.], 10., false);
    let presos: Vec<Id> = s.points.iter().map(|p| p.id).collect();
    for p in &presos {
        s.add_constraint(&mut a, Kind::Fixed(*p));
    }
    // aparada de (0, 10) a (-20, 0), com uma reta que sai do topo
    let topo = s.add_point(&mut a, 0., 10.);
    let lado = s.add_point(&mut a, -20., 0.);
    let Some(Curve::Ellipse { s: ini, e: fim, .. }) = s.curves.iter_mut().find(|c| c.id == e.curva).map(|c| &mut c.geom) else { unreachable!() };
    (*ini, *fim) = (topo, lado);
    s.escreve_elipses();
    s.add_constraint(&mut a, Kind::Fixed(topo));
    s.add_constraint(&mut a, Kind::Fixed(lado));
    let q = s.add_point(&mut a, 15., 13.);
    let l = s.add_curve(&mut a, Curve::Line { a: topo, b: q }, false);
    s.add_constraint(&mut a, Kind::Length(l, "15".into()));
    s.add_constraint(&mut a, Kind::Tangent(l, e.curva));
    let r = s.solve(&vars(), &[]);
    assert!(r.converged && r.dof == 0, "{r:?}");
    // no topo a elipse é horizontal
    assert!((s.pos(q)[0] - 15.).abs() < 1e-6 && (s.pos(q)[1] - 10.).abs() < 1e-6, "{:?}", s.pos(q));
}

#[test]
fn elipse_aparada_vai_e_volta_do_arquivo_e_se_reconhece() {
    let mut a = al();
    let mut s = SketchData::default();
    let e = s.add_elipse(&mut a, [5., 5.], [25., 5.], 10., false);
    let (p, q) = (s.add_point(&mut a, 5., 15.), s.add_point(&mut a, 5., -5.));
    let Some(Curve::Ellipse { s: ini, e: fim, .. }) = s.curves.iter_mut().find(|c| c.id == e.curva).map(|c| &mut c.geom) else { unreachable!() };
    (*ini, *fim) = (p, q);
    let r = s.solve(&vars(), &[]);
    // cinco da elipse e um de cada ponta sobre ela
    assert_eq!((r.dof, r.redundant), (7, 0), "{r:?}");
    let volta: SketchData = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(volta.elipses, s.elipses);
    assert_eq!(volta.curves.len(), s.curves.len());
    let mut lido = s.clone();
    lido.elipses.clear();
    lido.reconhecer_elipses();
    assert_eq!(lido.elipses, s.elipses);
}
