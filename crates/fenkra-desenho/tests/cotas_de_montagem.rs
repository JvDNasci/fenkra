// SPDX-License-Identifier: LGPL-2.1-or-later
//! B614: cota entre pontos em vista de montagem, com o identificador da peça mais o componente.

use fenkra_core::sketch::Curve;
use fenkra_core::*;
use fenkra_desenho::detalhar::{conferir, detalhar, CotaEntre, Detalhado, Pedido, Vista};
use fenkra_desenho::layout::dim_value;
use fenkra_desenho::source::Models;
use fenkra_desenho::*;
use fenkra_montagem::{Assembly, NodeKind, Placement};

/// Placa 100 × 60 × 10 com um furo em (20, 30).
fn placa() -> Document {
    let mut d = Document::new("Placa");
    let mut data = SketchData::default();
    let mut n = 17_000_000u64;
    let mut al = move || {
        n += 1;
        Id(n)
    };
    let ids: Vec<Id> = [[0., 0.], [100., 0.], [100., 60.], [0., 60.]].iter().map(|p| data.add_point(&mut al, p[0], p[1])).collect();
    for i in 0..4 {
        data.add_curve(&mut al, Curve::Line { a: ids[i], b: ids[(i + 1) % 4] }, false);
    }
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind("10".into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    let mut data = SketchData::default();
    let p = data.add_point(&mut al, 20., 30.);
    data.add_curve(&mut al, Curve::Point { p }, false);
    let sketch = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    let furo = d.add_feature(FeatureKind::Hole(Hole { sketch, kind: HoleKind::Simples, diameter: "8".into(), depth: Extent::ThroughAll, thread: None, thread_modeled: false, standard: None, points: vec![], dir: None, reverse: true, tip: None, taper: "0".into(), left_hand: false, extra: Default::default() }));
    d.feature_mut(furo).unwrap().name = "Furos".into();
    d
}

fn lugar(origin: [f64; 3]) -> Placement {
    Placement { origin, ..Default::default() }
}

/// Placa A na origem, Placa B girada 90° em (1000, 200) e um subconjunto em (500, 0) com uma placa
/// em (0, 100).
fn montagem() -> (Assembly, Assembly) {
    let peca = || NodeKind::Part { path: "placa.fkp".into() };
    let mut sub = Assembly::new("Conj");
    sub.add_component("Placa", peca(), lugar([0., 100., 0.]), None);
    let mut a = Assembly::new("Geral");
    a.add_component("Placa A", peca(), lugar([0.; 3]), None);
    let girada = Placement { origin: [1000., 200., 0.], rot: [[0., 1., 0.], [-1., 0., 0.], [0., 0., 1.]] };
    a.add_component("Placa B", peca(), girada, None);
    a.add_component("Conj", NodeKind::SubAssembly { path: "conj.fka".into() }, lugar([500., 0., 0.]), None);
    (a, sub)
}

fn cota(para: &str, tipo: DimKind) -> CotaEntre {
    CotaEntre { de: "furo:Placa A/Furos#1".into(), para: para.into(), tipo, vista: None }
}

fn gerar(nome: &str, entre: Vec<CotaEntre>) -> Result<(Detalhado, Models, std::path::PathBuf), String> {
    let dir = std::env::temp_dir().join(format!("fenkra_cota_asm_{nome}_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (a, sub) = montagem();
    std::fs::write(dir.join("placa.fkp"), placa().to_json()).unwrap();
    std::fs::write(dir.join("conj.fka"), sub.to_json()).unwrap();
    std::fs::write(dir.join("geral.fka"), a.to_json()).unwrap();
    let fonte = Source { path: "geral.fka".into(), display_state: String::new(), hidden: vec![] };
    let mut m = Models::new(Some(dir.clone()));
    let p = Pedido { vistas: vec![Vista::Superior], entre, ..Default::default() };
    detalhar(&fonte, &mut m, &p).map(|d| (d, m, dir))
}

fn valores(det: &Detalhado, m: &mut Models) -> Vec<f64> {
    det.desenho
        .dims
        .iter()
        .filter(|c| !c.alvos.is_empty())
        .map(|c| {
            let v = det.desenho.view(c.view).unwrap();
            let p = m.proj(&det.desenho, c.view);
            let atual = fenkra_desenho::pontos::viva(c, &v.source, m).0;
            dim_value(&atual, v, &p).unwrap().0
        })
        .collect()
}

#[test]
fn cotas_entre_componentes_e_dentro_de_subconjunto() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // furo da B girada: (1000 - 30, 200 + 20) = (970, 220); do subconjunto: (520, 130)
    let entre = vec![
        cota("furo:Placa B/Furos#1", DimKind::Horizontal),
        cota("furo:Placa B/Furos#1", DimKind::Vertical),
        cota("furo:Conj/Placa/Furos#1", DimKind::Horizontal),
        cota("furo:Conj/Placa/Furos#1", DimKind::Vertical),
    ];
    let (det, mut m, dir) = gerar("ok", entre).unwrap();
    let v = valores(&det, &mut m);
    assert!(v.len() == 4 && v.iter().zip([950., 190., 500., 100.]).all(|(a, b)| (a - b).abs() < 0.05), "{v:?}");
    let ix = fenkra_desenho::pontos::indice(&mut m, &det.desenho.views[0].source).unwrap();
    assert!(ix.listar().iter().any(|x| x.0 == "furo:Conj/Placa/Furos#1"), "{:?}", ix.listar());

    // sem a placa B, as duas cotas que iam até ela avisam
    let mut sem = montagem().0;
    sem.nodes.retain(|n| n.name != "Placa B");
    std::fs::write(dir.join("geral.fka"), sem.to_json()).unwrap();
    let mut m = Models::new(Some(dir));
    let c = conferir(&det.desenho, &mut m);
    assert_eq!(c.cotas_perdidas.len(), 2, "{:?}", c.cotas_perdidas);
    assert!(c.cotas_perdidas.iter().all(|x| x.contains("sumiu")), "{:?}", c.cotas_perdidas);
}

#[test]
fn componente_errado_diz_quais_existem() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let e = gerar("errado", vec![cota("furo:Placa C/Furos#1", DimKind::Horizontal)]).err().unwrap();
    assert!(e.starts_with("cota 1:") && e.contains("Placa A") && e.contains("Conj/Placa"), "{e}");
}
