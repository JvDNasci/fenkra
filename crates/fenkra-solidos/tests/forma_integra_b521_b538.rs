// SPDX-License-Identifier: LGPL-2.1-or-later
//! B521, B535 e B538: a forma livre com faces lisas nos comandos de superfície, sólido e chapa.
//!
//! A forma é uma cúpula: gaiola plana de 4 × 4 faces, 100 × 100 mm em z = 30, com o nó do meio 20 mm acima.
//! Na superfície de subdivisão o nó do meio pesa B(u)·B(v), a B-spline cúbica uniforme de cada direção, com
//! passo de 25 mm. Daí saem à mão: altura no centro 20·(2/3)² = 8,889 mm; volume entre a cúpula e z = 30 de
//! 20·25² = 12 500 mm³ (cada B integra 1); e a borda é o quadrado plano, de tangente horizontal.

mod common;

use common::*;
use fenkra_core::subd::Gaiola;
use fenkra_core::*;
use fenkra_solidos::{analise::Analise, recompute, regioes::area_da_malha, RecomputeResult, Status};
use std::f64::consts::PI;

fn s(x: &str) -> String {
    x.into()
}

fn ok(r: &RecomputeResult, d: &Document, id: Id) {
    assert!(matches!(r.status.get(&id), Some(Status::Ok | Status::Warning(_))), "{}: {:?}", d.name_of(id), r.status.get(&id));
}

fn erro(r: &RecomputeResult, id: Id) -> String {
    match r.status.get(&id) {
        Some(Status::Error(e)) => e.clone(),
        x => panic!("esperava erro: {x:?}"),
    }
}

fn cupula() -> Gaiola {
    let mut g = Gaiola::plano([0., 0., 30.], [100., 100.], [4, 4]);
    let meio = g.nos.iter().find(|n| n.p[0].hypot(n.p[1]) < 1e-9).expect("nó do meio").id;
    g.no_mut(meio).unwrap().p[2] += 20.;
    g
}

fn forma(g: Gaiola, faces_lisas: bool) -> FeatureKind {
    FeatureKind::Forma(Forma { gaiola: g, niveis: 3, congelada: false, conversao: Some(ConversaoForma { continuidade: 1, tol: s("0.01"), pausada: false, faces_lisas }), vinculos: Default::default() })
}

fn malha(r: &RecomputeResult, id: Id) -> &fenkra_kernel::Mesh {
    &r.surfaces.iter().find(|x| x.id == id).unwrap_or_else(|| panic!("superfície {id:?} no resultado")).mesh
}

fn area(r: &RecomputeResult, id: Id) -> f64 {
    area_da_malha(malha(r, id))
}

fn caixa(m: &fenkra_kernel::Mesh) -> ([f64; 3], [f64; 3]) {
    m.positions.chunks_exact(3).fold(([f64::MAX; 3], [f64::MIN; 3]), |(a, b), p| ([0, 1, 2].map(|k| a[k].min(p[k] as f64)), [0, 1, 2].map(|k| b[k].max(p[k] as f64))))
}

fn perto(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs()
}

/// Borda da cúpula em x = 50.
fn borda() -> CurveRef {
    CurveRef::Edge(vec![[50., -50., 30.], [50., 50., 30.]])
}

fn extrudada(d: &mut Document, curve: CurveRef, dir: OriginAxis, length: &str) -> Id {
    d.add_geometry(RefKind::SurfExtrude { curve, dir: AxisRef::Origin(dir), length: s(length), length2: s("0"), until: None, until2: None, mais: vec![] })
}

fn espessar(id: Id, t: &str) -> FeatureKind {
    FeatureKind::ThickSurface(ThickSurface { surface: SurfRef::Ref(id), t1: s(t), t2: s("0"), op: BoolOp::Add, simetrico: false, dir: None })
}

// ------------------------------------------------------------------ B521 e B535: faces lisas

#[test]
fn folha_4x4_vira_uma_face_igual_a_dos_256_remendos() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("b521");
    let (lisa, solta) = (d.add_feature(forma(cupula(), true)), d.add_feature(forma(cupula(), false)));
    let r = recompute(&d);
    ok(&r, &d, lisa);
    ok(&r, &d, solta);
    // 16 faces de gaiola × 16 remendos soltos; todos no mesmo pedaço liso
    assert_eq!((malha(&r, lisa).face_ranges.len(), malha(&r, solta).face_ranges.len()), (1, 256));
    assert!(perto(area(&r, lisa), area(&r, solta), 0.002), "{} e {}", area(&r, lisa), area(&r, solta));
    let (lo, hi) = caixa(malha(&r, lisa));
    assert!((hi[2] - 38.889).abs() < 0.05 && (lo[2] - 30.).abs() < 0.01, "{lo:?} {hi:?}");
    assert!((0..2).all(|k| (lo[k] + 50.).abs() < 0.01 && (hi[k] - 50.).abs() < 0.01), "{lo:?} {hi:?}");
}

#[test]
fn cupula_engrossada_sai_sem_aresta_interna() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("b535");
    let fm = d.add_feature(forma(cupula(), true));
    let gr = d.add_feature(espessar(fm, "2"));
    let r = recompute(&d);
    ok(&r, &d, gr);
    assert_eq!(r.bodies.len(), 1);
    // as duas peles e as quatro paredes da borda
    assert_eq!(r.bodies[0].mesh.face_ranges.len(), 6);
    let (v, a) = (r.bodies[0].mass.volume, area(&r, fm));
    assert!(perto(v, 2. * a, 0.015), "volume {v}, área × espessura {}", 2. * a);
}

#[test]
fn referencia_a_face_sobrevive_ao_corte_em_laco() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("b521");
    let fm = d.add_feature(forma(cupula(), true));
    let r = recompute(&d);
    let sv = r.surfaces.iter().find(|x| x.id == fm).unwrap();
    let (p, k) = (sv.mesh.face_info[0].point, sv.face_key(0).expect("chave"));
    let off = d.add_geometry(RefKind::SurfOffset { surface: SurfRef::Face { point: p, normal: [0., 0., 1.], owner: Some(fm), key: Some(k) }, dist: s("3"), both: false, join: OffsetJoin::Automatico });
    let r = recompute(&d);
    ok(&r, &d, off);
    let antes = area(&r, off);
    if let Some(FeatureKind::Forma(f)) = d.feature_mut(fm).map(|f| &mut f.kind) {
        let q = f.gaiola.faces[0].nos.clone();
        f.gaiola.corte_em_laco(q[0], q[1], 0.5).unwrap();
    }
    let r = recompute(&d);
    ok(&r, &d, off);
    assert_eq!(malha(&r, fm).face_ranges.len(), 1);
    // o corte só põe uma fileira na beira: a face continua sendo a folha inteira
    assert!(perto(area(&r, off), antes, 0.02), "{} e {antes}", area(&r, off));
}

#[test]
fn caixa_de_forma_livre_junta_o_que_e_liso_e_guarda_o_volume() {
    if !kernel_disponivel() {
        return;
    }
    let vol = |lisas: bool| {
        let mut d = Document::new("b521");
        let fm = d.add_feature(forma(Gaiola::caixa([0., 0., 25.], [60., 60., 50.], [2, 2, 2]), lisas));
        let r = recompute(&d);
        ok(&r, &d, fm);
        (r.bodies[0].mass.volume, r.bodies[0].mesh.face_ranges.len())
    };
    let ((v1, n1), (v2, n2)) = (vol(true), vol(false));
    assert!(perto(v1, v2, 0.002), "{v1} e {v2}");
    assert!(n1 < 60 && n2 > 300, "faces {n1} e {n2}");
}

#[test]
fn arquivo_antigo_abre_com_um_remendo_por_face_e_o_novo_guarda_a_escolha() {
    let c: ConversaoForma = serde_json::from_str(r#"{"continuidade":1,"tol":"0.01"}"#).unwrap();
    assert!(!c.faces_lisas);
    let mut d = Document::new("b521");
    let fm = d.add_feature(forma(cupula(), true));
    let v = Document::from_json(&d.to_json()).unwrap();
    assert_eq!(v.feature(fm).unwrap().kind, d.feature(fm).unwrap().kind);
}

// ------------------------------------------------------------------ B535: Curar no modo Suavizar

fn curar(d: &mut Document, id: Id, tol: &str) -> Id {
    d.add_geometry(RefKind::SurfHeal { surface: SurfRef::Ref(id), tol: s(tol), suavizar: true })
}

#[test]
fn suavizar_troca_256_faces_por_uma() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("b535");
    let fm = d.add_feature(forma(cupula(), false));
    let lisa = curar(&mut d, fm, "0.5");
    let r = recompute(&d);
    ok(&r, &d, lisa);
    assert_eq!(malha(&r, lisa).face_ranges.len(), 1);
    assert!(perto(area(&r, lisa), area(&r, fm), 0.01), "{} e {}", area(&r, lisa), area(&r, fm));
    // o topo fica a no máximo 0,5 mm do original (38,889)
    assert!((caixa(malha(&r, lisa)).1[2] - 38.889).abs() < 0.55);
}

#[test]
fn suavizar_recusa_canto_vivo_casco_fechado_e_tolerancia_zero() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("b535");
    // duas abas de 40 mm em esquadro: a face lisa corta o canto por dentro, bem mais que 0,05 mm
    let pts = [[0., 0., 0.], [40., 0., 0.], [40., 0., 40.]].map(PointRef::Fixed).to_vec();
    let l = d.add_geometry(RefKind::Polyline { points: pts, closed: false });
    let esquadro = extrudada(&mut d, CurveRef::Ref(l), OriginAxis::Y, "40");
    let canto = curar(&mut d, esquadro, "0.05");
    let esfera = d.add_geometry(RefKind::SurfSphere { center: PointRef::Fixed([200., 0., 0.]), radius: s("10") });
    let fechada = curar(&mut d, esfera, "0.1");
    let zero = curar(&mut d, esquadro, "0");
    let r = recompute(&d);
    assert!(erro(&r, canto).contains("tolerância"), "{}", erro(&r, canto));
    assert!(erro(&r, fechada).contains("aberta"), "{}", erro(&r, fechada));
    assert!(erro(&r, zero).contains("maior que zero"), "{}", erro(&r, zero));
}

// ------------------------------------------------------------------ B538: a forma em cada comando

#[test]
fn forma_nos_comandos_de_superficie() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("b538");
    let fm = d.add_feature(forma(cupula(), true));
    let r = recompute(&d);
    let sv = r.surfaces.iter().find(|x| x.id == fm).unwrap();
    let (p, k, a) = (sv.mesh.face_info[0].point, sv.face_key(0).unwrap(), area(&r, fm));

    let extrair = d.add_geometry(RefKind::SurfExtract { face: p, owner: Some(fm), prop: Propagation::Nenhuma, complement: false, expected: None, key: Some(k) });
    let deslocar = d.add_geometry(RefKind::SurfOffset { surface: SurfRef::Ref(fm), dist: s("2"), both: false, join: OffsetJoin::Automatico });
    // metade de cá do plano YZ
    let dividir = d.add_geometry(RefKind::SurfSplit { surface: SurfRef::Ref(fm), tool: SurfRef::Plane(PlaneRef::Origin(OriginPlane::YZ)), flip: false, more: vec![], curve: None, more_flip: vec![] });
    // a borda é horizontal: prolongar 10 mm tangente acrescenta 100 × 10
    let extrapolar = d.add_geometry(RefKind::SurfExtrapolate { surface: SurfRef::Ref(fm), near: PointRef::Fixed([50., 0., 30.]), length: s("10"), curvature: false, more: vec![], edges: vec![], until: None, normal_edge: false, tangent_prop: false });
    // saia de 20 mm para baixo na borda x = 50, juntada e arredondada com raio 5
    let saia = extrudada(&mut d, borda(), OriginAxis::Z, "-20");
    let juntar = d.add_geometry(RefKind::SurfJoin { items: vec![SurfRef::Ref(fm), SurfRef::Ref(saia)], tol: s("0.01"), curves: vec![] });
    let filetar = d.add_geometry(RefKind::SurfEdgeFillet { surface: SurfRef::Ref(juntar), edges: vec![[50., 0., 30.]], radius: s("5"), radius2: None });
    // concordância tangente até uma folha em x = 80, z = 40
    let l = d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed([80., -50., 40.]), b: PointRef::Fixed([80., 50., 40.]), start: s("0"), end: s("0") });
    let folha = extrudada(&mut d, CurveRef::Ref(l), OriginAxis::X, "30");
    let conc = d.add_geometry(RefKind::SurfBlend { a: borda(), sa: Some(SurfRef::Ref(fm)), b: CurveRef::Ref(l), sb: Some(SurfRef::Ref(folha)), cont: Continuity::G1, tension: s("1"), tension2: None, mais: Default::default() });
    let mede = d.add_geometry(RefKind::SurfCheck { mode: CheckMode::Conexao, a: SurfRef::Ref(conc), b: SurfRef::Ref(fm), curve: CurveRef::default(), samples: s("9"), scale: s("0.05") });
    let r = recompute(&d);
    for id in [extrair, deslocar, dividir, extrapolar, saia, juntar, filetar, folha, conc, mede] {
        ok(&r, &d, id);
    }
    assert!(perto(area(&r, extrair), a, 0.002));
    assert!(perto(area(&r, deslocar), a, 0.03), "{} e {a}", area(&r, deslocar));
    let topo = caixa(malha(&r, deslocar)).1[2];
    assert!((topo - 40.889).abs() < 0.05, "deslocada para cima: topo em {topo}");
    assert!(perto(area(&r, dividir), a / 2., 0.005), "{} e {}", area(&r, dividir), a / 2.);
    assert!((area(&r, extrapolar) - a - 1000.).abs() < 20., "{} e {}", area(&r, extrapolar), a + 1000.);
    assert!((area(&r, juntar) - a - 2000.).abs() < 20., "{} e {}", area(&r, juntar), a + 2000.);
    // cada lado perde 5 mm e entra o quarto de círculo: 100·(π/2·5 − 10) = −214,6
    let muda = area(&r, filetar) - area(&r, juntar);
    assert!((muda - 100. * (PI / 2. * 5. - 10.)).abs() < 40., "o filete mudou a área em {muda}");
    match r.notes.get(&mede).and_then(|n| n.analise.as_ref()) {
        Some(Analise::Conexao(x)) => assert!(x.angulo < 0.5, "a concordância sai a {} graus da forma", x.angulo),
        _ => panic!("sem análise"),
    }
}

#[test]
fn forma_nos_comandos_de_solido() {
    if !kernel_disponivel() {
        return;
    }
    // sobre o quadrado de 60 × 60 a cúpula tem 20·625·I², com I = ∫B de −1,2 a 1,2 = 1 − 0,8⁴/12 = 0,965867:
    // 11 661 mm³ acima de z = 30. O prisma até ela tem 3600·30 + 11 661 = 119 661
    const PRISMA: f64 = 119_661.;
    let prisma = |extent: Extent| {
        let mut d = Document::new("b538");
        let fm = d.add_feature(forma(cupula(), true));
        let sk = sk_rect(&mut d, PlaneRef::Origin(OriginPlane::XY), [-30., -30.], [30., 30.]);
        let extent = if matches!(extent, Extent::ThroughAll) { Extent::UpToSurface(SurfRef::Ref(fm)) } else { extent };
        let ex = d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent, reverse: false, taper: s("0"), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
        (d, fm, ex)
    };
    // extrudar até a forma
    let (d, _, ex) = prisma(Extent::ThroughAll);
    let r = recompute(&d);
    ok(&r, &d, ex);
    assert!(perto(volume_total(&r), PRISMA, 0.005), "até a forma: {}", volume_total(&r));
    // dividir um bloco de 60 mm de altura e ficar com o lado de baixo (contra a normal)
    let (mut d, fm, _) = prisma(Extent::Blind(s("60")));
    let corte = d.add_feature(FeatureKind::SplitBody(SplitBody { surface: SurfRef::Ref(fm), flip: true }));
    let r = recompute(&d);
    ok(&r, &d, corte);
    assert!(perto(volume_total(&r), PRISMA, 0.005), "dividido: {}", volume_total(&r));
    let (lo, hi) = caixa_da_malha(&r);
    assert!(lo[2].abs() < 1e-3 && (hi[2] - 38.889).abs() < 0.05, "{lo:?} {hi:?}");
    // fechar em sólido: a tampa é o plano z = 30
    let mut d = Document::new("b538");
    let fm = d.add_feature(forma(cupula(), true));
    let fechar = d.add_feature(FeatureKind::CloseSurface(CloseSurface { surface: SurfRef::Ref(fm), tol: s("0.01"), op: BoolOp::Add }));
    let r = recompute(&d);
    ok(&r, &d, fechar);
    assert!(perto(volume_total(&r), 12_500., 0.005), "fechado: {}", volume_total(&r));
}

/// Muda o lado que fica de cada superfície no aparar ou no filete.
fn lados(d: &mut Document, id: Id, fa: bool, fb: bool) {
    match d.references.iter_mut().find(|x| x.id == id).map(|x| &mut x.kind) {
        Some(RefKind::SurfTrim { flip_a, flip_b, .. } | RefKind::SurfFillet { flip_a, flip_b, .. }) => (*flip_a, *flip_b) = (fa, fb),
        x => panic!("{x:?}"),
    }
}

/// Parede vertical em x = 0, de z = 10 a 60, contra a cúpula. Ali a cúpula é horizontal na direção x (simetria), e a
/// junta é a curva z = 30 + 20·(2/3)·B(y/25), com ∫B(y/25) dy = 25: 333,33 mm² da parede ficam abaixo dela.
#[test]
fn forma_aparada_e_filetada_com_uma_parede() {
    if !kernel_disponivel() {
        return;
    }
    // parede da largura da forma, e parede mais larga, que a borda da forma não alcança (antes: "não atravessa")
    for meia in [50., 60.] {
        let mut d = Document::new("b538");
        let fm = d.add_feature(forma(cupula(), true));
        let l = d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed([0., -meia, 10.]), b: PointRef::Fixed([0., meia, 10.]), start: s("0"), end: s("0") });
        let parede = extrudada(&mut d, CurveRef::Ref(l), OriginAxis::Z, "50");
        let (a, b) = (SurfRef::Ref(fm), SurfRef::Ref(parede));
        let aparar = d.add_geometry(RefKind::SurfTrim { a, b, flip_a: false, flip_b: false });
        // meia cúpula (x < 0) com a parede acima dela (30·largura − 333,33)
        let mut certo = None;
        for (fa, fb) in [(false, false), (true, false), (false, true), (true, true)] {
            lados(&mut d, aparar, fa, fb);
            let r = recompute(&d);
            ok(&r, &d, aparar);
            let (lo, hi) = caixa(malha(&r, aparar));
            if hi[0] < 0.01 && lo[0] < -49. && hi[2] > 59. {
                certo = Some((fa, fb));
                let esperado = area(&r, fm) / 2. + 60. * meia - 333.33;
                assert!((area(&r, aparar) - esperado).abs() < 15., "meia largura {meia}: {} e {esperado}", area(&r, aparar));
                assert!(lo[2] > 29.9, "a parte de baixo da parede sai: {lo:?}");
            }
        }
        let (fa, fb) = certo.expect("uma das combinações deixa x < 0 com a parede de cima");
        if meia > 50. {
            continue;
        }
        // filete de 4 mm na junta de pouco mais de 100 mm, em ângulo reto: (π/2 − 2)·4·100 = −172 mm²
        let aparada = area(&{
            lados(&mut d, aparar, fa, fb);
            recompute(&d)
        }, aparar);
        let filete = d.add_geometry(RefKind::SurfFillet { a, b, flip_a: false, flip_b: false, radius: s("4"), radius2: None });
        let mut saiu = false;
        for (fa, fb) in [(false, false), (true, false), (false, true), (true, true)] {
            lados(&mut d, filete, fa, fb);
            let r = recompute(&d);
            ok(&r, &d, filete);
            let (lo, hi) = caixa(malha(&r, filete));
            if hi[0] < 0.01 && lo[0] < -49. && hi[2] > 59. {
                saiu = true;
                let muda = area(&r, filete) - aparada;
                assert!((muda - (PI / 2. - 2.) * 400.).abs() < 40., "o filete mudou a área em {muda}");
            }
        }
        assert!(saiu, "o filete sai do lado x < 0 com a parede de cima");
    }
}

/// Superfícies que não se tocam: o aparar diz o que fazer, em vez de entregar duas peças soltas.
#[test]
fn aparar_forma_com_parede_longe_e_erro() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("b538");
    let fm = d.add_feature(forma(cupula(), true));
    let l = d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed([200., -50., 100.]), b: PointRef::Fixed([200., 50., 100.]), start: s("0"), end: s("0") });
    let parede = extrudada(&mut d, CurveRef::Ref(l), OriginAxis::Z, "50");
    let aparar = d.add_geometry(RefKind::SurfTrim { a: SurfRef::Ref(fm), b: SurfRef::Ref(parede), flip_a: false, flip_b: false });
    let r = recompute(&d);
    let e = erro(&r, aparar);
    assert!(e.contains("não se encontram") || e.contains("nada sobra"), "{e}");
}

/// O caminho inverso: um sólido comum entra na forma fechada por união.
#[test]
fn solido_comum_se_une_a_forma_fechada() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = Document::new("b538");
    let fm = d.add_feature(forma(Gaiola::caixa([0., 0., 25.], [60., 60., 50.], [2, 2, 2]), true));
    let r = recompute(&d);
    ok(&r, &d, fm);
    let v0 = volume_total(&r);
    // pino de 10 × 10 × 100 a partir do centro da forma: cerca de um quarto fica dentro dela (até x ≈ 28)
    let sk = sk_rect(&mut d, PlaneRef::Origin(OriginPlane::XY), [0., -5.], [100., 5.]);
    let pino = d.add_feature(ext(sk, BoolOp::Add, "10"));
    let r = recompute(&d);
    ok(&r, &d, pino);
    let ganho = volume_total(&r) - v0;
    assert_eq!(r.bodies.len(), 1);
    assert!(ganho > 7_000. && ganho < 10_000., "o pino acrescentou {ganho}, menos que os 10 000 dele inteiro");
    assert!((caixa_da_malha(&r).1[0] - 100.).abs() < 1e-3);
}

/// Aba de chapa com a forma livre de suporte: a alma de 100 × 50 é cortada perto de x = 77 e a aba sobe 15.
#[test]
fn forma_como_suporte_da_aba_de_chapa() {
    if !kernel_disponivel() {
        return;
    }
    let mut g = Gaiola::plano([25., 20., 0.], [90., 70.], [4, 4]);
    for n in &mut g.nos {
        let [y, z, _] = n.p;
        n.p = [75. + 5. * (y / 60. * PI).sin(), y, z];
    }
    let mut d = Document::new("b538");
    d.sheet = Some(SheetParams { thickness: s("2"), radius: s("2"), k: s("0.44"), flat: false, ..Default::default() });
    let fm = d.add_feature(forma(g, true));
    let sk = sk_rect(&mut d, PlaneRef::Origin(OriginPlane::XY), [0., 0.], [100., 50.]);
    d.add_feature(FeatureKind::SmWall(SmWall { sketch: sk, reverse: false, offset: String::new(), mid: false, surface: None }));
    let aba = d.add_feature(FeatureKind::SmSurfFlange(SmSurfFlange { support: SurfRef::Ref(fm), face: [40., 25., 2.], length: s("15"), radius: None, flip: false, keep_base: false, mode: 0, angle: s("90"), limites: Default::default(), side: 0, inv_lado: false }));
    let r = recompute(&d);
    assert!(ok_ou_conformacao(&r.status[&aba]), "{:?}", r.status[&aba]);
    let (lo, hi) = caixa_da_malha(&r);
    assert!(hi[2] > 18. && hi[2] < 20. && lo[0].abs() < 0.1 && hi[0] < 90., "{lo:?} {hi:?}");
}
