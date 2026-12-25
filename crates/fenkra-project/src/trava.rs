// SPDX-License-Identifier: LGPL-2.1-or-later
//! Trava de gravação do projeto (B215): uma gravação por vez, mesmo com o projeto numa pasta de rede.
//!
//! Por que uma trava do sistema operacional (`File::lock`) e não um arquivo "ocupado": o sistema
//! solta a trava sozinho quando o programa fecha ou cai, então não sobra trava velha para apagar na
//! mão. O arquivo `.fenkra.trava` fica vazio; o que vale é a trava sobre ele. A mesma thread pode
//! pedir a trava de novo (uma operação que chama outra) sem se bloquear.

use std::cell::RefCell;
use std::collections::HashSet;
use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const ARQUIVO_TRAVA: &str = ".fenkra.trava";
/// quanto esperar outra gravação terminar antes de desistir com mensagem
const ESPERA_MAXIMA: Duration = Duration::from_secs(20);

thread_local! {
    static SEGURADAS: RefCell<HashSet<PathBuf>> = RefCell::new(HashSet::new());
}

/// Trava segurada; solta ao sair de escopo.
pub struct Trava {
    /// `None` quando a thread já segurava a trava (pedido aninhado)
    arquivo: Option<File>,
    chave: PathBuf,
}

impl Trava {
    pub fn obter(raiz: &Path) -> std::io::Result<Trava> {
        let chave = raiz.join(ARQUIVO_TRAVA);
        if SEGURADAS.with(|s| s.borrow().contains(&chave)) {
            return Ok(Trava { arquivo: None, chave });
        }
        let arquivo = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&chave)?;
        let inicio = Instant::now();
        let mut espera = Duration::from_millis(5);
        loop {
            match arquivo.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) if inicio.elapsed() < ESPERA_MAXIMA => {
                    std::thread::sleep(espera);
                    espera = (espera * 2).min(Duration::from_millis(100));
                }
                Err(TryLockError::WouldBlock) => {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::WouldBlock,
                        "outra pessoa está gravando neste projeto há mais de 20 s; tente de novo em instantes",
                    ))
                }
                Err(TryLockError::Error(e)) => return Err(e),
            }
        }
        SEGURADAS.with(|s| s.borrow_mut().insert(chave.clone()));
        Ok(Trava { arquivo: Some(arquivo), chave })
    }

    /// `true` na trava de fora (quando vale reler o índice do disco).
    pub fn primeira(&self) -> bool {
        self.arquivo.is_some()
    }
}

impl Drop for Trava {
    fn drop(&mut self) {
        if self.arquivo.is_some() {
            SEGURADAS.with(|s| s.borrow_mut().remove(&self.chave));
        }
    }
}
