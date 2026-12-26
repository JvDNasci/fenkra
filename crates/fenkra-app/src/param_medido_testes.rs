// SPDX-License-Identifier: LGPL-2.1-or-later
//! Parâmetro medido na peça calculada: segue a medida, para quando persegue a si mesmo, quando o
//! elemento some e quando a leitura não é exata.

use super::*;
use fenkra_core::sketch::Curve;
use fenkra_core::*;
use fenkra_solidos::{recompute, RecomputeResult, Status};
use std::f64::consts::PI;

fn ids(base: u64) -> impl FnMut() -> Id {
    let mut n = base;
    move || {
        n += 1;
        Id(n)
    }
}

fn extrudar(d: &mut Document, data: SketchData, altura: &str) -> Id {
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind(altura.into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }))
}

/// Bloco 10 × 20 × h (parâmetro, 30), com a medida entre o topo e a base e a medida da área da base.
fn bloco() -> (Document, Id, Id) {
    let mut d = Document::new("medido");
    d.add_param("h", "30", Unit::Comprimento).unwrap();
    let mut data = SketchData::default();
    data.add_rect(&mut ids(9_200_000), [-5., -10.], [5., 10.], false);
    extrudar(&mut d, data, "h");
    let r = calcular(&d);
    let (topo, base) = (face(&r, 0, 1.), face(&r, 0, -1.));
    let altura = d.add_medida(ModoMedida::Entre, vec![topo], vec![base.clone()], false);
    let area = d.add_medida(ModoMedida::Item, vec![base], vec![], false);
    (d, altura, area)
}

/// Face plana do corpo `b` com a normal em ±Z.
fn face(r: &RecomputeResult, b: usize, z: f64) -> RefMedida {
    let b = &r.bodies[b];
    let j = b.mesh.face_info.iter().position(|f| f.kind == 0 && (f.dir[2] - z).abs() < 1e-6).expect("face");
    RefMedida { elem: ElemMedida::Face, ponto: b.mesh.face_info[j].point, face: Some(b.face_key(j).expect("chave v2")), aresta: None }
}

fn calcular(d: &Document) -> RecomputeResult {
    let r = recompute(d);
    for f in &d.features {
        assert!(matches!(r.status.get(&f.id), Some(Status::Ok)), "{}: {:?}", f.name, r.status.get(&f.id));
    }
    r
}

/// O que o programa faz sozinho depois de uma edição: calcula, lê as medidas e repete enquanto muda.
/// Devolve o último resultado e quantos cálculos foram feitos.
fn assentar(d: &mut Document) -> (RecomputeResult, usize) {
    for rodada in 0..20 {
        let r = calcular(d);
        if !atualizar(d, &r, rodada).valor {
            return (r, rodada + 1);
        }
    }
    panic!("não parou em 20 cálculos");
}

fn expr<'a>(d: &'a Document, nome: &str) -> &'a str {
    &d.params.iter().find(|p| p.name == nome).unwrap().expr
}

fn problema(d: &Document, nome: &str) -> Option<ProblemaMedida> {
    d.params.iter().find(|p| p.name == nome).unwrap().medido.clone().unwrap().problema
}

fn caixa(r: &RecomputeResult, b: usize) -> ([f32; 3], [f32; 3]) {
    r.bodies[b].mesh.positions.chunks_exact(3).fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), p| {
        (std::array::from_fn(|i| lo[i].min(p[i])), std::array::from_fn(|i| hi[i].max(p[i])))
    })
}

#[test]
fn parametro_segue_a_medida_e_a_peca_segue_o_parametro() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (mut d, altura, _) = bloco();
    d.add_param_medido("M", altura, "Plano a plano", "30", Unit::Comprimento).unwrap();
    // pino de raio 2 em outro corpo, com o dobro da altura medida
    d.active_collector = d.add_collector("Pino");
    let mut data = SketchData::default();
    let mut al = ids(9_300_000);
    let c = data.add_point(&mut al, 40., 0.);
    data.add_curve(&mut al, Curve::Circle { c, r: 2. }, false);
    extrudar(&mut d, data, "M*2");
    let (r, n) = assentar(&mut d);
    assert_eq!((n, expr(&d, "M")), (1, "30"));
    // π·2²·60 = 753,98 mm³
    assert!((r.bodies[1].mass.volume - PI * 4. * 60.).abs() < 0.01, "{}", r.bodies[1].mass.volume);

    // o bloco cresce para 45: um cálculo a mais e o pino vai a 90
    d.params.iter_mut().find(|p| p.name == "h").unwrap().expr = "45".into();
    let (r, n) = assentar(&mut d);
    assert_eq!((n, expr(&d, "M")), (2, "45"));
    assert_eq!(problema(&d, "M"), None);
    // 10·20·45 = 9000 mm³ e π·2²·90 = 1130,97 mm³
    assert!((r.bodies[0].mass.volume - 9000.).abs() < 1e-3);
    assert!((r.bodies[1].mass.volume - PI * 4. * 90.).abs() < 0.01, "{}", r.bodies[1].mass.volume);
    let (lo, hi) = caixa(&r, 1);
    assert!(lo[2].abs() < 1e-4 && (hi[2] - 90.).abs() < 1e-4, "{lo:?} {hi:?}");

    // grava e abre com a ligação; calcular de novo não muda nada
    let mut lido = Document::from_json(&d.to_json()).unwrap();
    assert_eq!((&lido.params, &lido.medidas), (&d.params, &d.medidas));
    assert_eq!(assentar(&mut lido).1, 1);
}

#[test]
fn quem_faz_o_elemento_medido_nao_pode_usar_o_parametro() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (mut d, altura, _) = bloco();
    d.add_param_medido("M", altura, "Plano a plano", "30", Unit::Comprimento).unwrap();
    // a altura do bloco passa a ser a altura medida mais 1: cresceria para sempre
    d.params.iter_mut().find(|p| p.name == "h").unwrap().expr = "M + 1".into();
    let (r, n) = assentar(&mut d);
    assert_eq!((n, expr(&d, "M")), (1, "30"), "para no primeiro cálculo, com o último valor");
    assert!(matches!(problema(&d, "M"), Some(ProblemaMedida::Circulo(_))), "{:?}", problema(&d, "M"));
    assert!((r.bodies[0].mass.volume - 10. * 20. * 31.).abs() < 1e-3);
    let av = d.avisos_param();
    let t = crate::param_ui::avisos_do_param_texto(&av, d.params[1].id).unwrap();
    assert!(t.contains('M') && !t.contains("{}"), "{t}");
    // desfeito o círculo, volta a seguir e o aviso some
    d.params.iter_mut().find(|p| p.name == "h").unwrap().expr = "50".into();
    assentar(&mut d);
    assert_eq!((expr(&d, "M"), problema(&d, "M")), ("50", None));
}

#[test]
fn corte_posterior_que_muda_a_propria_medida_para_com_aviso() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (mut d, _, area) = bloco();
    // área da base: 10·20 = 200 mm²
    d.add_param_medido("A", area, "Área", "200", Unit::Numero).unwrap();
    // furo cego de raio A/100 na própria base: quanto maior a área, maior o furo, menor a área
    d.add_feature(FeatureKind::Primitive(Primitive { kind: PrimKind::Cilindro, plane: PlaneRef::Origin(OriginPlane::XY), a: "A/100".into(), b: "5".into(), c: "0".into(), d: "0".into(), op: BoolOp::Cut }));
    let (_, n) = assentar(&mut d);
    // raio 2: 200 − π·2² = 187,434; no cálculo seguinte ainda mudaria (188,963) e ele para
    assert_eq!((n, expr(&d, "A")), (2, "187.434"));
    assert_eq!(problema(&d, "A"), Some(ProblemaMedida::NaoEstabiliza));
    assert_eq!(d.avisos_param().len(), 1);
}

#[test]
fn elemento_que_some_e_leitura_aproximada_nao_passam_por_valor_novo() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (mut d, altura, area) = bloco();
    let r = calcular(&d);
    let nomes = |m: Id, d: &Document| seguiveis(&r, d.medida(m).unwrap()).iter().map(|l| l.rotulo).collect::<Vec<_>>();
    // a distância mínima entre faces e o perímetro saem da malha: ficam de fora
    assert_eq!(nomes(altura, &d), ["Ângulo", "Plano a plano"]);
    assert_eq!(nomes(area, &d), ["Área"]);
    // ponto solto, sem chave, não segue a peça
    let solta = d.add_medida(ModoMedida::Item, vec![RefMedida { elem: ElemMedida::Face, ponto: [0., 0., 30.], face: None, aresta: None }], vec![], false);
    assert!(nomes(solta, &d).is_empty());

    d.add_param_medido("M", altura, "Plano a plano", "30", Unit::Comprimento).unwrap();
    d.add_param_medido("G", area, "Perímetro", "60", Unit::Comprimento).unwrap();
    let ext = d.features.iter().find(|f| matches!(f.kind, FeatureKind::Extrude(_))).unwrap().id;
    let m = atualizar(&mut d, &r, 0);
    assert!(!m.valor && m.pararam.len() == 1);
    assert_eq!(problema(&d, "G"), Some(ProblemaMedida::DaMalha));
    // a extrusão sai: o valor fica no último, avisado
    d.feature_mut(ext).unwrap().suppressed = true;
    let r = recompute(&d);
    atualizar(&mut d, &r, 0);
    assert_eq!((expr(&d, "M"), problema(&d, "M")), ("30", Some(ProblemaMedida::Perdida)));
}

#[test]
fn numero_e_nome_do_parametro() {
    assert_eq!(numero(19.999998, Unidade::Mm), "20");
    assert_eq!(numero(-0.0000001, Unidade::Mm), "0");
    assert_eq!(numero(12.34567, Unidade::Mm2), "12.346");
    assert_eq!(numero(33.333333, Unidade::Grau), "33.33333");
    // nome de parâmetro só aceita letra sem acento
    assert_eq!(nome_de("Diâmetro"), "Diametro");
    assert_eq!(nome_de("Área"), "Area");
    let mut d = Document::new("nome");
    for r in medir::ROTULOS {
        let n = d.unique_name(&nome_de(r));
        d.add_param(&n, "1", Unit::Numero).unwrap_or_else(|e| panic!("{r}: {e}"));
    }
}
