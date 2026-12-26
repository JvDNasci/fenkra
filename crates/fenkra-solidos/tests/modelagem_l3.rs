// SPDX-License-Identifier: LGPL-2.1-or-later
//! Leva 3 de modelagem: padrão ao longo de curva, término da revolução, curvas por arquivo e combinada,
//! substituir face e parâmetro medido. Cada valor esperado sai da conta escrita no comentário do teste.

mod common;

use common::*;
use fenkra_core::sketch::Curve;
use fenkra_core::*;
use fenkra_solidos::{final_shape, recompute, RecomputeResult, Status};

fn s(x: &str) -> String {
    x.into()
}

const XY: PlaneRef = PlaneRef::Origin(OriginPlane::XY);

fn ok(d: &Document, r: &RecomputeResult, id: Id) {
    assert!(matches!(r.status[&id], Status::Ok), "{}: {:?}", d.name_of(id), r.status[&id]);
}

fn erro(r: &RecomputeResult, id: Id) -> String {
    match &r.status[&id] {
        Status::Error(m) => m.clone(),
        outro => panic!("esperava erro, veio {outro:?}"),
    }
}

fn volume(r: &RecomputeResult) -> f64 {
    r.bodies.iter().map(|b| b.mass.volume).sum()
}

/// Caixa envolvente dos corpos, pela malha.
fn caixa(r: &RecomputeResult) -> ([f64; 3], [f64; 3]) {
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in r.bodies.iter().flat_map(|b| b.mesh.positions.chunks_exact(3)) {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i] as f64);
            hi[i] = hi[i].max(p[i] as f64);
        }
    }
    (lo, hi)
}

fn perto(a: [f64; 3], b: [f64; 3], tol: f64) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < tol)
}

/// Salvar, abrir e desfazer (voltar ao documento de antes): mesmo documento e mesmo volume.
fn salva_e_abre(d: &Document) {
    let volta = Document::from_json(&d.to_json()).expect("reabre");
    assert_eq!(&volta, d);
    let (a, b) = (volume(&recompute(d)), volume(&recompute(&volta)));
    assert!((a - b).abs() < 1e-6 * a.max(1.), "{a} e {b}");
}

// ------------------------------------------------------------------ término da revolução e da ranhura

/// Perfil de 10 × 10 no plano XZ, de raio 20 a 30 e z de 5 a 15: uma volta em Z tem π·(900 − 400)·10 mm³.
fn giro(d: &mut Document, op: BoolOp, angulo: &str, end: Option<RevolveEnd>) -> Id {
    let sk = sk_rect(d, PlaneRef::Origin(OriginPlane::XZ), [20., 5.], [30., 15.]);
    d.add_feature(FeatureKind::Revolve(Revolve { end, sketch: sk, axis: AxisRef::Origin(OriginAxis::Z), angle: s(angulo), symmetric: false, op, thin: None, thin_side: 0, angle2: None, regioes: vec![] }))
}

fn termina(d: &mut Document, id: Id, fim: Option<RevolveEnd>, angulo: &str) {
    match &mut d.feature_mut(id).unwrap().kind {
        FeatureKind::Revolve(r) => (r.end, r.angle) = (fim, s(angulo)),
        x => panic!("{x:?}"),
    }
}

const VOLTA: f64 = std::f64::consts::PI * 5000.;

#[test]
fn revolucao_ate_o_vertice_segue_o_sentido() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("revolução até o vértice");
    let v = Some(RevolveEnd::Vertex(PointRef::Fixed([0., 50., 0.])));
    let g = giro(&mut d, BoolOp::Add, "360", v.clone());
    // do plano XZ até o ponto em +Y são 90°: um quarto de volta
    let r = recompute(&d);
    ok(&d, &r, g);
    assert!((volume(&r) - VOLTA / 4.).abs() < 0.5, "{}", volume(&r));
    let (lo, hi) = caixa(&r);
    assert!(perto(lo, [0., 0., 5.], 0.05) && perto(hi, [30., 30., 15.], 0.05), "{lo:?} {hi:?}");
    salva_e_abre(&d);
    // pelo outro sentido são 270°
    termina(&mut d, g, v, "-360");
    let r = recompute(&d);
    ok(&d, &r, g);
    assert!((volume(&r) - VOLTA * 0.75).abs() < 0.5, "{}", volume(&r));
    // ponto no eixo não define ângulo
    termina(&mut d, g, Some(RevolveEnd::Vertex(PointRef::Origin)), "360");
    assert!(erro(&recompute(&d), g).contains("no eixo"));
}

#[test]
fn revolucao_ate_a_face_e_ate_o_proximo() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("revolução até a parede");
    // bloco de 10 × 30 × 20 com a face x = 0 em cima do meio plano de 90°, maior que o perfil
    let sk = sk_rect(&mut d, XY, [-10., 10.], [0., 40.]);
    d.add_feature(ext(sk, BoolOp::Add, "20"));
    let face = SurfRef::Face { point: [0., 25., 10.], normal: [1., 0., 0.], owner: None, key: None };
    let g = giro(&mut d, BoolOp::Add, "360", Some(RevolveEnd::Face(face)));
    for fim in [RevolveEnd::Face(face), RevolveEnd::Next, RevolveEnd::Face(SurfRef::Plane(PlaneRef::Origin(OriginPlane::YZ)))] {
        termina(&mut d, g, Some(fim.clone()), "360");
        let r = recompute(&d);
        ok(&d, &r, g);
        assert!((volume(&r) - 6000. - VOLTA / 4.).abs() < 0.5, "{fim:?}: {}", volume(&r));
        assert_eq!(r.bodies.len(), 1);
    }
    // sem corpo no caminho, "até o próximo" avisa
    let mut d = Document::new("sem parede");
    let g = giro(&mut d, BoolOp::Add, "360", Some(RevolveEnd::Next));
    assert!(erro(&recompute(&d), g).contains("precisa de um corpo"));
}

#[test]
fn ranhura_ate_o_plano_corta_um_quarto() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("ranhura até o plano");
    // bloco de 100 × 100 × 20 centrado na origem: a ranhura inteira fica dentro dele
    let sk = sk_rect(&mut d, XY, [-50., -50.], [50., 50.]);
    d.add_feature(ext(sk, BoolOp::Add, "20"));
    let g = giro(&mut d, BoolOp::Cut, "360", Some(RevolveEnd::Face(SurfRef::Plane(PlaneRef::Origin(OriginPlane::YZ)))));
    let r = recompute(&d);
    ok(&d, &r, g);
    assert!((volume(&r) - 200_000. + VOLTA / 4.).abs() < 0.5, "{}", volume(&r));
    // dois lados não combinam com esse término: erro, e não um lado ignorado
    match &mut d.feature_mut(g).unwrap().kind {
        FeatureKind::Revolve(r) => r.symmetric = true,
        x => panic!("{x:?}"),
    }
    assert!(erro(&recompute(&d), g).contains("simétrico"));
}

// ------------------------------------------------------------------ substituir face

/// Bloco de 40 x 30 x 20 (24.000 mm³), com o topo em z = 20.
fn bloco_do_topo(d: &mut Document) {
    let sk = sk_rect(d, XY, [-20., -15.], [20., 15.]);
    d.add_feature(ext(sk, BoolOp::Add, "20"));
}

fn substitui(d: &mut Document, face: [f64; 3], alvo: SurfRef, folga: &str) -> Id {
    let mut e = DirectEdit::novo(OpDireta::Substituir);
    (e.faces, e.alvo, e.value) = (vec![face], Some(alvo), s(folga));
    d.add_feature(FeatureKind::DirectEdit(e))
}

/// Plano z = `meio` + x/4.
fn plano_inclinado(d: &mut Document, meio: f64) -> SurfRef {
    let p = |x: f64, y: f64| PointRef::Fixed([x, y, meio + x / 4.]);
    SurfRef::Plane(PlaneRef::Datum(d.add_geometry(RefKind::PlaneThreePoints { a: p(-20., 0.), b: p(20., 0.), c: p(0., 10.) })))
}

/// Telha de raio 50 com o eixo em z = -20 (topo em z = 30), de y = `y0` a y = `y0` + `comprimento`.
fn telha(d: &mut Document, y0: f64, comprimento: &str) -> SurfRef {
    let c = d.add_geometry(RefKind::Circle3 { a: PointRef::Fixed([-30., y0, 20.]), b: PointRef::Fixed([0., y0, 30.]), c: PointRef::Fixed([30., y0, 20.]), full: false });
    SurfRef::Ref(d.add_geometry(RefKind::SurfExtrude { curve: CurveRef::Ref(c), dir: AxisRef::Origin(OriginAxis::Y), length: s(comprimento), length2: s("0"), until: None, until2: None, mais: vec![] }))
}

#[test]
fn substituir_face_por_plano_cresce_recua_e_faz_os_dois() {
    if !kernel_disponivel() {
        return;
    }
    // a altura média do plano é a do meio: volume = 40 · 30 · meio; a ponta alta fica 5 mm acima dele
    for (meio, folga, volume_certo, topo) in [(30., "0", 36_000., 35.), (20., "0", 24_000., 25.), (10., "0", 12_000., 15.), (30., "-4", 31_200., 31.)] {
        let mut d = Document::new("substituir face");
        bloco_do_topo(&mut d);
        let alvo = plano_inclinado(&mut d, meio);
        let id = substitui(&mut d, [0., 0., 20.], alvo, folga);
        let r = recompute(&d);
        ok(&d, &r, id);
        assert!((volume(&r) - volume_certo).abs() < 0.5, "meio {meio}, folga {folga}: {}", volume(&r));
        assert!((caixa(&r).1[2] - topo).abs() < 0.01, "{:?}", caixa(&r));
        // continua um bloco de seis faces
        assert_eq!(final_shape(&d).unwrap().face_count(), 6);
        salva_e_abre(&d);
    }
}

#[test]
fn substituir_face_por_superficie_curva() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("topo curvo");
    bloco_do_topo(&mut d);
    let alvo = telha(&mut d, -20., "40");
    let id = substitui(&mut d, [0., 0., 20.], alvo, "0");
    let r = recompute(&d);
    ok(&d, &r, id);
    // 30 · ∫ (√(2500 − x²) − 20) dx de −20 a 20, com ∫√(R² − x²) = a·√(R² − a²) + R²·asen(a/R)
    let certo = 30. * (20. * 2100f64.sqrt() + 2500. * 0.4f64.asin() - 800.);
    assert!((volume(&r) - certo).abs() < 1., "{} e {certo}", volume(&r));
    assert!((caixa(&r).1[2] - 30.).abs() < 0.05);
    // a telha que só cobre metade do topo não serve de tampa
    let mut d = Document::new("telha curta");
    bloco_do_topo(&mut d);
    let alvo = telha(&mut d, 0., "20");
    let id = substitui(&mut d, [0., 0., 20.], alvo, "0");
    assert!(erro(&recompute(&d), id).contains("cobr"));
}

#[test]
fn substituir_face_nao_corta_a_torre_ao_lado() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("degrau");
    bloco_do_topo(&mut d);
    // torre de 20 x 30 até z = 40 sobre a metade x < 0
    let sk = sk_rect(&mut d, XY, [-20., -15.], [0., 15.]);
    d.add_feature(ext(sk, BoolOp::Add, "40"));
    let alvo = SurfRef::Plane(PlaneRef::Datum(d.add_offset_plane(XY, "30")));
    let id = substitui(&mut d, [10., 0., 20.], alvo, "0");
    let r = recompute(&d);
    ok(&d, &r, id);
    // 24.000 + 12.000 da torre + 20 · 30 · 10 do degrau que subiu
    assert!((volume(&r) - 42_000.).abs() < 0.5, "{}", volume(&r));
    assert!((caixa(&r).1[2] - 40.).abs() < 0.01);
}

// ------------------------------------------------------------------ curva combinada

fn so_curva(d: &Document, sk: Id) -> CurveRef {
    match &d.feature(sk).unwrap().kind {
        FeatureKind::Sketch(s) => CurveRef::SketchCurve { sketch: sk, curve: s.data.curves[0].id },
        x => panic!("{x:?}"),
    }
}

fn sk_reta(d: &mut Document, plane: PlaneRef, a: [f64; 2], b: [f64; 2]) -> Id {
    let mut data = SketchData::default();
    let mut al = || d.alloc();
    let (p, q) = (data.add_point(&mut al, a[0], a[1]), data.add_point(&mut al, b[0], b[1]));
    data.add_curve(&mut al, Curve::Line { a: p, b: q }, false);
    d.add_feature(FeatureKind::Sketch(Sketch { plane, data }))
}

#[test]
fn curva_combinada_tem_as_duas_vistas() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("curva combinada");
    // de cima, círculo de raio 30; de frente, a reta z = x/2: a curva é a elipse do cilindro cortado pelo plano
    let c = sk_circulos(&mut d, XY, &[([0., 0.], 30.)]);
    let l = sk_reta(&mut d, PlaneRef::Origin(OriginPlane::XZ), [-40., -20.], [40., 20.]);
    let (a, b) = (so_curva(&d, c), so_curva(&d, l));
    let id = d.add_geometry(RefKind::CurveCombine { a: a.clone(), b, which: 0, near: None });
    let r = recompute(&d);
    ok(&d, &r, id);
    let pts = &r.curves.iter().find(|x| x.id == id).unwrap().pts;
    for p in pts {
        assert!((p[0].hypot(p[1]) - 30.).abs() < 1e-3 && (p[2] - p[0] / 2.).abs() < 1e-3, "{p:?}");
    }
    // vai de x = -30 a 30, então z de -15 a 15
    let z = pts.iter().map(|p| p[2]).fold(f64::MIN, f64::max);
    assert!((z - 15.).abs() < 0.05, "{z}");
    assert_eq!(Document::from_json(&d.to_json()).expect("reabre"), d);
    // a mesma vista duas vezes não define curva
    let par = sk_circulos(&mut d, XY, &[([5., 0.], 30.)]);
    let b = so_curva(&d, par);
    let ruim = d.add_geometry(RefKind::CurveCombine { a: a.clone(), b, which: 0, near: None });
    // e curvas que não cobrem o mesmo trecho não se encontram
    let longe = sk_reta(&mut d, PlaneRef::Origin(OriginPlane::XZ), [50., 0.], [90., 10.]);
    let b = so_curva(&d, longe);
    let fora = d.add_geometry(RefKind::CurveCombine { a, b, which: 0, near: None });
    let r = recompute(&d);
    assert!(erro(&r, ruim).contains("planos paralelos"));
    assert!(erro(&r, fora).contains("não se encontram"), "{}", erro(&r, fora));
}

// ------------------------------------------------------------------ padrão ao longo de curva

/// Bloco de 20 × 6 × 5 com o centro em (50, 0).
fn bloco(d: &mut Document) -> Id {
    let sk = sk_rect(d, XY, [40., -3.], [60., 3.]);
    d.add_feature(ext(sk, BoolOp::Add, "5"))
}

fn padrao(curve: CurveRef, count: &str, spacing: Option<&str>, follow: bool, reverse: bool, fonte: Id) -> FeatureKind {
    let kind = PatternKind::Curve { curve, count: s(count), spacing: s(spacing.unwrap_or("0")), equal: spacing.is_none(), follow, reverse };
    FeatureKind::Pattern(Pattern { kind, sources: vec![fonte], skip: vec![] })
}

fn muda(d: &mut Document, id: Id, f: impl FnOnce(&mut Pattern)) {
    match &mut d.feature_mut(id).unwrap().kind {
        FeatureKind::Pattern(p) => f(p),
        x => panic!("{x:?}"),
    }
}

/// Círculo de raio 50 que começa em (50, 0, 0).
fn circulo(d: &mut Document) -> CurveRef {
    let p = |x: f64, y: f64| PointRef::Fixed([x, y, 0.]);
    CurveRef::Ref(d.add_geometry(RefKind::Circle3 { a: p(50., 0.), b: p(0., 50.), c: p(-50., 0.), full: true }))
}

#[test]
fn padrao_na_curva_fechada_gira_ou_so_desloca() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("padrão na curva");
    let c = circulo(&mut d);
    let b = bloco(&mut d);
    let p = d.add_feature(padrao(c, "4", None, true, false, b));
    // 4 cópias por igual numa curva fechada: 90° entre elas. Girando, o lado de 20 fica radial: ±60 em x e y
    let r = recompute(&d);
    ok(&d, &r, p);
    assert!((volume(&r) - 4. * 600.).abs() < 0.01, "{}", volume(&r));
    let (lo, hi) = caixa(&r);
    assert!(perto(lo, [-60., -60., 0.], 0.01) && perto(hi, [60., 60., 5.], 0.01), "{lo:?} {hi:?}");
    salva_e_abre(&d);
    // sem girar, a cópia de cima mantém os 6 mm em y: 50 + 3
    muda(&mut d, p, |x| {
        let PatternKind::Curve { follow, .. } = &mut x.kind else { panic!() };
        *follow = false;
    });
    let r = recompute(&d);
    ok(&d, &r, p);
    let (lo, hi) = caixa(&r);
    assert!(perto(lo, [-60., -53., 0.], 0.01) && perto(hi, [60., 53., 5.], 0.01), "{lo:?} {hi:?}");
    // pular a cópia oposta tira a metade de x negativo, e os pontos da prévia continuam quatro
    muda(&mut d, p, |x| x.skip = vec![(2, 0)]);
    let r = recompute(&d);
    ok(&d, &r, p);
    assert!((volume(&r) - 3. * 600.).abs() < 0.01 && caixa(&r).0[0] > -10.01, "{:?}", caixa(&r));
    let v = fenkra_solidos::padrao::instancias_do_padrao(&d, p);
    assert_eq!(v.len(), 4);
    assert!(v[2].pulada && perto(v[2].centro, [-50., 0., 2.5], 0.01), "{:?}", v[2]);
}

#[test]
fn padrao_na_curva_por_espacamento_inverte_e_avisa_quando_nao_cabe() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("padrão na reta");
    let l = d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed([0.; 3]), b: PointRef::Fixed([0., 90., 0.]), start: s("0"), end: s("0") });
    let b = bloco(&mut d);
    let p = d.add_feature(padrao(CurveRef::Ref(l), "4", Some("30"), true, false, b));
    // na reta não há giro: y de -3 a 3 + 3·30
    let r = recompute(&d);
    ok(&d, &r, p);
    let (lo, hi) = caixa(&r);
    assert!(perto(lo, [40., -3., 0.], 0.01) && perto(hi, [60., 93., 5.], 0.01), "{lo:?} {hi:?}");
    // invertida, anda para y negativo
    muda(&mut d, p, |x| {
        let PatternKind::Curve { reverse, .. } = &mut x.kind else { panic!() };
        *reverse = true;
    });
    let r = recompute(&d);
    ok(&d, &r, p);
    let (lo, hi) = caixa(&r);
    assert!(perto(lo, [40., -93., 0.], 0.01) && perto(hi, [60., 3., 5.], 0.01), "{lo:?} {hi:?}");
    // a quinta cópia cairia a 120 mm, fora da reta de 90
    muda(&mut d, p, |x| {
        let PatternKind::Curve { count, .. } = &mut x.kind else { panic!() };
        *count = s("5");
    });
    assert!(erro(&recompute(&d), p).contains("cabem 4"));
}

#[test]
fn padrao_na_helice_nao_deforma_as_copias() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("padrão na hélice");
    // duas voltas de passo 40: três cópias por igual ficam uma volta acima da outra
    let h = d.add_geometry(RefKind::Helix { origin: PointRef::Origin, axis: AxisRef::Origin(OriginAxis::Z), radius: s("50"), pitch: s("40"), height: s("80"), taper: s("0"), left: false });
    let b = bloco(&mut d);
    let p = d.add_feature(padrao(CurveRef::Ref(h), "3", None, false, false, b));
    let r = recompute(&d);
    ok(&d, &r, p);
    assert!((volume(&r) - 1800.).abs() < 0.01);
    // só deslocadas: a última sobe os 80 mm da hélice
    assert!((caixa(&r).1[2] - 85.).abs() < 0.05, "{:?}", caixa(&r));
    muda(&mut d, p, |x| {
        let PatternKind::Curve { follow, .. } = &mut x.kind else { panic!() };
        *follow = true;
    });
    let r = recompute(&d);
    ok(&d, &r, p);
    // giradas em 3D continuam rígidas: três blocos de 600 mm³
    assert!((volume(&r) - 1800.).abs() < 0.01, "{}", volume(&r));
}
