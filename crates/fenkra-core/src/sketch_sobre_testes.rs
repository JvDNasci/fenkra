// SPDX-License-Identifier: LGPL-2.1-or-later
use super::*;
use crate::sketch::spline_samples;

type Vars = HashMap<String, f64>;

fn alloc() -> impl FnMut() -> Id {
    let mut n = 0;
    move || {
        n += 1;
        Id(n)
    }
}

fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Três nós com cordas iguais: a curva é a parábola y = h − h·(x − 10)²/100, de vértice (10, h).
fn parabola(s: &mut SketchData, al: &mut impl FnMut() -> Id, h: f64) -> (Id, [Id; 3]) {
    let p = [[0., 0.], [10., h], [20., 0.]].map(|q| s.add_point(al, q[0], q[1]));
    (s.add_curve(al, Curve::Spline { pts: p.to_vec() }, false), p)
}

#[test]
fn distancia_ate_a_spline_tem_lado() {
    let h = Hermite::interpolada(&[[0., 0.], [10., 10.], [20., 0.]], false).unwrap();
    // vértice em (10, 10), percorrido da esquerda para a direita: 2 mm acima fica à esquerda (+)
    assert!((fora_da_spline(&h, [10., 12.]) - 2.).abs() < 1e-9);
    // raio de curvatura 5 no vértice: 3 mm abaixo, o vértice ainda é o ponto mais perto
    assert!((fora_da_spline(&h, [10., 7.]) + 3.).abs() < 1e-9);
    // em cima da curva: y(5) = 10 − 10·25/100 = 7,5
    assert!(fora_da_spline(&h, [5., 7.5]).abs() < 1e-9);
}

#[test]
fn ponto_preso_a_spline_fica_nela_e_a_acompanha() {
    let mut al = alloc();
    let mut s = SketchData::default();
    let (c, nos) = parabola(&mut s, &mut al, 10.);
    let p = s.add_point(&mut al, 5., 9.);
    let v = Vars::new();
    // o ponto solto tem 2 graus de liberdade; preso à curva sobra 1, o de andar por ela
    assert_eq!(s.solve(&v, &nos).dof, 2);
    s.add_constraint(&mut al, Kind::PointOnCurve(p, c));
    let r = s.solve(&v, &nos);
    assert!(r.converged && r.dof == 1 && r.redundant == 0, "{r:?}");
    let q = s.pos(p);
    assert!((q[1] - (10. - (q[0] - 10.).powi(2) / 10.)).abs() < 1e-6, "{q:?}");
    // o vértice sobe para 20 e o ponto vai junto. As cordas continuam iguais: y = 20 − (x − 10)²/5
    s.point_mut(nos[1]).unwrap().y = 20.;
    assert!(s.solve(&v, &nos).converged);
    let q = s.pos(p);
    assert!((q[1] - (20. - (q[0] - 10.).powi(2) / 5.)).abs() < 1e-6, "{q:?}");
    // é a mesma curva que a tela desenha
    let nos_uv = [[0., 0.], [10., 20.], [20., 0.]];
    assert!(spline_samples(&nos_uv, 400).iter().any(|a| dist(*a, q) < 0.06));
}

#[test]
fn no_da_propria_spline_nao_gera_equacao_sobrando() {
    let mut al = alloc();
    let mut s = SketchData::default();
    let (c, nos) = parabola(&mut s, &mut al, 10.);
    s.add_constraint(&mut al, Kind::PointOnCurve(nos[1], c));
    let r = s.solve(&Vars::new(), &[]);
    assert!(r.converged && r.dof == 6 && r.redundant == 0, "{r:?}");
}

#[test]
fn ponto_preso_a_elipse_trazida_de_fora() {
    let mut al = alloc();
    let mut s = SketchData::default();
    let c = s.add_point(&mut al, 0., 0.);
    s.point_mut(c).unwrap().fixed = true;
    let e = s.add_curve(&mut al, Curve::Ellipse { c, s: c, e: c, major: [10., 0.], minor: 5., t0: 0., t1: std::f64::consts::TAU }, false);
    let p = s.add_point(&mut al, 3., 9.);
    s.add_constraint(&mut al, Kind::PointOnCurve(p, e));
    let r = s.solve(&Vars::new(), &[]);
    let q = s.pos(p);
    assert!(r.converged && r.dof == 1, "{r:?}");
    assert!(((q[0] / 10.).powi(2) + (q[1] / 5.).powi(2) - 1.).abs() < 1e-6, "{q:?}");
}

#[test]
fn igual_entre_linha_e_circulo_nao_zera_o_raio() {
    let mut al = alloc();
    let mut s = SketchData::default();
    let (a, b, c) = (s.add_point(&mut al, 0., 0.), s.add_point(&mut al, 10., 0.), s.add_point(&mut al, 30., 0.));
    let l = s.add_curve(&mut al, Curve::Line { a, b }, false);
    let k = s.add_curve(&mut al, Curve::Circle { c, r: 4. }, false);
    s.add_constraint(&mut al, Kind::Equal(l, k));
    s.solve(&Vars::new(), &[]);
    assert_eq!(s.radius_of(k), Some(4.));
}

#[test]
fn juntar_a_ponta_guarda_a_alca_e_tira_o_que_nao_diz_nada() {
    let mut al = alloc();
    let mut s = SketchData::default();
    let (c, nos) = parabola(&mut s, &mut al, 10.);
    let outro = s.add_point(&mut al, 20., 0.);
    s.set_spline_tangent(c, nos[2], Some([3., 0.]));
    s.add_constraint(&mut al, Kind::Coincident(nos[2], outro));
    s.add_constraint(&mut al, Kind::HorizontalPts(nos[2], outro));
    s.add_constraint(&mut al, Kind::Distance(nos[2], outro, "0".into()));
    s.add_constraint(&mut al, Kind::Distance(nos[0], outro, "20".into()));
    s.merge_points(nos[2], outro);
    assert_eq!(s.own_tangents(c), vec![None, None, Some([3., 0.])]);
    assert_eq!(s.constraints.len(), 1, "só a distância até o outro nó continua valendo: {:?}", s.constraints);
}

#[test]
fn par_simetrico_que_vira_um_ponto_fica_sobre_a_linha() {
    let mut al = alloc();
    let mut s = SketchData::default();
    let (a, b) = (s.add_point(&mut al, 0., -20.), s.add_point(&mut al, 0., 20.));
    let l = s.add_curve(&mut al, Curve::Line { a, b }, true);
    let (p, q) = (s.add_point(&mut al, 0.1, 3.), s.add_point(&mut al, -0.1, 3.));
    for x in [p, q] {
        s.add_curve(&mut al, Curve::Point { p: x }, false);
    }
    s.add_constraint(&mut al, Kind::Symmetric(p, q, l));
    s.merge_points(q, p);
    assert_eq!(s.constraints.iter().map(|c| c.kind.clone()).collect::<Vec<_>>(), vec![Kind::PointOnCurve(p, l)]);
}

/// Arco de centro (10, 0) e raio 5 com o espelho dele em x = 0. O espelho troca o sentido, então o
/// começo de um corresponde ao fim do outro.
#[test]
fn arco_espelhado_nao_deixa_o_esboco_redundante() {
    let mut al = alloc();
    let mut s = SketchData::default();
    let (a, b) = (s.add_point(&mut al, 0., -20.), s.add_point(&mut al, 0., 20.));
    let l = s.add_curve(&mut al, Curve::Line { a, b }, true);
    let o = [[10., 0.], [15., 0.], [10., 5.]].map(|q| s.add_point(&mut al, q[0], q[1]));
    let e = [[-10., 0.], [-15., 0.], [-10., 5.]].map(|q| s.add_point(&mut al, q[0], q[1]));
    s.add_curve(&mut al, Curve::Arc { c: o[0], s: o[1], e: o[2] }, false);
    let copia = s.add_curve(&mut al, Curve::Arc { c: e[0], s: e[2], e: e[1] }, false);
    for k in 0..3 {
        s.add_constraint(&mut al, Kind::Symmetric(o[k], e[k], l));
    }
    assert_eq!(s.arcos_espelhados(), HashSet::from([copia]));
    // com a linha parada: 6 coordenadas do arco menos 1 (raios iguais) = 5; a cópia não acrescenta
    let r = s.solve(&Vars::new(), &[a, b]);
    assert!(r.converged && r.dof == 5 && r.redundant == 0, "{r:?}");
    // sem uma das simetrias a equação do arco volta a fazer falta
    s.constraints.pop();
    assert!(s.arcos_espelhados().is_empty());
}

#[test]
fn pontas_soltas_e_encontros() {
    let mut al = alloc();
    let mut s = SketchData::default();
    let p = [[0., 0.], [10., 0.], [10., 0.], [10., 10.], [20., 0.]].map(|q| s.add_point(&mut al, q[0], q[1]));
    s.add_curve(&mut al, Curve::Line { a: p[0], b: p[1] }, false);
    s.add_curve(&mut al, Curve::Line { a: p[2], b: p[3] }, false);
    // os pontos 1 e 2 estão no mesmo lugar: contam como uma ponta só, igual ao perfil
    assert_eq!(s.pontas_soltas(), PontasSoltas { abertas: vec![[0., 0.], [10., 10.]], encontros: vec![] });
    s.add_curve(&mut al, Curve::Line { a: p[1], b: p[4] }, false);
    assert_eq!(s.pontas_soltas(), PontasSoltas { abertas: vec![[0., 0.], [10., 10.], [20., 0.]], encontros: vec![[10., 0.]] });
    // linha de construção não faz parte do perfil
    let c = s.curves.len() - 1;
    s.curves[c].construction = true;
    assert!(s.pontas_soltas().encontros.is_empty());
}

#[test]
fn dominio_herda_o_pedaco_novo() {
    let mut al = alloc();
    let mut s = SketchData::default();
    let (a, b) = (s.add_point(&mut al, 0., 0.), s.add_point(&mut al, 10., 0.));
    let l = s.add_curve(&mut al, Curve::Line { a, b }, false);
    let n = s.add_curve(&mut al, Curve::Line { a, b }, false);
    let d = s.add_dominio(&mut al, &[l]).unwrap();
    s.herda_dominio(l, &[n, n]);
    assert_eq!(s.dominio(d).unwrap().curvas, vec![l, n]);
    s.herda_dominio(n, &[]);
    assert_eq!(s.dominio(d).unwrap().curvas, vec![l, n]);
}

#[test]
fn tangentes_da_spline_sao_as_da_curva_desenhada() {
    let mut al = alloc();
    let mut s = SketchData::default();
    let (c, nos) = parabola(&mut s, &mut al, 5.);
    // y = 5 − (x − 10)²/20 tem inclinação 1, 0 e −1 nos nós, e cada vão anda 10 em x
    for (t, e) in s.tangentes_da_spline(c).iter().zip([[10., 10.], [10., 0.], [10., -10.]]) {
        assert!(dist(*t, e) < 1e-9, "{t:?} {e:?}");
    }
    let antes = s.spline_pelos_nos(c, 8);
    for (n, t) in nos.iter().zip(s.tangentes_da_spline(c)) {
        s.set_spline_tangent(c, *n, Some(t));
    }
    // gravadas, a curva é a mesma
    assert!(antes.iter().zip(s.spline_pelos_nos(c, 8)).all(|(a, b)| dist(*a, b) < 1e-9));
}
