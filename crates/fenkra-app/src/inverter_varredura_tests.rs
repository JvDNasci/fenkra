// SPDX-License-Identifier: LGPL-2.1-or-later
//! B562: varredura de todos os comandos. Cada variante de `FeatureKind` e de `RefKind` está numa das
//! duas listas abaixo: tem direção (e então tem inverter no painel e no 3D) ou não tem (e diz por quê).
//! Os `match` não têm coringa: um comando novo não compila sem que alguém decida.

use super::*;
use crate::slots;
use crate::sup3d::{inverter_lado, setas_de_lado};
use fenkra_core::recurso_plastico::{Boss, Grelha, Lip, RecursoPlastico, Snap};
use fenkra_core::sketch::Curve;
use fenkra_solidos::{recompute, RecomputeResult, Status};
use std::collections::BTreeSet;

enum Direcao {
    Tem(&'static str),
    Nao(&'static str),
}
use Direcao::{Nao, Tem};

fn de_feature(k: &FeatureKind) -> Direcao {
    use FeatureKind as F;
    match k {
        F::Extrude(_) => Tem("Extrude"),
        F::Revolve(_) => Tem("Revolve"),
        F::Hole(_) => Tem("Hole"),
        F::Shell(_) => Tem("Shell"),
        F::Draft(_) => Tem("Draft"),
        F::Thickness(_) => Tem("Thickness"),
        F::Pattern(_) => Tem("Pattern"),
        F::Stiffener(_) => Tem("Stiffener"),
        F::SplitBody(_) => Tem("SplitBody"),
        F::ThickSurface(_) => Tem("ThickSurface"),
        F::SewSurface(_) => Tem("SewSurface"),
        F::MoveBody(_) => Tem("MoveBody"),
        F::SmWall(_) => Tem("SmWall"),
        F::SmFlange(_) => Tem("SmFlange"),
        F::SmHem(_) => Tem("SmHem"),
        F::SmJoggle(_) => Tem("SmJoggle"),
        F::SmBend(_) => Tem("SmBend"),
        F::SmLouver(_) => Tem("SmLouver"),
        F::SmStamp(_) => Tem("SmStamp"),
        F::SmFlangedHole(_) => Tem("SmFlangedHole"),
        F::SmCut(_) => Tem("SmCut"),
        F::SmProfileFlange(_) => Tem("SmProfileFlange"),
        F::SmCurveFlange(_) => Tem("SmCurveFlange"),
        F::SmFlangeLoop(_) => Tem("SmFlangeLoop"),
        F::SmLoftFlange(_) => Tem("SmLoftFlange"),
        F::SmSurfFlange(_) => Tem("SmSurfFlange"),
        F::StructLigacao(_) => Tem("StructLigacao"),
        F::Plastico(_) => Tem("Plastico"),
        F::Molde(_) => Tem("Molde"),
        F::Sketch(_) => Nao("o plano do esboço se troca no próprio esboço"),
        F::Fillet(_) | F::Chamfer(_) => Nao("segue a aresta; a face de referência do chanfro é um campo"),
        F::Sweep(_) | F::Loft(_) => Nao("vai pela guia ou de um perfil ao outro"),
        F::Primitive(_) => Nao("nasce num plano, com medidas nos eixos dele"),
        F::DirectEdit(_) => Nao("arrasta a face para qualquer lado no 3D"),
        F::Mirror(_) => Nao("os dois lados do plano saem iguais"),
        F::Scale(_) => Nao("escala em volta do centro"),
        F::Thread(_) => Nao("segue o eixo da face; a mão da rosca é da norma escolhida"),
        F::Combine(_) => Nao("a operação entre corpos não tem sentido"),
        F::CloseSurface(_) | F::BoundaryFill(_) => Nao("enche o volume fechado"),
        F::MeshImport(_) | F::MeshOp(_) | F::LinkedBody(_) | F::Forma(_) => Nao("a geometria vem pronta"),
        F::SmCone(_) => Nao("as duas bocas têm raio próprio"),
        F::SmCornerRelief(_) | F::SmCornerClose(_) => Nao("fica no canto entre as paredes; quem cobre quem é um campo"),
        F::SmUnfoldPartial(_) | F::SmConvert(_) => Nao("muda o estado das dobras que já existem"),
        F::SmArcSlot(_) => Nao("o rasgo atravessa a chapa"),
        F::StructMember(_) => Nao("corre pela linha; girar e espelhar a seção são campos"),
        F::StructPlate(_) => Nao("por fora ou por dentro do perfil é uma escolha com campos próprios"),
        F::StructGusset(_) => Nao("três posições da espessura, num campo próprio"),
        F::StructWeld(_) => Nao("o cordão fica entre as faces escolhidas"),
    }
}

fn de_ref(k: &RefKind) -> Direcao {
    use RefKind as R;
    match k {
        R::OffsetPlane { .. } => Tem("OffsetPlane"),
        R::AnglePlane { .. } => Tem("AnglePlane"),
        R::PlaneNormalCurve { .. } => Tem("PlaneNormalCurve"),
        R::PointOnCurve { .. } => Tem("PointOnCurve"),
        R::PointOffset { .. } => Tem("PointOffset"),
        R::LineDir { .. } => Tem("LineDir"),
        R::LineAngle { .. } => Tem("LineAngle"),
        R::LineNormalSurface { .. } => Tem("LineNormalSurface"),
        R::Helix { .. } => Tem("Helix"),
        R::GeoTransform { .. } => Tem("GeoTransform"),
        R::CurveParallel { .. } => Tem("CurveParallel"),
        R::SurfExtrude { .. } => Tem("SurfExtrude"),
        R::SurfRevolve { .. } => Tem("SurfRevolve"),
        R::SurfOffset { .. } => Tem("SurfOffset"),
        R::SurfCylinder { .. } => Tem("SurfCylinder"),
        R::SurfRuled { .. } => Tem("SurfRuled"),
        R::SurfSplit { .. } => Tem("SurfSplit"),
        R::SurfTrim { .. } => Tem("SurfTrim"),
        R::SurfFillet { .. } => Tem("SurfFillet"),
        R::FacePlane { .. } | R::PlaneParallelPoint { .. } | R::PlaneThreePoints { .. } | R::AxisSystem { .. } | R::PlaneTwoLines { .. } | R::PlanePointLine { .. } | R::PlaneCurve { .. } | R::PlaneTangentSurface { .. } | R::PlaneEquation { .. } | R::PlaneMeanPoints { .. } | R::PlanePointNormal { .. } | R::PlaneMid { .. } => Nao("o plano sai inteiro das referências"),
        R::PointCoords { .. } | R::PointOnPlane { .. } | R::PointOnSurface { .. } => Nao("as coordenadas têm sinal em cada eixo"),
        R::PointCenter { .. } | R::PointBetween { .. } | R::PointCurveCurve { .. } | R::PointProject { .. } | R::PointProjectCurve { .. } => Nao("o ponto sai das referências"),
        R::PointTangent { .. } | R::PointCurvePlane { .. } | R::CurveIntersect { .. } | R::CurveBoundary { .. } => Nao("com mais de uma solução, escolhe-se a bolinha no 3D"),
        R::LinePoints { .. } | R::LinePlanes { .. } | R::LineBisector { .. } | R::LineAxis { .. } | R::AxisLine { .. } => Nao("a linha vai de um lado ao outro das referências"),
        R::Polyline { .. } | R::Spline { .. } | R::SplineControl { .. } | R::Circle { .. } | R::Circle3 { .. } | R::Spiral { .. } | R::Conic { .. } | R::Connect { .. } | R::Corner { .. } | R::Spine { .. } => Nao("a curva sai dos pontos, do plano ou das pontas escolhidas"),
        R::CurveProject { .. } | R::CurveProjectSurf { .. } | R::CurveCopy { .. } | R::CurveExtract { .. } | R::CurveJoin { .. } | R::CurveCombine { .. } => Nao("a curva vem de outra"),
        R::SurfExtract { .. } | R::SurfMulti { .. } | R::SurfPart { .. } | R::SurfUntrim { .. } | R::SurfJoin { .. } | R::SurfHeal { .. } | R::SurfCheck { .. } => Nao("a superfície vem de outra"),
        R::SurfFill { .. } | R::SurfSphere { .. } | R::SurfSweep { .. } | R::SurfSweepX { .. } | R::SurfLoft { .. } | R::SurfBlend { .. } | R::SurfConnect { .. } | R::SurfEdgeFillet { .. } => Nao("a superfície fica entre as curvas ou bordas escolhidas"),
        R::SurfPolos { .. } => Nao("passa pela grade de polos, que se arrastam no 3D"),
        R::SurfExtrapolate { .. } => Nao("prolonga sempre para fora da borda"),
        R::SurfRegions { .. } => Nao("os pedaços se escolhem com clique"),
        R::Linked { .. } | R::Isolated { .. } => Nao("a geometria vem pronta"),
    }
}

fn s(x: &str) -> String {
    x.into()
}

const Z: AxisRef = AxisRef::Origin(OriginAxis::Z);
const X: AxisRef = AxisRef::Origin(OriginAxis::X);

/// Pelo menos uma amostra de cada comando com direção, na forma em que o sentido existe.
fn amostras_feature() -> Vec<FeatureKind> {
    let mut v = super::tests::comandos_com_inverter();
    let sf = || SurfRef::Ref(Id(1));
    v.extend([
        FeatureKind::Revolve(Revolve { end: None, sketch: Id(1), axis: Z, angle: s("90"), symmetric: false, op: BoolOp::Add, thin: None, thin_side: 0, angle2: None, regioes: vec![] }),
        FeatureKind::Hole(Hole { sketch: Id(1), kind: HoleKind::Simples, diameter: s("6"), depth: Extent::ThroughAll, thread: None, thread_modeled: false, standard: None, points: vec![], dir: None, reverse: false, tip: None, taper: s("0"), left_hand: false, extra: Default::default() }),
        casca(false),
        saida(),
        FeatureKind::Thickness(Thickness { faces: vec![[1., 0., 0.]], value: s("3"), face_keys: vec![], remove: false, regras: vec![] }),
        FeatureKind::Pattern(Pattern { kind: PatternKind::Linear { dir: X, count: s("3"), spacing: s("10"), dir2: Some(Z), count2: s("2"), spacing2: s("5"), total: false }, sources: vec![], skip: vec![] }),
        FeatureKind::Pattern(Pattern { kind: PatternKind::Circular { axis: Z, count: s("3"), angle: s("90") }, sources: vec![], skip: vec![] }),
        nervura(Id(1)),
        FeatureKind::SplitBody(SplitBody { surface: sf(), flip: false }),
        FeatureKind::SewSurface(SewSurface { surface: sf(), remove: true, flip: false }),
        FeatureKind::ThickSurface(ThickSurface::normal(sf(), "2", "0")),
        mover(),
        FeatureKind::MoveBody(MoveBody { xf: BodyXf::Rotate { axis: Z, angle: s("30") } }),
        estampo(Id(1), 0),
        FeatureKind::SmFlangedHole(SmFlangedHole { sketch: Id(1), diameter: s("8"), height: s("4"), flip: false, points: vec![], standard: String::new(), serie: None }),
        recorte(Id(1)),
        FeatureKind::SmLoftFlange(SmLoftFlange { a: Id(1), b: Id(2), ruled: false, flip: false }),
        FeatureKind::StructLigacao(Ligacao::nova(TipoLigacao::Dobradica, PontaRef::default(), Some(PontaRef::default()))),
        FeatureKind::Molde(fenkra_core::molde::Molde::novo(Id(1), Id(2))),
        FeatureKind::Plastico(RecursoPlastico::Boss(Boss::novo(Id(1), None))),
        FeatureKind::Plastico(RecursoPlastico::Snap(Snap::novo(Id(1), None))),
        FeatureKind::Plastico(RecursoPlastico::Grelha(Grelha::novo(Id(1), None))),
        FeatureKind::Plastico(RecursoPlastico::Lip(Lip::novo(Id(1), None, false))),
    ]);
    v
}

fn casca(outward: bool) -> FeatureKind {
    FeatureKind::Shell(Shell { espessuras: vec![], faces: vec![[50., 25., 10.]], thickness: s("2"), outward, face_keys: vec![], closed: false, regras: vec![] })
}
fn saida() -> FeatureKind {
    FeatureKind::Draft(Draft { faces: vec![[100., 25., 5.]], neutral: PlaneRef::Origin(OriginPlane::XY), angle: s("3"), reverse: false, face_keys: vec![], regras: vec![] })
}
fn nervura(sketch: Id) -> FeatureKind {
    FeatureKind::Stiffener(Stiffener { sketch, thickness: s("3"), depth: s("15"), reverse: false, to_body: false, side: 0 })
}
fn mover() -> FeatureKind {
    FeatureKind::MoveBody(MoveBody { xf: BodyXf::Translate { dir: X, dist: s("15") } })
}
fn estampo(sketch: Id, kind: u8) -> FeatureKind {
    FeatureKind::SmStamp(SmStamp { sketch, depth: s("3"), flip: false, kind, width: String::new(), punch: None })
}
fn recorte(sketch: Id) -> FeatureKind {
    FeatureKind::SmCut(SmCut { sketch, mode: 0, offset: String::new(), draft: s("5"), height: s("4"), flip: false, normal_face: false, passagem: None })
}

fn amostras_ref() -> Vec<RefKind> {
    let c = || slots::curve();
    let sf = || slots::surf();
    let xy = PlaneRef::Origin(OriginPlane::XY);
    let o = || PointRef::Origin;
    vec![
        RefKind::OffsetPlane { base: xy, offset: s("10") },
        RefKind::AnglePlane { base: xy, axis: X, angle: s("30") },
        RefKind::PlaneNormalCurve { curve: c(), at: OnCurve::Ratio(s("0.2")), reverse: false, point: None, project: false },
        RefKind::PointOnCurve { curve: c(), at: OnCurve::Ratio(s("0.2")), reverse: false },
        RefKind::PointOffset { point: o(), dir: Z, dist: s("7") },
        RefKind::LineDir { point: o(), dir: X, start: s("0"), end: s("50") },
        RefKind::LineAngle { curve: c(), point: o(), support: xy, angle: s("45"), start: s("0"), end: s("50") },
        RefKind::LineNormalSurface { surface: sf(), point: o(), start: s("0"), end: s("50") },
        RefKind::Helix { origin: o(), axis: Z, radius: s("5"), pitch: s("2"), height: s("10"), taper: s("0"), left: false },
        RefKind::GeoTransform { source: Id(1), class: RefClass::Point, xf: GeoXform::Translate { dir: X, dist: s("50") } },
        RefKind::GeoTransform { source: Id(1), class: RefClass::Point, xf: GeoXform::Rotate { axis: Z, angle: s("90") } },
        RefKind::CurveParallel { curve: c(), support: sf(), d1: s("5"), d2: s("5"), flip: false, more: vec![], both: false, d_other: String::new() },
        RefKind::SurfExtrude { curve: c(), dir: Z, length: s("30"), length2: s("0"), until: None, until2: None, mais: vec![] },
        RefKind::SurfRevolve { curve: c(), axis: Z, angle: s("90"), angle2: s("0"), mais: vec![] },
        RefKind::SurfOffset { surface: sf(), dist: s("2"), both: false, join: Default::default() },
        RefKind::SurfCylinder { point: o(), dir: Z, radius: s("10"), start: s("0"), end: s("20") },
        RefKind::SurfRuled { curves: vec![c()], support: None, mode: RuledMode::Normal, dir: Z, length: s("5"), flip: false },
        RefKind::SurfSplit { surface: sf(), tool: sf(), flip: false, more: vec![], curve: None, more_flip: vec![] },
        RefKind::SurfTrim { a: sf(), b: sf(), flip_a: false, flip_b: false },
        RefKind::SurfFillet { a: sf(), b: sf(), flip_a: false, flip_b: false, radius: s("5"), radius2: None },
    ]
}

/// Os nomes `Tem("...")` escritos nas duas tabelas deste arquivo, entre os marcadores.
fn nomes(de: &str, ate: &str) -> BTreeSet<String> {
    let fonte = include_str!("inverter_varredura_tests.rs");
    let i = fonte.find(de).unwrap();
    let j = i + fonte[i..].find(ate).unwrap();
    fonte[i..j].split("=> Tem(\"").skip(1).map(|x| x[..x.find('"').unwrap()].to_string()).collect()
}

/// Todo comando com direção tem inverter; o inverter muda o comando, mostra o estado e, apertado duas
/// vezes, devolve o comando de antes.
#[test]
fn todo_comando_com_direcao_tem_inverter() {
    let mut vistos = BTreeSet::new();
    for k in amostras_feature() {
        let nome = match de_feature(&k) {
            Tem(n) => n,
            Nao(por) => panic!("amostra de um comando sem direção: {por}"),
        };
        vistos.insert(nome.to_string());
        let cs = controles(Alvo::Feature(&k));
        assert!(!cs.is_empty(), "{nome}: sem inverter");
        for c in cs {
            let mut m = k.clone();
            assert!(!estado(Alvo::Feature(&m), c.campo), "{nome}: a amostra nasce no sentido normal");
            alternar_feature(&mut m, c.campo);
            assert_ne!(m, k, "{nome}: o controle {} não mudou nada", c.campo);
            assert!(estado(Alvo::Feature(&m), c.campo), "{nome}: invertido, o botão fica destacado");
            alternar_feature(&mut m, c.campo);
            assert_eq!(m, k, "{nome}: duas trocas voltam");
        }
    }
    assert_eq!(vistos, nomes("fn de_feature(", "fn de_ref("), "falta amostra de algum comando com direção");

    let mut vistos = BTreeSet::new();
    for k in amostras_ref() {
        let nome = match de_ref(&k) {
            Tem(n) => n,
            Nao(por) => panic!("amostra de um elemento sem direção: {por}"),
        };
        vistos.insert(nome.to_string());
        let cs = controles(Alvo::Ref(&k));
        assert!(!cs.is_empty(), "{nome}: sem inverter");
        for c in cs {
            let mut m = k.clone();
            assert!(!estado(Alvo::Ref(&m), c.campo), "{nome}");
            alternar_ref(&mut m, c.campo);
            assert_ne!(m, k, "{nome}: o controle {} não mudou nada", c.campo);
            assert!(estado(Alvo::Ref(&m), c.campo), "{nome}: invertido, o botão fica destacado");
            alternar_ref(&mut m, c.campo);
            assert_eq!(m, k, "{nome}: duas trocas voltam");
        }
    }
    assert_eq!(vistos, nomes("fn de_ref(", "fn s(x"), "falta amostra de algum elemento com direção");
}

/// Onde os dois lados saem iguais, ou o lado não vale naquele modo, não aparece botão que não faz nada.
#[test]
fn sem_sentido_a_trocar_nao_ha_botao() {
    let o = || PointRef::Origin;
    for k in [
        RefKind::LineDir { point: o(), dir: X, start: s("-25"), end: s("25") },
        RefKind::SurfCylinder { point: o(), dir: Z, radius: s("10"), start: s("20"), end: s("20") },
        RefKind::GeoTransform { source: Id(1), class: RefClass::Point, xf: GeoXform::Mirror { plane: PlaneRef::Origin(OriginPlane::XY) } },
        RefKind::PlaneNormalCurve { curve: slots::curve(), at: OnCurve::Ratio(s("0.5")), reverse: false, point: Some(o()), project: true },
    ] {
        assert!(controles(Alvo::Ref(&k)).is_empty(), "{k:?}");
    }
    for k in [
        estampo(Id(1), 3),
        estampo(Id(1), 4),
        FeatureKind::MoveBody(MoveBody { xf: BodyXf::Symmetry { plane: PlaneRef::Origin(OriginPlane::XY) } }),
        FeatureKind::StructLigacao(Ligacao::nova(TipoLigacao::PlacaDeBase, PontaRef::default(), None)),
    ] {
        assert!(controles(Alvo::Feature(&k)).is_empty(), "{k:?}");
    }
}

/// Sentido escrito com parâmetro: a troca guarda o texto e volta.
#[test]
fn inverter_com_formula_volta_ao_texto_de_antes() {
    let k0 = RefKind::LineDir { point: PointRef::Origin, dir: X, start: s("0"), end: s("comprimento") };
    let mut k = k0.clone();
    alternar_ref(&mut k, 0);
    assert!(matches!(&k, RefKind::LineDir { start, end, .. } if start == "-(comprimento)" && end == "0"), "{k:?}");
    assert!(estado(Alvo::Ref(&k), 0));
    alternar_ref(&mut k, 0);
    assert_eq!(k, k0);
}

fn retangulo(d: &mut Document, a: [f64; 2], b: [f64; 2]) -> Id {
    let mut data = SketchData::default();
    let mut n = 9_700_000u64 + d.features.len() as u64 * 1000;
    let mut al = || {
        n += 1;
        Id(n)
    };
    let ids: Vec<Id> = [[a[0], a[1]], [b[0], a[1]], [b[0], b[1]], [a[0], b[1]]].iter().map(|p| data.add_point(&mut al, p[0], p[1])).collect();
    for i in 0..4 {
        data.add_curve(&mut al, Curve::Line { a: ids[i], b: ids[(i + 1) % 4] }, false);
    }
    d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }))
}

/// Bloco 100 × 50 × 10 apoiado no plano XY.
fn bloco() -> Document {
    let mut d = Document::new("bloco");
    let sk = retangulo(&mut d, [0., 0.], [100., 50.]);
    d.add_feature(FeatureKind::Extrude(Extrude { thin_side: 0, sketch: sk, op: BoolOp::Add, extent: Extent::Blind(s("10")), reverse: false, taper: s("0"), thin: None, dir: None, ends: Default::default() }));
    d
}

fn caixa(pts: impl Iterator<Item = [f64; 3]>) -> ([f64; 3], [f64; 3]) {
    pts.fold(([f64::MAX; 3], [f64::MIN; 3]), |(lo, hi), p| ([0, 1, 2].map(|i| lo[i].min(p[i])), [0, 1, 2].map(|i| hi[i].max(p[i]))))
}

fn caixa_do_corpo(r: &RecomputeResult) -> ([f64; 3], [f64; 3]) {
    caixa(r.bodies.iter().flat_map(|b| b.mesh.positions.chunks_exact(3).map(|p| [p[0] as f64, p[1] as f64, p[2] as f64])))
}

fn perto(a: ([f64; 3], [f64; 3]), b: ([f64; 3], [f64; 3]), nome: &str) {
    for i in 0..3 {
        assert!((a.0[i] - b.0[i]).abs() < 0.02 && (a.1[i] - b.1[i]).abs() < 0.02, "{nome}: caixa {a:?}, esperada {b:?}");
    }
}

/// Recalcula, confere a caixa, clica na seta do 3D, recalcula e confere a caixa do outro lado e que a
/// seta virou.
fn confere_corpo(d: &Document, id: Id, nome: &str, antes: ([f64; 3], [f64; 3]), depois: ([f64; 3], [f64; 3])) {
    let r = recompute(d);
    assert!(matches!(r.status.get(&id), Some(Status::Ok)), "{nome}: {:?}", r.status.get(&id));
    perto(caixa_do_corpo(&r), antes, nome);
    let seta = setas_de_lado(d, &r, id).into_iter().next().unwrap_or_else(|| panic!("{nome}: sem seta no 3D"));
    let mut d2 = d.clone();
    inverter_lado(&mut d2, id, seta.campo);
    let r2 = recompute(&d2);
    assert!(matches!(r2.status.get(&id), Some(Status::Ok)), "{nome} invertido: {:?}", r2.status.get(&id));
    perto(caixa_do_corpo(&r2), depois, &format!("{nome} invertido"));
    let outra = setas_de_lado(&d2, &r2, id).into_iter().next().unwrap();
    assert!(seta.dir.dot(outra.dir) < -0.9, "{nome}: a seta não virou ({:?} → {:?})", seta.dir, outra.dir);
}

#[test]
fn mover_casca_e_nervura_vao_para_o_outro_lado() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = bloco();
    let id = d.add_feature(mover());
    // 15 mm em X: de 15 a 115; invertido, de -15 a 85
    confere_corpo(&d, id, "mover", ([15., 0., 0.], [115., 50., 10.]), ([-15., 0., 0.], [85., 50., 10.]));

    let mut d = bloco();
    let id = d.add_feature(casca(false));
    // aberta em cima, 2 mm: por dentro a caixa não muda; por fora cresce 2 mm nos lados e embaixo
    confere_corpo(&d, id, "casca", ([0., 0., 0.], [100., 50., 10.]), ([-2., -2., -2.], [102., 52., 10.]));

    let mut d = bloco();
    let sk = retangulo(&mut d, [20., 10.], [80., 40.]);
    let id = d.add_feature(nervura(sk));
    // desce 15 mm contra a normal do plano XY; invertida sobe 15 e passa 5 mm do bloco de 10
    confere_corpo(&d, id, "nervura", ([0., 0., -15.], [100., 50., 10.]), ([0., 0., 0.], [100., 50., 15.]));
}

#[test]
fn seta_da_saida_vira_com_a_direcao_de_extracao() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = bloco();
    let id = d.add_feature(saida());
    for esperado in [1., -1.] {
        let r = recompute(&d);
        assert!(matches!(r.status.get(&id), Some(Status::Ok)), "{:?}", r.status.get(&id));
        let seta = setas_de_lado(&d, &r, id).pop().expect("seta da saída");
        assert!((seta.dir.z - esperado).abs() < 1e-4, "{:?}", seta.dir);
        inverter_lado(&mut d, id, 0);
    }
}

/// Elementos de referência medidos à mão: a caixa dos pontos antes e depois de clicar na seta.
#[test]
fn elementos_de_referencia_vao_para_o_outro_lado() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("refs");
    let linha = d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed([0., 0., 0.]), b: PointRef::Fixed([100., 0., 0.]), start: s("0"), end: s("0") });
    let ponto = d.add_geometry(RefKind::PointCoords { x: s("10"), y: s("0"), z: s("0"), frame: None });
    let o = PointRef::Origin;
    let casos = [
        ("ponto deslocado", RefKind::PointOffset { point: o, dir: Z, dist: s("7") }, [[0., 0., 7.], [0., 0., 7.]], [[0., 0., -7.], [0., 0., -7.]]),
        ("linha por direção", RefKind::LineDir { point: o, dir: X, start: s("0"), end: s("50") }, [[0., 0., 0.], [50., 0., 0.]], [[-50., 0., 0.], [0., 0., 0.]]),
        // a 20% de 100 mm: 20 mm de uma ponta, 80 da outra
        ("ponto na curva", RefKind::PointOnCurve { curve: CurveRef::Ref(linha), at: OnCurve::Ratio(s("0.2")), reverse: false }, [[20., 0., 0.], [20., 0., 0.]], [[80., 0., 0.], [80., 0., 0.]]),
        ("mover ponto", RefKind::GeoTransform { source: ponto, class: RefClass::Point, xf: GeoXform::Translate { dir: X, dist: s("50") } }, [[60., 0., 0.], [60., 0., 0.]], [[-40., 0., 0.], [-40., 0., 0.]]),
        // (10, 0) girado 90° vai a (0, 10); para o outro lado, a (0, -10)
        ("girar ponto", RefKind::GeoTransform { source: ponto, class: RefClass::Point, xf: GeoXform::Rotate { axis: Z, angle: s("90") } }, [[0., 10., 0.], [0., 10., 0.]], [[0., -10., 0.], [0., -10., 0.]]),
        // 5 voltas de raio 5: dá a caixa de 10 × 10 e sobe 10, ou desce 10
        ("hélice", RefKind::Helix { origin: o, axis: Z, radius: s("5"), pitch: s("2"), height: s("10"), taper: s("0"), left: false }, [[-5., -5., 0.], [5., 5., 10.]], [[-5., -5., -10.], [5., 5., 0.]]),
    ];
    let onde = |r: &RecomputeResult, id: Id| caixa(r.points.iter().filter(|p| p.id == id).map(|p| p.p).chain(r.curves.iter().filter(|c| c.id == id).flat_map(|c| c.pts.clone())));
    for (nome, k, antes, depois) in casos {
        let mut d = d.clone();
        let id = d.add_geometry(k);
        let r = recompute(&d);
        perto(onde(&r, id), (antes[0], antes[1]), nome);
        let seta = setas_de_lado(&d, &r, id).pop().unwrap_or_else(|| panic!("{nome}: sem seta no 3D"));
        inverter_lado(&mut d, id, seta.campo);
        let r2 = recompute(&d);
        perto(onde(&r2, id), (depois[0], depois[1]), &format!("{nome} invertido"));
        let outra = setas_de_lado(&d, &r2, id).pop().unwrap();
        assert!(seta.dir.dot(outra.dir) < -0.9, "{nome}: a seta não virou");
    }
}

/// No painel: nenhum comando desenha o inverter com caixa de marcar própria, e os rótulos novos têm
/// tradução.
#[test]
fn paineis_usam_o_botao_padrao_e_os_rotulos_tem_traducao() {
    let feat = include_str!("feat_ui.rs");
    for esperado in ["inverter::botao(ui, &mut s.outward)", "inverter::botao(ui, &mut s.flip)", "inverter::botao(ui, &mut h.flip)", "inverter::botao(ui, &mut c.flip)", "&mut b.down)", "&mut l.down)", "inverter::botao_do_sinal(ui, dist, None)", "inverter::botao_do_sinal(ui, angle, None)"] {
        assert!(feat.contains(esperado), "falta {esperado}");
    }
    assert!(include_str!("st_ligacao_ui.rs").contains("inverter::botao(ui, &mut l.inverter)"));
    let rotulos = amostras_feature().iter().flat_map(|k| controles(Alvo::Feature(k))).chain(amostras_ref().iter().flat_map(|k| controles(Alvo::Ref(k)))).map(|c| c.rotulo).collect::<BTreeSet<_>>();
    for r in rotulos {
        assert!(crate::i18n::tem_traducao(r), "sem tradução: {r}");
    }
}
