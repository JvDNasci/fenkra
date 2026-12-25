// SPDX-License-Identifier: LGPL-2.1-or-later
//! B616 e B495 pela linha de comando: texto gravado e furo com as medidas da norma.

use fenkra_cli::pasta::Pasta;
use fenkra_cli::{Isolamento, Sessao};
use serde_json::{json, Value};

fn ponto(id: &str, x: f64, y: f64) -> Value {
    json!({ "id": id, "x": x, "y": y })
}

#[test]
fn furar_por_tamanho_e_extrudar_texto() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = std::env::temp_dir().join(format!("fenkra-cli-o1-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = Sessao::nova(Pasta::nova(&dir).unwrap(), Isolamento::Local);
    s.executar("nova_peca", &json!({ "nome": "Placa" })).unwrap();
    // placa 80 × 30 × 10
    let esboco = json!({ "plano": "XY", "pontos": [ponto("a", -40., -15.), ponto("b", 40., -15.), ponto("c", 40., 15.), ponto("d", -40., 15.)],
        "curvas": [{ "id": "l1", "geometria": { "tipo": "reta", "a": "a", "b": "b" } }, { "id": "l2", "geometria": { "tipo": "reta", "a": "b", "b": "c" } },
                   { "id": "l3", "geometria": { "tipo": "reta", "a": "c", "b": "d" } }, { "id": "l4", "geometria": { "tipo": "reta", "a": "d", "b": "a" } }] });
    let e = s.executar("criar_esboco", &esboco).unwrap();
    s.executar("extrudar", &json!({ "esboco": e["id"], "operacao": "unir", "termino": { "tipo": "cego", "distancia": "10" } })).unwrap();
    let centro = s.executar("criar_esboco", &json!({ "plano": "XY", "pontos": [ponto("p", 30., 0.)], "curvas": [{ "id": "c", "geometria": { "tipo": "ponto", "ponto": "p" } }] })).unwrap();
    // o furo entra contra a normal do plano XY (para z negativo): "inverter" leva para dentro da placa
    let f = s.executar("furar", &json!({ "esboco": centro["id"], "tamanho": "M6", "cabeca": "sextavada", "forma": { "tipo": "rebaixado" }, "termino": { "tipo": "atravessar" }, "inverter": true })).unwrap();
    assert_eq!(f["status"], "ok", "{f}");
    assert!(f["aviso"].as_str().unwrap().contains("chave soquete"), "{f}");
    let v = s.executar("medir", &json!({})).unwrap()["massa"]["volume"].as_f64().unwrap();
    // passagem normal M6 = 6,6; rebaixo sugerido Ø18 × (4 + 0,4)
    let pi = std::f64::consts::PI;
    let furo = pi * 9. * 9. * 4.4 + pi * 3.3 * 3.3 * (10. - 4.4);
    assert!((v - (24000. - furo)).abs() < 0.01, "{v} {}", 24000. - furo);
    let topo = s.executar("criar_esboco", &json!({ "plano": "XY", "pontos": [], "curvas": [] })).unwrap();
    let t = s.executar("extrudar", &json!({ "esboco": topo["id"], "operacao": "cortar", "inverter": true, "texto": { "texto": "I", "altura": "8" }, "termino": { "tipo": "cego", "distancia": "1" } })).unwrap();
    assert_eq!(t["status"], "ok", "{t}");
    assert!(s.executar("medir", &json!({})).unwrap()["massa"]["volume"].as_f64().unwrap() < v - 1.);
    // B493 pela linha de comando: o ponto escolhe a região (o esquema precisa aceitar o campo)
    let r = s.executar("extrudar", &json!({ "esboco": e["id"], "operacao": "unir", "regioes": [[0, 0]], "termino": { "tipo": "cego", "distancia": "12" } })).unwrap();
    assert_eq!(r["status"], "ok", "{r}");
}
