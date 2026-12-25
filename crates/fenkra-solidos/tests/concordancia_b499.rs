// SPDX-License-Identifier: LGPL-2.1-or-later
//! B499: concordância com continuidade e tensão por lado. O valor esperado sai da conta da curva de
//! Hermite entre as duas bordas, no comentário de cada teste.

use fenkra_core::*;
use fenkra_solidos::analise::Analise;
use fenkra_solidos::{recompute, RecomputeResult, Status};

fn t(x: &str) -> String {
    x.into()
}

fn reta(d: &mut Document, a: [f64; 3], b: [f64; 3]) -> CurveRef {
    CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(a), b: PointRef::Fixed(b), start: t("0"), end: t("0") }))
}

fn folha(d: &mut Document, a: [f64; 3], b: [f64; 3]) -> SurfRef {
    let curve = reta(d, a, b);
    SurfRef::Ref(d.add_geometry(RefKind::SurfExtrude { curve, dir: AxisRef::Origin(OriginAxis::Y), length: t("40"), length2: t("0"), until: None, until2: None, mais: vec![] }))
}

fn borda(x: f64, z: f64) -> CurveRef {
    CurveRef::Edge(vec![[x, 0., z], [x, 40., z]])
}

fn ok(r: &RecomputeResult, id: Id) {
    assert!(matches!(r.status.get(&id), Some(Status::Ok)), "{:?}", r.status.get(&id));
}

fn caixa(r: &RecomputeResult, id: Id) -> ([f64; 3], [f64; 3]) {
    let m = &r.surfaces.iter().find(|s| s.id == id).expect("superfície").mesh;
    m.positions.chunks_exact(3).fold(([f64::MAX; 3], [f64::MIN; 3]), |(a, b), p| ([0, 1, 2].map(|k| a[k].min(p[k] as f64)), [0, 1, 2].map(|k| b[k].max(p[k] as f64))))
}

fn angulo(d: &mut Document, a: Id, b: SurfRef) -> Id {
    d.add_geometry(RefKind::SurfCheck { mode: CheckMode::Conexao, a: SurfRef::Ref(a), b, curve: CurveRef::default(), samples: t("9"), scale: t("0.05") })
}

fn medido(r: &RecomputeResult, id: Id) -> f64 {
    ok(r, id);
    match r.notes.get(&id).and_then(|n| n.analise.as_ref()) {
        Some(Analise::Conexao(x)) => {
            assert!(x.folga < 1e-3, "folga {}", x.folga);
            x.angulo
        }
        _ => panic!("sem análise"),
    }
}

/// Folha em z = 0 até x = 0 e folha em z = 20 a partir de x = 30, com 40 mm em y.
fn ponte(d: &mut Document, cont: Continuity, tensoes: [&str; 2], mais: ConcordanciaMais) -> (Id, SurfRef, SurfRef) {
    let (a, b) = (folha(d, [-40., 0., 0.], [0., 0., 0.]), folha(d, [30., 0., 20.], [70., 0., 20.]));
    let id = d.add_geometry(RefKind::SurfBlend { a: borda(0., 0.), sa: Some(a), b: borda(30., 20.), sb: Some(b), cont, tension: t(tensoes[0]), tension2: Some(t(tensoes[1])), mais });
    (id, a, b)
}

#[test]
fn g1_com_tensoes_diferentes_sai_tangente_dos_dois_lados() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // corda = √(30² + 20²) = 36,06. Com as saídas em x, z(t) = 20·(3t² − 2t³) fica em [0; 20] e y em [0; 40]
    // para qualquer tensão. Com tensão 1, x'(t) = 36,06 + (180 − 216,3)·(t − t²) > 0: x em [0; 30]
    for tensoes in [["1", "1"], ["0.4", "1.8"], ["2.5", "0.5"]] {
        let mut d = Document::new("b499");
        let (id, a, b) = ponte(&mut d, Continuity::G1, tensoes, Default::default());
        let (ca, cb) = (angulo(&mut d, id, a), angulo(&mut d, id, b));
        let r = recompute(&d);
        ok(&r, id);
        let (x, y) = (medido(&r, ca), medido(&r, cb));
        assert!(x < 0.5 && y < 0.5, "tensões {tensoes:?}: desvio de {x} e {y} graus");
        let (lo, hi) = caixa(&r, id);
        assert!(lo[2].abs() < 1e-3 && (hi[2] - 20.).abs() < 1e-3 && lo[1].abs() < 1e-3 && (hi[1] - 40.).abs() < 1e-3, "{lo:?} {hi:?}");
        if tensoes == ["1", "1"] {
            assert!(lo[0].abs() < 1e-3 && (hi[0] - 30.).abs() < 1e-3, "{lo:?} {hi:?}");
        }
    }
}

#[test]
fn um_lado_tangente_e_o_outro_so_encosta() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("b499");
    let (id, a, b) = ponte(&mut d, Continuity::G1, ["1", "1"], ConcordanciaMais { cont2: Some(Continuity::G0), ..Default::default() });
    let (ca, cb) = (angulo(&mut d, id, a), angulo(&mut d, id, b));
    let r = recompute(&d);
    ok(&r, id);
    // o lado G0 chega na direção da corda: atan(20/30) = 33,69 graus com a folha
    let (x, y) = (medido(&r, ca), medido(&r, cb));
    assert!(x < 0.5 && (y - 33.69).abs() < 0.5, "{x} e {y}");
}

#[test]
fn g2_leva_a_curvatura_do_apoio() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // quarto de cilindro de raio 20 em volta de Y, de (−20, y, 0) a (0, y, 20): na borda ele é
    // horizontal e curva para baixo com 1/20. A folha começa em (30, y, 20), plana.
    // Em G1 a ponte é a reta z = 20. Em G2 a curva tem z'' = −30²/20 = −45 na saída, e a quíntica dá
    // z(t) = 20 − 45·½·t²·(1 − t)³, com o mínimo em t = 2/5: 20 − 45·0,01728 = 19,222
    for (cont, minimo) in [(Continuity::G1, 20.), (Continuity::G2, 19.2224)] {
        let mut d = Document::new("b499");
        let g = reta(&mut d, [-20., 0., 0.], [-20., 40., 0.]);
        let a = SurfRef::Ref(d.add_geometry(RefKind::SurfRevolve { curve: g, axis: AxisRef::Origin(OriginAxis::Y), angle: t("90"), angle2: t("0"), mais: vec![] }));
        let b = folha(&mut d, [30., 0., 20.], [70., 0., 20.]);
        let id = d.add_geometry(RefKind::SurfBlend { a: borda(0., 20.), sa: Some(a), b: borda(30., 20.), sb: Some(b), cont, tension: t("1"), tension2: None, mais: Default::default() });
        let r = recompute(&d);
        ok(&r, id);
        let (lo, hi) = caixa(&r, id);
        assert!((lo[2] - minimo).abs() < 0.03 && hi[2] < 20.01, "{cont:?}: z de {} a {}", lo[2], hi[2]);
    }
}

#[test]
fn entrada_errada_diz_o_que_corrigir() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let erro = |tensoes: [&str; 2], mais: ConcordanciaMais| {
        let mut d = Document::new("b499");
        let (id, ..) = ponte(&mut d, Continuity::G1, tensoes, mais);
        match recompute(&d).status.get(&id) {
            Some(Status::Error(e)) => e.clone(),
            s => panic!("esperava erro: {s:?}"),
        }
    };
    assert!(erro(["1", "0"], Default::default()).contains("tensão 2"));
    assert!(erro(["1", "1"], ConcordanciaMais { inicio2: t("25"), ..Default::default() }).contains("bordas fechadas"));
}

#[test]
fn arquivo_antigo_abre_com_a_mesma_continuidade_dos_dois_lados() {
    let c = CurveRef::Edge(vec![[0.; 3], [0., 1., 0.]]);
    let k = RefKind::SurfBlend { a: c.clone(), sa: None, b: c, sb: None, cont: Continuity::G2, tension: t("1"), tension2: None, mais: Default::default() };
    let v = serde_json::to_value(&k).unwrap();
    // sem as opções novas, o arquivo sai como antes; e volta igual
    assert!(!v.to_string().contains("mais"));
    assert_eq!(serde_json::from_value::<RefKind>(v).unwrap(), k);
    let mut novo = k.clone();
    if let RefKind::SurfBlend { mais, .. } = &mut novo {
        *mais = ConcordanciaMais { cont2: Some(Continuity::G1), inverter: true, inicio2: t("30") };
    }
    assert_eq!(serde_json::from_value::<RefKind>(serde_json::to_value(&novo).unwrap()).unwrap(), novo);
}
