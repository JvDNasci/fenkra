// SPDX-License-Identifier: LGPL-2.1-or-later
//! Conjuntos de saída guardados no desenho: o que sai de uma vez (PDF, DXF, DWG, lista) e o CSV da
//! lista de materiais. A gravação está em `fenkra_conversor::saidas`.

use crate::source::Models;
use crate::{Drawing, TableKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ConjuntoSaida {
    pub nome: String,
    pub pdf: bool,
    pub dxf: bool,
    pub dwg: bool,
    /// CSV de cada lista de materiais posta no desenho
    pub lista: bool,
}

impl Default for ConjuntoSaida {
    fn default() -> Self {
        ConjuntoSaida { nome: "Entrega".into(), pdf: true, dxf: true, dwg: false, lista: true }
    }
}

/// CSV (separado por `;`, como as outras exportações em português) das listas do desenho.
pub fn listas_csv(d: &Drawing, m: &mut Models) -> Vec<String> {
    let campo = |s: &str| if s.contains([';', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
    let linha = |l: &[String]| l.iter().map(|c| campo(c)).collect::<Vec<_>>().join(";") + "\r\n";
    d.tables
        .iter()
        .filter(|t| t.kind == TableKind::Bom)
        .map(|t| {
            let f = crate::tabela::dados(m, t, d);
            std::iter::once(linha(&f.data.headers)).chain(f.data.rows.iter().map(|r| linha(r))).collect()
        })
        .collect()
}

/// Nome de arquivo sem os caracteres que o sistema recusa.
pub fn nome_limpo(s: &str) -> String {
    let n: String = s.trim().chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '_' } else { c }).collect();
    if n.is_empty() || n.chars().all(|c| c == '.') {
        "saida".into()
    } else {
        n
    }
}
