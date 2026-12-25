// SPDX-License-Identifier: LGPL-2.1-or-later
//! B578: a subárvore do sketch desenhada e clicada, e o domínio na cena, nas listas e nos comandos.

use super::*;
use crate::sketch_ui::Ent;
use fenkra_core::sketch::Curve;
use fenkra_core::{OriginPlane, PlaneRef, Sketch};
use std::collections::HashSet;

/// Dois contornos: quadrado de 40 e círculo de raio 18.
fn doc() -> (Document, Id, Vec<Id>, Id) {
    let mut d = Document::new("B578");
    let mut n = 10_000u64;
    let mut al = || {
        n += 1;
        Id(n)
    };
    let mut s = SketchData::default();
    let (_, l) = s.add_rect(&mut al, [-60., -20.], [-20., 20.], false);
    let c = s.add_point(&mut al, 30., 0.);
    let k = s.add_curve(&mut al, Curve::Circle { c, r: 18. }, false);
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: s }));
    (d, sk, l.to_vec(), k)
}

fn app() -> (App, std::sync::MutexGuard<'static, ()>) {
    let serie = crate::pmi_nota_cmd::tests::SERIE.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_var("FENKRA_DEMO_TESTE", "1");
    let ctx = egui::Context::default();
    let mut a = App::new(&eframe::CreationContext::_new_kittest(ctx));
    a.started = true;
    (a, serie)
}

#[test]
fn nomes_por_tipo_e_nome_proprio() {
    let (mut d, sk, l, k) = doc();
    let s = d.dados_do_sketch(sk).unwrap();
    assert_eq!((s.nome_curva(l[0]), s.nome_curva(l[3]), s.nome_curva(k)), ("Linha.1".into(), "Linha.4".into(), "Círculo.1".into()));
    d.rename_item(k, "Furo do eixo").unwrap();
    assert_eq!(d.nome_no_sketch(sk, k), format!("{} · Furo do eixo", d.name_of(sk)));
}

#[test]
fn agrupar_escolher_e_listar_o_dominio() {
    let (d, sk, l, k) = doc();
    let (mut a, _s) = app();
    a.load_doc_pub(d, None);
    a.acao_no_sketch(Acao::Agrupar { sketch: sk, curvas: l.clone() });
    let dom = a.open.doc.dados_do_sketch(sk).unwrap().dominios[0].id;
    assert_eq!(a.sel, Sel::Feature(dom));
    assert_eq!(a.renaming(), Some(dom), "o grupo novo já nasce com o nome aberto");
    let guias = crate::curvas_modelo::lista_de(&a.open.doc, None);
    assert!(guias.iter().any(|(n, c)| n.ends_with("Domínio.1") && matches!(c, fenkra_core::CurveRef::SketchCurve { curve, .. } if *curve == dom)));
    // sai uma curva, volta outra
    a.acao_no_sketch(Acao::Mudar { dominio: dom, curvas: vec![l[0]], tirar: true });
    a.acao_no_sketch(Acao::Mudar { dominio: dom, curvas: vec![k], tirar: false });
    let c = a.open.doc.dominio(dom).unwrap().1.curvas.clone();
    assert!(!c.contains(&l[0]) && c.contains(&k) && c.len() == 4);
}

#[test]
fn com_o_sketch_aberto_o_clique_entra_na_selecao_dele() {
    let (d, sk, l, k) = doc();
    let (mut a, _s) = app();
    a.load_doc_pub(d, None);
    crate::sketch_ui::begin(&mut a, sk);
    let escolhe = |a: &mut App, c, soma| a.acao_no_sketch(Acao::Escolher { sketch: sk, itens: vec![Ent::Cv(c)], soma });
    escolhe(&mut a, l[0], false);
    escolhe(&mut a, k, true);
    assert_eq!(a.sketch.as_ref().unwrap().sel, vec![Ent::Cv(l[0]), Ent::Cv(k)]);
    escolhe(&mut a, k, true);
    assert_eq!(a.sketch.as_ref().unwrap().sel, vec![Ent::Cv(l[0])], "Ctrl de novo tira");
}

#[test]
fn cena_acende_so_o_dominio_e_esconde_o_oculto() {
    let (mut d, sk, l, k) = doc();
    let dom = d.add_dominio(sk, &l).unwrap();
    let ents: Vec<(Id, bool, Vec<[f32; 3]>)> = l.iter().chain([&k]).map(|c| (*c, false, vec![])).collect();
    let r = Realce::novo(&d, sk, &HashSet::from([dom]), &ents);
    assert_eq!((r.acesas.len(), r.ocultas.len(), r.acesas.contains(&k)), (4, 0, false));
    d.dominio_visivel(dom, false);
    let r = Realce::novo(&d, sk, &HashSet::new(), &ents);
    assert_eq!((r.acesas.len(), r.ocultas.len()), (0, 4));
    assert!(Realce::novo(&d, sk, &HashSet::from([sk]), &ents[4..]).inteiro());
}

/// A subárvore se desenha com os três grupos e o clique na linha da curva vira a ação de escolher.
#[test]
fn a_subarvore_mostra_os_tres_grupos() {
    let (mut d, sk, l, _) = doc();
    d.add_dominio(sk, &l).unwrap();
    let (a, _s) = app();
    let ctx = egui::Context::default();
    let mut textos = String::new();
    let mut quadro = |evs: Vec<egui::Event>, t: f64, alvo: &str| {
        let mut acoes = vec![];
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400., 900.))), time: Some(t), events: evs, ..Default::default() };
        let mut onde = None;
        let mut saida = ctx.run_ui(raw, |ui| {
            let mut sel = None;
            nos(&a, ui, d.feature(sk).unwrap(), &mut sel, &mut acoes);
        });
        textos.clear();
        for s in &saida.shapes {
            if let egui::Shape::Text(t) = &s.shape {
                textos.push_str(t.galley.text());
                textos.push('\n');
                if t.galley.text().starts_with(alvo) {
                    onde = Some(t.pos + t.galley.size() / 2.);
                }
            }
        }
        saida.textures_delta.clear();
        (acoes, onde, textos.clone())
    };
    let geo = tr("Geometrias");
    quadro(vec![], 0., geo);
    let (_, onde, t) = quadro(vec![], 0.1, geo);
    for g in [tr("Geometrias"), tr("Restrições"), tr("Domínios"), "Domínio.1"] {
        assert!(t.contains(g), "falta '{g}' em:\n{t}");
    }
    // o grupo nasce fechado: um sketch aberto na árvore não a enche de curvas
    let linha = format!("{}.2", tr("Linha"));
    assert!(!t.contains(&linha), "{t}");
    let b = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let pos = onde.expect("grupo das geometrias");
    quadro(vec![egui::Event::PointerMoved(pos)], 0.2, geo);
    quadro(vec![b(pos, true)], 0.3, geo);
    quadro(vec![b(pos, false)], 0.4, geo);
    let (_, onde, _) = quadro(vec![], 1.5, &linha);
    let pos = onde.expect("linha da curva");
    quadro(vec![egui::Event::PointerMoved(pos)], 1.6, &linha);
    quadro(vec![b(pos, true)], 1.7, &linha);
    let (acoes, ..) = quadro(vec![b(pos, false)], 1.8, &linha);
    assert!(acoes.iter().any(|x| matches!(x, TreeAction::NoSketch(Acao::Escolher { itens, soma: false, .. }) if *itens == vec![Ent::Cv(l[1])])));
}

/// Excluir pela árvore, com o sketch fechado e aberto: a curva sai do domínio e as restrições dela vão
/// junto; a cota sai sozinha e devolve o grau de liberdade.
#[test]
fn excluir_curva_e_restricao_pela_arvore() {
    let (mut d, sk, l, k) = doc();
    let dom = d.add_dominio(sk, &l).unwrap();
    let mut n = 20_000u64;
    let cota = d.dados_do_sketch_mut(sk).unwrap().add_constraint(
        &mut || {
            n += 1;
            Id(n)
        },
        Kind::Diameter(k, "36".into()),
    );
    let (mut a, _s) = app();
    a.load_doc_pub(d, None);
    a.acao_no_sketch(Acao::Excluir { sketch: sk, itens: vec![Ent::Cv(l[0])] });
    let s = a.open.doc.dados_do_sketch(sk).unwrap();
    assert!(s.curve(l[0]).is_none() && s.dominio(dom).unwrap().curvas.len() == 3);
    assert!(!s.constraints.iter().any(|c| c.kind.refs().contains(&l[0])));
    crate::sketch_ui::begin(&mut a, sk);
    let antes = a.sketch.as_ref().unwrap().report.dof;
    a.sketch.as_mut().unwrap().sel = vec![Ent::Cs(cota)];
    a.acao_no_sketch(Acao::Excluir { sketch: sk, itens: vec![Ent::Cs(cota)] });
    let e = a.sketch.as_ref().unwrap();
    assert!(e.sel.is_empty());
    assert_eq!(e.report.dof, antes + 1, "o raio ficou livre");
}
