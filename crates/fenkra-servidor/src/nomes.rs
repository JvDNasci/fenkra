// SPDX-License-Identifier: LGPL-2.1-or-later
//! Tudo o que vem de fora e vira caminho de arquivo passa por aqui.

use std::path::{Component, Path};

const RESERVADOS: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5",
    "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Nome de projeto ou de usuário: letras, números, espaço, `-`, `_` e `.`, sem sair da pasta.
pub fn nome_valido(nome: &str) -> Result<(), String> {
    let base = nome.split('.').next().unwrap_or_default().trim().to_lowercase();
    let bom = !nome.is_empty()
        && nome.chars().count() <= 64
        && nome.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
        && !nome.starts_with(['.', ' '])
        && !nome.ends_with(['.', ' '])
        && !nome.contains("..")
        && !RESERVADOS.contains(&base.as_str());
    if bom {
        Ok(())
    } else {
        Err("nome inválido: use de 1 a 64 letras, números, espaço, hífen, sublinhado ou ponto (sem começar com ponto)".into())
    }
}

/// Identificador de versão: 16 dígitos hexadecimais, como o `fenkra-project` grava.
pub fn versao_valida(hash: &str) -> Result<(), String> {
    if hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err("identificador de versão inválido".into())
    }
}

/// Caminho gravado no índice: tem de ficar dentro da pasta do projeto.
pub fn relativo_seguro(caminho: &str) -> bool {
    !caminho.is_empty() && Path::new(caminho).components().all(|c| matches!(c, Component::Normal(_)))
}
