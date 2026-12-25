// SPDX-License-Identifier: LGPL-2.1-or-later
//! B613, B617 e B578 pelo `overlay` de verdade: cliques, teclas e o cartão de conflito, com os eventos
//! crus do egui, sobre a mesma bancada do teste do primeiro clique.

use super::primeiro_clique_testes::{ids, Bancada};
use super::*;
use fenkra_core::sketch_padrao::TipoPadrao;

fn texto(b: &mut Bancada, t: &str) {
    for c in t.chars() {
        b.quadro(vec![egui::Event::Text(c.to_string())]);
    }
}

fn tecla(b: &mut Bancada, key: egui::Key) {
    for pressed in [true, false] {
        b.quadro(vec![egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE }]);
    }
}

fn mover(b: &mut Bancada, uv: [f64; 2]) {
    let p = b.tela_de(uv);
    b.quadro(vec![egui::Event::PointerMoved(p)]);
}

fn caixa(sk: &SketchData, curvas: &[Id]) -> [f64; 4] {
    let mut r = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for p in curvas.iter().filter_map(|c| sk.curve(*c)).flat_map(|c| SketchData::curve_points(&c.geom)) {
        let q = sk.pos(p);
        r = [r[0].min(q[0]), r[1].min(q[1]), r[2].max(q[0]), r[3].max(q[1])];
    }
    r
}

/// Círculo de raio 6 a 32 do centro fixo, com cota de diâmetro.
fn furo() -> (SketchData, Id, Id) {
    let mut al = ids();
    let mut s = SketchData::default();
    let (o, c) = (s.add_point(&mut al, 0., 0.), s.add_point(&mut al, 32., 0.));
    s.point_mut(o).unwrap().fixed = true;
    let k = s.add_curve(&mut al, Curve::Circle { c, r: 6. }, false);
    s.add_constraint(&mut al, Kind::Diameter(k, "12".into()));
    (s, o, k)
}

#[test]
fn retangulo_de_80_por_40_digitado_no_traco() {
    let mut b = Bancada::nova(SketchData::default());
    // a bancada desliga a cota do valor digitado; aqui vale o padrão do programa
    b.app.settings.dim_on_type = true;
    b.ferramenta(Tool::Rect, false);
    b.clique([-60., -35.]);
    mover(&mut b, [10., 12.]);
    texto(&mut b, "80");
    tecla(&mut b, egui::Key::Tab);
    texto(&mut b, "40");
    tecla(&mut b, egui::Key::Enter);
    let curvas: Vec<Id> = b.formas().iter().map(|f| f.0).collect();
    assert_eq!(curvas.len(), 4);
    let c = caixa(b.sk(), &curvas);
    assert!((c[2] - c[0] - 80.).abs() < 1e-6 && (c[3] - c[1] - 40.).abs() < 1e-6, "{c:?}");
    // digitar vira cota, sem caixa de diálogo
    let cotas: Vec<String> = b.sk().constraints.iter().filter_map(|c| c.kind.clone().value_mut().cloned()).collect();
    assert!(cotas.contains(&"80".to_string()) && cotas.contains(&"40".to_string()), "{cotas:?}");
    assert!(b.edit().dim_edit.is_none());
}

#[test]
fn linha_de_50_a_30_graus_digitada_no_traco() {
    let mut b = Bancada::nova(SketchData::default());
    b.ferramenta(Tool::Line, false);
    b.clique([-50., -35.]);
    mover(&mut b, [0., -3.]);
    texto(&mut b, "50");
    tecla(&mut b, egui::Key::Tab);
    texto(&mut b, "30");
    tecla(&mut b, egui::Key::Enter);
    let f = b.formas();
    let [(_, Curve::Line { a, b: q })] = f.as_slice() else { panic!("{f:?}") };
    let (p, q) = (b.sk().pos(*a), b.sk().pos(*q));
    let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
    assert!((dx.hypot(dy) - 50.).abs() < 1e-6 && (dy.atan2(dx).to_degrees() - 30.).abs() < 1e-6, "{dx} {dy}");
}

#[test]
fn padrao_circular_pelos_cliques_e_seis_viram_oito_na_etiqueta() {
    let (s, o, k) = furo();
    let mut b = Bancada::nova(s);
    b.edit().sel = vec![Ent::Cv(k)];
    b.ferramenta(Tool::PatCircular, false);
    b.edit().sel = vec![Ent::Cv(k)];
    let centro = b.sk().pos(o);
    b.clique(centro);
    b.quadro(vec![]);
    let circulos = |b: &Bancada| b.formas().iter().filter(|f| matches!(f.1, Curve::Circle { .. })).count();
    assert_eq!(circulos(&b), 6, "seis é a quantidade de fábrica");
    // depois de criar, a quantidade fica aberta com o número marcado: digitar troca
    assert!(b.edit().padrao.aberto.is_some());
    b.quadro(vec![]);
    texto(&mut b, "8");
    tecla(&mut b, egui::Key::Enter);
    b.quadro(vec![]);
    b.quadro(vec![]);
    assert_eq!(b.sk().padroes[0].n, "8");
    assert_eq!(circulos(&b), 8);
    for (_, c) in b.formas() {
        let Curve::Circle { c, r } = c else { continue };
        let q = b.sk().pos(c);
        assert!((q[0].hypot(q[1]) - 32.).abs() < 1e-6 && (r - 6.).abs() < 1e-9);
    }
}

#[test]
fn girar_e_escalar_digitados() {
    let mut al = ids();
    let mut s = SketchData::default();
    let (_, l) = s.add_rect(&mut al, [10., 10.], [50., 30.], false);
    s.add_constraint(&mut al, Kind::Length(l[0], "40".into()));
    s.add_constraint(&mut al, Kind::Length(l[1], "20".into()));
    let mut b = Bancada::nova(s);
    let sel: Vec<Ent> = l.iter().map(|c| Ent::Cv(*c)).collect();
    b.ferramenta(Tool::Scale, false);
    b.edit().sel = sel.clone();
    b.clique([10., 10.]);
    mover(&mut b, [55., 45.]);
    texto(&mut b, "1.5");
    tecla(&mut b, egui::Key::Enter);
    let c = caixa(b.sk(), &l);
    assert!((c[2] - c[0] - 60.).abs() < 1e-6 && (c[3] - c[1] - 30.).abs() < 1e-6, "{c:?}");
    b.ferramenta(Tool::Rotate, false);
    b.edit().sel = sel;
    let p = [c[0], c[1]];
    b.clique(p);
    mover(&mut b, [p[0] + 30., p[1] + 20.]);
    texto(&mut b, "90");
    tecla(&mut b, egui::Key::Enter);
    let c = caixa(b.sk(), &l);
    assert!((c[2] - c[0] - 30.).abs() < 1e-6 && (c[3] - c[1] - 60.).abs() < 1e-6, "girado 90° troca largura e altura: {c:?}");
    let r = b.sk().clone().solve(&Default::default(), &[]);
    assert!(r.converged && r.failing.is_empty(), "{r:?}");
}

#[test]
fn elipse_de_tres_cliques_guarda_os_eixos() {
    let mut b = Bancada::nova(SketchData::default());
    b.ferramenta(Tool::Ellipse, false);
    b.clique([-30., -20.]);
    b.clique([10., -12.]);
    b.clique([-35., 3.]);
    let sk = b.sk();
    assert_eq!(sk.elipses.len(), 1);
    let e = &sk.elipses[0];
    assert!(sk.curve(e.maior).unwrap().construction && sk.curve(e.menor).unwrap().construction);
    assert!(sk.e_elipse_propria(e.curva));
}

#[test]
fn cota_de_sobra_abre_o_cartao_e_tirar_a_outra_resolve() {
    let mut al = ids();
    let mut s = SketchData::default();
    let (_, l) = s.add_rect(&mut al, [-40., -20.], [40., 20.], false);
    let certa = s.add_constraint(&mut al, Kind::Length(l[0], "80".into()));
    s.add_constraint(&mut al, Kind::Length(l[1], "40".into()));
    let nova = s.add_constraint(&mut al, Kind::Length(l[2], "90".into()));
    let mut b = Bancada::nova(s);
    b.edit().ver_conflito = true;
    b.quadro(vec![]);
    b.quadro(vec![]);
    let c = b.edit().conflito.clone().expect("cartão aberto");
    assert_eq!(c.nova, nova);
    assert!(c.sobram.contains(&certa), "{c:?}");
    assert!(c.contraria, "90 contra 80 não tem forma possível");
    // com o mesmo valor a cota só repete
    let mut igual = b.sk().clone();
    *igual.constraints.iter_mut().find(|c| c.id == nova).unwrap().kind.value_mut().unwrap() = "80".into();
    let r = crate::sketch_conflito_ui::Conflito::de(&igual, nova, None, &Default::default(), Pos2::ZERO).expect("sobra");
    assert!(!r.contraria && r.sobram.contains(&certa), "{r:?}");
    let mut sk = b.sk().clone();
    c.aplicar(&mut sk, crate::sketch_conflito_ui::Acao::Tirar(certa));
    let r = sk.solve(&Default::default(), &[]);
    assert!(r.converged && r.failing.is_empty(), "{r:?}");
    let q = caixa(&sk, &l);
    assert!((q[2] - q[0] - 90.).abs() < 1e-6, "a nova passa a comandar: {q:?}");
}

#[test]
fn quantidade_por_parametro_no_documento() {
    let (mut s, o, k) = furo();
    let mut al = ids();
    for _ in 0..50 {
        al();
    }
    let v: HashMap<String, f64> = [("n".to_string(), 6.)].into();
    s.add_padrao(&mut al, TipoPadrao::Circular { centro: o, angulo: "360".into() }, &[k], "n", &v).unwrap();
    let b = Bancada::nova(s);
    let sk = b.sk();
    assert_eq!(crate::sketch_padrao_ui::etiqueta(&sk.padroes[0], &v), "n = 6×");
}
