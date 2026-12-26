// SPDX-License-Identifier: LGPL-2.1-or-later
//! Leva 3 de modelagem: padrão ao longo de curva, término da revolução, curvas por arquivo e combinada,
//! substituir face e parâmetro medido. Cada valor esperado sai da conta escrita no comentário do teste.

mod common;

use common::*;
use fenkra_core::*;
use fenkra_solidos::{recompute, RecomputeResult, Status};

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
