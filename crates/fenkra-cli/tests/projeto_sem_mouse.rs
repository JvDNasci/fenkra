// SPDX-License-Identifier: LGPL-2.1-or-later
//! B420: um projeto inteiro por comandos: transição, varredura, cor, vínculo entre peças, juntas com
//! limite, acoplamento e interferência. Cada número esperado sai de conta à mão, no comentário.

use fenkra_cli::pasta::Pasta;
use fenkra_cli::{Isolamento, Sessao};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn pasta_limpa(nome: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fenkra-projeto-{nome}-{}", std::process::id()));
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

fn codigo(s: &mut Sessao, c: &str, a: Value) -> String {
    match s.executar(c, &a) {
        Ok(v) => panic!("{c} devia falhar e deu {v}"),
        Err(e) => e.codigo,
    }
}

fn perto(v: &Value, esperado: f64, tol: f64) {
    let x = v.as_f64().unwrap_or_else(|| panic!("esperava número, veio {v}"));
    assert!((x - esperado).abs() <= tol, "{x} em vez de {esperado}");
}

/// Retângulo solto de (x0, y0) a (x1, y1).
fn ret(plano: Value, x0: f64, y0: f64, x1: f64, y1: f64) -> Value {
    json!({
        "plano": plano,
        "pontos": [{ "id": "a", "x": x0, "y": y0 }, { "id": "b", "x": x1, "y": y0 }, { "id": "c", "x": x1, "y": y1 }, { "id": "d", "x": x0, "y": y1 }],
        "curvas": [
            { "id": "l1", "geometria": { "tipo": "reta", "a": "a", "b": "b" } }, { "id": "l2", "geometria": { "tipo": "reta", "a": "b", "b": "c" } },
            { "id": "l3", "geometria": { "tipo": "reta", "a": "c", "b": "d" } }, { "id": "l4", "geometria": { "tipo": "reta", "a": "d", "b": "a" } },
        ],
    })
}

/// Bloco de `z0` até `z0 + h`, gravado em `arquivo`.
fn bloco(s: &mut Sessao, arquivo: &str, r: [f64; 4], z0: f64, h: f64) {
    faz(s, "nova_peca", json!({ "nome": arquivo.trim_end_matches(".fkp") }));
    let p = faz(s, "criar_plano", json!({ "deslocamento": z0 }));
    let e = faz(s, "criar_esboco", ret(json!({ "referencia": p["id"] }), r[0], r[1], r[2], r[3]));
    let x = faz(s, "extrudar", json!({ "esboco": e["id"], "operacao": "unir", "termino": { "tipo": "cego", "distancia": h } }));
    assert_eq!(x["status"], "ok", "{x}");
    perto(&x["volume"], (r[2] - r[0]) * (r[3] - r[1]) * h, 1e-3);
    faz(s, "salvar", json!({ "arquivo": arquivo }));
}

/// Duas folhas de 60 × 30 × 3 que se encontram no eixo X, abertas lado a lado.
fn dobradica(s: &mut Sessao) {
    bloco(s, "folha_a.fkp", [0., 0., 60., 30.], -3., 3.);
    bloco(s, "folha_b.fkp", [0., -30., 60., 0.], -3., 3.);
    faz(s, "nova_montagem", json!({ "nome": "Dobradiça" }));
    faz(s, "inserir_componente", json!({ "arquivo": "folha_a.fkp", "id": "a" }));
    faz(s, "inserir_componente", json!({ "arquivo": "folha_b.fkp", "id": "b" }));
}

fn junta_da_dobradica(s: &mut Sessao, min: f64, max: f64) -> Value {
    faz(s, "criar_junta", json!({ "id": "pino", "tipo": "revolucao", "a": { "componente": "a", "eixo": "X" }, "b": { "componente": "b", "eixo": "X" }, "limites": { "giro": [min, max] } }))
}

#[test]
fn dobradica_com_junta_limite_e_interferencia() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let d = pasta_limpa("dobradica");
    let mut s = sessao(&d);
    dobradica(&mut s);
    let j = junta_da_dobradica(&mut s, -90., 0.);
    assert_eq!(j["status"], "ok", "{j}");
    perto(&j["valores"]["giro"], 0., 1e-6);

    // girar −90° em X leva (y, z) a (z, −y): a folha b vai de y −30..0, z −3..0 para y −3..0, z 0..30
    let r = faz(&mut s, "mover_junta", json!({ "junta": "pino", "valor": -90 }));
    assert_eq!(r["status"], "ok", "{r}");
    perto(&r["alcancado"], -90., 1e-3);
    assert_eq!(r["no_batente"], true, "{r}");
    let m = faz(&mut s, "montagem", json!({}));
    let b = &m["componentes"][1];
    for (k, (lo, hi)) in [(0., 60.), (-3., 0.), (0., 30.)].into_iter().enumerate() {
        perto(&b["caixa"]["min"][k], lo, 1e-3);
        perto(&b["caixa"]["max"][k], hi, 1e-3);
    }
    let i = faz(&mut s, "conferir_interferencia", json!({}));
    assert_eq!(i["livre"], true, "{i}");

    // o limite segura: pedir +90 para em 0, e a resposta não diz "ok"
    let r = faz(&mut s, "mover_junta", json!({ "junta": "pino", "valor": 90 }));
    assert_eq!(r["status"], "aviso", "{r}");
    perto(&r["alcancado"], 0., 1e-3);

    // sem o limite, a folha b entra na a: 60 × 3 × 3 = 540 mm³
    faz(&mut s, "limitar_junta", json!({ "junta": "pino", "limites": { "giro": [-90, 90] } }));
    let v = faz(&mut s, "conferir_interferencia", json!({ "varrer": { "junta": "pino", "de": 0, "ate": 90, "posicoes": 4 } }));
    assert_eq!(v["livre"], false, "{v}");
    perto(&v["primeira_interferencia_em"], 30., 1e-3);
    // a varredura não moveu a montagem
    perto(&faz(&mut s, "montagem", json!({}))["juntas"][0]["valores"]["giro"], 0., 1e-3);
    faz(&mut s, "mover_junta", json!({ "junta": "pino", "valor": 90 }));
    let i = faz(&mut s, "conferir_interferencia", json!({}));
    assert_eq!(i["livre"], false, "{i}");
    perto(&i["pares"][0]["volume"], 540., 0.5);

    // desfazer volta o movimento; gravar e abrir guarda junta e limite
    faz(&mut s, "desfazer", json!({}));
    perto(&faz(&mut s, "montagem", json!({}))["juntas"][0]["valores"]["giro"], 0., 1e-3);
    faz(&mut s, "colorir", json!({ "componente": "b", "cor": "#3b7dd8" }));
    faz(&mut s, "mover_junta", json!({ "junta": "pino", "valor": -45 }));
    faz(&mut s, "salvar_montagem", json!({ "arquivo": "dobradica.fka" }));
    let mut outra = sessao(&d);
    let m = faz(&mut outra, "abrir_montagem", json!({ "arquivo": "dobradica.fka" }));
    assert_eq!(m["juntas"][0]["limites"]["giro"], json!([-90.0, 90.0]), "{m}");
    perto(&m["juntas"][0]["valores"]["giro"], -45., 1e-3);
    assert_eq!(m["componentes"][1]["cor"], json!([59, 125, 216]), "{m}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn pedido_errado_de_junta_diz_o_que_corrigir_e_nao_muda_nada() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let d = pasta_limpa("junta-errada");
    let mut s = sessao(&d);
    assert_eq!(codigo(&mut s, "criar_junta", json!({ "tipo": "revolucao" })), "sem_montagem");
    dobradica(&mut s);
    let eixo = |c: &str| json!({ "componente": c, "eixo": "X" });
    for a in [
        json!({ "tipo": "voar", "a": eixo("a"), "b": eixo("b") }),
        json!({ "tipo": "revolucao", "a": eixo("a"), "b": eixo("a") }),
        json!({ "tipo": "revolucao", "a": { "componente": "a", "ponto": [0, 0, 0] }, "b": eixo("b") }),
        json!({ "tipo": "parafuso", "a": eixo("a"), "b": eixo("b") }),
        json!({ "tipo": "revolucao", "a": eixo("a"), "b": eixo("b"), "limites": { "curso": [0, 1] } }),
        json!({ "tipo": "revolucao", "a": eixo("a"), "b": eixo("b"), "limites": { "giro": [10, -10] } }),
        json!({ "tipo": "revolucao", "a": eixo("a"), "b": eixo("b"), "limite": { "giro": [0, 1] } }),
    ] {
        assert_eq!(codigo(&mut s, "criar_junta", a), "argumento");
    }
    assert!(faz(&mut s, "montagem", json!({}))["juntas"].is_null());
    junta_da_dobradica(&mut s, -90., 0.);
    assert_eq!(codigo(&mut s, "mover_junta", json!({ "junta": "outra", "valor": 1 })), "junta");
    assert_eq!(codigo(&mut s, "mover_junta", json!({ "junta": "pino", "grau": "curso", "valor": 1 })), "junta");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn engrenagem_e_cremalheira_seguem_a_junta_motora() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let d = pasta_limpa("acoplar");
    let mut s = sessao(&d);
    bloco(&mut s, "disco.fkp", [-5., -5., 5., 5.], 0., 2.);
    faz(&mut s, "nova_montagem", json!({}));
    for (id, z) in [("base", 0), ("motora", 10), ("movida", 20), ("carro", 30)] {
        faz(&mut s, "inserir_componente", json!({ "arquivo": "disco.fkp", "id": id, "origem": [0, 0, z] }));
    }
    let eixo = |c: &str, e: &str| json!({ "componente": c, "eixo": e });
    for (id, c) in [("j1", "motora"), ("j2", "movida")] {
        faz(&mut s, "criar_junta", json!({ "id": id, "tipo": "revolucao", "a": eixo("base", "Z"), "b": eixo(c, "Z") }));
    }
    faz(&mut s, "criar_junta", json!({ "id": "j3", "tipo": "prismatica", "a": eixo("base", "X"), "b": { "componente": "carro" } }));
    // prismática não tira a peça do lugar ao nascer
    assert_eq!(faz(&mut s, "montagem", json!({}))["componentes"][3]["origem"], json!([0.0, 0.0, 30.0]));
    assert_eq!(codigo(&mut s, "acoplar_juntas", json!({ "tipo": "engrenagem", "a": "j1", "b": "j3", "razao": -1 })), "junta");
    faz(&mut s, "acoplar_juntas", json!({ "tipo": "engrenagem", "a": "j1", "b": "j2", "razao": "-20/40" }));
    faz(&mut s, "acoplar_juntas", json!({ "tipo": "pinhao_cremalheira", "a": "j1", "b": "j3", "razao": 100 }));
    let r = faz(&mut s, "mover_junta", json!({ "junta": "j1", "valor": 36 }));
    assert_eq!(r["status"], "ok", "{r}");
    let m = faz(&mut s, "montagem", json!({}));
    // 36° × −20/40 = −18°; 36/360 de volta × 100 mm = 10 mm
    perto(&m["juntas"][1]["valores"]["giro"], -18., 1e-2);
    perto(&m["juntas"][2]["valores"]["curso"], 10., 1e-2);
    assert_eq!(m["acoplamentos"].as_array().unwrap().len(), 2);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn transicao_e_varredura_conferem_volume_e_voltam_do_arquivo() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let d = pasta_limpa("transicao");
    let mut s = sessao(&d);
    faz(&mut s, "nova_peca", json!({}));
    let p = faz(&mut s, "criar_plano", json!({ "deslocamento": 10 }));
    let a = faz(&mut s, "criar_esboco", ret(json!("XY"), -10., -10., 10., 10.));
    let b = faz(&mut s, "criar_esboco", ret(json!({ "referencia": p["id"] }), -5., -5., 5., 5.));
    let r = faz(&mut s, "adicionar", json!({ "tipo": "transicao", "secoes": [a["id"], b["id"]], "operacao": "unir", "regrada": true }));
    assert_eq!(r["status"], "ok", "{r}");
    // tronco de pirâmide: 10/3 × (400 + 100 + √(400 × 100)) = 2333,33 mm³
    perto(&r["volume"], 7000. / 3., 0.01);
    let m = faz(&mut s, "medir", json!({}));
    for (k, t) in [20., 20., 10.].into_iter().enumerate() {
        perto(&m["caixa"]["tamanho"][k], t, 1e-3);
    }
    assert_eq!(codigo(&mut s, "adicionar", json!({ "tipo": "transicao", "secoes": [a["id"]], "operacao": "unir" })), "arvore");
    faz(&mut s, "salvar", json!({ "arquivo": "tronco.fkp" }));
    // o .fkp volta editável e com o mesmo volume
    let mut outra = sessao(&d);
    let r = faz(&mut outra, "abrir", json!({ "arquivo": "tronco.fkp" }));
    assert_eq!(r["editavel"], true, "{r}");
    perto(&faz(&mut outra, "recalcular", json!({}))["volume"], 7000. / 3., 0.01);

    faz(&mut s, "nova_peca", json!({}));
    let c = faz(&mut s, "criar_esboco", json!({ "plano": "XY", "pontos": [{ "id": "o", "x": 0, "y": 0 }], "curvas": [{ "id": "c", "geometria": { "tipo": "circulo", "centro": "o", "raio": 3 } }] }));
    let r = faz(&mut s, "adicionar", json!({ "tipo": "varredura", "esboco": c["id"], "caminho": { "pontos": [[0, 0, 0], [0, 0, 30]] }, "operacao": "unir" }));
    assert_eq!(r["status"], "ok", "{r}");
    // cilindro reto: π × 3² × 30 = 848,23 mm³
    perto(&r["volume"], std::f64::consts::PI * 270., 0.05);
    faz(&mut s, "desfazer", json!({}));
    assert_eq!(faz(&mut s, "arvore", json!({}))["pecas"][0]["arvore"].as_array().unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(&d);
}

/// Bloco de `nome` × 30 × 20, com a largura num parâmetro.
fn bloco_com_parametro(s: &mut Sessao, arquivo: &str, nome: &str, v: f64, publicado: bool) {
    faz(s, "nova_peca", json!({ "nome": arquivo.trim_end_matches(".fkp") }));
    faz(s, "definir_parametro", json!({ "nome": nome, "expressao": v, "publicado": publicado }));
    let mut e = ret(json!("XY"), 0., 0., v, 30.);
    e["restricoes"] = json!([
        { "tipo": "fixa", "entidades": ["a"] }, { "tipo": "horizontal", "entidades": ["l1"] }, { "tipo": "vertical", "entidades": ["l2"] },
        { "tipo": "horizontal", "entidades": ["l3"] }, { "tipo": "vertical", "entidades": ["l4"] },
        { "tipo": "comprimento", "entidades": ["l1"], "valor": nome }, { "tipo": "comprimento", "entidades": ["l2"], "valor": "30" },
    ]);
    let k = faz(s, "criar_esboco", e);
    faz(s, "extrudar", json!({ "esboco": k["id"], "operacao": "unir", "termino": { "tipo": "cego", "distancia": 20 } }));
    faz(s, "salvar", json!({ "arquivo": arquivo, "sobrescrever": true }));
}

#[test]
fn valor_publicado_chega_a_outra_peca_e_a_montagem() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let d = pasta_limpa("vinculo");
    let mut s = sessao(&d);
    bloco_com_parametro(&mut s, "mestre.fkp", "L", 40., true);
    bloco_com_parametro(&mut s, "tampa.fkp", "largura", 25., true);
    let p = faz(&mut s, "publicacoes", json!({ "arquivo": "mestre.fkp" }));
    assert_eq!(p["publicacoes"][0], json!({ "nome": "L", "tipo": "valor", "valor": 40.0 }), "{p}");

    let pedido = json!({ "de": "mestre.fkp", "publicacao": "L", "para": "tampa.fkp", "parametro": "largura" });
    assert_eq!(codigo(&mut s, "vincular", pedido.clone()), "ja_existe");
    let mut aceito = pedido;
    aceito["sobrescrever"] = json!(true);
    faz(&mut s, "vincular", aceito);
    // o caminho de volta fecharia um ciclo; publicação que não existe é dita pelo nome
    assert_eq!(codigo(&mut s, "vincular", json!({ "de": "tampa.fkp", "publicacao": "largura", "para": "mestre.fkp", "sobrescrever": true })), "vinculo");
    assert_eq!(codigo(&mut s, "vincular", json!({ "de": "mestre.fkp", "publicacao": "Z", "para": "tampa.fkp", "sobrescrever": true })), "vinculo");
    faz(&mut s, "abrir", json!({ "arquivo": "tampa.fkp" }));
    // 40 × 30 × 20
    perto(&faz(&mut s, "recalcular", json!({}))["volume"], 24000., 1e-3);

    faz(&mut s, "nova_montagem", json!({}));
    faz(&mut s, "inserir_componente", json!({ "arquivo": "mestre.fkp", "id": "m" }));
    faz(&mut s, "inserir_componente", json!({ "arquivo": "tampa.fkp", "id": "t", "origem": [0, 0, 50] }));
    assert_eq!(faz(&mut s, "vincular", json!({ "de": "mestre.fkp", "publicacao": "L", "parametro": "vao" }))["parametro"], "vao");
    faz(&mut s, "restringir", json!({ "tipo": "distancia", "valor": "vao / 2", "alinhamento": "mesmo", "a": { "componente": "m", "plano": "XY" }, "b": { "componente": "t", "plano": "XY" } }));

    bloco_com_parametro(&mut s, "mestre.fkp", "L", 60., true);
    assert_eq!(codigo(&mut s, "atualizar_vinculos", json!({})), "ja_existe");
    let r = faz(&mut s, "atualizar_vinculos", json!({ "sobrescrever": true }));
    assert_eq!(r["status"], "ok", "{r}");
    assert_eq!(r["pecas_regravadas"], json!(["tampa.fkp"]), "{r}");
    let m = faz(&mut s, "montagem", json!({}));
    // 60 × 30 × 20 = 36000, e a distância vira 60 / 2 = 30
    perto(&m["componentes"][1]["volume"], 36000., 1e-3);
    let z = m["componentes"][1]["origem"][2].as_f64().unwrap();
    assert!((z.abs() - 30.).abs() < 1e-3, "{m}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn cor_da_peca_e_do_item_ficam_no_arquivo_e_se_desfazem() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let d = pasta_limpa("cor");
    let mut s = sessao(&d);
    bloco(&mut s, "x.fkp", [0., 0., 10., 10.], 0., 5.);
    faz(&mut s, "colorir", json!({ "cor": [200, 10, 20] }));
    faz(&mut s, "colorir", json!({ "cor": "#0a0b0c", "item": "extrusao1" }));
    let a = faz(&mut s, "arvore", json!({}));
    assert_eq!(a["pecas"][0]["corpos"][0]["cor"], json!([200, 10, 20]), "{a}");
    assert_eq!(a["pecas"][0]["arvore"][1]["cor"], json!([10, 11, 12]), "{a}");
    faz(&mut s, "salvar", json!({ "arquivo": "cor.fkp" }));
    let doc = fenkra_core::Document::from_json(&std::fs::read_to_string(d.join("cor.fkp")).unwrap()).unwrap();
    assert_eq!(doc.collectors[0].color, [200, 10, 20]);
    faz(&mut s, "desfazer", json!({}));
    assert!(faz(&mut s, "arvore", json!({}))["pecas"][0]["arvore"][1]["cor"].is_null());
    for ruim in [json!("vermelho"), json!([1, 2]), json!([1, 2, 300]), json!("#12345g")] {
        assert_eq!(codigo(&mut s, "colorir", json!({ "cor": ruim })), "argumento");
    }
    assert_eq!(codigo(&mut s, "colorir", json!({})), "argumento");
    let _ = std::fs::remove_dir_all(&d);
}

/// Braço solto na horizontal: pesa, cai até o batente, e o torque que o segura é o peso vezes a distância.
#[test]
fn mecanismo_com_peso_torque_e_batente() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let d = pasta_limpa("mecanismo");
    let mut s = sessao(&d);
    bloco(&mut s, "base.fkp", [-20., -5., 0., 5.], -5., 10.);
    bloco(&mut s, "braco.fkp", [0., -5., 200., 5.], -5., 10.);
    faz(&mut s, "nova_montagem", json!({ "nome": "Braço" }));
    faz(&mut s, "inserir_componente", json!({ "arquivo": "base.fkp", "id": "base", "fixo": true }));
    faz(&mut s, "inserir_componente", json!({ "arquivo": "braco.fkp", "id": "braco", "fixo": false }));
    faz(&mut s, "criar_junta", json!({ "id": "pino", "tipo": "revolucao", "a": { "componente": "base", "eixo": "Y" }, "b": { "componente": "braco", "eixo": "Y" }, "limites": { "giro": [-60, 60] } }));

    let r = faz(&mut s, "simular_mecanismo", json!({ "segurar": [{ "junta": "pino" }] }));
    let kg = r["massa_kg"]["braco"].as_f64().unwrap();
    assert!((0.12..0.2).contains(&kg), "200 × 10 × 10 mm de aço: {kg} kg");
    let torque = kg * 9.80665 * 0.1;
    assert!((r["segurar"][0]["esforco"].as_f64().unwrap().abs() - torque).abs() < 0.01 * torque + 5e-4, "{r}");

    let antes = faz(&mut s, "montagem", json!({}));
    let r = faz(&mut s, "simular_mecanismo", json!({ "duracao": 1, "quadros": 5 }));
    let fim = &r["instantes"][5]["juntas"]["pino"];
    assert!((fim["giro"].as_f64().unwrap().abs() - 60.).abs() < 0.05, "{fim}");
    assert!(fim["batente"].as_f64().unwrap().abs() > 0.3 * torque, "{fim}");
    assert_eq!(faz(&mut s, "montagem", json!({})), antes, "simular não muda a montagem");

    // o motor gira o braço e a resposta diz o torque dele
    let r = faz(&mut s, "simular_mecanismo", json!({ "comandos": [{ "junta": "pino", "lei": "-30*t" }], "quadros": 4 }));
    assert!((r["maximos"]["pino"]["comando"]["valor"].as_f64().unwrap().abs() - torque).abs() < 0.05 * torque, "{}", r["maximos"]);
    assert_eq!(codigo(&mut s, "simular_mecanismo", json!({ "esforcos": [{ "junta": "x", "valor": 1 }] })), "junta");
    assert_eq!(codigo(&mut s, "simular_mecanismo", json!({ "segurar": [] })), "mecanismo");
    let _ = std::fs::remove_dir_all(&d);
}

/// Braço que cai e bate num apoio: a tensão sai do próprio mecanismo e a reação das duas contas é a mesma.
#[test]
fn tensao_sai_do_mecanismo_e_a_batida_pesa_mais_que_o_movimento() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let d = pasta_limpa("tensao");
    let mut s = sessao(&d);
    // o apoio fica 20 mm abaixo da ponta do braço
    bloco(&mut s, "base.fkp", [150., -20., 200., 20.], -45., 20.);
    bloco(&mut s, "braco.fkp", [0., -5., 200., 5.], -5., 10.);
    faz(&mut s, "nova_montagem", json!({ "nome": "Braço" }));
    faz(&mut s, "inserir_componente", json!({ "arquivo": "base.fkp", "id": "base", "fixo": true }));
    faz(&mut s, "inserir_componente", json!({ "arquivo": "braco.fkp", "id": "braco", "fixo": false }));
    faz(&mut s, "criar_junta", json!({ "id": "pino", "tipo": "revolucao", "a": { "componente": "base", "eixo": "Y" }, "b": { "componente": "braco", "eixo": "Y" } }));
    let r = faz(&mut s, "tensao_no_mecanismo", json!({ "componente": "braco", "duracao": 0.2, "elementos": 1500, "contatos": [{ "a": "base", "b": "braco" }], "arquivo": "braco.ply" }));
    let c = r["casos"].as_array().unwrap();
    assert_eq!(c.len(), 2, "{r}");
    let v = |i: usize, k: &str| c[i][k].as_f64().unwrap();
    assert!(v(0, "diferenca") < 0.02 && v(1, "diferenca") < 0.02, "{r}");
    assert!(v(1, "tensao_maxima_mpa") > 3. * v(0, "tensao_maxima_mpa"), "{r}");
    // a energia da batida é a da queda: m·g·15 mm no centro do braço, menos o que o giro guarda
    assert!((0.005..0.03).contains(&v(1, "energia_da_batida_j")), "{r}");
    assert!(d.join("braco.ply").exists() && d.join("braco_2.ply").exists());
    assert_eq!(codigo(&mut s, "tensao_no_mecanismo", json!({ "componente": "base" })), "mecanismo");
    let _ = std::fs::remove_dir_all(&d);
}
