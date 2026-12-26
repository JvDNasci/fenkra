// SPDX-License-Identifier: LGPL-2.1-or-later
//! Escoamento laminar de fluido incompressível em volta ou por dentro de uma peça (B603).
//!
//! Recebe a superfície fechada, o fluido e a velocidade; devolve velocidade, pressão, linhas de corrente,
//! arrasto (por fora) ou queda de pressão (por dentro). Não conhece documento, interface nem kernel. O
//! método está no ADR 0120: rede de Boltzmann D3Q19 em grade de cubos.
//!
//! Só vale para escoamento laminar e permanente, até o Reynolds conferido nos testes
//! ([`RE_MAX_FORA`] e [`RE_MAX_DENTRO`]). Acima disso o cálculo se recusa, ou devolve só o desenho.
//!
//! Unidades de entrada e saída: mm, m/s, Pa, N.

mod calculo;
pub mod dominio;
pub mod fluidos;
pub mod geometria;
mod linhas;
pub mod metas;
pub mod nucleo;
pub mod openfoam;

pub use calculo::{estabilizar, Dominio, Fim, Grade, Parar, Pedido, Resultado, Ressalva, CELULAS_MAX, CELULAS_NA_BOCA, CELULAS_NA_FRENTE, RE_MAX_DENTRO, RE_MAX_FORA, RE_MIN_FORA};
pub use dominio::{arestas_livres, dominio_fluido, DominioFluido, ErroDominio, Papel, Regiao};
pub use fluidos::{Fluido, FLUIDOS};
pub use geometria::{Abertura, Superficie, V3};
pub use linhas::Linha;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum ErroEsc {
    #[error("a superfície da peça não está fechada")]
    MalhaAberta,
    #[error("grade grande demais: {celulas} células contra o limite de {maximo}")]
    GradeGrande { celulas: usize, maximo: usize },
    #[error("nenhuma abertura encontrada nos lados da peça")]
    SemBoca,
    #[error("a entrada não chega à saída")]
    SemPassagem,
    #[error("o fluido escapa para fora da peça: há parede fina demais para a grade ou um furo lateral")]
    Vaza,
    #[error("Reynolds {re:.0} acima do limite conferido de {maximo:.0}")]
    ReynoldsAlto { re: f64, maximo: f64 },
    #[error("faltam dados: {0}")]
    Incompleto(&'static str),
    #[error("a conta ficou instável")]
    Instavel,
    #[error("cancelado")]
    Cancelado,
}

/// Cancelar e progresso, divididos entre a interface e o fio do cálculo.
#[derive(Clone, Debug, Default)]
pub struct Controle {
    parar: Arc<AtomicBool>,
    feito: Arc<AtomicU32>,
}

impl Controle {
    pub fn cancelar(&self) {
        self.parar.store(true, Ordering::Relaxed);
    }
    pub fn cancelado(&self) -> bool {
        self.parar.load(Ordering::Relaxed)
    }
    /// Só anda para a frente.
    pub(crate) fn progresso(&self, f: f64) {
        self.feito.fetch_max((f.clamp(0., 1.) * 1000.) as u32, Ordering::Relaxed);
    }
    /// Fração feita, de 0 a 1.
    pub fn fracao(&self) -> f32 {
        self.feito.load(Ordering::Relaxed) as f32 / 1000.
    }
}
