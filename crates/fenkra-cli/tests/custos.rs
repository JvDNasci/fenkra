// SPDX-License-Identifier: LGPL-2.1-or-later
//! B118: `custos` pela sessão, numa peça e numa montagem, conferido à mão.

#[path = "../../fenkra-solidos/tests/common/mod.rs"]
mod common;

use common::*;
use fenkra_cli::pasta::Pasta;
use fenkra_cli::{Isolamento, Sessao};
use fenkra_core::*;
use serde_json::json;

#[test]
fn custo_da_peca_e_da_montagem_com_o_modelo_de_exemplo() {
    if !kernel_disponivel() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("fenkra-cli-custos-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // bloco 40 × 30 × 20 = 24000 mm³ em Aço 1020 (7,87 g/cm³) = 0,18888 kg
    let mut d = Document::new("calco");
    let sk = sk_rect(&mut d, PlaneRef::Origin(OriginPlane::XY), [0., 0.], [40., 30.]);
    d.add_feature(ext(sk, BoolOp::Add, "20"));
    std::fs::write(dir.join("calco.fkp"), d.to_json()).unwrap();
    let mut s = Sessao::nova(Pasta::nova(&dir).unwrap(), Isolamento::Local);
    s.executar("abrir", &json!({ "arquivo": "calco.fkp" })).unwrap();

    // 0,18888 × 1,10 de perda = 0,207768 kg × 10,00 = 2,08; margem 20% = 0,42; preço 2,50
    let r = s.executar("custos", &json!({})).unwrap();
    assert_eq!((r["custo"].as_str(), r["margem"].as_str(), r["preco"].as_str()), (Some("2.08"), Some("0.42"), Some("2.50")), "{r}");
    assert_eq!(r["modelo"]["usa_exemplo"], true);
    // lote de 3: 0,623304 kg × 10,00 = 6,23; margem 1,25; preço 7,48
    let r = s.executar("custos", &json!({ "quantidade": "3", "saida": "c.csv" })).unwrap();
    assert_eq!(r["preco"], "7.48", "{r}");
    assert!(std::fs::read_to_string(dir.join("c.csv")).unwrap().contains("preço;;;;7,48;"));
    assert_eq!(s.executar("custos", &json!({ "saida": "c.csv" })).unwrap_err().codigo, "ja_existe");
    assert!(s.executar("custos", &json!({ "quantidade": 0 })).is_err());

    // modelo sem nenhum preço: pendente, nunca zero
    s.executar("custos", &json!({ "modelo_exemplo": "precos.json" })).unwrap();
    let mut m: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("precos.json")).unwrap()).unwrap();
    m["materiais"] = json!([]);
    std::fs::write(dir.join("vazio.json"), m.to_string()).unwrap();
    let r = s.executar("custos", &json!({ "modelo": "vazio.json" })).unwrap();
    assert!(r["custo"].is_null() && r["pendencias"][0].as_str().unwrap().contains("Aço 1020"), "{r}");

    // montagem com duas peças iguais: 0,415536 kg × 10,00 = 4,16; margem 0,83; preço 4,99
    let mut s = Sessao::nova(Pasta::nova(&dir).unwrap(), Isolamento::Local);
    s.executar("nova_montagem", &json!({ "nome": "par" })).unwrap();
    s.executar("inserir_componente", &json!({ "arquivo": "calco.fkp", "id": "a" })).unwrap();
    s.executar("inserir_componente", &json!({ "arquivo": "calco.fkp", "id": "b", "origem": [100, 0, 0] })).unwrap();
    let r = s.executar("custos", &json!({})).unwrap();
    assert_eq!((r["custo"].as_str(), r["preco"].as_str(), r["lista"][0]["pecas"].as_u64()), (Some("4.16"), Some("4.99"), Some(2)), "{r}");
    // o mesmo pelo arquivo gravado
    s.executar("salvar_montagem", &json!({ "arquivo": "par.fka" })).unwrap();
    let r = s.executar("custos", &json!({ "montagem": "par.fka" })).unwrap();
    assert_eq!(r["preco"], "4.99", "{r}");
    let _ = std::fs::remove_dir_all(&dir);
}
