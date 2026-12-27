// SPDX-License-Identifier: LGPL-2.1-or-later
//! B678: duas chapas parafusadas pela sessão, com a força em cada parafuso contra a conta à mão, a troca do
//! parafuso sem digitar mais nada e o dado que falta aparecendo como não verificado.

use fenkra_cli::pasta::Pasta;
use fenkra_cli::{Isolamento, Sessao};
use serde_json::{json, Value};
use std::path::PathBuf;

fn sessao(nome: &str) -> (PathBuf, Sessao) {
    let d = std::env::temp_dir().join(format!("fenkra-prendedores-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let s = Sessao::nova(Pasta::nova(&d).unwrap(), Isolamento::Local);
    (d, s)
}

fn f(s: &mut Sessao, c: &str, a: Value) -> Value {
    s.executar(c, &a).unwrap_or_else(|e| panic!("{c}: {} {}", e.codigo, e.mensagem))
}

fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("esperava número: {v}"))
}

/// Chapa de x0 a x1 por 120 mm, com quatro furos de 9 mm num quadrado de 60 mm.
fn chapa(s: &mut Sessao, arquivo: &str, x: [f64; 2], esp: f64) {
    f(s, "nova_peca", json!({ "nome": arquivo.trim_end_matches(".fkp") }));
    let q = [[x[0], -60.], [x[1], -60.], [x[1], 60.], [x[0], 60.]];
    let pontos: Vec<Value> = q.iter().enumerate().map(|(i, p)| json!({ "id": format!("p{i}"), "x": p[0], "y": p[1] })).collect();
    let curvas: Vec<Value> = (0..4).map(|i| json!({ "id": format!("c{i}"), "geometria": { "tipo": "reta", "a": format!("p{i}"), "b": format!("p{}", (i + 1) % 4) } })).collect();
    f(s, "criar_esboco", json!({ "id": "e1", "plano": "XY", "pontos": pontos, "curvas": curvas }));
    f(s, "extrudar", json!({ "esboco": "e1", "operacao": "unir", "termino": { "tipo": "cego", "distancia": esp.to_string() } }));
    f(s, "criar_plano", json!({ "id": "topo", "base": "XY", "deslocamento": esp.to_string() }));
    let centros = [[-30., -30.], [30., -30.], [30., 30.], [-30., 30.]];
    let pontos: Vec<Value> = centros.iter().enumerate().map(|(i, p)| json!({ "id": format!("f{i}"), "x": p[0], "y": p[1] })).collect();
    let curvas: Vec<Value> = (0..4).map(|i| json!({ "id": format!("k{i}"), "geometria": { "tipo": "ponto", "ponto": format!("f{i}") } })).collect();
    f(s, "criar_esboco", json!({ "id": "e2", "plano": { "referencia": "topo" }, "pontos": pontos, "curvas": curvas }));
    f(s, "furar", json!({ "esboco": "e2", "diametro": "9", "termino": { "tipo": "atravessar" } }));
    f(s, "salvar", json!({ "arquivo": arquivo }));
}

#[test]
fn quatro_parafusos_pela_sessao() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (d, mut s) = sessao("quatro");
    chapa(&mut s, "base.fkp", [-60., 60.], 10.);
    chapa(&mut s, "aba.fkp", [-60., 140.], 8.);
    f(&mut s, "nova_montagem", json!({ "nome": "suporte" }));
    f(&mut s, "inserir_componente", json!({ "arquivo": "base.fkp", "id": "base", "fixo": true }));
    f(&mut s, "inserir_componente", json!({ "arquivo": "aba.fkp", "id": "aba", "origem": [0, 0, 10] }));

    assert!(s.executar("verificar_prendedores", &json!({})).is_err(), "sem prendedor não há o que verificar");
    let c = f(&mut s, "criar_prendedores", json!({ "id": "p", "familia": "iso4762", "superior": ["iso7089"], "inferior": ["iso7089", "iso4032"] }));
    assert_eq!((c["id"].as_str(), c["tamanho"].as_str()), (Some("p"), Some("M8")), "o tamanho sai do furo: {c}");
    assert_eq!(c["prendedores"].as_array().unwrap().len(), 4, "{c}");

    // 1000 N a 100 mm do centro: 250 N diretos e 100 000·42,43/7200 = 589,3 N da torção; o pior soma 786,2 N
    let carga = json!({ "gravidade": [0, 0, 0], "chapas": { "base": { "material": "ASTM A36" }, "aba": { "material": "ASTM A36" } }, "cargas": [{ "componente": "aba", "ponto": [100, 0, 10], "forca": [0, 1000, 0] }] });
    let r = f(&mut s, "verificar_prendedores", carga.clone());
    assert_eq!(r["estado"], "verificada", "{r:#}");
    let l = r["prendedores"].as_array().unwrap();
    let pior = l.iter().map(|x| n(&x["corte_n"])).fold(0., f64::max);
    assert!((pior - 786.17).abs() < 0.1, "{pior}");
    assert_eq!(r["apoio"], json!(["base"]));
    assert!(l.iter().all(|x| x["contas"].as_array().is_some_and(|c| !c.is_empty())), "{r:#}");
    // verificar não muda a montagem
    assert_eq!(f(&mut s, "verificar_prendedores", carga.clone()), r);

    // o parafuso menor no mesmo conjunto: só o tamanho vem no pedido
    let m6 = f(&mut s, "criar_prendedores", json!({ "id": "p", "tamanho": "M6" }));
    assert_eq!(m6["prendedores"].as_array().unwrap().len(), 4, "{m6}");
    let v = f(&mut s, "verificar_prendedores", carga.clone());
    assert_eq!(v["prendedores"][0]["tamanho"], "M6");
    let razao = n(&v["aproveitamento"]) / n(&r["aproveitamento"]);
    assert!((razao - 64. / 36.).abs() < 0.02, "{razao}");

    // material sem dado: nunca passa
    let mut falta = carga;
    falta["chapas"]["aba"] = json!({ "material": "Madeira" });
    let v = f(&mut s, "verificar_prendedores", falta);
    assert_eq!(v["estado"], "nao_verificada");
    assert!(v["motivo"].as_str().is_some_and(|m| m.contains("Madeira")), "{v:#}");

    // grava e reabre: o conjunto continua ali, com id
    f(&mut s, "salvar_montagem", json!({ "arquivo": "suporte.fka" }));
    f(&mut s, "abrir_montagem", json!({ "arquivo": "suporte.fka" }));
    let v = f(&mut s, "verificar_prendedores", json!({ "chapas": {} }));
    assert_eq!(v["prendedores"].as_array().unwrap().len(), 4, "{v:#}");
    assert_ne!(v["estado"], "reprovada", "o peso da aba é pouco: {v:#}");
    let _ = std::fs::remove_dir_all(d);
}
