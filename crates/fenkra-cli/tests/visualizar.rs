// SPDX-License-Identifier: LGPL-2.1-or-later
//! `fenkra-cli visualizar`: gera o `.fkv` e a página, dentro da pasta, sem sobrescrever sem pedir.

use fenkra_cli::pasta::Pasta;
use fenkra_cli::visualizar::{visualizar, Pedido};
use fenkra_pacote::Pacote;

#[test]
fn gera_pacote_e_pagina_conferidos() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = std::env::temp_dir().join(format!("fenkra_cli_vis_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("placa.fkp"), fenkra_solidos::example_document().to_json()).unwrap();
    let pasta = Pasta::nova(&dir).unwrap();
    let pedido = Pedido { arquivo: "placa.fkp", saida: "placa.fkv", html: Some("placa.html"), decimar: None, compactar: false, sobrescrever: false };
    let r = visualizar(&pasta, &pedido).unwrap();
    assert_eq!(r["tipo"], "peca");
    let b = std::fs::read(dir.join("placa.fkv")).unwrap();
    assert_eq!(r["bytes"], b.len());
    Pacote::ler(&b).unwrap().validar().unwrap();
    let html = std::fs::read_to_string(dir.join("placa.html")).unwrap();
    assert!(html.contains("fkv-dados") && !html.contains("/*@PACOTE@*/"));
    // não sobrescreve sem pedir
    assert_eq!(visualizar(&pasta, &pedido).unwrap_err().codigo, "ja_existe");
    // fora da pasta e extensão errada são recusados
    let fora = Pedido { arquivo: "../placa.fkp", ..pedido };
    assert!(visualizar(&pasta, &fora).is_err());
    let ruim = Pedido { arquivo: "placa.fkp", saida: "placa.step", html: None, decimar: None, compactar: false, sobrescrever: true };
    assert!(visualizar(&pasta, &ruim).is_err());
    // decimar fora da faixa
    let d = Pedido { arquivo: "placa.fkp", saida: "leve.fkv", html: None, decimar: Some(5.), compactar: false, sobrescrever: true };
    assert_eq!(visualizar(&pasta, &d).unwrap_err().codigo, "argumento");
    let d = Pedido { decimar: Some(0.3), ..d };
    let r = visualizar(&pasta, &d).unwrap();
    assert!(r["bytes"].as_u64().unwrap() < b.len() as u64);
    // compactado (meshopt): menor que o inteiro e ainda válido para o leitor de referência
    let c = Pedido { saida: "compacto.fkv", decimar: None, compactar: true, ..d };
    let r = visualizar(&pasta, &c).unwrap();
    assert!(r["bytes"].as_u64().unwrap() < b.len() as u64);
    let lido = fenkra_pacote::Pacote::ler(&std::fs::read(dir.join("compacto.fkv")).unwrap()).unwrap();
    lido.validar().unwrap();
}

/// B604: com `cliente` na configuração da pasta, a página sai com a capa; com `simplificada`, sem
/// árvore, nomes, parâmetros nem caminhos.
#[test]
fn pagina_para_o_cliente_sai_da_configuracao_da_pasta() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = std::env::temp_dir().join(format!("fenkra_cli_cliente_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut doc = fenkra_solidos::example_document();
    doc.name = "NOME-INTERNO".into();
    doc.props.pn = "PN-INTERNO".into();
    std::fs::write(dir.join("placa.fkp"), doc.to_json()).unwrap();
    std::fs::write(dir.join("logo.svg"), "<svg xmlns='http://www.w3.org/2000/svg' width='10' height='10'/>").unwrap();
    let cfg = |simples: bool| {
        format!(r#"{{"simplificada": {simples}, "cliente": {{"remetente": "Oficina Exemplo", "titulo": "Placa para aprovar", "logotipo": "logo.svg", "fundo": "prancheta"}}}}"#)
    };
    let pasta = Pasta::nova(&dir).unwrap();
    for simples in [false, true] {
        std::fs::write(dir.join(".visualizacao.json"), cfg(simples)).unwrap();
        let pedido = Pedido { arquivo: "placa.fkp", saida: "placa.fkv", html: Some("placa.html"), decimar: None, compactar: false, sobrescrever: true };
        let r = visualizar(&pasta, &pedido).unwrap();
        assert_eq!(r["cliente"], true);
        assert_eq!(r["simplificado"], simples);
        let html = std::fs::read_to_string(dir.join("placa.html")).unwrap();
        assert!(html.contains("Oficina Exemplo") && html.contains("connect-src 'none'"));
        let p = Pacote::ler(&std::fs::read(dir.join("placa.fkv")).unwrap()).unwrap();
        p.validar().unwrap();
        let mut tudo = p.manifesto.to_string();
        p.arquivos.iter().for_each(|a| tudo.push_str(&String::from_utf8_lossy(&a.1)));
        assert_eq!(tudo.contains("NOME-INTERNO"), !simples);
        assert_eq!(tudo.contains("PN-INTERNO"), !simples);
        assert_eq!(tudo.contains("capturas\":{"), !simples, "os pontos exatos só vão na versão completa");
    }
    // logotipo fora da pasta é recusado
    std::fs::write(dir.join(".visualizacao.json"), r#"{"cliente": {"logotipo": "../logo.svg"}}"#).unwrap();
    let pedido = Pedido { arquivo: "placa.fkp", saida: "outra.fkv", html: Some("outra.html"), decimar: None, compactar: false, sobrescrever: true };
    assert!(visualizar(&pasta, &pedido).is_err());
    assert!(!dir.join("outra.fkv").exists());
}
