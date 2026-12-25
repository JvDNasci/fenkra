// SPDX-License-Identifier: LGPL-2.1-or-later
use super::*;
use crate::sketch::Kind;

fn al() -> impl FnMut() -> Id {
    let mut n = 100;
    move || {
        n += 1;
        Id(n)
    }
}
fn perto(a: P2, b: P2) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6
}

/// Furo de raio 3 a 20 do centro, com o centro na origem e tudo cotado.
fn flange(n: &str) -> (SketchData, Id, Id, Id, impl FnMut() -> Id) {
    let mut a = al();
    let mut s = SketchData::default();
    let o = s.add_point(&mut a, 0., 0.);
    s.point_mut(o).unwrap().fixed = true;
    let c = s.add_point(&mut a, 20., 0.);
    let furo = s.add_curve(&mut a, Curve::Circle { c, r: 3. }, false);
    s.add_constraint(&mut a, Kind::HorizontalPts(o, c));
    let raio = s.add_constraint(&mut a, Kind::DistanceX(o, c, "20".into()));
    s.add_constraint(&mut a, Kind::Diameter(furo, "6".into()));
    let vars = Vars::from([("furos".to_string(), 6.)]);
    let p = s.add_padrao(&mut a, TipoPadrao::Circular { centro: o, angulo: "360".into() }, &[furo], n, &vars).unwrap();
    (s, p, furo, raio, a)
}

fn centros(s: &SketchData) -> Vec<P2> {
    s.curves.iter().filter_map(|c| if let Curve::Circle { c, .. } = c.geom { Some(s.pos(c)) } else { None }).collect()
}

#[test]
fn seis_furos_viram_oito_mudando_um_numero() {
    let (mut s, p, furo, raio, mut a) = flange("6");
    assert_eq!(s.curves.len(), 6);
    let r = s.solve(&Vars::new(), &[]);
    assert!(r.converged && r.dof == 0 && r.redundant == 0, "{r:?}");
    let antigas: Vec<Id> = s.padrao(p).unwrap().copias.iter().flat_map(|c| c.curvas.clone()).collect();

    s.padrao_mut(p).unwrap().n = "8".into();
    assert!(s.sincronizar_padroes(&mut a, &Vars::new()).unwrap());
    let r = s.solve(&Vars::new(), &[]);
    assert!(r.converged && r.dof == 0, "{r:?}");
    let c = centros(&s);
    assert_eq!(c.len(), 8);
    for (i, q) in c.iter().enumerate() {
        let t = std::f64::consts::TAU * i as f64 / 8.;
        assert!(perto(*q, [20. * t.cos(), 20. * t.sin()]), "{i}: {q:?}");
    }
    assert!(antigas.iter().all(|x| s.curve(*x).is_some()), "as cópias que ficam guardam os ids");

    // a cota do original comanda todos
    let k = s.constraints.iter_mut().find(|c| c.id == raio).unwrap();
    *k.kind.value_mut().unwrap() = "30".into();
    if let Some(c) = s.constraints.iter_mut().find(|c| matches!(c.kind, Kind::Diameter(f, _) if f == furo)) {
        *c.kind.value_mut().unwrap() = "10".into();
    }
    assert!(s.solve(&Vars::new(), &[]).converged);
    assert!(centros(&s).iter().all(|q| (q[0].hypot(q[1]) - 30.).abs() < 1e-6));
    assert!(s.curves.iter().all(|c| (s.radius_of(c.id).unwrap() - 5.).abs() < 1e-9));

    // e de volta a três, as que sobram saem com os pontos
    s.padrao_mut(p).unwrap().n = "3".into();
    s.sincronizar_padroes(&mut a, &Vars::new()).unwrap();
    assert_eq!((s.curves.len(), s.points.len()), (3, 4));
}

#[test]
fn quantidade_por_parametro_e_valor_ruim() {
    let (mut s, p, _, _, mut a) = flange("furos");
    assert_eq!(s.curves.len(), 6);
    s.sincronizar_padroes(&mut a, &Vars::from([("furos".into(), 9.)])).unwrap();
    assert_eq!(s.curves.len(), 9);
    for ruim in ["0", "2.5", "nao_existe", "100000"] {
        s.padrao_mut(p).unwrap().n = ruim.into();
        assert!(s.sincronizar_padroes(&mut a, &Vars::new()).is_err(), "{ruim}");
        assert_eq!(s.curves.len(), 9, "o erro não apaga nada");
    }
    assert!(s.exprs_mut().any(|e| e == "100000"), "a renomeação de parâmetros enxerga a quantidade");
}

#[test]
fn linear_em_grade_segue_a_linha_de_direcao() {
    let mut a = al();
    let mut s = SketchData::default();
    let p0 = s.add_point(&mut a, 0., 0.);
    let p1 = s.add_point(&mut a, 30., 40.);
    let guia = s.add_curve(&mut a, Curve::Line { a: p0, b: p1 }, true);
    let c = s.add_point(&mut a, 1., 1.);
    let furo = s.add_curve(&mut a, Curve::Circle { c, r: 1. }, false);
    let tipo = TipoPadrao::Linear { direcao: Some(guia), angulo: "0".into(), passo: "10".into(), total: false, n2: "2".into(), passo2: "5".into() };
    let id = s.add_padrao(&mut a, tipo, &[furo], "3", &Vars::new()).unwrap();
    let c = centros(&s);
    assert_eq!(c.len(), 6);
    // a direção é (0,6; 0,8) e a perpendicular (-0,8; 0,6)
    assert!(perto(c[2], [1. + 12., 1. + 16.]), "{c:?}");
    assert!(perto(c[5], [1. + 12. - 4., 1. + 16. + 3.]), "{c:?}");
    // comprimento total: do primeiro ao último
    if let TipoPadrao::Linear { total, .. } = &mut s.padrao_mut(id).unwrap().tipo {
        *total = true;
    }
    s.sincronizar_padroes(&mut a, &Vars::new()).unwrap();
    assert!(perto(centros(&s)[2], [1. + 6., 1. + 8.]));
}

#[test]
fn copia_so_se_move_com_o_original() {
    let (mut s, p, furo, raio, _) = flange("4");
    s.constraints.retain(|c| c.id != raio && !matches!(c.kind, Kind::HorizontalPts(..)));
    let r = s.solve(&Vars::new(), &[]);
    assert_eq!(r.dof, 2, "só o centro do original é livre: {r:?}");
    // arrastar a segunda cópia (a 180°) leva o original para o lado oposto
    let copia = s.padrao(p).unwrap().copias[1].curvas[0];
    let Curve::Circle { c, .. } = s.curve(copia).unwrap().geom else { unreachable!() };
    let q = s.point_mut(c).unwrap();
    (q.x, q.y) = (-25., -10.);
    assert!(s.solve(&Vars::new(), &[c]).converged);
    let Curve::Circle { c: orig, .. } = s.curve(furo).unwrap().geom else { unreachable!() };
    assert!(perto(s.pos(orig), [25., 10.]), "{:?}", s.pos(orig));
    assert!(perto(s.pos(c), [-25., -10.]));
}

#[test]
fn apagar_copia_pula_e_apagar_original_leva_as_copias() {
    let (mut s, p, furo, _, mut a) = flange("6");
    let copia = s.padrao(p).unwrap().copias[1].curvas[0];
    s.remove_curve(copia);
    assert_eq!(s.curves.len(), 5);
    s.sincronizar_padroes(&mut a, &Vars::new()).unwrap();
    assert_eq!(s.curves.len(), 5, "a instância apagada continua pulada");
    let mut solto = s.clone();
    solto.remover_padrao(p, true);
    assert!(solto.padroes.is_empty() && solto.curves.len() == 5);
    s.remove_curve(furo);
    assert!(s.curves.is_empty() && s.padroes.is_empty());
}

#[test]
fn perfil_girado_fecha_com_a_vizinha() {
    // um lado repetido quatro vezes em 90° forma o quadrado, sem ponto repetido depois de juntar
    let mut a = al();
    let mut s = SketchData::default();
    let o = s.add_point(&mut a, 0., 0.);
    s.point_mut(o).unwrap().fixed = true;
    let p = s.add_point(&mut a, 10., -10.);
    let q = s.add_point(&mut a, 10., 10.);
    let l = s.add_curve(&mut a, Curve::Line { a: p, b: q }, false);
    let id = s.add_padrao(&mut a, TipoPadrao::Circular { centro: o, angulo: "360".into() }, &[l], "4", &Vars::new()).unwrap();
    let ls: Vec<Id> = std::iter::once(l).chain(s.padrao(id).unwrap().copias.iter().map(|c| c.curvas[0])).collect();
    for i in 0..4 {
        let (Curve::Line { b, .. }, Curve::Line { a: ini, .. }) = (s.curve(ls[i]).unwrap().geom.clone(), s.curve(ls[(i + 1) % 4]).unwrap().geom.clone()) else { unreachable!() };
        s.merge_points(ini, b);
    }
    let r = s.solve(&Vars::new(), &[]);
    assert!(r.converged, "{r:?}");
    let (lacos, abertos) = s.loops();
    assert_eq!((lacos.len(), abertos), (1, 0));
    assert_eq!(lacos[0].len(), 4);
}

#[test]
fn arquivo_antigo_abre_igual_e_volta_igual() {
    let mut a = al();
    let mut s = SketchData::default();
    s.add_rect(&mut a, [0., 0.], [10., 5.], false);
    let j = serde_json::to_string(&s).unwrap();
    for campo in ["padroes", "elipses", "dominios", "nomes"] {
        assert!(!j.contains(campo), "{campo} só vai para o arquivo quando existe");
    }
    assert_eq!(serde_json::from_str::<SketchData>(&j).unwrap(), s);
    let (s, ..) = flange("6");
    let volta: SketchData = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(volta, s);
}

#[test]
fn elipse_e_spline_giram_com_o_padrao() {
    let mut a = al();
    let mut s = SketchData::default();
    let o = s.add_point(&mut a, 0., 0.);
    s.point_mut(o).unwrap().fixed = true;
    let e = s.add_elipse(&mut a, [30., 0.], [40., 0.], 4., false);
    let id = s.add_padrao(&mut a, TipoPadrao::Circular { centro: o, angulo: "360".into() }, &[e.curva, e.maior, e.menor], "4", &Vars::new()).unwrap();
    let c = s.padrao(id).unwrap().copias[0].curvas.clone();
    assert_eq!(c.len(), 1, "os eixos ficam só no original");
    let Curve::Ellipse { c: pc, major, minor, .. } = s.curve(c[0]).unwrap().geom else { unreachable!() };
    assert!(perto(s.pos(pc), [0., 30.]) && perto(major, [0., 10.]) && (minor - 4.).abs() < 1e-9);
}

#[test]
fn juntar_nao_tira_a_copia_do_lugar() {
    let mut a = al();
    let mut s = SketchData::default();
    let o = s.add_point(&mut a, 0., 0.);
    s.point_mut(o).unwrap().fixed = true;
    let (p, q) = (s.add_point(&mut a, 10., 0.), s.add_point(&mut a, 20., 0.));
    let l = s.add_curve(&mut a, Curve::Line { a: p, b: q }, false);
    let id = s.add_padrao(&mut a, TipoPadrao::Circular { centro: o, angulo: "360".into() }, &[l], "4", &Vars::new()).unwrap();
    let c = s.padrao(id).unwrap().copias[0].curvas[0];
    let Curve::Line { a: pc, .. } = s.curve(c).unwrap().geom.clone() else { unreachable!() };
    assert!(perto(s.pos(pc), [0., 10.]));
    // linha solta: a ponta dela vem até a cópia
    let (u, v) = (s.add_point(&mut a, 3., 12.), s.add_point(&mut a, 30., 30.));
    let solta = s.add_curve(&mut a, Curve::Line { a: u, b: v }, false);
    s.juntar(&mut a, pc, u);
    assert!(s.point(pc).is_some() && s.point(u).is_none());
    assert!(matches!(s.curve(solta).unwrap().geom, Curve::Line { a, .. } if a == pc));
    // ponto fixo não muda de dono: vira coincidência
    let f = s.add_point(&mut a, 0., 10.);
    s.point_mut(f).unwrap().fixed = true;
    s.juntar(&mut a, pc, f);
    assert!(s.point(pc).is_some() && s.constraints.iter().any(|k| k.kind == Kind::Coincident(pc, f)));
    assert!(s.solve(&Vars::new(), &[]).converged);
}
