// SPDX-License-Identifier: LGPL-2.1-or-later
//! Custos (B118): quanto custa uma peça ou uma montagem, com a conta aberta.
//!
//! O modelo de custo ([`ModeloCusto`]) é um arquivo JSON da pessoa: preço de material, processos com
//! preparo e tempo, hora de máquina, hora de pessoa, perda e margem. As quantidades
//! ([`Quantidades`]) vêm do modelo 3D e são calculadas fora daqui: este crate não conhece o kernel
//! nem a interface. [`custear`] junta os dois e devolve uma linha por parcela, no formato
//! quantidade × taxa = valor.
//!
//! Três regras valem em todo lugar:
//! - **dinheiro é inteiro**: cada linha arredonda uma vez, para o centavo, e os totais são somas de
//!   inteiros. A soma do que está escrito é sempre o total escrito;
//! - **o que falta é pendente, nunca zero**: material sem preço ou processo sem cadastro vira
//!   [`Pendencia`], e o item fica sem total até alguém resolver;
//! - **preço de fábrica é exemplo**: a marca `exemplo` acompanha o preço até a linha do relatório.

mod conta;
mod csv;
mod dinheiro;
mod modelo;

pub use conta::{custear, Aviso, Compra, CustoItem, Linha, Origem, Pendencia, Quantidades, Quem, Situacao, Uso};
pub use csv::{campo as campo_csv, csv_do_item};
pub use dinheiro::{multiplicar, percentual, repartir, somar, Taxa, Valor};
pub use modelo::{Base, Grandeza, ModeloCusto, Moeda, PrecoCompra, PrecoMaterial, Processo, FORMATO};
