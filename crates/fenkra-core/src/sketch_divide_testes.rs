// SPDX-License-Identifier: LGPL-2.1-or-later
use super::*;
use crate::sketch_padrao::TipoPadrao;
use std::collections::HashMap;

type Vars = HashMap<String, f64>;

fn al() -> impl FnMut() -> Id {
    let mut n = 100;
    move || {
        n += 1;
        Id(n)
    }
}
fn livre(p: P2) -> Corte {
    Corte { p, preso: Preso::Livre }
}
fn linha(s: &mut SketchData, a: &mut impl FnMut() -> Id, p: P2, q: P2) -> (Id, Id, Id) {
    let (p, q) = (s.add_point(a, p[0], p[1]), s.add_point(a, q[0], q[1]));
    (s.add_curve(a, Curve::Line { a: p, b: q }, false), p, q)
}
fn tem(s: &SketchData, k: Kind) -> bool {
    s.constraints.iter().any(|c| c.kind == k)
}
/// Resolve e confere que nada conflita nem sobra; devolve os graus de liberdade.
fn livres(s: &mut SketchData) -> usize {
    let r = s.solve(&Vars::new(), &[]);
    assert!(r.converged && r.redundant == 0, "{r:?}");
    r.dof
}

/// Retângulo 80 × 40 todo cotado. A base se divide em 30 + 50: só o ponto do corte fica livre, na reta.
#[test]
fn linha_dividida_guarda_a_cota_do_comprimento_todo() {
    let (mut s, mut a) = (SketchData::default(), al());
    let (p, l) = s.add_rect(&mut a, [0., 0.], [80., 40.], false);
    s.add_constraint(&mut a, Kind::Fixed(p[0]));
    let cota = s.add_constraint(&mut a, Kind::Length(l[0], "80".into()));
    s.add_constraint(&mut a, Kind::Length(l[1], "40".into()));
    s.constraints.iter_mut().find(|k| k.id == cota).unwrap().label = Some([3., -9.]);
    s.add_dominio(&mut a, &l);
    assert_eq!(livres(&mut s), 0);
    let d = s.dividir(&mut a, l[0], &[livre([30., 0.])]).unwrap();
    assert_eq!(d.sairam, 0);
    assert_eq!(livres(&mut s), 1);
    let k = s.constraints.iter().find(|k| k.id == cota).unwrap();
    assert_eq!((&k.kind, k.label), (&Kind::Distance(p[0], p[1], "80".into()), Some([3., -9.])));
    let lacos = s.loops_com_curvas();
    assert_eq!((lacos.len(), lacos[0].1.len()), (1, 5), "o contorno continua fechado, com um lado a mais");
    assert!(s.dominios[0].curvas.contains(&d.nova));
    // 80 vira 100: a ponta de fora anda e o corte segue na reta
    *s.constraints.iter_mut().find(|k| k.id == cota).unwrap().kind.value_mut().unwrap() = "100".into();
    assert_eq!(livres(&mut s), 1);
    let Some(Curve::Line { a: n, b }) = s.curve(d.nova).map(|c| c.geom.clone()) else { panic!("linha") };
    assert!((s.pos(b)[0] - 100.).abs() < 1e-6 && s.pos(n)[1].abs() < 1e-6, "{:?} {:?}", s.pos(n), s.pos(b));
}

/// Base de 0 a 100, com um montante em x = 40 e outro em x = 70, os dois presos a ela.
#[test]
fn corte_no_encontro_usa_o_ponto_que_ja_existe() {
    let (mut s, mut a) = (SketchData::default(), al());
    let (base, ..) = linha(&mut s, &mut a, [0., 0.], [100., 0.]);
    let (m1, q1, _) = linha(&mut s, &mut a, [40., 0.], [40., 50.]);
    let (_, q2, _) = linha(&mut s, &mut a, [70., 0.], [70., 50.]);
    s.add_constraint(&mut a, Kind::PointOnCurve(q1, base));
    let preso2 = s.add_constraint(&mut a, Kind::PointOnCurve(q2, base));
    s.add_constraint(&mut a, Kind::Perpendicular(m1, base));
    s.add_constraint(&mut a, Kind::Equal(m1, base));
    let antes = s.points.len();
    let d = s.dividir(&mut a, base, &[Corte { p: [40., 0.], preso: Preso::Ponto(q1) }]).unwrap();
    assert_eq!(d.sairam, 1, "a igualdade era com a linha inteira");
    assert_eq!(s.points.len(), antes);
    assert!(!tem(&s, Kind::PointOnCurve(q1, base)) && tem(&s, Kind::Perpendicular(m1, base)));
    // o de x = 70 está no segundo pedaço
    assert_eq!(s.constraints.iter().find(|k| k.id == preso2).unwrap().kind, Kind::PointOnCurve(q2, d.nova));
    livres(&mut s);
}

/// O meio é o corte: as metades ficam iguais, com os mesmos graus de liberdade de antes.
#[test]
fn ponto_medio_vira_metades_iguais() {
    let (mut s, mut a) = (SketchData::default(), al());
    let (base, _, b) = linha(&mut s, &mut a, [0., 0.], [100., 0.]);
    let (_, m, _) = linha(&mut s, &mut a, [50., 0.], [50., 30.]);
    s.add_constraint(&mut a, Kind::Midpoint(m, base));
    let antes = livres(&mut s);
    let d = s.dividir(&mut a, base, &[Corte { p: [50., 0.], preso: Preso::Ponto(m) }]).unwrap();
    assert!(d.sairam == 0 && tem(&s, Kind::Equal(base, d.nova)));
    assert_eq!(livres(&mut s), antes);
    // e em outro lugar o ponto médio não tem como ficar
    let mut t = SketchData::default();
    let (base, ..) = linha(&mut t, &mut a, [0., 0.], [100., 0.]);
    let (_, m, _) = linha(&mut t, &mut a, [50., 0.], [50., 30.]);
    t.add_constraint(&mut a, Kind::Midpoint(m, base));
    assert_eq!(t.dividir(&mut a, base, &[livre([20., 0.])]).unwrap().sairam, 1);
    assert!(b != m);
}

/// Linha que chega num arco de raio 20 pela ponta da direita: a tangência vai com o segundo pedaço.
#[test]
fn tangencia_fica_no_pedaco_que_encosta() {
    let (mut s, mut a) = (SketchData::default(), al());
    let (l, _, b) = linha(&mut s, &mut a, [0., 0.], [100., 0.]);
    let (c, e) = (s.add_point(&mut a, 100., 20.), s.add_point(&mut a, 120., 20.));
    let arco = s.add_curve(&mut a, Curve::Arc { c, s: b, e }, false);
    s.add_constraint(&mut a, Kind::Tangent(l, arco));
    let antes = livres(&mut s);
    let d = s.dividir(&mut a, l, &[livre([60., 0.])]).unwrap();
    assert!(tem(&s, Kind::Tangent(d.nova, arco)) && !tem(&s, Kind::Tangent(l, arco)));
    assert_eq!(livres(&mut s), antes + 1, "só o corte desliza");
}

/// Quarto de círculo de raio 10 cortado a 45°. O raio vira 20 e o corte acompanha.
#[test]
fn arco_dividido_continua_no_mesmo_circulo() {
    let (mut s, mut a) = (SketchData::default(), al());
    let [c, i, f] = [[0., 0.], [10., 0.], [0., 10.]].map(|p| s.add_point(&mut a, p[0], p[1]));
    let arco = s.add_curve(&mut a, Curve::Arc { c, s: i, e: f }, false);
    s.add_constraint(&mut a, Kind::Radius(arco, "10".into()));
    let antes = livres(&mut s);
    let v = 10. * std::f64::consts::FRAC_1_SQRT_2;
    let d = s.dividir(&mut a, arco, &[livre([v, v])]).unwrap();
    assert_eq!(livres(&mut s), antes + 1);
    *s.constraints[0].kind.value_mut().unwrap() = "20".into();
    livres(&mut s);
    assert!((s.radius_of(arco).unwrap() - 20.).abs() < 1e-6 && (s.radius_of(d.nova).unwrap() - 20.).abs() < 1e-6);
}

/// Círculo de 20 cortado em 0° e 180°: o arco de cima guarda o id e a cota; o ponto de baixo muda de
/// arco. Antes sobram centro (2) e o giro do ponto (1); depois, também os dois cortes.
#[test]
fn circulo_vira_dois_arcos_sem_equacao_sobrando() {
    let (mut s, mut a) = (SketchData::default(), al());
    let (c, p) = (s.add_point(&mut a, 0., 0.), s.add_point(&mut a, 0., -10.));
    let k = s.add_curve(&mut a, Curve::Circle { c, r: 10. }, false);
    s.add_constraint(&mut a, Kind::Diameter(k, "20".into()));
    s.add_constraint(&mut a, Kind::PointOnCurve(p, k));
    assert_eq!(livres(&mut s), 3);
    assert_eq!(s.dividir(&mut a, k, &[livre([10., 0.])]), Err(DOIS_CORTES));
    let d = s.dividir(&mut a, k, &[livre([10., 0.]), livre([-10., 0.])]).unwrap();
    assert_eq!(livres(&mut s), 5);
    assert!(tem(&s, Kind::PointOnCurve(p, d.nova)));
    let lacos = s.loops_com_curvas();
    assert_eq!((lacos.len(), lacos[0].1.len()), (1, 2));
}

/// Elipse de semieixos 50 e 25 cortada em 45° e 225° do parâmetro, e o primeiro pedaço de novo em 90°.
#[test]
fn elipse_dividida_segue_os_mesmos_eixos() {
    let (mut s, mut a) = (SketchData::default(), al());
    let e = s.add_elipse(&mut a, [0., 0.], [50., 0.], 25., false);
    let antes = livres(&mut s);
    let v = std::f64::consts::FRAC_1_SQRT_2;
    let d = s.dividir(&mut a, e.curva, &[livre([50. * v, 25. * v]), livre([-50. * v, -25. * v])]).unwrap();
    assert_eq!(livres(&mut s), antes + 2);
    for c in [e.curva, d.nova] {
        let Some(Curve::Ellipse { major, minor, t0, t1, .. }) = s.curve(c).map(|k| k.geom.clone()) else { panic!("elipse") };
        assert!((major[0].abs() - 50.).abs() < 1e-6 && (minor - 25.).abs() < 1e-6 && (t1 - t0 - std::f64::consts::PI).abs() < 1e-6);
    }
    s.dividir(&mut a, e.curva, &[livre([0., 25.])]).unwrap();
    assert_eq!(livres(&mut s), antes + 3);
    assert_eq!(s.pedacos_da_elipse(&e).len(), 3);
    assert_eq!(s.pode_dividir(e.maior), Err(EIXO_DA_ELIPSE));
}

/// Vãos de corda igual (50): a forma dos dois pedaços é a da curva inteira, ponto a ponto.
#[test]
fn spline_dividida_no_no_guarda_a_forma() {
    let (mut s, mut a) = (SketchData::default(), al());
    let pts: Vec<Id> = [[0., 0.], [30., 40.], [60., 0.], [90., 40.], [120., 0.]].map(|p| s.add_point(&mut a, p[0], p[1])).to_vec();
    let c = s.add_curve(&mut a, Curve::Spline { pts: pts.clone() }, false);
    let (_, q, r) = linha(&mut s, &mut a, [120., 0.], [150., 0.]);
    s.merge_points(q, pts[4]);
    assert!(r != q);
    let inteira = s.spline_pelos_nos(c, 10);
    // o clique perto do terceiro ponto acha o nó do meio
    let d = s.dividir(&mut a, c, &[livre([62., 5.])]).unwrap();
    assert!(tem(&s, Kind::Tangent(c, d.nova)));
    livres(&mut s);
    let (um, dois) = (s.spline_pelos_nos(c, 10), s.spline_pelos_nos(d.nova, 10));
    assert_eq!((um.len(), dois.len()), (21, 21));
    for (i, p) in um.iter().chain(&dois[1..]).enumerate() {
        assert!(dist(*p, inteira[i]) < 1e-9, "{i}: {p:?} {:?}", inteira[i]);
    }
    // só pontas: não há onde dividir sem mudar a forma
    let dois = s.add_curve(&mut a, Curve::Spline { pts: vec![pts[0], pts[2]] }, false);
    assert_eq!(s.dividir(&mut a, dois, &[livre([30., 0.])]), Err(SO_PONTAS));
}

/// Três linhas em fila: dividir a primeira divide as cópias, que guardam os ids.
#[test]
fn dividir_o_original_divide_as_copias() {
    let (mut s, mut a) = (SketchData::default(), al());
    let (l, ..) = linha(&mut s, &mut a, [0., 0.], [0., 40.]);
    let tipo = TipoPadrao::Linear { direcao: None, passo: "20".into(), angulo: "0".into(), n2: "1".into(), passo2: "20".into(), total: false };
    let p = s.add_padrao(&mut a, tipo, &[l], "3", &Vars::new()).unwrap();
    let antigas: Vec<Id> = s.padrao(p).unwrap().copias.iter().flat_map(|c| c.curvas.clone()).collect();
    assert_eq!(s.dividir(&mut a, antigas[0], &[livre([20., 10.])]), Err(crate::sketch_transforma::COPIA));
    s.dividir(&mut a, l, &[livre([0., 10.])]).unwrap();
    s.sincronizar_padroes(&mut a, &Vars::new()).unwrap();
    livres(&mut s);
    assert_eq!(s.curves.len(), 6);
    assert!(antigas.iter().all(|c| s.curve(*c).is_some()));
    for (k, c) in s.padrao(p).unwrap().copias.iter().enumerate() {
        let Some(Curve::Line { a, b }) = s.curve(c.curvas[1]).map(|x| x.geom.clone()) else { panic!("linha") };
        let x = 20. * (k + 1) as f64;
        assert!(dist(s.pos(a), [x, 10.]) < 1e-6 && dist(s.pos(b), [x, 40.]) < 1e-6);
    }
}

#[test]
fn recusa_deixa_o_sketch_como_estava() {
    let (mut s, mut a) = (SketchData::default(), al());
    s.garantir_eixos(&mut a);
    let h = s.eixos.unwrap().h;
    let (l, ..) = linha(&mut s, &mut a, [0., 0.], [10., 0.]);
    let antes = s.clone();
    assert_eq!(s.dividir(&mut a, l, &[livre([0., 0.])]), Err(NA_PONTA));
    assert_eq!(s.dividir(&mut a, l, &[livre([14., 0.])]), Err(NA_PONTA));
    assert_eq!(s.dividir(&mut a, h, &[livre([5., 0.])]), Err(EIXO));
    assert_eq!(s, antes);
}
