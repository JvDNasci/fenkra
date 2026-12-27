// SPDX-License-Identifier: LGPL-2.1-or-later
//! Peça da comparação de chapa: o que perdia para outro programa livre vira teste. Alívio de canto pelo
//! arco da dobra sem película e com poucas faces, canto fechado que planifica sem corte falso, furo de aba
//! que chega ao DXF e material unido a uma aba.

use super::*;
use std::f64::consts::PI;

fn s(x: &str) -> String {
    x.to_string()
}

fn ids(inicio: u64) -> impl FnMut() -> Id {
    let mut n = inicio;
    move || {
        n += 1;
        Id(n)
    }
}

/// Placa 100 x 50 x 2 (raio 2, K 0,44) com abas de 20 em x = 100 e em y = 50.
fn duas_abas() -> Document {
    let mut d = Document::new("chapa");
    d.sheet = Some(SheetParams { thickness: s("2"), radius: s("2"), k: s("0.44"), ..Default::default() });
    let mut data = SketchData::default();
    data.add_rect(&mut ids(6_100_000), [0., 0.], [100., 50.], false);
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    d.add_feature(FeatureKind::SmWall(SmWall { sketch: sk, reverse: false, offset: String::new(), mid: false, surface: None }));
    for e in [[100., 25., 2.], [50., 50., 2.]] {
        d.add_feature(FeatureKind::SmFlange(SmFlange { edge: e, length: s("20"), angle: s("90"), radius: None, off1: s("0"), off2: s("0"), flip: false, relief: None, relief_kind: 0, side: 0, miter: false, min_gap: true, edge_key: None }));
    }
    d
}

fn tudo_ok(d: &Document) -> RecomputeResult {
    let r = recompute(d);
    for f in &d.features {
        assert!(matches!(r.status[&f.id], Status::Ok | Status::Warning(_)), "{}: {:?}", f.name, r.status[&f.id]);
    }
    r
}

/// O alívio redondo no pé de duas abas é o mesmo recorte no plano e no arco: volume pela conta exata (a
/// película que as fatias deixavam aparece aqui) e um cilindro por dobra em vez de uma face por fatia.
#[test]
fn alivio_de_canto_segue_o_arco_sem_pelicula_nem_faces_de_sobra() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = duas_abas();
    tudo_ok(&d);
    let antes = final_shape(&d).expect("corpo").volume_preciso();
    d.add_feature(FeatureKind::SmCornerRelief(SmCornerRelief { at: [100., 50., 2.], size: s("5"), kind: 0 }));
    tudo_ok(&d);
    let ba = chapa::compensacao(2., 2., 90., 0.44).ba;
    let quarto = PI * 2.5 * 2.5 / 4.;
    let ro = ba / (PI / 2.);
    // um quarto do círculo na base e um quarto em cada zona de dobra, que o arco leva
    let tirado = quarto * 2. + 2. * quarto / ro * (16. - 4.) / 2.;
    let forma = final_shape(&d).expect("corpo");
    let medido = antes - forma.volume_preciso();
    assert!((medido - tirado).abs() < 2e-3, "tirou {medido}, esperado {tirado}");
    assert!(forma.is_valid(), "corpo inválido");
    assert!(forma.face_count() <= 24, "{} faces", forma.face_count());
}

/// Rasgo desenhado na planificada atravessando a zona da dobra: no dobrado sai pela conta exata.
#[test]
fn rasgo_na_dobra_sai_com_a_geometria_do_arco() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = duas_abas();
    let antes = tudo_ok(&d).bodies[0].mass.volume;
    let faces = final_shape(&d).expect("corpo").face_count();
    let ba = chapa::compensacao(2., 2., 90., 0.44).ba;
    let mut data = SketchData::default();
    data.add_rect(&mut ids(6_200_000), [95., 20.], [100. + ba + 5., 28.], false);
    let plano = PlaneRef::Datum(d.add_face_plane([0., 0., 2.], [1., 0., 0.], [0., 0., 1.], None));
    d.sheet.as_mut().unwrap().flat = true;
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: plano, data }));
    let c = d.add_feature(FeatureKind::SmCut(SmCut { sketch: sk, mode: 0, offset: String::new(), draft: String::new(), height: String::new(), flip: false, normal_face: false, passagem: None }));
    d.feature_mut(c).unwrap().flat_space = true;
    d.sheet.as_mut().unwrap().flat = false;
    let r = tudo_ok(&d);
    let tirado = 8. * 2. * 10. + 8. * PI / 4. * 12.;
    let medido = antes - r.bodies[0].mass.volume;
    assert!((medido - tirado).abs() < 1e-3, "tirou {medido}, esperado {tirado}");
    let forma = final_shape(&d).expect("corpo");
    // duas laterais planas inteiras (base, arco e parede no mesmo plano), duas pontas e os dois cilindros
    // da dobra, que o rasgo corta de um lado ao outro
    assert!(forma.is_valid() && forma.face_count() == faces + 6, "{} faces, eram {faces}", forma.face_count());
}

/// Retângulo extrudado num plano dado por origem, eixo x e normal.
fn extruda(d: &mut Document, o: V3, x: V3, n: V3, a: [f64; 2], b: [f64; 2], dist: &str, op: BoolOp, semente: u64) -> Id {
    let plano = PlaneRef::Datum(d.add_face_plane(o, x, n, None));
    let mut data = SketchData::default();
    data.add_rect(&mut ids(semente), a, b, false);
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: plano, data }));
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op, extent: Extent::Blind(s(dist.trim_start_matches('-'))), reverse: dist.starts_with('-'), taper: s("0"), thin: None, thin_side: 0, dir: None, ends: ExtrudeEnds::default() }))
}

fn ponto_3d(d: &mut Document, p: V3, dir: V3, diametro: &str) -> Id {
    d.add_feature(FeatureKind::Hole(Hole { sketch: Id(0), kind: HoleKind::Simples, diameter: s(diametro), depth: Extent::Blind(s("5")), thread: None, thread_modeled: false, left_hand: false, standard: None, points: vec![PointRef::Fixed(p)], dir: Some(AxisRef::Fixed { origin: p, dir }), reverse: false, tip: None, taper: s("0"), extra: Default::default() }))
}

fn segmentos(p: &planificada::Planificada) -> usize {
    p.contorno.len() + p.furos.len()
}

/// O canto fechado do próprio programa entra 0,01 mm na parede de propósito. Isso não é colisão: o DXF sai.
#[test]
fn canto_fechado_nativo_planifica_sem_acusar_sobreposicao() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = duas_abas();
    d.add_feature(FeatureKind::SmCornerClose(SmCornerClose { at: [100., 50., 2.], kind: 1, gap: s("0.5"), ratio: s("1"), narrow: false, propagate: false, invert: false, relief_kind: 1, relief_size: s("5") }));
    let p = planificada::planificar(&d).expect("planificada");
    assert!(p.valida(), "{:?}", p.problemas());
    assert_eq!(p.furos.len(), 0, "o canto fechado não abre furo na chapa: {:?}", p.furos);
}

/// Duas abas que só se encontram no plano continuam recusadas.
#[test]
fn colisao_que_so_existe_no_plano_continua_recusada() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = duas_abas();
    // prolonga a aba de x = 100 por 10 mm além do canto: dobrada passa ao lado da outra; no plano, não
    extruda(&mut d, [104., 0., 0.], [0., 1., 0.], [1., 0., 0.], [49., 4.], [90., 24.], "-2", BoolOp::Add, 6_300_000);
    extruda(&mut d, [0., 54., 0.], [-1., 0., 0.], [0., 1., 0.], [-140., 4.], [-99., 24.], "-2", BoolOp::Add, 6_310_000);
    let p = planificada::planificar(&d).expect("planificada");
    assert!(!p.sobreposicoes.is_empty(), "{:?}", p.problemas());
}

/// Furo de broca numa aba, feito na peça dobrada: aparece no plano como círculo de verdade, no lugar certo.
#[test]
fn furo_na_aba_chega_ao_plano_como_circulo() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = duas_abas();
    ponto_3d(&mut d, [104., 25., 14.], [-1., 0., 0.], "6");
    tudo_ok(&d);
    let p = planificada::planificar(&d).expect("planificada");
    assert!(p.valida(), "{:?}", p.problemas());
    let [planificada::Entidade::Circulo { centro, raio }] = p.furos.as_slice() else { panic!("furo no plano: {:?}", p.furos) };
    let ba = chapa::compensacao(2., 2., 90., 0.44).ba;
    // 14 de altura: 4 até o fim da dobra e 10 de parede
    assert!((raio - 3.).abs() < 1e-6 && (centro[0] - (100. + ba + 10.)).abs() < 1e-4 && (centro[1] - 25.).abs() < 1e-4, "{centro:?} r {raio}");
}

/// Furo que não acha a aba no plano é erro com o nome do furo, nunca um DXF sem ele.
#[test]
fn furo_que_nao_sai_no_plano_e_recusado_com_o_nome() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = duas_abas();
    // boca longe da aba: no dobrado o raio acha a parede, no plano o ponto não pertence a aba nenhuma
    let f = ponto_3d(&mut d, [160., 25., 14.], [-1., 0., 0.], "6");
    tudo_ok(&d);
    let p = planificada::planificar(&d).expect("planificada");
    assert!(p.furos.len() == 1 || p.ausentes.iter().any(|a| a.feature == f), "o furo sumiu calado: {:?}", p.problemas());
}

/// Orelha unida à ponta de uma aba (que termina 0,0001 mm antes da aresta): uma peça só, sem corte no meio.
#[test]
fn material_unido_a_ponta_da_aba_nao_deixa_corte_falso() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = duas_abas();
    let antes = planificada::planificar(&d).expect("planificada");
    // aba de x = 100: parede em x 102..104, z de 4 a 24, y de 0 a 50; a orelha cresce para y < 0
    extruda(&mut d, [104., 0., 0.], [0., 1., 0.], [1., 0., 0.], [-8., 8.], [8., 20.], "-2", BoolOp::Add, 6_400_000);
    let r = tudo_ok(&d);
    assert_eq!(r.bodies.len(), 1);
    let p = planificada::planificar(&d).expect("planificada");
    assert!(p.valida(), "{:?}", p.problemas());
    assert_eq!(p.lacos(), (1, 0), "{:?}", p.contorno);
    // contorno da aba com a orelha: perímetro maior em duas laterais de 8, sem ida e volta de 12 no meio
    let mais = p.comprimento_de_corte() - antes.comprimento_de_corte();
    assert!((mais - 16.).abs() < 0.01, "corte a mais: {mais}");
}

/// Corte numa orelha longe da aba: ou sai no plano, ou é recusado com o nome dele.
#[test]
fn corte_que_so_vale_num_estado_e_recusado_com_o_nome() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = duas_abas();
    extruda(&mut d, [104., 0., 0.], [0., 1., 0.], [1., 0., 0.], [-40., 8.], [8., 20.], "-2", BoolOp::Add, 6_600_000);
    let c = extruda(&mut d, [110., 0., 0.], [0., 1., 0.], [1., 0., 0.], [-30., 10.], [-22., 18.], "-20", BoolOp::Cut, 6_610_000);
    tudo_ok(&d);
    let p = planificada::planificar(&d).expect("planificada");
    assert!(p.furos.len() == 4 || p.ausentes.iter().any(|a| a.feature == c && !a.motivo.is_empty()), "sumiu calado: {:?} {:?}", p.furos, p.problemas());
}

/// Rasgo com pontas redondas e cantos arredondados saem em arcos, sem polilinha.
#[test]
fn rasgo_e_raio_saem_em_arcos() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = duas_abas();
    let plano = PlaneRef::Datum(d.add_face_plane([0., 0., 2.], [1., 0., 0.], [0., 0., 1.], None));
    let mut data = SketchData::default();
    let mut al = ids(6_500_000);
    let p: Vec<Id> = [[20., 21.], [40., 21.], [40., 29.], [20., 29.], [40., 25.], [20., 25.]].iter().map(|q| data.add_point(&mut al, q[0], q[1])).collect();
    data.add_curve(&mut al, fenkra_core::sketch::Curve::Line { a: p[0], b: p[1] }, false);
    data.add_curve(&mut al, fenkra_core::sketch::Curve::Arc { c: p[4], s: p[1], e: p[2] }, false);
    data.add_curve(&mut al, fenkra_core::sketch::Curve::Line { a: p[2], b: p[3] }, false);
    data.add_curve(&mut al, fenkra_core::sketch::Curve::Arc { c: p[5], s: p[3], e: p[0] }, false);
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: plano, data }));
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Cut, extent: Extent::Symmetric(s("10")), reverse: false, taper: s("0"), thin: None, thin_side: 0, dir: None, ends: ExtrudeEnds::default() }));
    d.add_feature(FeatureKind::Fillet(EdgeOp { edges: EdgeSel::Edges(vec![[0., 0., 1.]]), value: s("5"), mode: Default::default(), prop: Default::default(), keys: vec![], extra: Default::default() }));
    tudo_ok(&d);
    let p = planificada::planificar(&d).expect("planificada");
    assert!(p.valida(), "{:?}", p.problemas());
    let conta = |l: &[planificada::Entidade], arco: bool| l.iter().filter(|e| if arco { matches!(e, planificada::Entidade::Arco { .. }) } else { matches!(e, planificada::Entidade::Linha(..)) }).count();
    assert_eq!((conta(&p.furos, true), conta(&p.furos, false), p.furos.len()), (2, 2, 4), "{:?}", p.furos);
    assert_eq!(conta(&p.contorno, true), 1, "{:?}", p.contorno);
    assert!(segmentos(&p) <= 20 && !p.contorno.iter().any(|e| matches!(e, planificada::Entidade::Polilinha(..))), "{:?}", p.contorno);
}

/// Desenho e pacote de fábrica perguntam pela mesma peça muitas vezes: com a memória aberta, a segunda
/// pergunta não refaz comando nenhum, e a resposta é a mesma. Fora dela nada fica guardado.
#[test]
fn consultas_seguidas_dividem_o_mesmo_calculo() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = duas_abas();
    d.add_feature(FeatureKind::SmCornerRelief(SmCornerRelief { at: [100., 50., 2.], size: s("5"), kind: 0 }));
    let livre = final_shape(&d).expect("corpo").mass().volume;
    {
        let _memoria = lembrar_estrutura();
        let dobrada = recompute(&d).bodies[0].mass.volume;
        let plana = planificada::planificar(&d).expect("planificada").comprimento_de_corte();
        for _ in 0..2 {
            assert_eq!(recompute(&d).bodies[0].mass.volume, dobrada);
            assert_eq!(planificada::planificar(&d).expect("planificada").comprimento_de_corte(), plana);
            assert!((final_shape(&d).expect("corpo").mass().volume - livre).abs() < 1e-6);
        }
        let (refeitos, formas) = LEMBRANCA.with(|l| {
            let l = l.borrow();
            let l = l.as_ref().unwrap();
            (d.features.len() - l.cache.as_ref().unwrap().reused, l.formas.len())
        });
        assert_eq!((refeitos, formas), (0, 1));
        // a tabela de furos se enche com os comandos rodando: a forma guardada não pode deixá-la vazia
        let mut furada = d.clone();
        ponto_3d(&mut furada, [104., 25., 14.], [-1., 0., 0.], "6");
        final_shape(&furada).expect("corpo");
        assert_eq!(hole_table(&furada).len(), 1);
        // peça mudada não recebe a resposta da antiga
        let mut outra = d.clone();
        outra.sheet.as_mut().unwrap().thickness = s("3");
        assert!((final_shape(&outra).expect("corpo").mass().volume - livre).abs() > 1000.);
        assert!((recompute(&outra).bodies[0].mass.volume - dobrada).abs() > 1000.);
    }
    assert!(LEMBRANCA.with(|l| l.borrow().is_none()));
}
