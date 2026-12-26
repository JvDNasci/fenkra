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

/// ADR 0154: a imagem de exemplo entra com 200 × 150 mm e o meio na origem; os furos de baixo ficam em
/// (−60, −45) e (60, −45), a 120 mm um do outro.
#[test]
fn imagem_de_referencia_se_calibra_por_dois_cliques() {
    let mut b = Bancada::nova(SketchData::default());
    let id = b.edit().feature;
    crate::sketch_imagem_ui::demo(&mut b.app.open.doc, id);
    b.edit().imagem.calibra = Some(Default::default());
    b.quadro(vec![]);
    b.clique([-140., 0.]);
    let pontos = |b: &mut Bancada| b.edit().imagem.calibra.as_ref().map(|c| c.pontos.len());
    assert_eq!(pontos(&mut b), Some(0), "fora da imagem não conta");
    b.clique([-60., -45.]);
    b.clique([60., -45.]);
    assert_eq!(pontos(&mut b), Some(2));
    b.edit().imagem.calibra.as_mut().unwrap().texto = "240".into();
    b.quadro(vec![]);
    let enter = egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
    b.quadro(vec![enter]);
    // 120 mm viram 240: escala 2, largura de 200 para 400, com o primeiro furo parado
    let i = b.app.open.doc.imagem_sketch(id).unwrap().clone();
    assert!((i.largura - 400.).abs() < 0.5 && i.calibrada && i.travada, "{i:?}");
    // o furo está em u = 80/400 e v = 1 − 240/300
    let furo = i.ponto(0.2, 0.2);
    assert!((furo[0] + 60.).abs() < 0.1 && (furo[1] + 45.).abs() < 0.1, "{furo:?}");
    assert!(b.edit().imagem.calibra.is_none() && b.formas().is_empty() && b.edit().sel.is_empty(), "nada fica aceso nem vira desenho");
}

#[test]
fn imagem_de_referencia_anda_pela_alca_e_travada_fica_parada() {
    let mut b = Bancada::nova(SketchData::default());
    let id = b.edit().feature;
    crate::sketch_imagem_ui::demo(&mut b.app.open.doc, id);
    let antes = b.app.open.doc.clone();
    let arrasta = |b: &mut Bancada, de: [f64; 2], ate: [f64; 2]| {
        let (p, q) = (b.tela_de(de), b.tela_de(ate));
        let ev = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        b.quadro(vec![egui::Event::PointerMoved(p)]);
        b.quadro(vec![ev(p, true)]);
        b.quadro(vec![egui::Event::PointerMoved(p.lerp(q, 0.5))]);
        b.quadro(vec![egui::Event::PointerMoved(q)]);
        b.quadro(vec![ev(q, false)]);
        b.quadro(vec![]);
    };
    // o meio vai de (0, 0) para (20, 10): o canto sai de (−100, −75) para (−80, −65)
    arrasta(&mut b, [0., 0.], [20., 10.]);
    let i = b.app.open.doc.imagem_sketch(id).unwrap().clone();
    assert!((i.pos[0] + 80.).abs() < 0.1 && (i.pos[1] + 65.).abs() < 0.1 && i.largura == 200., "{i:?}");
    // desfazer e refazer trocam o documento inteiro: a imagem vai junto
    let mut h = crate::historico::Historico::new(0);
    let depois = b.app.open.doc.clone();
    h.registrar(antes.clone(), &depois);
    let (volta, _) = h.desfazer(depois.clone()).unwrap();
    assert_eq!(volta.imagem_sketch(id), antes.imagem_sketch(id));
    assert_eq!(h.refazer(volta).unwrap().0.imagem_sketch(id), depois.imagem_sketch(id));
    b.app.open.doc.imagem_sketch_mut(id).unwrap().travada = true;
    arrasta(&mut b, [20., 10.], [-30., 40.]);
    assert_eq!(b.app.open.doc.imagem_sketch(id).unwrap().pos, i.pos);
    // Esc desiste da medida sem sair do sketch
    b.edit().imagem.calibra = Some(Default::default());
    assert!(b.edit().cancel() && b.edit().imagem.calibra.is_none());
}

/// Dividir: a linha num clique; o círculo em dois, e o Esc desiste do primeiro.
#[test]
fn dividir_pelo_clique() {
    let (mut sk, mut al) = (SketchData::default(), ids());
    let l = linha(&mut sk, &mut al, [-50., -20.], [50., -20.]);
    let c = sk.add_point(&mut al, 25., 25.);
    let k = sk.add_curve(&mut al, Curve::Circle { c, r: 15. }, false);
    let mut b = Bancada::nova(sk);
    b.ferramenta(Tool::Split, true);
    b.clique([-20., -20.]);
    assert_eq!(b.formas().len(), 3);
    let [a, n] = pontas(b.sk(), l);
    assert!((a[0] + 50.).abs() < 1e-6 && (n[0] + 20.).abs() < 0.5 && (n[1] + 20.).abs() < 1e-6, "{n:?}");
    b.clique([40., 25.]);
    assert!(b.edit().divide.is_some() && b.formas().len() == 3, "o círculo espera o segundo corte");
    assert!(b.edit().cancel() && b.edit().divide.is_none() && b.edit().tool == Tool::Split);
    b.clique([40., 25.]);
    b.clique([10., 25.]);
    assert_eq!(b.formas().len(), 4);
    assert!(matches!(b.sk().curve(k).unwrap().geom, Curve::Arc { .. }));
    let r = b.edit().report.clone();
    assert!(r.converged && r.redundant == 0, "{r:?}");
    assert!(b.edit().sel.is_empty() && b.edit().divide.is_none(), "nada fica aceso");
}

/// B102: o valor digitado na cota vai para a configuração "Longa"; o valor base continua 100.
#[test]
fn cota_vira_configuracao_pelo_campo() {
    let (mut sk, mut al) = (SketchData::default(), ids());
    let l = linha(&mut sk, &mut al, [-50., -20.], [50., -20.]);
    let cota = sk.add_constraint(&mut al, Kind::Length(l, "100".into()));
    let mut b = Bancada::nova(sk);
    let antes = b.app.open.doc.clone();
    b.edit().dim_edit = Some((cota, "60".into(), false));
    b.edit().dim_config = Some(crate::cota_config::ConfigDaCota::nova(cota));
    b.quadro(vec![]);
    let enter = || egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
    b.quadro(vec![enter()]);
    assert!(b.edit().dim_edit.is_some() && b.app.open.doc.tabela.vazia(), "sem nome, nada acontece");
    b.edit().dim_config.as_mut().unwrap().nome = "Longa".into();
    b.quadro(vec![enter()]);
    b.quadro(vec![]);
    let d = b.app.open.doc.clone();
    assert_eq!((d.tabela.ativa.as_str(), d.tabela.linhas[0].celulas[0].as_str()), ("Longa", "60"));
    assert!((d.params[0].expr.as_str(), b.edit().dim_edit.is_none()) == ("100", true));
    let [p, q] = pontas(b.sk(), l);
    assert!(((q[0] - p[0]).hypot(q[1] - p[1]) - 60.).abs() < 1e-6, "o esboço mostra a configuração ativa");
    // desfazer e refazer trocam o documento inteiro
    let mut h = crate::historico::Historico::new(0);
    h.registrar(antes, &d);
    let (volta, _) = h.desfazer(d.clone()).unwrap();
    assert!(volta.tabela.vazia() && volta.params.is_empty());
    assert_eq!(h.refazer(volta).unwrap().0.tabela, d.tabela);
}
