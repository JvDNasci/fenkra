// SPDX-License-Identifier: LGPL-2.1-or-later
//! Campos novos na árvore de comandos (B616, furo pela norma e revolução por regiões): leem com os
//! padrões e arquivo antigo continua valendo.

use fenkra_conversor::arvore::Comando;

#[test]
fn furo_so_com_tamanho_e_texto_minimo_sao_lidos() {
    let f: Comando = serde_json::from_value(serde_json::json!({ "tipo": "furo", "esboco": "f1", "tamanho": "M6", "cabeca": "sextavada", "forma": { "tipo": "rebaixado" }, "termino": { "tipo": "atravessar" } })).unwrap();
    assert!(matches!(f, Comando::Furo { tamanho: Some(t), .. } if t == "M6"));
}
