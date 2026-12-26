// SPDX-License-Identifier: LGPL-2.1-or-later
//! ADR 0157: o campo de perfil, linha ou ponto aceita qualquer geometria. Cada origem entra na
//! extrusão, na dobra por linha e no recorte de chapa, com volume e caixa calculados à mão.

mod common;

use common::*;
use fenkra_core::sketch::Curve;
use fenkra_core::*;
use fenkra_solidos::{recompute, RecomputeResult, Status};
use std::f64::consts::PI;

const XY: PlaneRef = PlaneRef::Origin(OriginPlane::XY);

fn s(x: &str) -> String {
    x.to_string()
}

fn pt(p: [f64; 3]) -> PointRef {
    PointRef::Fixed(p)
}

fn plano(d: &mut Document, base: OriginPlane, dist: &str) -> PlaneRef {
    PlaneRef::Datum(d.add_geometry(RefKind::OffsetPlane { base: PlaneRef::Origin(base), offset: s(dist) }))
}

/// Face pelo ponto, como o clique no 3D guarda quando ela não tem chave.
fn face(point: [f64; 3], normal: [f64; 3]) -> SurfRef {
    SurfRef::Face { point, normal, owner: None, key: None }
}

fn pele(d: &mut Document, face: [f64; 3], prop: Propagation) -> Id {
    d.add_geometry(RefKind::SurfExtract { face, owner: None, prop, complement: false, expected: None, key: None })
}

fn intersecao(d: &mut Document, a: SurfRef, plano: PlaneRef) -> Id {
    d.add_geometry(RefKind::CurveIntersect { a, b: SurfRef::Plane(plano), which: 0, near: None })
}

fn retangulo_3d(d: &mut Document, z: f64, a: [f64; 2], b: [f64; 2]) -> Id {
    let points = [[a[0], a[1], z], [b[0], a[1], z], [b[0], b[1], z], [a[0], b[1], z]].map(pt).to_vec();
    d.add_geometry(RefKind::Polyline { points, closed: true })
}

fn copia_da_aresta(d: &mut Document, perto: [f64; 3]) -> Id {
    let r = recompute(d);
    let b = &r.bodies[0];
    let e = aresta_perto(b, perto);
    let m = ponto_medio(b, e);
    let curve = CurveRef::BodyEdge { pts: vec![m, m], key: b.edge_key(e).expect("aresta com chave") };
    d.add_geometry(RefKind::CurveCopy { curve, mais: vec![] })
}

fn ok(nome: &str, d: &Document) -> RecomputeResult {
    let r = recompute(d);
    if let Some(p) = problema_de_status(d, &r) {
        panic!("{nome}: {p}");
    }
    r
}

/// Volume e tamanho da caixa (não a posição: o lado da curva solta é arbitrário).
fn mede(nome: &str, d: &Document, vol: f64, tol: f64, tam: [f64; 3]) {
    let r = ok(nome, d);
    let v = volume_total(&r);
    assert!((v - vol).abs() <= tol, "{nome}: volume {v:.3}, esperado {vol:.3}");
    let (lo, hi) = caixa_da_malha(&r);
    for i in 0..3 {
        assert!((hi[i] - lo[i] - tam[i]).abs() < 0.02, "{nome}: eixo {i} mede {:.3}, esperado {:.3}", hi[i] - lo[i], tam[i]);
    }
}

fn fina(sketch: Id, dist: &str, t: &str) -> FeatureKind {
    let FeatureKind::Extrude(e) = ext(sketch, BoolOp::Add, dist) else { unreachable!() };
    FeatureKind::Extrude(Extrude { thin: Some(s(t)), ..e })
}

/// Bloco 100 x 50 x 10 com um canto na origem.
fn bloco() -> Document {
    let mut d = Document::new("bloco");
    let sk = sk_rect(&mut d, XY, [0., 0.], [100., 50.]);
    d.add_feature(ext(sk, BoolOp::Add, "10"));
    d
}

// ------------------------------------------------------------------ extrusão

#[test]
fn extrusao_de_curva_3d_e_de_projecao() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // retângulo solto no espaço: 20 x 10 x 5 = 1000
    let mut d = Document::new("curva");
    let c = retangulo_3d(&mut d, 7., [0., 0.], [20., 10.]);
    d.add_feature(ext(c, BoolOp::Add, "5"));
    mede("curva 3D", &d, 1000., 0.01, [20., 10., 5.]);
    // o mesmo retângulo projetado no plano XY: o sólido encosta em z = 0
    let mut d = Document::new("projeção");
    let c = retangulo_3d(&mut d, 7., [0., 0.], [20., 10.]);
    let p = d.add_geometry(RefKind::CurveProject { curve: CurveRef::Ref(c), plane: XY });
    d.add_feature(ext(p, BoolOp::Add, "5"));
    mede("projeção", &d, 1000., 0.01, [20., 10., 5.]);
    let (lo, hi) = caixa_envolvente(&d);
    assert!(lo[2].abs().min(hi[2].abs()) < 1e-3, "um lado em z = 0: {lo:?} {hi:?}");
}

#[test]
fn extrusao_do_contorno_de_uma_face_com_furo_sai_para_fora() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = bloco();
    let furo = sk_circulos(&mut d, XY, &[([50., 25.], 10.)]);
    let mut corte = ext(furo, BoolOp::Cut, "20");
    if let FeatureKind::Extrude(e) = &mut corte {
        e.reverse = true; // o esboço está embaixo do bloco: corta para cima
    }
    d.add_feature(corte);
    // face de cima inteira, com o furo: sobe 5 mm. Área 5000 − 100π, altura total 15
    let f = pele(&mut d, [5., 5., 10.], Propagation::Nenhuma);
    d.add_feature(ext(f, BoolOp::Add, "5"));
    let vol = (5000. - 100. * PI) * 15.;
    confere("contorno de face", &d, &Esperado::prisma(vol, [100., 50., 15.], [0., 0., 0.]));
}

#[test]
fn extrusao_da_intersecao_de_plano_com_o_corpo() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // plano z = 5 corta o bloco num retângulo de 100 x 50; 20 mm para qualquer lado soma 15 mm ao bloco
    // para cima (5 + 20 − 10) ou para baixo (20 − 5): 25 mm de altura dos dois jeitos
    let mut d = bloco();
    let corpo = pele(&mut d, [5., 5., 10.], Propagation::Completo);
    let p = plano(&mut d, OriginPlane::XY, "5");
    let c = intersecao(&mut d, SurfRef::Ref(corpo), p);
    d.add_feature(ext(c, BoolOp::Add, "20"));
    mede("plano x corpo", &d, 100. * 50. * 25., 1., [100., 50., 25.]);
}

#[test]
fn parede_fina_da_linha_de_intersecao_nasce_na_face() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // plano x = 30 corta a face de cima numa linha de 50 mm; parede de 4 x 8 sobe da face
    let mut d = bloco();
    let p = plano(&mut d, OriginPlane::YZ, "30");
    let c = intersecao(&mut d, face([50., 25., 10.], [0., 0., 1.]), p);
    d.add_feature(fina(c, "8", "4"));
    confere("plano x face", &d, &Esperado::prisma(50000. + 50. * 4. * 8., [100., 50., 18.], [0., 0., 0.]));
}

#[test]
fn extrusao_de_aresta_e_de_eixo() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // aresta circular de um cilindro r 10, h 20: outros 5 mm a partir da tampa, para dentro ou para fora
    let mut d = Document::new("aresta");
    let sk = sk_circulos(&mut d, XY, &[([0., 0.], 10.)]);
    d.add_feature(ext(sk, BoolOp::Add, "20"));
    let a = copia_da_aresta(&mut d, [-10., 0., 20.]);
    d.add_feature(ext(a, BoolOp::Add, "25"));
    // 25 mm a partir de z = 20: para fora soma 25 (total 45); para dentro cobre o cilindro e passa 5 (25)
    let r = ok("aresta", &d);
    let v = volume_total(&r) / (100. * PI);
    assert!((v - 45.).abs() < 0.05 || (v - 25.).abs() < 0.05, "altura equivalente {v}");
    // eixo X como linha de 1000 mm: parede fina de 2 x 5 = 10000
    let mut d = Document::new("eixo");
    let e = d.add_geometry(RefKind::CurveCopy { curve: CurveRef::Axis(OriginAxis::X), mais: vec![] });
    d.add_feature(fina(e, "5", "2"));
    mede("eixo", &d, 10000., 0.1, [1000., 2., 5.]);
}

#[test]
fn furo_no_centro_de_uma_aresta_circular_e_num_ponto() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // cilindro r 10, h 20, furo passante de 6 no centro da borda ou no ponto clicado: π(100 − 9)20
    for ponto in [false, true] {
        let mut d = Document::new("furo");
        let sk = sk_circulos(&mut d, XY, &[([0., 0.], 10.)]);
        d.add_feature(ext(sk, BoolOp::Add, "20"));
        let c = if ponto { d.add_geometry(RefKind::PointCoords { x: s("0"), y: s("0"), z: s("20"), frame: None }) } else { copia_da_aresta(&mut d, [-10., 0., 20.]) };
        let mut f = furo_passante(c, "6");
        if let FeatureKind::Hole(h) = &mut f {
            // o lado da borda é arbitrário: a direção escolhida manda
            h.dir = Some(AxisRef::Fixed { origin: [0.; 3], dir: [0., 0., -1.] });
        }
        d.add_feature(f);
        let v = volume_total(&ok("furo", &d));
        assert!((v - PI * 91. * 20.).abs() < 2., "ponto {ponto}: {v}");
    }
}

// ------------------------------------------------------------------ dobra por linha

/// Chapa de 2 mm, 100 x 50 (`largura` = Y), raio 2 e K 0,44.
fn chapa(largura: f64) -> Document {
    let mut d = Document::new("chapa");
    d.sheet = Some(SheetParams { thickness: s("2"), radius: s("2"), k: s("0.44"), flat: false, ..Default::default() });
    let sk = sk_rect(&mut d, XY, [0., 0.], [100., largura]);
    d.add_feature(FeatureKind::SmWall(SmWall { sketch: sk, reverse: false, offset: String::new(), mid: false, surface: None }));
    d
}

fn dobra(linha: Id) -> FeatureKind {
    FeatureKind::SmBend(SmBend { a: [0.; 3], b: [0.; 3], angle: s("90"), radius: None, flip: false, down: false, sketch: Some(linha), position: 0, cega: None })
}

/// Dobra de 90° com o centro da zona em x = `x`. Desenvolvimento da zona: π/2 (2 + 0,44·2) = 4,5239.
/// Cada perna plana tem a distância até a linha menos metade disso; por fora soma raio + espessura = 4.
/// Volume: pernas + quarto de anel π/4 (4² − 2²).
fn confere_dobra(nome: &str, d: &Document, x: f64, largura: f64) {
    let zona = PI / 2. * 2.88;
    let (p1, p2) = (x - zona / 2., 100. - x - zona / 2.);
    let vol = (p1 + p2) * 2. * largura + PI / 4. * 12. * largura;
    let r = ok(nome, d);
    let v = volume_total(&r);
    assert!((v - vol).abs() < 1., "{nome}: volume {v:.3}, esperado {vol:.3}");
    let (lo, hi) = caixa_da_malha(&r);
    let mut lados = [hi[0] - lo[0], hi[2] - lo[2]];
    lados.sort_by(f64::total_cmp);
    let mut certo = [p1 + 4., p2 + 4.];
    certo.sort_by(f64::total_cmp);
    assert!((hi[1] - lo[1] - largura).abs() < 0.02, "{nome}: largura {}", hi[1] - lo[1]);
    assert!((lados[0] - certo[0]).abs() < 0.02 && (lados[1] - certo[1]).abs() < 0.02, "{nome}: {lados:?}, esperado {certo:?}");
}

#[test]
fn dobra_por_linha_de_cada_origem() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // esboço
    let mut d = chapa(50.);
    let topo = plano(&mut d, OriginPlane::XY, "2");
    let mut data = SketchData::default();
    let mut al = || d.alloc();
    let (a, b) = (data.add_point(&mut al, 50., 0.), data.add_point(&mut al, 50., 50.));
    data.add_curve(&mut al, Curve::Line { a, b }, false);
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: topo, data }));
    d.add_feature(dobra(sk));
    confere_dobra("esboço", &d, 50., 50.);

    // linha 3D sobre a face
    let mut d = chapa(50.);
    let l = d.add_geometry(RefKind::LinePoints { a: pt([50., 0., 2.]), b: pt([50., 50., 2.]), start: s("0"), end: s("0") });
    d.add_feature(dobra(l));
    confere_dobra("linha 3D", &d, 50., 50.);

    // linha acima da chapa, projetada no plano da face
    let mut d = chapa(50.);
    let l = d.add_geometry(RefKind::LinePoints { a: pt([50., 0., 30.]), b: pt([50., 50., 30.]), start: s("0"), end: s("0") });
    let topo = plano(&mut d, OriginPlane::XY, "2");
    let p = d.add_geometry(RefKind::CurveProject { curve: CurveRef::Ref(l), plane: topo });
    d.add_feature(dobra(p));
    confere_dobra("projeção", &d, 50., 50.);

    // aresta guardada como polilinha
    let mut d = chapa(50.);
    let l = d.add_geometry(RefKind::CurveCopy { curve: CurveRef::Edge(vec![[50., 0., 2.], [50., 50., 2.]]), mais: vec![] });
    d.add_feature(dobra(l));
    confere_dobra("aresta", &d, 50., 50.);
}

#[test]
fn dobra_na_intersecao_do_plano_com_a_face_segue_o_modelo() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = chapa(50.);
    let p = plano(&mut d, OriginPlane::YZ, "50");
    let l = intersecao(&mut d, face([20., 25., 2.], [0., 0., 1.]), p);
    d.add_feature(dobra(l));
    confere_dobra("plano x face", &d, 50., 50.);

    // o plano anda para x = 30: a dobra vai junto
    let PlaneRef::Datum(pid) = p else { unreachable!() };
    if let Some(r) = d.references.iter_mut().find(|r| r.id == pid) {
        r.kind = RefKind::OffsetPlane { base: PlaneRef::Origin(OriginPlane::YZ), offset: s("30") };
    }
    confere_dobra("plano em 30", &d, 30., 50.);

    // a chapa alarga para 60: a linha cresce com a face
    let sk = d.features[0].id;
    set_rect(&mut d, sk, [0., 0.], [100., 60.]);
    confere_dobra("chapa de 60", &d, 30., 60.);
}

/// A dobra não declarava a linha entre as entradas: editar o esboço dela não refazia a dobra.
#[test]
fn a_dobra_declara_a_linha_que_usa() {
    assert!(Document::refs_of(&dobra(Id(42))).contains(&Id(42)));
}

// ------------------------------------------------------------------ recorte

fn recorte(perfil: Id, folga: &str) -> FeatureKind {
    FeatureKind::SmCut(SmCut { sketch: perfil, mode: 0, offset: s(folga), draft: s("0"), height: s("0"), flip: false, normal_face: false, passagem: None })
}

#[test]
fn recorte_de_cada_origem() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let caixa = [100., 50., 2.];
    // janela de 20 x 10 na chapa de 2 mm: 10000 − 400
    let mut d = chapa(50.);
    let topo = plano(&mut d, OriginPlane::XY, "2");
    let sk = sk_rect(&mut d, topo, [40., 20.], [60., 30.]);
    d.add_feature(recorte(sk, ""));
    mede("esboço", &d, 9600., 0.01, caixa);

    let mut d = chapa(50.);
    let c = retangulo_3d(&mut d, 2., [40., 20.], [60., 30.]);
    d.add_feature(recorte(c, ""));
    mede("curva 3D", &d, 9600., 0.01, caixa);

    let mut d = chapa(50.);
    let c = retangulo_3d(&mut d, 30., [40., 20.], [60., 30.]);
    let topo = plano(&mut d, OriginPlane::XY, "2");
    let p = d.add_geometry(RefKind::CurveProject { curve: CurveRef::Ref(c), plane: topo });
    d.add_feature(recorte(p, ""));
    mede("projeção", &d, 9600., 0.01, caixa);

    // tubo de raio 5 que atravessa a chapa: interseção com o plano da face, 10000 − 50π
    let mut d = chapa(50.);
    let cil = d.add_geometry(RefKind::SurfCylinder { point: pt([50., 25., 0.]), dir: AxisRef::Origin(OriginAxis::Z), radius: s("5"), start: s("10"), end: s("10") });
    let topo = plano(&mut d, OriginPlane::XY, "2");
    let c = intersecao(&mut d, SurfRef::Ref(cil), topo);
    d.add_feature(recorte(c, ""));
    mede("plano x superfície", &d, 10000. - 50. * PI, 1., caixa);
}

#[test]
fn recorte_pela_borda_de_um_furo_segue_o_furo() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // a borda do furo r 5 com folga de 3 abre um furo r 8; o furo passa a r 6 e a borda abre r 9
    let mut d = chapa(50.);
    let furo = sk_circulos(&mut d, XY, &[([50., 25.], 5.)]);
    d.add_feature(recorte(furo, ""));
    let a = copia_da_aresta(&mut d, [45., 25., 2.]);
    d.add_feature(recorte(a, "3"));
    mede("borda r 5", &d, 10000. - 2. * 64. * PI, 1., [100., 50., 2.]);
    set_circulo(&mut d, furo, [50., 25.], 6.);
    mede("borda r 6", &d, 10000. - 2. * 81. * PI, 1., [100., 50., 2.]);
}

// ------------------------------------------------------------------ aba por perfil e recusas

#[test]
fn aba_por_perfil_de_linha_3d() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // cadeia em L de 30 + 20 (canto por fora) no plano XZ, 40 mm de comprimento em Y, chapa de 2
    let mut d = Document::new("perfil");
    d.sheet = Some(SheetParams { thickness: s("2"), radius: s("2"), k: s("0.44"), flat: false, ..Default::default() });
    let points = [[0., 0., 0.], [30., 0., 0.], [30., 0., 20.]].map(pt).to_vec();
    let c = d.add_geometry(RefKind::Polyline { points, closed: false });
    d.add_feature(FeatureKind::SmProfileFlange(SmProfileFlange { sketch: c, l1: s("40"), l2: String::new(), radius: None, flip: false }));
    let r = ok("aba por perfil", &d);
    let (lo, hi) = caixa_da_malha(&r);
    assert!((hi[1] - lo[1] - 40.).abs() < 0.02, "comprimento {}", hi[1] - lo[1]);
    // a espessura cai para dentro (30 x 20) ou para fora do L (32 x 22)
    let t = [hi[0] - lo[0], hi[2] - lo[2]];
    assert!([[30., 20.], [32., 22.]].iter().any(|e| (t[0] - e[0]).abs() < 0.05 && (t[1] - e[1]).abs() < 0.05), "{t:?}");
}

#[test]
fn entrada_que_nao_serve_diz_o_que_fazer() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let erro = |d: &Document, id: Id| match recompute(d).status[&id].clone() {
        Status::Error(m) => m,
        x => panic!("esperava erro, veio {x:?}"),
    };
    // plano inteiro não tem contorno
    let mut d = Document::new("plano");
    let PlaneRef::Datum(p) = plano(&mut d, OriginPlane::XY, "5") else { unreachable!() };
    let e = d.add_feature(ext(p, BoolOp::Add, "5"));
    assert!(erro(&d, e).contains("interseção"), "{}", erro(&d, e));
    // face cilíndrica não é perfil plano
    let mut d = Document::new("cilindro");
    let sk = sk_circulos(&mut d, XY, &[([0., 0.], 10.)]);
    d.add_feature(ext(sk, BoolOp::Add, "20"));
    let f = pele(&mut d, [-10., 0., 10.], Propagation::Nenhuma);
    let e = d.add_feature(ext(f, BoolOp::Add, "5"));
    assert!(erro(&d, e).contains("não é uma face plana"), "{}", erro(&d, e));
    // recorte com linha aberta
    let mut d = chapa(50.);
    let l = d.add_geometry(RefKind::LinePoints { a: pt([50., 0., 2.]), b: pt([50., 50., 2.]), start: s("0"), end: s("0") });
    let e = d.add_feature(recorte(l, ""));
    assert!(erro(&d, e).contains("perfil fechado"), "{}", erro(&d, e));
}

// ------------------------------------------------------------------ arquivo

#[test]
fn arquivo_antigo_com_sketch_abre_igual() {
    // o campo gravado continua um número com o nome `sketch`
    let antigo = r#"{"sketch":7,"op":"Add","extent":{"Blind":"10"},"reverse":false,"taper":"0","thin":null}"#;
    let e: Extrude = serde_json::from_str(antigo).expect("extrusão antiga");
    assert_eq!(e.sketch, Id(7));
    assert_eq!(serde_json::to_value(&e).unwrap()["sketch"], serde_json::json!(7));

    // com esboço e com interseção: salva, abre e dá o mesmo documento
    let mut d = bloco();
    let p = plano(&mut d, OriginPlane::YZ, "30");
    let c = intersecao(&mut d, face([50., 25., 10.], [0., 0., 1.]), p);
    d.add_feature(fina(c, "8", "4"));
    let volta = Document::from_json(&d.to_json()).expect("abre");
    assert_eq!(volta.features, d.features);
    assert_eq!(volta.references, d.references);
    if fenkra_kernel::AVAILABLE {
        confere("reaberto", &volta, &Esperado::prisma(51600., [100., 50., 18.], [0., 0., 0.]));
    }
}
