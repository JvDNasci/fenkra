// SPDX-License-Identifier: LGPL-2.1-or-later
//! Seção composta de casca para o CalculiX (B200): materiais, orientações e um `*SHELL SECTION,
//! COMPOSITE` por zona do laminado, para incluir num arquivo de análise.
//!
//! O que o arquivo não traz: a malha. Os conjuntos de elementos `ZONA1`, `ZONA2`... têm a numeração do
//! livro de camadas e a casca precisa ser de elementos S8R ou S6, os que o CalculiX aceita com seção
//! composta. A superfície de referência é a face do molde (`OFFSET=-0.5`), com a normal para o lado em
//! que as camadas crescem.
//!
//! A orientação é a direção de 0° no começo da laminação, em coordenadas da peça: exata em casca plana
//! e só aproximada em molde curvo.

use crate::acomoda::{girar, Superficie};
use crate::{cross, Entrada, Resumo};
use std::fmt::Write;

/// Poisson entre as duas direções atravessadas à fibra: valor de partida, sem ensaio.
const NU23: f64 = 0.4;

pub fn secoes(e: &Entrada, r: &Resumo) -> Result<String, &'static str> {
    let normal = Superficie::nova(&e.molde).perto(r.semente).ok_or("O molde não tem superfície.")?.1;
    let mut s = String::from("** Laminado do Fenkra para o CalculiX. Unidades: mm, N, MPa, t/mm3.\n** Crie os conjuntos ZONA1... na malha (elementos S8R ou S6). nu23 = 0.4 e G23 sao valores de partida.\n** A orientacao vale no comeco da laminacao: em molde curvo ela e so aproximada.\n");
    for (i, m) in e.materiais.iter().enumerate() {
        let g23 = m.e2 / (2. * (1. + NU23));
        let _ = write!(s, "** {}\n*MATERIAL, NAME=MAT{}\n*ELASTIC, TYPE=ENGINEERING CONSTANTS\n{},{},{},{},{},{NU23},{},{},\n{:.1},\n*DENSITY\n{:.4e}\n", m.nome.replace(['\n', '\r'], " "), i + 1, m.e1, m.e2, m.e2, m.nu12, m.nu12, m.g12, m.g12, g23, m.densidade * 1e-9);
    }
    // uma orientação por ângulo da lista
    let mut angulos: Vec<f64> = vec![];
    let qual: Vec<usize> = e
        .camadas
        .iter()
        .map(|c| {
            let a = crate::sequencia::reduzir(c.angulo + e.giro);
            angulos.iter().position(|x| (x - a).abs() < 1e-9).unwrap_or_else(|| {
                angulos.push(a);
                angulos.len() - 1
            })
        })
        .collect();
    for (i, ang) in angulos.iter().enumerate() {
        let a = girar(e.eixo, normal, *ang).ok_or("O 0° fura o molde de frente no começo da laminação. Escolha outro eixo.")?;
        let b = cross(normal, a);
        let _ = write!(s, "** {ang} graus\n*ORIENTATION, NAME=OR{}, SYSTEM=RECTANGULAR\n{:.6},{:.6},{:.6},{:.6},{:.6},{:.6}\n", i + 1, a[0], a[1], a[2], b[0], b[1], b[2]);
    }
    for (k, z) in r.zonas.iter().enumerate() {
        // zona sem camada nenhuma não tem seção
        if z.camadas.is_empty() {
            continue;
        }
        let _ = writeln!(s, "*SHELL SECTION, ELSET=ZONA{}, COMPOSITE, OFFSET=-0.5", k + 1);
        // do molde para fora, como a normal da casca
        for p in &z.camadas {
            let base = r.pilha[*p].base;
            let m = e.camadas[base].material;
            let _ = writeln!(s, "{},,MAT{},OR{}", e.materiais[m].espessura, m + 1, qual[base] + 1);
        }
    }
    Ok(s)
}
