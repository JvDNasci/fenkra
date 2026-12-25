// SPDX-License-Identifier: LGPL-2.1-or-later
//! Presença (B216): quem está com cada documento aberto, em qual ramo e desde quando. É só aviso,
//! nunca trava. Cada registro vence sozinho se não for renovado, então quem fechou o programa ou
//! perdeu a rede some da lista.

use crate::seguro::gravar_atomico;
use crate::trava::Trava;
use crate::{now, PResult, Project};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const ARQUIVO_PRESENCA: &str = ".presenca.json";
/// sem renovação por este tempo, a pessoa sai da lista
pub const VALIDADE_S: u64 = 120;
const TEXTO_MAXIMO: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Presenca {
    pub quem: String,
    /// computador, para a mesma pessoa em duas máquinas
    pub estacao: String,
    pub doc_id: u64,
    #[serde(default)]
    pub ramo: String,
    /// segundos desde 1970 em que abriu
    pub desde: u64,
    pub visto: u64,
}

fn curto(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(TEXTO_MAXIMO).collect()
}

/// Registros ainda válidos em `agora`. Arquivo ilegível vale como lista vazia: presença é descartável.
fn validos(raiz: &Path, agora: u64) -> Vec<Presenca> {
    let lista: Vec<Presenca> = std::fs::read(raiz.join(ARQUIVO_PRESENCA)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    lista.into_iter().filter(|p| agora.saturating_sub(p.visto) <= VALIDADE_S).collect()
}

fn gravar(raiz: &Path, lista: &[Presenca]) -> PResult<()> {
    gravar_atomico(&raiz.join(ARQUIVO_PRESENCA), &serde_json::to_vec(lista)?)?;
    Ok(())
}

impl Project {
    /// Quem está com algum documento aberto agora.
    pub fn presentes(&self) -> Vec<Presenca> {
        validos(&self.root, now())
    }

    /// Abre ou renova a presença de `self.autor` no documento e devolve **os outros** que estão nele.
    /// Chamar de novo antes de [`VALIDADE_S`] para continuar na lista.
    pub fn marcar_presenca(&self, doc_id: u64, estacao: &str, ramo: &str) -> PResult<Vec<Presenca>> {
        self.entry(doc_id)?;
        let _t = Trava::obter(&self.root)?;
        let agora = now();
        let (quem, estacao) = (curto(&self.autor), curto(estacao));
        let mut lista = validos(&self.root, agora);
        let meu = |p: &Presenca| p.quem == quem && p.estacao == estacao && p.doc_id == doc_id;
        let desde = lista.iter().find(|p| meu(p)).map_or(agora, |p| p.desde);
        lista.retain(|p| !meu(p));
        let outros = lista.iter().filter(|p| p.doc_id == doc_id).cloned().collect();
        lista.push(Presenca { quem, estacao, doc_id, ramo: curto(ramo), desde, visto: agora });
        gravar(&self.root, &lista)?;
        Ok(outros)
    }

    /// Fecha tudo o que `self.autor` tinha aberto neste computador.
    pub fn sair_presenca(&self, estacao: &str) -> PResult<()> {
        let _t = Trava::obter(&self.root)?;
        let (quem, estacao) = (curto(&self.autor), curto(estacao));
        let mut lista = validos(&self.root, now());
        lista.retain(|p| !(p.quem == quem && p.estacao == estacao));
        gravar(&self.root, &lista)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use fenkra_core::Document;

    #[test]
    fn mostra_o_colega_nao_trava_e_vence_sozinha() {
        let raiz = std::env::temp_dir().join(format!("fenkra-presenca-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        let mut p = Project::create(&raiz, "T").unwrap();
        let id = p.add_document(Document::new("Eixo")).unwrap();
        p.autor = "ana".into();
        assert!(p.marcar_presenca(id, "pc1", "principal").unwrap().is_empty());
        p.autor = "bia".into();
        let outros = p.marcar_presenca(id, "pc2", "furo-maior").unwrap();
        assert_eq!(outros.len(), 1);
        assert_eq!((outros[0].quem.as_str(), outros[0].ramo.as_str()), ("ana", "principal"));
        // presença não é reserva: bia grava mesmo com a ana no documento
        let d = p.load(id).unwrap();
        p.save(id, &d, "n").unwrap();
        assert_eq!(p.presentes().len(), 2);
        assert!(validos(&raiz, now() + VALIDADE_S + 1).is_empty());
        p.sair_presenca("pc2").unwrap();
        assert_eq!(p.presentes().len(), 1);
        assert!(p.marcar_presenca(999, "pc2", "").is_err());
        let _ = std::fs::remove_dir_all(raiz);
    }
}
