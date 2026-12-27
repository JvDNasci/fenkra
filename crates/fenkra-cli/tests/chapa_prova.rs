// SPDX-License-Identifier: LGPL-2.1-or-later
//! Chapa montada só por comandos: aba que segue a largura, plano na aba inclinada, canto, alívio, recorte
//! pela dobra e furo de aba no DXF.

#[path = "../../fenkra-solidos/tests/common/mod.rs"]
mod common;

use common::*;
use fenkra_cli::pasta::Pasta;
use fenkra_cli::{Isolamento, Sessao};
use serde_json::{json, Value};
use std::f64::consts::PI;
use std::path::PathBuf;

fn sessao(nome: &str) -> (Sessao, PathBuf) {
    let d = std::env::temp_dir().join(format!("fenkra-cli-chapa-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    (Sessao::nova(Pasta::nova(&d).unwrap(), Isolamento::Local), d)
}

fn faz(s: &mut Sessao, comando: &str, args: Value) -> Value {
    let r = s.executar(comando, &args).unwrap_or_else(|e| panic!("{comando} {args}: {e:?}"));
    assert_ne!(r["status"], "erro", "{comando} {args}: {r}");
    r
}

fn retangulo(plano: Value, a: [&str; 2], b: [&str; 2]) -> Value {
    // cotas a partir da origem, para o contorno seguir os parâmetros
    json!({
        "plano": plano,
        "pontos": [{ "id": "o", "x": 0, "y": 0 }, { "id": "a", "x": 1, "y": 1 }, { "id": "b", "x": 100, "y": 1 }, { "id": "c", "x": 100, "y": 50 }, { "id": "d", "x": 1, "y": 50 }],
        "curvas": [
            { "id": "l1", "geometria": { "tipo": "reta", "a": "a", "b": "b" } }, { "id": "l2", "geometria": { "tipo": "reta", "a": "b", "b": "c" } },
            { "id": "l3", "geometria": { "tipo": "reta", "a": "c", "b": "d" } }, { "id": "l4", "geometria": { "tipo": "reta", "a": "d", "b": "a" } },
        ],
        "restricoes": [
            { "tipo": "fixa", "entidades": ["o"] },
            { "tipo": "distancia_x", "entidades": ["o", "a"], "valor": a[0] }, { "tipo": "distancia_y", "entidades": ["o", "a"], "valor": a[1] },
            { "tipo": "distancia_x", "entidades": ["o", "c"], "valor": b[0] }, { "tipo": "distancia_y", "entidades": ["o", "c"], "valor": b[1] },
            { "tipo": "horizontal", "entidades": ["l1"] }, { "tipo": "vertical", "entidades": ["l2"] }, { "tipo": "horizontal", "entidades": ["l3"] }, { "tipo": "vertical", "entidades": ["l4"] },
        ],
    })
}

fn volume(s: &mut Sessao) -> f64 {
    s.executar("medir", &json!({})).unwrap()["massa"]["volume"].as_f64().unwrap()
}

/// Volume de aba: arco de ângulo `g` (raios 2 e 4) mais parede `l`, na largura `w`.
fn aba(g: f64, l: f64, w: f64) -> f64 {
    (g.to_radians() / 2. * 12. + 2. * l) * w
}

fn base(s: &mut Sessao) {
    faz(s, "nova_peca", json!({ "nome": "Chapa" }));
    faz(s, "definir_parametro", json!({ "nome": "largura", "expressao": "100" }));
    faz(s, "definir_chapa", json!({ "espessura": 2, "raio": 2, "fator_k": 0.44 }));
    let mut e = retangulo(json!("XY"), ["0", "0"], ["largura", "50"]);
    e["id"] = json!("e1");
    faz(s, "criar_esboco", e);
    faz(s, "adicionar", json!({ "tipo": "parede_chapa", "esboco": "e1" }));
}

#[test]
fn abas_seguem_a_largura_pela_sessao_e_pelo_arquivo() {
    if !kernel_disponivel() {
        return;
    }
    let (mut s, dir) = sessao("largura");
    base(&mut s);
    faz(&mut s, "adicionar", json!({ "tipo": "aba", "aresta": [100, 25, 2], "comprimento": 20, "angulo": 90 }));
    // aba sobre a aba: a aresta dela também anda
    faz(&mut s, "adicionar", json!({ "tipo": "aba", "aresta": [102, 25, 24], "comprimento": 15, "angulo": 90 }));
    let v = |w: f64| w * 50. * 2. + aba(90., 20., 50.) + aba(90., 15., 50.);
    assert!((volume(&mut s) - v(100.)).abs() < 0.1);
    faz(&mut s, "definir_parametro", json!({ "nome": "largura", "expressao": "137" }));
    let r = s.executar("recalcular", &json!({})).unwrap();
    assert!((volume(&mut s) - v(137.)).abs() < 0.1, "a aba não seguiu a largura: {r}");
    // o arquivo de árvore leva o ponto novo, e o .fkp a chave
    for a in ["p.fkx", "p.fkp"] {
        faz(&mut s, "salvar", json!({ "arquivo": a }));
    }
    for a in ["p.fkx", "p.fkp"] {
        faz(&mut s, "abrir", json!({ "arquivo": a }));
        faz(&mut s, "definir_parametro", json!({ "nome": "largura", "expressao": "80" }));
        assert!((volume(&mut s) - v(80.)).abs() < 0.1, "{a}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn furo_na_aba_inclinada_segue_a_largura_e_sai_no_dxf() {
    if !kernel_disponivel() {
        return;
    }
    let (mut s, dir) = sessao("inclinada");
    base(&mut s);
    faz(&mut s, "adicionar", json!({ "tipo": "aba", "aresta": [100, 25, 2], "comprimento": 20, "angulo": 60 }));
    // ponto da face externa da aba a 60°: eixo da dobra em (100, z 4), raio externo 4, 10 mm de parede
    let (sn, cs) = 60f64.to_radians().sin_cos();
    let p = [100. + 4. * sn + 10. * cs, 25., 4. - 4. * cs + 10. * sn];
    let pl = faz(&mut s, "criar_plano", json!({ "id": "pl", "face": p }));
    assert_eq!(pl["id"], "pl");
    faz(&mut s, "criar_esboco", json!({ "id": "e2", "plano": { "referencia": "pl" }, "pontos": [{ "id": "c", "x": 0, "y": 0 }], "curvas": [{ "id": "k", "geometria": { "tipo": "ponto", "ponto": "c" } }] }));
    faz(&mut s, "furar", json!({ "esboco": "e2", "diametro": 6, "termino": { "tipo": "cego", "distancia": 4 } }));
    let v = |w: f64| w * 100. + aba(60., 20., 50.) - PI * 9. * 2.;
    assert!((volume(&mut s) - v(100.)).abs() < 0.1, "{} {}", volume(&mut s), v(100.));
    faz(&mut s, "exportar", json!({ "arquivo": "plana.dxf" }));
    let dxf = std::fs::read_to_string(dir.join("plana.dxf")).unwrap();
    assert_eq!(dxf.matches("\nCIRCLE").count() + dxf.matches("\r\nCIRCLE").count(), 1, "o furo da aba não saiu no DXF");
    faz(&mut s, "definir_parametro", json!({ "nome": "largura", "expressao": "120" }));
    assert!((volume(&mut s) - v(120.)).abs() < 0.1, "{} {}", volume(&mut s), v(120.));
    faz(&mut s, "exportar", json!({ "arquivo": "larga.dxf" }));
    let dxf = std::fs::read_to_string(dir.join("larga.dxf")).unwrap();
    assert_eq!(dxf.matches("\nCIRCLE").count() + dxf.matches("\r\nCIRCLE").count(), 1, "o furo da aba sumiu do DXF");
    // o mesmo plano por ângulo, sem clicar na face
    faz(&mut s, "criar_plano", json!({ "id": "pa", "base": "XY", "angulo": -60, "eixo": { "origem": [120, 0, 0], "direcao": [0, 1, 0] } }));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn canto_alivio_e_recorte_pela_dobra_por_comando() {
    if !kernel_disponivel() {
        return;
    }
    let (mut s, dir) = sessao("canto");
    base(&mut s);
    for e in [[100, 25, 2], [50, 50, 2]] {
        faz(&mut s, "adicionar", json!({ "tipo": "aba", "aresta": e, "comprimento": 20, "angulo": 90 }));
    }
    let v0 = volume(&mut s);
    faz(&mut s, "adicionar", json!({ "tipo": "alivio_canto", "em": [100, 50, 2], "tamanho": 5 }));
    let v1 = volume(&mut s);
    assert!(v1 < v0 - 20., "o alívio não cortou: {v0} {v1}");
    faz(&mut s, "adicionar", json!({ "tipo": "canto_fechado", "em": [100, 50, 2], "encontro": "sobreposto", "folga": "0.5" }));
    let v2 = volume(&mut s);
    assert!(v2 > v1 + 50., "o canto não fechou: {v1} {v2}");
    let mut e = retangulo(json!("XY"), ["95", "10"], ["110", "18"]);
    e["id"] = json!("e3");
    faz(&mut s, "criar_esboco", e);
    // contorno sobre a planificada: 5 mm da base, o arco inteiro e o resto na parede
    faz(&mut s, "adicionar", json!({ "tipo": "recorte_chapa", "esboco": "e3", "na_planificada": true, "inverter": true }));
    let ba = PI / 2. * (2. + 0.44 * 2.);
    let tirado = 8. * (5. * 2. + PI / 4. * 12. + (10. - ba) * 2.);
    let v3 = volume(&mut s);
    assert!((v2 - v3 - tirado).abs() < 0.05, "tirou {} esperado {tirado}", v2 - v3);
    faz(&mut s, "exportar", json!({ "arquivo": "plana.dxf" }));
    // o arquivo volta igual
    faz(&mut s, "salvar", json!({ "arquivo": "c.fkx" }));
    faz(&mut s, "abrir", json!({ "arquivo": "c.fkx" }));
    assert!((volume(&mut s) - v3).abs() < 1e-3);
    // o canto e o alívio andam com as abas quando a largura muda, no arquivo de árvore e no da peça
    faz(&mut s, "salvar", json!({ "arquivo": "c.fkp" }));
    for a in ["c.fkx", "c.fkp"] {
        faz(&mut s, "abrir", json!({ "arquivo": a }));
        faz(&mut s, "definir_parametro", json!({ "nome": "largura", "expressao": "130" }));
        let r = s.executar("recalcular", &json!({})).unwrap();
        assert_eq!(r["status"], "ok", "{a}: {r}");
        // 30 a mais de base e de aba do fundo; o recorte, que tem cota fixa, sai da dobra e fica na base
        let mais = 30. * 50. * 2. + aba(90., 20., 30.) + tirado - 8. * 15. * 2.;
        assert!((volume(&mut s) - v3 - mais).abs() < 0.1, "{a}: {} esperado {mais}", volume(&mut s) - v3);
    }
    let _ = std::fs::remove_dir_all(dir);
}
