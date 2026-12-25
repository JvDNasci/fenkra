// SPDX-License-Identifier: LGPL-2.1-or-later
//! B631: `verificar_soldas` na sessão, com o L de referência (base a 19,6 % com 2 kN para baixo).

use fenkra_cli::pasta::Pasta;
use fenkra_cli::{Isolamento, Sessao};
use fenkra_core::*;
use serde_json::json;

fn s(x: &str) -> String {
    x.into()
}

fn membro(d: &mut Document, nome: &str, a: [f64; 3], b: [f64; 3], dims: [&str; 2], recuo: &str) {
    let l = CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(a), b: PointRef::Fixed(b), start: s("0"), end: s("0") }));
    let id = d.add_feature(FeatureKind::StructMember(StructMember {
        paths: vec![l],
        family: s("Tubo quadrado"),
        designation: dims.join("x"),
        kind: SectionKind::TuboQuadrado,
        dims: dims.iter().map(|x| s(x)).collect(),
        anchor: 0,
        angle: s("0"),
        off_x: s("0"),
        off_y: s("0"),
        ext1: s(recuo),
        ext2: s("0"),
        corner: CornerMode::Nenhum,
        gap: s("0"),
        joints: vec![],
        material: String::new(),
        mirror: false,
        tube_bend: None,
        fit: Default::default(),
    }));
    d.feature_mut(id).unwrap().name = nome.into();
}

#[test]
fn verificar_soldas_pela_sessao() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("L");
    membro(&mut d, "Pilar", [0.; 3], [0., 0., 400.], ["60", "4"], "0");
    membro(&mut d, "Braço", [0., 0., 350.], [300., 0., 350.], ["50", "4"], "-30");
    d.add_feature(FeatureKind::StructPlate(StructPlate::nova([0.; 3], "16", "50")));
    let mut w = StructWeld::novo("5");
    for p in [[30., 0., 200.], [-30., 0., 200.], [0., 30., 200.], [0., -30., 200.]] {
        w.adicionar(p, None);
    }
    w.picking_b = true;
    w.adicionar([60., 0., 0.], None);
    d.add_feature(FeatureKind::StructWeld(w));
    let pasta = std::env::temp_dir().join(format!("fenkra-verificar-soldas-{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    std::fs::write(pasta.join("l.fkp"), d.to_json()).unwrap();
    let mut x = Sessao::nova(Pasta::nova(&pasta).unwrap(), Isolamento::Local);
    x.executar("abrir", &json!({ "arquivo": "l.fkp" })).unwrap();
    // sem apoio: não some, volta com o motivo
    let r = x.executar("verificar_soldas", &json!({})).unwrap();
    assert_eq!((r["nao_verificadas"].as_u64(), r["linhas"][0]["estado"].as_str()), (Some(1), Some("nao_verificada")), "{r}");
    assert!(r["linhas"][0]["motivo"].as_str().unwrap().contains("sem apoio"));
    let base = json!([{ "ponto": [0, 0, 0], "tipo": "engaste" }]);
    let r = x.executar("verificar_soldas", &json!({ "apoios": base, "cargas": [{ "ponto": [300, 0, 350], "forca": [0, 0, -2000] }] })).unwrap();
    let u = r["linhas"][0]["aproveitamento"].as_f64().unwrap();
    assert!((u - 0.196).abs() < 0.001, "{r}");
    assert_eq!(r["linhas"][0]["perna_minima"], 3.);
    assert!(r["aviso"].as_str().unwrap().contains("engenheiro") && r["memorial"].as_str().unwrap().contains("aproveitamento"));
    // a mesma carga espalhada no braço de 300 mm pesa menos na base; eletrodo mais fraco pesa mais
    let q = json!({ "apoios": base, "distribuidas": [{ "barra": "Braço", "q": [0, 0, -2000. / 300.] }] });
    let meio = x.executar("verificar_soldas", &q).unwrap()["linhas"][0]["aproveitamento"].as_f64().unwrap();
    assert!(meio < u && meio > 0.4 * u, "{meio}");
    // nada ficou gravado na peça
    assert_eq!(x.executar("verificar_soldas", &json!({})).unwrap()["nao_verificadas"], 1);
    // argumento errado é recusado com o nome do campo
    for a in [json!({ "fw": -1 }), json!({ "apoios": [{ "ponto": [0, 0] }] }), json!({ "distribuidas": [{ "barra": "Nada", "q": [0, 0, 1] }] }), json!({ "xis": 1 })] {
        assert!(x.executar("verificar_soldas", &a).is_err(), "{a}");
    }
    let _ = std::fs::remove_dir_all(&pasta);
}
