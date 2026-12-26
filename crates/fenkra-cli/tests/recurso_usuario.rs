// SPDX-License-Identifier: LGPL-2.1-or-later
//! B496: recurso de usuário guardado num arquivo, posto duas vezes com medidas diferentes e refeito
//! quando a definição muda. Bloco de 100 × 60 × 20 = 120000 mm³; as contas estão nos comentários.

use fenkra_cli::pasta::Pasta;
use fenkra_cli::{Isolamento, Sessao};
use serde_json::{json, Value};
use std::f64::consts::PI;
use std::path::{Path, PathBuf};

const BLOCO: f64 = 120_000.;

fn pasta_limpa(nome: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fenkra-recurso-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn sessao(d: &Path) -> Sessao {
    Sessao::nova(Pasta::nova(d).unwrap(), Isolamento::Local)
}

fn faz(s: &mut Sessao, c: &str, a: Value) -> Value {
    s.executar(c, &a).unwrap_or_else(|e| panic!("{c} {a}: {e}"))
}

fn erro(s: &mut Sessao, c: &str, a: Value) -> (String, String) {
    match s.executar(c, &a) {
        Ok(v) => panic!("{c} devia falhar e deu {v}"),
        Err(e) => (e.codigo, e.mensagem),
    }
}

fn perto(v: &Value, esperado: f64) {
    let x = v.as_f64().unwrap_or_else(|| panic!("esperava número, veio {v}"));
    assert!((x - esperado).abs() < 0.05, "{x} em vez de {esperado}");
}

fn bloco(s: &mut Sessao) {
    faz(s, "nova_peca", json!({ "nome": "Bloco" }));
    faz(s, "criar_esboco", json!({
        "id": "base", "plano": "XY",
        "pontos": [{ "id": "a", "x": 0, "y": 0 }, { "id": "b", "x": 100, "y": 0 }, { "id": "c", "x": 100, "y": 60 }, { "id": "d", "x": 0, "y": 60 }],
        "curvas": [
            { "id": "l1", "geometria": { "tipo": "reta", "a": "a", "b": "b" } }, { "id": "l2", "geometria": { "tipo": "reta", "a": "b", "b": "c" } },
            { "id": "l3", "geometria": { "tipo": "reta", "a": "c", "b": "d" } }, { "id": "l4", "geometria": { "tipo": "reta", "a": "d", "b": "a" } },
        ],
    }));
    let r = faz(s, "extrudar", json!({ "id": "corpo", "esboco": "base", "operacao": "unir", "termino": { "tipo": "cego", "distancia": 20 } }));
    perto(&r["volume"], BLOCO);
}

/// Rebaixo redondo de diâmetro `d` e fundo `h`, aberto por baixo do bloco, guardado em `rebaixo.fku`.
fn definir_rebaixo(s: &mut Sessao, h: f64, sobrescrever: bool) -> Value {
    bloco(s);
    faz(s, "definir_parametro", json!({ "nome": "raio", "expressao": 5 }));
    faz(s, "definir_parametro", json!({ "nome": "d", "expressao": "2 * raio" }));
    faz(s, "definir_parametro", json!({ "nome": "h", "expressao": h }));
    faz(s, "definir_parametro", json!({ "nome": "alheio", "expressao": 1 }));
    faz(s, "criar_esboco", json!({
        "id": "furo", "plano": "XY",
        "pontos": [{ "id": "o", "x": 0, "y": 0, "fixo": true }],
        "curvas": [{ "id": "c", "geometria": { "tipo": "circulo", "centro": "o", "raio": 5 } }],
        "restricoes": [{ "tipo": "diametro", "entidades": ["c"], "valor": "d" }],
        "posicao": { "origem": [30, 30] },
    }));
    // o corte entra contra a normal do plano; o bloco está a favor dela, então o sentido é invertido
    let r = faz(s, "extrudar", json!({ "id": "corte", "esboco": "furo", "operacao": "cortar", "inverter": true, "termino": { "tipo": "cego", "distancia": "h" } }));
    // na peça de origem: π × 5² × h
    perto(&r["volume"], BLOCO - PI * 25. * h);
    faz(s, "salvar_recurso", json!({
        "arquivo": "rebaixo.fku", "nome": "Rebaixo", "itens": ["furo", "corte"], "sobrescrever": sobrescrever,
        "entradas": [{ "nome": "centro", "onde": ["furo.posicao"] }, { "nome": "plano", "onde": ["furo.plano"] }],
        "publicados": [{ "nome": "d", "minimo": 4, "maximo": 30 }, "h"],
    }))
}

#[test]
fn rebaixo_posto_duas_vezes_com_medidas_diferentes_e_atualizado() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let d = pasta_limpa("rebaixo");
    let mut s = sessao(&d);
    let r = definir_rebaixo(&mut s, 5., false);
    assert_eq!(r["parametros"][0]["padrao"], "2 * raio", "{r}");
    assert_eq!(r["entradas"][0]["tipo"], "posicao", "{r}");
    // só vai o que o recurso usa
    let arquivo: Value = serde_json::from_str(&std::fs::read_to_string(d.join("rebaixo.fku")).unwrap()).unwrap();
    let nomes: Vec<&str> = arquivo["peca"]["parametros"].as_array().unwrap().iter().filter_map(|p| p["nome"].as_str()).collect();
    assert_eq!(nomes, ["raio", "d", "h"]);

    bloco(&mut s);
    // a peça que recebe tem um parâmetro com o mesmo nome: um não mexe no outro
    faz(&mut s, "definir_parametro", json!({ "nome": "d", "expressao": 16 }));
    let a = faz(&mut s, "inserir_recurso", json!({ "arquivo": "rebaixo.fku", "entradas": { "centro": [20, 15], "plano": "XY" } }));
    assert_eq!((&a["id"], &a["status"]), (&json!("r1"), &json!("ok")), "{a}");
    // padrão: π × 5² × 5 = 125π
    perto(&a["volume"], BLOCO - 125. * PI);
    let b = faz(&mut s, "inserir_recurso", json!({ "arquivo": "rebaixo.fku", "entradas": { "centro": [70, 40], "plano": "XY" }, "valores": { "d": "d", "h": 8 } }));
    // o segundo usa o `d` da peça: π × 8² × 8 = 512π
    perto(&b["volume"], BLOCO - (125. + 512.) * PI);
    assert_eq!(b["itens"], json!(["r2_furo", "r2_corte"]));

    // desfazer tira o segundo inteiro
    faz(&mut s, "desfazer", json!({}));
    perto(&faz(&mut s, "recalcular", json!({}))["volume"], BLOCO - 125. * PI);
    faz(&mut s, "inserir_recurso", json!({ "arquivo": "rebaixo.fku", "id": "r2", "entradas": { "centro": [70, 40], "plano": "XY" }, "valores": { "d": "d", "h": 8 } }));

    // salvar e abrir guarda o vínculo; o .fkp avisa que não guarda
    assert_eq!(faz(&mut s, "salvar", json!({ "arquivo": "bloco.fkx" }))["fora"], json!([]));
    assert_eq!(faz(&mut s, "salvar", json!({ "arquivo": "bloco.fkp" }))["fora"].as_array().unwrap().len(), 2);
    definir_rebaixo(&mut s, 6., true);
    faz(&mut s, "abrir", json!({ "arquivo": "bloco.fkx" }));
    let l = faz(&mut s, "recursos", json!({}));
    assert_eq!(l["recursos"][0]["desatualizado"], true, "{l}");
    // mudar a definição não muda a peça sozinha
    perto(&faz(&mut s, "recalcular", json!({}))["volume"], BLOCO - 637. * PI);
    faz(&mut s, "definir_parametro", json!({ "nome": "r1_d", "expressao": 12 }));
    let r = faz(&mut s, "atualizar_recurso", json!({}));
    assert_eq!(r["atualizados"], json!(["r1", "r2"]), "{r}");
    // o primeiro: d mudado na peça fica e o fundo segue a definição, π × 6² × 6 = 216π; o segundo
    // tem os dois valores próprios, 512π
    perto(&r["volume"], BLOCO - 728. * PI);
    assert_eq!(faz(&mut s, "recursos", json!({}))["recursos"][0]["desatualizado"], false);
    let r = faz(&mut s, "atualizar_recurso", json!({ "id": "r2", "valores": { "d": 10, "h": 4 } }));
    // π × 5² × 4 = 100π
    perto(&r["volume"], BLOCO - 316. * PI);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn chanfro_de_usuario_em_arestas_diferentes() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let d = pasta_limpa("chanfro");
    let mut s = sessao(&d);
    bloco(&mut s);
    faz(&mut s, "definir_parametro", json!({ "nome": "c", "expressao": 1 }));
    faz(&mut s, "chanfrar", json!({ "id": "quebra", "distancia": "c", "arestas": [[50, 0, 20]] }));
    // aresta marcada por ponto fica presa a esta peça: tem de ser entrada
    let (c, m) = erro(&mut s, "salvar_recurso", json!({ "arquivo": "quebra.fku", "itens": ["quebra"], "publicados": ["c"] }));
    assert_eq!(c, "recurso");
    assert!(m.contains("quebra.arestas"), "{m}");
    faz(&mut s, "salvar_recurso", json!({ "arquivo": "quebra.fku", "itens": ["quebra"], "entradas": [{ "nome": "arestas", "onde": ["quebra.arestas"] }], "publicados": ["c"] }));

    bloco(&mut s);
    // chanfro de c × c numa aresta de comprimento L tira c²/2 × L: 2²/2 × 100 = 200
    let r = faz(&mut s, "inserir_recurso", json!({ "arquivo": "quebra.fku", "entradas": { "arestas": [[50, 0, 20]] }, "valores": { "c": 2 } }));
    perto(&r["volume"], BLOCO - 200.);
    // 3²/2 × 60 = 270
    let r = faz(&mut s, "inserir_recurso", json!({ "arquivo": "quebra.fku", "entradas": { "arestas": [[100, 30, 0]] }, "valores": { "c": 3 } }));
    perto(&r["volume"], BLOCO - 470.);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn pedido_errado_explica_e_nao_muda_a_peca() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let d = pasta_limpa("errado");
    let mut s = sessao(&d);
    definir_rebaixo(&mut s, 5., false);
    // o corte sem o esboço dele depende do que ficou de fora
    assert!(erro(&mut s, "salvar_recurso", json!({ "arquivo": "x.fku", "itens": ["corte"] })).1.contains("furo"));
    assert!(erro(&mut s, "salvar_recurso", json!({ "arquivo": "x.fku", "itens": ["furo", "corte"], "publicados": ["alheio"] })).1.contains("alheio"));
    assert_eq!(erro(&mut s, "salvar_recurso", json!({ "arquivo": "../x.fku", "itens": ["furo", "corte"] })).0, "caminho_fora");

    bloco(&mut s);
    let bom = json!({ "centro": [20, 15], "plano": "XY" });
    for (a, dica) in [
        (json!({ "entradas": { "plano": "XY" } }), "centro"),
        (json!({ "entradas": { "centro": [20, 15], "plano": "XY", "lado": 1 } }), "lado"),
        (json!({ "entradas": { "centro": "meio", "plano": "XY" } }), "posicao"),
        (json!({ "entradas": bom, "valores": { "raio": 3 } }), "raio"),
        (json!({ "entradas": bom, "valores": { "d": 40 } }), "faixa"),
        (json!({ "entradas": bom, "valores": { "d": "naoexiste" } }), "naoexiste"),
        (json!({ "entradas": bom, "id": "1 a" }), "id"),
    ] {
        let mut a = a;
        a["arquivo"] = json!("rebaixo.fku");
        let (c, m) = erro(&mut s, "inserir_recurso", a);
        assert_eq!(c, "recurso", "{m}");
        assert!(m.contains(dica), "'{m}' não fala de {dica}");
    }
    perto(&faz(&mut s, "recalcular", json!({}))["volume"], BLOCO);
    assert_eq!(erro(&mut s, "atualizar_recurso", json!({})).0, "recurso");
    // arquivo de um programa mais novo é recusado
    let t = std::fs::read_to_string(d.join("rebaixo.fku")).unwrap().replace("\"format_version\": 1", "\"format_version\": 9");
    std::fs::write(d.join("novo.fku"), t).unwrap();
    assert!(erro(&mut s, "recursos", json!({ "arquivo": "novo.fku" })).1.contains("mais novo"));
    let _ = std::fs::remove_dir_all(&d);
}
