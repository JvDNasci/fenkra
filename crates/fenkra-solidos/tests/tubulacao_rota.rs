// SPDX-License-Identifier: LGPL-2.1-or-later
//! B127: rota de tubo dobrado por pontos, do documento ao sólido.
//!
//! Conta à mão da rota padrão (0,0,0) (300,0,0) (300,200,0) (300,200,250), raio 50, tubo 25 x 2:
//! retos 250 + 100 + 200, dois arcos de 50·π/2 = 78,5398; desenvolvido 707,0796. Área do tubo
//! π·(12,5² − 10,5²) = 144,5133; volume 144,5133 · 707,0796 = 102 182 mm³. Caixa: x de 0 a 312,5;
//! y de −12,5 a 212,5; z de −12,5 a 250.

use fenkra_core::{Document, FeatureKind, Id};
use fenkra_solidos::rota_tubo::{atualizar, criar, ler, refazer_pontos, rotas, ParamRota};
use fenkra_solidos::st_dobra_maquina::rota_do_tubo;
use fenkra_solidos::{recompute, structural_members, tubos_dobrados, RecomputeResult, Status};
use std::f64::consts::PI;

fn caixa(r: &RecomputeResult) -> ([f64; 3], [f64; 3]) {
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in r.bodies.iter().flat_map(|b| b.mesh.positions.chunks_exact(3)) {
        for k in 0..3 {
            lo[k] = lo[k].min(f64::from(p[k]));
            hi[k] = hi[k].max(f64::from(p[k]));
        }
    }
    (lo, hi)
}

fn volume(r: &RecomputeResult) -> f64 {
    r.bodies.iter().map(|b| b.mass.volume).sum()
}

fn nova(p: &ParamRota) -> (Document, Id) {
    let mut d = Document::new("rota");
    let id = criar(&mut d, p).unwrap();
    (d, id)
}

#[test]
fn a_rota_vira_um_tubo_com_a_tabela_da_conta() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let p = ParamRota::default();
    let (d, id) = nova(&p);
    let r = recompute(&d);
    assert_eq!(r.status[&id], Status::Ok, "{:?}", r.status[&id]);
    assert_eq!(structural_members(&d).len(), 1, "a rota é um tubo só");
    let esperado = PI * (12.5f64.powi(2) - 10.5f64.powi(2)) * 707.079_632_7;
    assert!((volume(&r) - esperado).abs() < 0.003 * esperado, "{} contra {esperado}", volume(&r));
    let (lo, hi) = caixa(&r);
    for (k, (a, b)) in [(0., 312.5), (-12.5, 212.5), (-12.5, 250.)].into_iter().enumerate() {
        assert!((lo[k] - a).abs() < 0.3 && (hi[k] - b).abs() < 0.3, "eixo {k}: {lo:?} {hi:?}");
    }
    // a tabela que a dobradeira recebe sai do modelo, não da janela, e refaz os pontos
    let tubos = tubos_dobrados(&d);
    assert_eq!(tubos.len(), 1);
    let t = rota_do_tubo(&tubos[0]).unwrap();
    for (l, e) in t.retos.iter().zip([250., 100., 200.]) {
        assert!((l - e).abs() < 1e-6, "{:?}", t.retos);
    }
    assert!((t.dobras[1].rotacao.abs() - 90.).abs() < 1e-6);
    let volta = refazer_pontos(&p.tabela().unwrap(), &p.pontos).unwrap();
    for (a, b) in volta.iter().zip(&p.pontos) {
        assert!((0..3).all(|k| (a[k] - b[k]).abs() < 1e-9), "{a:?} contra {b:?}");
    }
}

#[test]
fn raio_diferente_em_cada_canto() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (d, id) = nova(&ParamRota { raios: vec![50., 80.], ..Default::default() });
    let r = recompute(&d);
    assert_eq!(r.status[&id], Status::Ok, "{:?}", r.status[&id]);
    // retos 250 + (200 − 50 − 80 = 70) + (250 − 80 = 170); arcos (50 + 80)·π/2 = 204,2035
    let esperado = PI * (12.5f64.powi(2) - 10.5f64.powi(2)) * (490. + 204.203_522);
    assert!((volume(&r) - esperado).abs() < 0.003 * esperado, "{} contra {esperado}", volume(&r));
}

#[test]
fn minimos_digitados_viram_aviso_no_comando() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (d, id) = nova(&ParamRota { raio_min: 60., reto_min: 120., ..Default::default() });
    match &recompute(&d).status[&id] {
        Status::Warning(t) => assert!(t.contains("60.0") && t.contains("trecho reto 2"), "{t}"),
        outro => panic!("esperava aviso, veio {outro:?}"),
    }
    // no limite exato não há aviso
    let (d, id) = nova(&ParamRota { raio_min: 50., reto_min: 100., ..Default::default() });
    assert_eq!(recompute(&d).status[&id], Status::Ok);
}

#[test]
fn salvar_reabrir_e_desfazer_guardam_a_rota() {
    let p = ParamRota { nome: "Freio dianteiro".into(), raio_min: 40., raios: vec![50., 60.], ..Default::default() };
    let (d, id) = nova(&p);
    let volta: Document = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
    assert_eq!(volta, d);
    assert_eq!(ler(&volta, id).as_ref(), Some(&p));
    // editar e voltar ao instantâneo (é assim que o desfazer do programa trabalha)
    let mut e = d.clone();
    let q = ParamRota { pontos: vec![[0.; 3], [400., 0., 0.], [400., 200., 0.], [400., 200., 250.]], ..p.clone() };
    atualizar(&mut e, id, &q).unwrap();
    assert_eq!(rotas(&e), vec![(id, q)]);
    assert_eq!(rotas(&d), vec![(id, p)]);
}

#[test]
fn mudar_um_raio_nao_apaga_a_expressao_do_diametro() {
    let (mut d, id) = nova(&ParamRota::default());
    d.add_param("bitola", "25", fenkra_core::Unit::Comprimento).unwrap();
    if let Some(FeatureKind::StructMember(m)) = d.feature_mut(id).map(|f| &mut f.kind) {
        m.dims[0] = "bitola".into();
    }
    let mut p = ler(&d, id).unwrap();
    assert_eq!(p.diametro, 25.);
    p.raios[1] = 70.;
    atualizar(&mut d, id, &p).unwrap();
    let Some(FeatureKind::StructMember(m)) = d.feature(id).map(|f| &f.kind) else { panic!() };
    assert_eq!(m.dims[0], "bitola");
    assert_eq!(ler(&d, id).unwrap().raios, vec![50., 70.]);
}
