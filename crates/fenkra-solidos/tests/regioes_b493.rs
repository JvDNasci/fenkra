// SPDX-License-Identifier: LGPL-2.1-or-later
//! B493: extrusão por regiões escolhidas do esboço.
//!
//! Conta de base: retângulo de 40 x 20 (área 800) e círculo de raio 10 centrado no canto (40, 20).
//! Comum = um quarto de círculo = π·10²/4 = 78,5398; resto do retângulo = 800 − 78,5398 = 721,4602;
//! resto do círculo = π·10² − 78,5398 = 235,6194. Com altura 10, volume = área × 10.

mod common;

use common::*;
use fenkra_core::*;
use fenkra_solidos::{recompute, RecomputeResult, Status};
use std::f64::consts::PI;

const XY: PlaneRef = PlaneRef::Origin(OriginPlane::XY);
const QUARTO: f64 = PI * 25.;

fn esboco(d: &mut Document, circulo: ([f64; 2], f64)) -> Id {
    let mut data = SketchData::default();
    let mut al = || d.alloc();
    data.add_rect(&mut al, [0., 0.], [40., 20.], false);
    let c = data.add_point(&mut al, circulo.0[0], circulo.0[1]);
    data.add_curve(&mut al, fenkra_core::sketch::Curve::Circle { c, r: circulo.1 }, false);
    d.add_feature(FeatureKind::Sketch(Sketch { plane: XY, data }))
}

fn extrusao(sketch: Id, regioes: Vec<RegiaoEsboco>) -> FeatureKind {
    let ends = ExtrudeEnds { regioes, ..Default::default() };
    FeatureKind::Extrude(Extrude { sketch, op: BoolOp::Add, extent: Extent::Blind("10".into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends })
}

fn por_ponto(p: [f64; 2]) -> RegiaoEsboco {
    RegiaoEsboco { ponto: p, curvas: vec![] }
}

fn volume(d: &Document, id: Id) -> f64 {
    let r = recompute(d);
    assert_eq!(r.status[&id], Status::Ok, "{:?}", r.status[&id]);
    volume_total(&r)
}

fn regioes_de(r: &RecomputeResult, sk: Id) -> Vec<(f64, RegiaoEsboco)> {
    r.sketches.iter().find(|s| s.feature == sk).unwrap().regioes.iter().map(|g| (g.area, g.id.clone())).collect()
}

#[test]
fn b493_circulo_e_retangulo_extrudam_so_a_intersecao_depois_so_o_resto() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("regiões");
    let sk = esboco(&mut d, ([40., 20.], 10.));
    let id = d.add_feature(extrusao(sk, vec![]));
    let lista = regioes_de(&recompute(&d), sk);
    assert_eq!(lista.len(), 3, "{lista:?}");
    let achar = |area: f64| lista.iter().find(|(a, _)| (a - area).abs() < 0.2).map(|x| x.1.clone()).unwrap_or_else(|| panic!("sem região de área {area}: {lista:?}"));
    let (comum, retangulo, circulo) = (achar(QUARTO), achar(800. - QUARTO), achar(PI * 100. - QUARTO));
    let com = |d: &mut Document, r: Vec<RegiaoEsboco>| {
        d.feature_mut(id).unwrap().kind = extrusao(sk, r);
        volume(d, id)
    };
    for (nome, escolha, area) in [
        ("interseção", vec![comum.clone()], QUARTO),
        ("resto do retângulo", vec![retangulo.clone()], 800. - QUARTO),
        ("resto do círculo", vec![circulo.clone()], PI * 100. - QUARTO),
        ("os dois restos", vec![retangulo.clone(), circulo.clone()], 800. + PI * 100. - 2. * QUARTO),
        ("tudo", vec![comum, retangulo, circulo], 800. + PI * 100. - QUARTO),
    ] {
        let v = com(&mut d, escolha);
        assert!((v - area * 10.).abs() < 1e-3, "{nome}: {v} != {}", area * 10.);
    }
    // só o ponto (linha de comando): dentro do quarto de círculo que está no retângulo
    let v = com(&mut d, vec![por_ponto([37., 17.])]);
    assert!((v - QUARTO * 10.).abs() < 1e-3, "{v}");
}

#[test]
fn b493_o_mesmo_esboco_serve_a_duas_extrusoes() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("duas");
    let sk = esboco(&mut d, ([40., 20.], 10.));
    d.add_feature(extrusao(sk, vec![por_ponto([37., 17.])]));
    let b = d.add_feature(extrusao(sk, vec![por_ponto([5., 5.])]));
    // as duas somam o retângulo inteiro: 800 × 10
    let v = volume(&d, b);
    assert!((v - 8000.).abs() < 1e-3, "{v}");
}

#[test]
fn b493_a_escolha_segue_a_regiao_quando_o_esboco_muda() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("muda");
    let sk = esboco(&mut d, ([40., 20.], 10.));
    let id = d.add_feature(extrusao(sk, vec![]));
    let lista = regioes_de(&recompute(&d), sk);
    let comum = lista.iter().find(|(a, _)| (a - QUARTO).abs() < 0.2).unwrap().1.clone();
    d.feature_mut(id).unwrap().kind = extrusao(sk, vec![comum]);
    // o raio passa a 4: o ponto gravado pode ficar de fora, mas as curvas são as mesmas. π·4²/4 × 10
    if let FeatureKind::Sketch(s) = &mut d.feature_mut(sk).unwrap().kind {
        for c in &mut s.data.curves {
            if let fenkra_core::sketch::Curve::Circle { r, .. } = &mut c.geom {
                *r = 4.;
            }
        }
    }
    let v = volume(&d, id);
    assert!((v - PI * 4. * 10.).abs() < 1e-3, "{v}");
}

#[test]
fn b493_regiao_que_sumiu_da_erro_claro() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("sumiu");
    let sk = esboco(&mut d, ([40., 20.], 10.));
    let id = d.add_feature(extrusao(sk, vec![por_ponto([200., 200.])]));
    let r = recompute(&d);
    match &r.status[&id] {
        Status::Error(m) => assert!(m.contains("não existe mais"), "{m}"),
        x => panic!("{x:?}"),
    }
    assert!(r.bodies.iter().all(|b| b.mass.volume.abs() < 1e-9));
}

#[test]
fn b493_contorno_encaixado_sem_escolha_continua_virando_furo() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("furo");
    let sk = esboco(&mut d, ([10., 10.], 5.));
    let id = d.add_feature(extrusao(sk, vec![]));
    // como antes: (800 − π·25) × 10; escolhendo o disco, π·25 × 10
    assert!((volume(&d, id) - (800. - PI * 25.) * 10.).abs() < 1e-3);
    d.feature_mut(id).unwrap().kind = extrusao(sk, vec![por_ponto([10., 10.])]);
    assert!((volume(&d, id) - PI * 25. * 10.).abs() < 1e-3);
}

#[test]
fn b493_arquivo_antigo_nao_ganha_campo() {
    let e = ExtrudeEnds::default();
    assert!(!serde_json::to_string(&e).unwrap().contains("regioes"));
}

/// B493 com B578: o domínio com contornos que se cruzam oferece as regiões dele, e a extrusão usa uma.
#[test]
fn b493_regiao_dentro_de_um_dominio() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("domínio");
    let sk = esboco(&mut d, ([40., 20.], 10.));
    let FeatureKind::Sketch(s) = &d.feature(sk).unwrap().kind else { unreachable!() };
    let curvas: Vec<Id> = s.data.curves.iter().map(|c| c.id).collect();
    let dom = d.add_dominio(sk, &curvas).unwrap();
    let lista: Vec<_> = recompute(&d).perfil(dom).unwrap().regioes.iter().map(|g| (g.area, g.id.clone())).collect();
    assert_eq!(lista.len(), 3, "{lista:?}");
    let comum = lista.iter().find(|(a, _)| (a - QUARTO).abs() < 0.2).unwrap().1.clone();
    let id = d.add_feature(extrusao(dom, vec![comum]));
    let v = volume(&d, id);
    assert!((v - QUARTO * 10.).abs() < 1e-3, "{v}");
}

/// Chapa de 31 contornos (30 furos afastados): 30 círculos e o resto da chapa, com a conta certa.
#[test]
fn b493_muitos_furos_afastados() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("chapa furada");
    let mut data = SketchData::default();
    let mut al = || d.alloc();
    data.add_rect(&mut al, [0., 0.], [120., 100.], false);
    for i in 0..6 {
        for j in 0..5 {
            let c = data.add_point(&mut al, 10. + 20. * i as f64, 10. + 20. * j as f64);
            data.add_curve(&mut al, fenkra_core::sketch::Curve::Circle { c, r: 5. }, false);
        }
    }
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: XY, data }));
    let lista = regioes_de(&recompute(&d), sk);
    assert_eq!(lista.len(), 31);
    let total: f64 = lista.iter().map(|x| x.0).sum();
    assert!((total - 12000.).abs() < 1e-3, "{total}");
}

#[test]
fn revolucao_usa_so_a_regiao_escolhida() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("revolução por região");
    let sk = esboco(&mut d, ([40., 20.], 10.));
    // o ponto (36, 16) está no quarto de círculo comum ao retângulo e ao círculo
    let id = d.add_feature(FeatureKind::Revolve(Revolve { end: None, sketch: sk, axis: AxisRef::Origin(OriginAxis::Y), angle: "360".into(), symmetric: false, op: BoolOp::Add, thin: None, thin_side: 0, angle2: None, regioes: vec![por_ponto([36., 16.])] }));
    // Pappus: área 25π vezes o caminho do centroide, que fica a 40 − 4·10/(3π) do eixo Y
    let esperado = QUARTO * 2. * PI * (40. - 40. / (3. * PI));
    let v = volume(&d, id);
    assert!((v - esperado).abs() < 1e-3, "{v} != {esperado}");
}

/// Corta o canto (0, 0) do retângulo em 5 por 5, com uma linha nova entre as duas do canto.
fn corta_o_canto(d: &mut Document, sk: Id) {
    let ids = [d.alloc(), d.alloc(), d.alloc()];
    let FeatureKind::Sketch(s) = &mut d.feature_mut(sk).unwrap().kind else { panic!("sketch") };
    let mut livres = ids.into_iter();
    let mut al = || livres.next().unwrap();
    let (x, y) = (s.data.add_point(&mut al, 5., 0.), s.data.add_point(&mut al, 0., 5.));
    let origem = s.data.points[0].id;
    for c in &mut s.data.curves {
        if let fenkra_core::sketch::Curve::Line { a, b } = &mut c.geom {
            // o retângulo dá a volta: a primeira linha sai do canto e a última chega nele
            if *a == origem {
                *a = x;
            } else if *b == origem {
                *b = y;
            }
        }
    }
    s.data.add_curve(&mut al, fenkra_core::sketch::Curve::Line { a: y, b: x }, false);
}

#[test]
fn b493_a_escolha_sobrevive_ao_canto_cortado() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("canto");
    let sk = esboco(&mut d, ([40., 20.], 10.));
    let id = d.add_feature(extrusao(sk, vec![]));
    let lista = regioes_de(&recompute(&d), sk);
    let resto = lista.iter().find(|(a, _)| (a - (800. - QUARTO)).abs() < 0.2).unwrap().1.clone();
    d.feature_mut(id).unwrap().kind = extrusao(sk, vec![resto]);
    corta_o_canto(&mut d, sk);
    // o resto do retângulo perde o triângulo de 5 por 5: (800 − 78,5398 − 12,5) × 10
    let v = volume(&d, id);
    assert!((v - (800. - QUARTO - 12.5) * 10.).abs() < 1e-3, "{v}");
}

#[test]
fn b493_apagar_o_circulo_nao_troca_a_intersecao_pelo_retangulo() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("apagado");
    let sk = esboco(&mut d, ([40., 20.], 10.));
    let id = d.add_feature(extrusao(sk, vec![]));
    let lista = regioes_de(&recompute(&d), sk);
    let comum = lista.iter().find(|(a, _)| (a - QUARTO).abs() < 0.2).unwrap().1.clone();
    d.feature_mut(id).unwrap().kind = extrusao(sk, vec![comum]);
    if let FeatureKind::Sketch(s) = &mut d.feature_mut(sk).unwrap().kind {
        let k = s.data.curves.iter().find(|c| matches!(c.geom, fenkra_core::sketch::Curve::Circle { .. })).unwrap().id;
        s.data.remove_curve(k);
    }
    assert!(matches!(&recompute(&d).status[&id], Status::Error(m) if m.contains("não existe mais")));
}

#[test]
fn b493_salvar_e_abrir_guarda_a_escolha() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("salvo");
    let sk = esboco(&mut d, ([40., 20.], 10.));
    let id = d.add_feature(extrusao(sk, vec![]));
    let lista = regioes_de(&recompute(&d), sk);
    let comum = lista.iter().find(|(a, _)| (a - QUARTO).abs() < 0.2).unwrap().1.clone();
    d.feature_mut(id).unwrap().kind = extrusao(sk, vec![comum]);
    let volta = Document::from_json(&d.to_json()).unwrap();
    let v = volume(&volta, id);
    assert!((v - QUARTO * 10.).abs() < 1e-3, "{v}");
}
