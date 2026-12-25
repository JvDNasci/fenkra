// SPDX-License-Identifier: LGPL-2.1-or-later
//! Laminados compostos (B622, ADR 0121), sem interface e sem OpenCASCADE.
//!
//! Entra a malha da superfície do molde, a direção de 0°, os contornos e a lista de camadas. Saem:
//! - a sequência inteira, com a simetria aplicada (`sequencia`);
//! - as zonas do molde, cada uma com as camadas que passam por ela, a área, a espessura e a massa
//!   (`zonas`);
//! - a rigidez de cada zona pela teoria clássica de laminados e a tensão em cada camada (`classica`);
//! - a acomodação da fibra na curvatura, com o cisalhamento e o molde plano de cada camada (`acomoda`);
//! - as fibras e o corte para a tela (`vista`);
//! - o livro de camadas em tabela, página e DXF (`livro`).
//!
//! Unidades: mm, MPa, N/mm, graus na entrada, g/cm³ e gramas.

pub mod acomoda;
pub mod ccx;
pub mod classica;
pub mod livro;
pub mod material;
pub mod molde;
pub mod sequencia;
pub mod vista;
pub mod zonas;

pub use acomoda::{Local, Rede};
pub use classica::{Criterio, Laminado, Lamina, Rigidez};
pub use material::{Familia, Material, FABRICA};
pub use molde::{Contorno, Molde, Peca};
pub use sequencia::{expandir, notacao, Aviso, Item, Simetria};
pub use zonas::{Entrada, ErroLam, ResultadoCamada, Resumo, Zona};

pub type V3 = [f64; 3];
pub type P2 = [f64; 2];

pub(crate) fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub(crate) fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub(crate) fn mul(a: V3, k: f64) -> V3 {
    a.map(|v| v * k)
}
pub(crate) fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(crate) fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub(crate) fn norma(a: V3) -> f64 {
    dot(a, a).sqrt()
}
pub(crate) fn unit(a: V3) -> Option<V3> {
    let l = norma(a);
    (l > 1e-12).then(|| mul(a, 1. / l))
}
pub(crate) fn mistura(a: V3, b: V3, t: f64) -> V3 {
    add(a, mul(sub(b, a), t))
}
