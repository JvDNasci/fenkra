// SPDX-License-Identifier: LGPL-2.1-or-later
//! CAM 2.5D (B308): fresa de 3 eixos e corte 2D (laser, plasma, router) de uma peça.
//!
//! Sem interface e sem OpenCASCADE: recebe a malha da peça e os contornos já resolvidos. O caminho é
//! gerado, escrito em G-code, **lido de volta** por um interpretador próprio e só então verificado e
//! simulado; o que se confere é o texto que vai para a máquina (ADR 0114).
//!
//! Para crescer: uma operação nova só precisa devolver `operacoes::Mov`, e o resto (pós, leitura,
//! verificação, simulação) já serve. Foi assim que entrou o acabamento de [`superficie`] em 3 eixos (B588),
//! com a esfera como outro perfil em `simula::Ponta`. O torneamento ([`torno`], B587) troca o mapa de alturas por uma fila de raios ao longo do
//! eixo e o plano G17 por G18, com dados próprios e a mesma ordem de etapas de `programa`.

pub mod biblioteca;
pub mod geo;
pub mod interprete;
pub mod operacoes;
pub mod pos;
pub mod preparo;
pub mod problema;
pub mod programa;
pub mod protecao;
pub mod simula;
pub mod superficie;
pub mod torno;
pub mod verifica;

pub use preparo::{Caixa, Montado};
pub use problema::{Codigo, Problema};
pub use programa::{assinaturas, calcular, estado, exportar, Estado, Evento, MalhaPeca, Programa, Situacao};
