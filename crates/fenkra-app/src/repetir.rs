// SPDX-License-Identifier: LGPL-2.1-or-later
//! B617: repetir o último comando com Enter (ou pelo botão direito no vazio).
//!
//! Regra: o Enter só repete quando não há nada aberto para ele concluir nem item escolhido na árvore
//! (esse o Enter abre, B321). Concluir um comando já solta a seleção, então três furos saem com
//! Enter, clique, Enter.

use crate::app::Cmd;

#[derive(Default, Debug)]
pub struct Repetir {
    ultimo: Option<Cmd>,
    /// último quadro em que havia algo aberto: o Enter que conclui não pode reabrir no mesmo gesto
    ocupado: u64,
}

impl Repetir {
    pub fn registrar(&mut self, c: Cmd) {
        // pasta e corpo não são operações que se repitam em série
        if !matches!(c, Cmd::Folder | Cmd::Collector) {
            self.ultimo = Some(c);
        }
    }
    pub fn ultimo(&self) -> Option<Cmd> {
        self.ultimo
    }
    pub fn marcar_ocupado(&mut self, quadro: u64) {
        self.ocupado = quadro;
    }
    /// O comando que o Enter repete neste quadro.
    pub fn no_enter(&self, quadro: u64) -> Option<Cmd> {
        self.ultimo.filter(|_| quadro > self.ocupado + 1)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn enter_repete_o_ultimo_e_nao_o_que_acabou_de_concluir_no_mesmo_gesto() {
        let mut r = Repetir::default();
        assert_eq!(r.no_enter(10), None);
        r.registrar(Cmd::Hole);
        r.registrar(Cmd::Folder);
        assert_eq!(r.ultimo(), Some(Cmd::Hole));
        r.marcar_ocupado(20);
        assert_eq!(r.no_enter(20), None);
        assert_eq!(r.no_enter(21), None);
        assert_eq!(r.no_enter(22), Some(Cmd::Hole));
    }
}
