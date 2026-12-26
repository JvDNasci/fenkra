// SPDX-License-Identifier: LGPL-2.1-or-later
//! Marca d'água do desenho que ainda não foi liberado. O estado vem do índice do projeto, achado
//! subindo da pasta do desenho; o desenho é reconhecido pela identidade gravada nele (B66).

use crate::layout::{Align, Item, Prim};
use crate::{Drawing, V2};
use std::path::Path;

/// Texto da marca, ou `None` se o desenho está liberado.
pub fn texto(dir: Option<&Path>, uid: &str) -> Option<&'static str> {
    let estado = dir.and_then(|d| estado_no_projeto(d, uid));
    match estado.as_deref() {
        Some("Liberado") => None,
        Some("EmAprovacao") => Some("EM APROVAÇÃO"),
        Some("Obsoleto") => Some("OBSOLETO"),
        Some("EmTrabalho") => Some("EM TRABALHO"),
        _ => Some("NÃO LIBERADO"),
    }
}

fn estado_no_projeto(dir: &Path, uid: &str) -> Option<String> {
    let indice = dir.ancestors().map(|p| p.join("projeto.fenkra.json")).find(|p| p.is_file())?;
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(indice).ok()?).ok()?;
    let docs = v.get("documents")?.as_array()?;
    let doc = docs.iter().find(|d| !uid.is_empty() && d.get("uid").and_then(|u| u.as_str()) == Some(uid))?;
    Some(doc.get("state")?.as_str()?.to_string())
}

/// Põe a marca por baixo de tudo: texto claro, na diagonal, no meio da folha.
pub fn aplicar(d: &Drawing, tamanho: V2, dir: Option<&Path>, itens: &mut Vec<Item>) {
    let Some(t) = texto(dir, &d.uid.0).filter(|_| d.marca_dagua) else { return };
    let [w, h] = tamanho;
    let angle = (h / w).atan().to_degrees();
    let prim = Prim::Text { pos: [w / 2., h / 2.], text: t.to_string(), size: h / 9., angle, align: Align::Center };
    itens.insert(0, Item { owner: None, prim, color: Some([205, 205, 205]), width: None, bold: true, alert: false, camada: None });
}
