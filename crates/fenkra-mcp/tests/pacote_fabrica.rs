// SPDX-License-Identifier: LGPL-2.1-or-later
//! B612: a ferramenta `pacote_fabrica` chamada no servidor real, por stdio.

#[path = "../../fenkra-solidos/tests/common/mod.rs"]
mod common;

use common::*;
use fenkra_core::*;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

#[test]
fn pacote_pelo_servidor_em_zip_e_em_pasta() {
    if !kernel_disponivel() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("fenkra-mcp-fabrica-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut d = Document::new("calço");
    let sk = sk_rect(&mut d, PlaneRef::Origin(OriginPlane::XY), [0., 0.], [40., 30.]);
    d.add_feature(ext(sk, BoolOp::Add, "20"));
    std::fs::write(dir.join("calco.fkp"), d.to_json()).unwrap();
    let mut filho = Command::new(env!("CARGO_BIN_EXE_fenkra-mcp")).arg("--pasta").arg(&dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let mut entrada = filho.stdin.take().unwrap();
    let mut saida = BufReader::new(filho.stdout.take().unwrap());
    let mut id = 0;
    let mut pedido = |metodo: &str, params: Value| {
        id += 1;
        writeln!(entrada, "{}", json!({ "jsonrpc": "2.0", "id": id, "method": metodo, "params": params })).unwrap();
        entrada.flush().unwrap();
        let mut l = String::new();
        saida.read_line(&mut l).unwrap();
        serde_json::from_str::<Value>(&l).unwrap_or_else(|e| panic!("{e}: {l:?}"))
    };
    pedido("initialize", json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "t", "version": "1" } }));
    let mut chamar = |nome: &str, args: Value| {
        let r = pedido("tools/call", json!({ "name": nome, "arguments": args }));
        assert!(r["result"]["isError"] != true && r["result"].is_object(), "{nome}: {r}");
        r["result"]["structuredContent"].clone()
    };
    chamar("abrir_peca", json!({ "arquivo": "calco.fkp" }));
    let aviso = chamar("pacote_fabrica", json!({ "saida": "a.zip" }));
    assert_eq!(aviso["gerado"], false, "{aviso}");
    assert!(!dir.join("a.zip").exists());
    let zip = chamar("pacote_fabrica", json!({ "saida": "a.zip", "gerar_com_faltas": true }));
    let pasta = chamar("pacote_fabrica", json!({ "saida": "solto", "gerar_com_faltas": true }));
    assert_eq!((&zip["gerado"], &pasta["gerado"]), (&json!(true), &json!(true)), "{zip} {pasta}");
    assert_eq!(zip["arquivos"], pasta["arquivos"]);
    assert!(std::fs::read(dir.join("a.zip")).unwrap().starts_with(b"PK"));
    for n in pasta["arquivos"].as_array().unwrap() {
        assert!(dir.join("solto").join(n.as_str().unwrap()).is_file(), "{n}");
    }
    let _ = filho.kill();
    let _ = filho.wait();
    let _ = std::fs::remove_dir_all(&dir);
}
