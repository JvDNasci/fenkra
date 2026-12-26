// SPDX-License-Identifier: LGPL-2.1-or-later
//! Um arquivo por configuração.

use fenkra_cli::familia::gerar;
use fenkra_core::configuracoes::{Coluna, Linha, TabelaProjeto};

#[test]
fn um_step_por_configuracao() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = std::env::temp_dir().join(format!("fenkra_familia_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut d = fenkra_solidos::example_document();
    let peca = dir.join("placa.fkp");
    std::fs::write(&peca, d.to_json()).unwrap();
    let saida = dir.join("saida");
    assert!(gerar(&peca, &saida, "step", false).unwrap_err().contains("tabela de configurações"));
    let linha = |n: &str, v: &str| Linha { nome: n.into(), celulas: vec![v.into()] };
    d.tabela = TabelaProjeto { colunas: vec![Coluna::Parametro("L".into())], linhas: vec![linha("P", "100"), linha("G", "200")], ativa: String::new() };
    std::fs::write(&peca, d.to_json()).unwrap();
    let (feitos, falhas) = gerar(&peca, &saida, "step", false).unwrap();
    assert!(falhas.is_empty(), "{falhas:?}");
    assert_eq!(feitos.len(), 2);
    assert!(saida.join("placa_P.step").is_file() && saida.join("placa_G.step").is_file());
    assert!(gerar(&peca, &saida, "step", false).unwrap_err().contains("sobrescrever"));
    assert!(gerar(&peca, &saida, "xyz", true).is_err());
    let _ = std::fs::remove_dir_all(dir);
}
