// SPDX-License-Identifier: LGPL-2.1-or-later
//! B131: o roteiro de exemplo monta a placa furada, com volume conferido por conta, e um roteiro que
//! falha no meio não deixa rastro na peça.

use fenkra_cli::pasta::Pasta;
use fenkra_cli::{Isolamento, Sessao};
use serde_json::{json, Value};
use std::f64::consts::PI;
use std::path::{Path, PathBuf};

fn pasta_limpa(nome: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fenkra-roteiro-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../exemplos/cli/placa_furada.json"), d.join("placa_furada.json")).unwrap();
    d
}

fn sessao(d: &Path) -> Sessao {
    Sessao::nova(Pasta::nova(d).unwrap(), Isolamento::Local).com_registro()
}

fn faz(s: &mut Sessao, c: &str, a: Value) -> Value {
    s.executar(c, &a).unwrap_or_else(|e| panic!("{c} {a}: {e}"))
}

fn volume(s: &mut Sessao, esperado: f64) {
    let r = faz(s, "recalcular", json!({}));
    let v = r["volume"].as_f64().unwrap();
    assert_eq!(r["status"], "ok", "{r}");
    assert!((v - esperado).abs() < 0.05, "{v} em vez de {esperado}");
}

#[test]
fn exemplo_simula_sem_kernel() {
    let d = pasta_limpa("simular");
    let mut s = sessao(&d);
    let r = faz(&mut s, "roteiro", json!({ "arquivo": "placa_furada.json", "simular": true }));
    // peça, parâmetro, esboço e placa; 4 × 3 furos com esboço e corte cada
    assert_eq!(r["total"], 4 + 24, "{r}");
    assert_eq!(r["comandos"][0]["args"]["nome"], "Placa 4 x 3");
    let r = faz(&mut s, "roteiro", json!({ "arquivo": "placa_furada.json", "simular": true, "valores": { "cantos": 0 } }));
    assert_eq!(r["total"], 4 + 16, "{r}");
    // simular não cria nada
    assert!(s.executar("arvore", &json!({})).is_err());
    assert!(!d.join("comandos").exists());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn placa_furada_por_roteiro_com_volume_conferido() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let d = pasta_limpa("placa");
    let mut s = sessao(&d);
    faz(&mut s, "roteiro", json!({ "arquivo": "placa_furada.json" }));
    // 80 × 60 × 5 = 24000, menos 12 furos de π × 3² × 5 = 45π
    volume(&mut s, 24_000. - 540. * PI);
    faz(&mut s, "roteiro", json!({ "arquivo": "placa_furada.json", "valores": { "cantos": 0, "colunas": 5 } }));
    // 100 × 60 × 5 = 30000, menos 15 − 4 = 11 furos
    volume(&mut s, 30_000. - 495. * PI);
    // o furo continua ligado ao parâmetro da peça: π × 4² × 5 = 80π
    faz(&mut s, "definir_parametro", json!({ "nome": "furo", "expressao": 8 }));
    volume(&mut s, 30_000. - 880. * PI);
    // um desfazer para o parâmetro, outro para o roteiro inteiro
    faz(&mut s, "desfazer", json!({}));
    faz(&mut s, "desfazer", json!({}));
    volume(&mut s, 24_000. - 540. * PI);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn falha_no_meio_volta_tudo_e_nao_entra_no_registro() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let d = pasta_limpa("falha");
    let mut s = sessao(&d);
    faz(&mut s, "roteiro", json!({ "arquivo": "placa_furada.json" }));
    let antes = faz(&mut s, "arvore", json!({}));
    let anotados = s.registro_json()["comandos"].as_array().unwrap().len();
    assert_eq!(anotados, 28);
    let passos = json!([
        { "comando": "definir_parametro", "args": { "nome": "novo", "expressao": 1 } },
        { "comando": "salvar", "args": { "arquivo": "meio.fkx" } },
        { "comando": "extrudar", "args": { "esboco": "nao_existe", "operacao": "unir", "termino": { "tipo": "cego", "distancia": 1 } } },
    ]);
    let e = s.executar("roteiro", &json!({ "roteiro": { "formato": "fenkra-roteiro", "format_version": 1, "passos": passos } })).unwrap_err();
    assert_eq!(e.codigo, "roteiro");
    assert!(e.mensagem.contains("comando 3 de 3") && e.mensagem.contains("meio.fkx"), "{}", e.mensagem);
    assert_eq!(faz(&mut s, "arvore", json!({})), antes);
    assert_eq!(s.registro_json()["comandos"].as_array().unwrap().len(), anotados);
    // arquivo fora da pasta não é lido
    assert_eq!(s.executar("roteiro", &json!({ "arquivo": "../fora.json" })).unwrap_err().codigo, "caminho_fora");
    let _ = std::fs::remove_dir_all(&d);
}
