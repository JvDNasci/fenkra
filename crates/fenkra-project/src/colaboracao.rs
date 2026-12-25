// SPDX-License-Identifier: LGPL-2.1-or-later
//! Trabalho a várias mãos sobre a mesma pasta de projeto (B215): reserva de arquivo e publicação
//! que não sobrescreve o trabalho do colega.
//!
//! Duas proteções, independentes:
//! - **publicar com base**: quem envia diz de qual versão partiu. Se o projeto já andou, o envio é
//!   recusado como conflito e o arquivo de quem enviou continua intacto do lado dele;
//! - **reserva**: opcional. Enquanto um documento está reservado, só o dono da reserva grava nele.

use crate::seguro::gravar_atomico;
use crate::trava::Trava;
use crate::{now, PResult, Project, ProjectError};
use fenkra_core::Document;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub const ARQUIVO_RESERVAS: &str = ".reservas.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reserva {
    pub quem: String,
    /// segundos desde 1970
    pub desde: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Publicacao {
    /// versão nova gravada
    Gravada { id: u64, hash: String },
    /// o conteúdo enviado já é o atual
    SemMudanca { id: u64, hash: String },
    /// o projeto andou desde a versão de partida: nada foi gravado
    Conflito { id: u64, hash_atual: String, autor: String, tempo: u64 },
}

fn ler_reservas(raiz: &Path) -> PResult<BTreeMap<u64, Reserva>> {
    match std::fs::read(raiz.join(ARQUIVO_RESERVAS)) {
        Ok(b) => Ok(serde_json::from_slice(&b)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(e.into()),
    }
}

fn gravar_reservas(raiz: &Path, r: &BTreeMap<u64, Reserva>) -> PResult<()> {
    gravar_atomico(&raiz.join(ARQUIVO_RESERVAS), serde_json::to_string_pretty(r)?.as_bytes())?;
    Ok(())
}

fn mesmo_usuario(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

impl Project {
    pub fn reservas(&self) -> PResult<BTreeMap<u64, Reserva>> {
        ler_reservas(&self.root)
    }

    /// Recusa a gravação se o documento está reservado por outra pessoa.
    pub(crate) fn conferir_reserva(&self, id: u64) -> PResult<()> {
        match ler_reservas(&self.root)?.get(&id) {
            Some(r) if !mesmo_usuario(&r.quem, &self.autor) => Err(ProjectError::Recusado(format!(
                "o documento está reservado por {}; peça para soltar a reserva ou trabalhe numa cópia",
                r.quem
            ))),
            _ => Ok(()),
        }
    }

    /// Reserva o documento para `self.autor`.
    pub fn reservar(&mut self, id: u64) -> PResult<()> {
        self.exclusivo(|p| {
            p.entry(id)?;
            p.conferir_reserva(id)?;
            let mut r = ler_reservas(&p.root)?;
            r.entry(id).or_insert_with(|| Reserva { quem: p.autor.clone(), desde: now() });
            gravar_reservas(&p.root, &r)
        })
    }

    /// Solta a reserva. `forcar` solta a de outra pessoa (quem chama decide se pode).
    pub fn soltar_reserva(&mut self, id: u64, forcar: bool) -> PResult<()> {
        let _t = Trava::obter(&self.root)?;
        if !forcar {
            self.conferir_reserva(id)?;
        }
        let mut r = ler_reservas(&self.root)?;
        r.remove(&id);
        gravar_reservas(&self.root, &r)
    }

    /// Grava o documento `id` somente se a versão atual ainda é a `base` de quem editou.
    pub fn publicar(&mut self, id: u64, doc: &Document, base: &str, nota: &str) -> PResult<Publicacao> {
        self.exclusivo(|p| {
            let e = p.entry(id)?;
            if !e.uid.is_empty() && !doc.uid.esta_vazio() && e.uid != doc.uid.0 {
                return Err(ProjectError::Recusado("o arquivo enviado é outro documento, não uma versão deste".into()));
            }
            let ultima = e.versions.last().cloned().ok_or(ProjectError::NotFound)?;
            let mut enviado = doc.clone();
            if enviado.uid.esta_vazio() {
                enviado.uid.0 = e.uid.clone();
            }
            if crate::identidade(&enviado.to_json()) == ultima.hash {
                return Ok(Publicacao::SemMudanca { id, hash: ultima.hash });
            }
            if ultima.hash != base {
                return Ok(Publicacao::Conflito { id, hash_atual: ultima.hash, autor: ultima.author, tempo: ultima.time });
            }
            p.save_comentado(id, &enviado, nota, "")?;
            let hash = p.entry(id)?.versions.last().map(|v| v.hash.clone()).unwrap_or_default();
            Ok(Publicacao::Gravada { id, hash })
        })
    }
}
