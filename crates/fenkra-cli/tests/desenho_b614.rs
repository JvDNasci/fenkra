// SPDX-License-Identifier: LGPL-2.1-or-later
//! B614 pela linha de comando: perfil de 3 m interrompido em A3 com cota de 3000, saindo em PDF, SVG,
//! DXF e DWG; o DWG relido tem as mesmas entidades e camadas do DXF.

use fenkra_cli::pasta::Pasta;
use fenkra_cli::{Isolamento, Sessao};
use fenkra_core::sketch::Curve;
use fenkra_core::*;
use serde_json::{json, Value};

fn perfil() -> Document {
    let mut d = Document::new("Perfil");
    let mut data = SketchData::default();
    let mut n = 13_000_000u64;
    let mut al = move || {
        n += 1;
        Id(n)
    };
    let p: Vec<Id> = [[0., 0.], [3000., 0.], [3000., 40.], [0., 40.]].iter().map(|q: &[f64; 2]| data.add_point(&mut al, q[0], q[1])).collect();
    for i in 0..4 {
        data.add_curve(&mut al, Curve::Line { a: p[i], b: p[(i + 1) % 4] }, false);
    }
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind("40".into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    d
}

fn contagem(bytes: &[u8]) -> (usize, Vec<String>) {
    let d = fenkra_dxf::ler(bytes).unwrap();
    let mut camadas: Vec<String> = d.itens.iter().map(|i| i.camada.clone()).collect();
    camadas.sort();
    camadas.dedup();
    (d.itens.len(), camadas)
}

#[test]
fn perfil_interrompido_sai_nos_quatro_formatos() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = std::env::temp_dir().join(format!("fenkra-cli-b614-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("perfil.fkp"), perfil().to_json()).unwrap();
    let mut s = Sessao::nova(Pasta::nova(&dir).unwrap(), Isolamento::Local);
    let r = s
        .executar("detalhar", &json!({ "peca": "perfil.fkp", "formato": "A3", "vistas": ["frente"], "interromper": true, "cotas_em": "cadeia", "saida": ["p.pdf", "p.svg", "p.dxf", "p.dwg"], "sobrescrever": true }))
        .unwrap();
    let valores: Vec<f64> = r["cotas"].as_array().unwrap().iter().map(|c: &Value| c["valor"].as_f64().unwrap()).collect();
    assert!(valores.contains(&3000.), "{r}");
    assert_eq!(r["conferencia"]["fora_da_folha"], 0, "{r}");
    assert_eq!(r["conferencia"]["sobrepostos"], json!([]), "{r}");
    assert!(std::fs::read(dir.join("p.pdf")).unwrap().starts_with(b"%PDF"));
    assert!(std::fs::read_to_string(dir.join("p.svg")).unwrap().contains(">3000<"));
    let dxf = std::fs::read(dir.join("p.dxf")).unwrap();
    let dwg = fenkra_conversor::dwg::para_dxf(&dir.join("p.dwg")).unwrap();
    assert_eq!(contagem(&dxf), contagem(&dwg));
    if let Some(destino) = std::env::var_os("FENKRA_EXEMPLOS_SAIDA") {
        for f in ["p.pdf", "p.svg", "p.dxf", "p.dwg", "perfil.fkp"] {
            let _ = std::fs::copy(dir.join(f), std::path::Path::new(&destino).join(f));
        }
    }
    // cunha em XZ: a face inclinada aparece na frente. Com auxiliar ou com corte, as marcas na frente
    // não podem fazer a folha cair na menor escala
    let mut cunha = perfil();
    for f in &mut cunha.features {
        if let FeatureKind::Sketch(sk) = &mut f.kind {
            sk.plane = PlaneRef::Origin(OriginPlane::XZ);
            for (p, q) in sk.data.points.iter_mut().zip([[0., 0.], [80., 0.], [80., 20.], [40., 50.]]) {
                (p.x, p.y) = (q[0], q[1]);
            }
        }
    }
    std::fs::write(dir.join("cunha.fkp"), cunha.to_json()).unwrap();
    for segunda in ["auxiliar", "corte"] {
        let r = s.executar("detalhar", &json!({ "peca": "cunha.fkp", "formato": "A3", "vistas": ["frente", segunda], "saida": ["c.pdf"], "sobrescrever": true })).unwrap();
        assert_eq!(r["avisos"], json!([]), "{segunda}: {r}");
        assert_eq!(r["conferencia"]["fora_da_folha"], 0, "{segunda}: {r}");
        assert_ne!(r["escala"], "1:100", "{segunda}: {r}");
        if let Some(destino) = std::env::var_os("FENKRA_EXEMPLOS_SAIDA") {
            let _ = std::fs::copy(dir.join("c.pdf"), std::path::Path::new(&destino).join(format!("{segunda}.pdf")));
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// Folhas de continuação também saem em SVG, DXF e DWG, um arquivo por folha.
#[test]
fn folha_extra_sai_em_arquivo_proprio_e_abre() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = std::env::temp_dir().join(format!("fenkra-cli-folhas-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut bloco = perfil();
    for f in &mut bloco.features {
        if let FeatureKind::Sketch(sk) = &mut f.kind {
            for (p, q) in sk.data.points.iter_mut().zip([[0., 0.], [200., 0.], [200., 100.], [0., 100.]]) {
                (p.x, p.y) = (q[0], q[1]);
            }
        }
    }
    std::fs::write(dir.join("bloco.fkp"), bloco.to_json()).unwrap();
    let mut s = Sessao::nova(Pasta::nova(&dir).unwrap(), Isolamento::Local);
    let r = s
        .executar("detalhar", &json!({ "peca": "bloco.fkp", "formato": "A4", "escala": "1:1", "vistas": ["frente", "topo", "lateral"], "saida": ["b.svg", "b.dxf", "b.dwg"], "sobrescrever": true }))
        .unwrap();
    assert_eq!(r["formato"], "A4", "{r}");
    assert!(r["folhas"].as_u64().unwrap() >= 2, "{r}");
    let svg = std::fs::read_to_string(dir.join("b_folha2.svg")).unwrap();
    assert!(svg.contains("<svg") && svg.trim_end().ends_with("</svg>"), "svg da folha 2");
    let dxf = fenkra_dxf::ler(&std::fs::read(dir.join("b_folha2.dxf")).unwrap()).unwrap();
    assert!(!dxf.itens.is_empty());
    let dwg = fenkra_conversor::dwg::para_dxf(&dir.join("b_folha2.dwg")).unwrap();
    assert_eq!(contagem(&std::fs::read(dir.join("b_folha2.dxf")).unwrap()), contagem(&dwg));
}

#[test]
fn carimbo_que_nao_existe_na_pasta_diz_qual_arquivo() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = std::env::temp_dir().join(format!("fenkra-cli-b602-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("perfil.fkp"), perfil().to_json()).unwrap();
    let mut s = Sessao::nova(Pasta::nova(&dir).unwrap(), Isolamento::Local);
    let e = s.executar("detalhar", &json!({ "peca": "perfil.fkp", "carimbo": "nao-existe.dxf" })).unwrap_err();
    assert!(format!("{e:?}").contains("nao-existe.dxf"), "{e:?}");
    std::fs::write(dir.join("ruim.dxf"), "0\nSECTION\n").unwrap();
    let e = s.executar("detalhar", &json!({ "peca": "perfil.fkp", "carimbo": "ruim.dxf" })).unwrap_err();
    assert!(format!("{e:?}").contains("EOF"), "{e:?}");
}
