// SPDX-License-Identifier: LGPL-2.1-or-later
//! B612: `fenkra-cli pacote_fabrica` rodado pelo binário, em ZIP e em pasta.

#[path = "../../fenkra-solidos/tests/common/mod.rs"]
mod common;

use common::*;
use fenkra_core::*;
use serde_json::Value;
use std::process::Command;

#[test]
fn pacote_pela_linha_de_comando_em_zip_e_em_pasta() {
    if !kernel_disponivel() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("fenkra-cli-fabrica-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut d = Document::new("calço");
    let sk = sk_rect(&mut d, PlaneRef::Origin(OriginPlane::XY), [0., 0.], [40., 30.]);
    d.add_feature(ext(sk, BoolOp::Add, "20"));
    std::fs::write(dir.join("calco.fkp"), d.to_json()).unwrap();
    let rodar = |extra: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_fenkra-cli")).arg("--pasta").arg(&dir).args(["pacote_fabrica", "calco.fkp"]).args(extra).output().unwrap();
        let t = String::from_utf8_lossy(&o.stdout).to_string();
        assert!(o.status.success(), "{t}{}", String::from_utf8_lossy(&o.stderr));
        t
    };
    // sem código nem revisão: avisa e não grava (o material nasce Aço 1020)
    let t = rodar(&["--saida", "a.zip"]);
    assert!(t.contains("sem revisão") && !dir.join("a.zip").exists(), "{t}");
    let nomes = |t: &str| {
        let v: Value = serde_json::from_str(t.trim()).ok().or_else(|| t.lines().rev().find_map(|l| serde_json::from_str::<Value>(l).ok().filter(Value::is_object))).unwrap_or_else(|| panic!("{t}"));
        t_arquivos(&v).unwrap_or_else(|| panic!("{t}"))
    };
    let zip = nomes(&rodar(&["--saida", "a.zip", "--gerar-com-faltas"]));
    assert!(std::fs::read(dir.join("a.zip")).unwrap().starts_with(b"PK"));
    let pasta = nomes(&rodar(&["--saida", "solto", "--gerar-com-faltas"]));
    assert_eq!(zip, pasta);
    assert!(zip.iter().any(|n| n.starts_with("step/")) && zip.iter().any(|n| n.starts_with("pdf/")), "{zip:?}");
    let lidos = fenkra_project::pacote::ler_zip(&std::fs::read(dir.join("a.zip")).unwrap()).unwrap();
    assert_eq!(lidos.iter().map(|x| x.0.clone()).collect::<Vec<_>>(), pasta);
    for (n, b) in &lidos {
        let solto = std::fs::read(dir.join("solto").join(n)).unwrap();
        // o manifesto e o STEP levam a hora da geração
        if n.ends_with(".csv") || n.ends_with(".pdf") {
            assert_eq!(&solto, b, "{n}");
        } else {
            assert!(!solto.is_empty(), "{n}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A lista `arquivos` onde quer que a resposta a ponha.
fn t_arquivos(v: &Value) -> Option<Vec<String>> {
    match v {
        Value::Object(o) => o.get("arquivos").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).or_else(|| o.values().find_map(t_arquivos)),
        Value::Array(a) => a.iter().rev().find_map(t_arquivos),
        _ => None,
    }
}
