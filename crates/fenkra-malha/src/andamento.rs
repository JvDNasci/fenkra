// SPDX-License-Identifier: LGPL-2.1-or-later
//! Progresso e cancelamento de conta longa. Quem calcula avisa a etapa e a fração; quem mostra lê de
//! outra thread e pode pedir para parar.

use crate::Erro;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

/// Texto do erro de uma conta parada pela pessoa.
pub const CANCELADO: &str = "cálculo cancelado";

#[derive(Debug, Default)]
struct Dentro {
    /// fração da etapa, em milésimos
    fracao: AtomicU32,
    parar: AtomicBool,
    etapa: Mutex<&'static str>,
}

/// Copiar é barato: as cópias falam da mesma conta.
#[derive(Clone, Debug, Default)]
pub struct Andamento(Arc<Dentro>);

impl Andamento {
    /// Começa uma etapa, com a fração em zero.
    pub fn etapa(&self, nome: &'static str) {
        if let Ok(mut e) = self.0.etapa.lock() {
            *e = nome;
        }
        self.avisar(0.);
    }

    pub fn avisar(&self, fracao: f64) {
        self.0.fracao.store((fracao.clamp(0., 1.) * 1000.) as u32, Ordering::Relaxed);
    }

    /// Nome da etapa e fração dela, de 0 a 1.
    pub fn ler(&self) -> (&'static str, f32) {
        let nome = self.0.etapa.lock().map(|e| *e).unwrap_or("");
        (nome, self.0.fracao.load(Ordering::Relaxed) as f32 / 1000.)
    }

    pub fn cancelar(&self) {
        self.0.parar.store(true, Ordering::Relaxed);
    }

    pub fn cancelado(&self) -> bool {
        self.0.parar.load(Ordering::Relaxed)
    }

    /// Erro quando a pessoa pediu para parar.
    pub fn conferir(&self) -> Result<(), Erro> {
        if self.cancelado() {
            Err(Erro::Operacao(CANCELADO.into()))
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_copia_le_e_cancela_a_mesma_conta() {
        let a = Andamento::default();
        let b = a.clone();
        a.etapa("Medindo as paredes");
        a.avisar(0.25);
        assert_eq!(b.ler(), ("Medindo as paredes", 0.25));
        assert!(a.conferir().is_ok());
        b.cancelar();
        assert_eq!(a.conferir().unwrap_err().to_string(), CANCELADO);
    }
}
