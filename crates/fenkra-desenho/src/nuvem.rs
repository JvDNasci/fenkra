// SPDX-License-Identifier: LGPL-2.1-or-later
//! Nuvem e triângulo de revisão, ligados à tabela de revisões do desenho.

use crate::modelo_folha::Revisao;
use crate::{Drawing, V2};
use fenkra_core::Id;
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Nuvem {
    pub id: Id,
    pub sheet: Id,
    /// canto inferior esquerdo e superior direito na folha (mm)
    pub de: V2,
    pub ate: V2,
    /// letra da revisão
    pub rev: String,
}

/// Contorno em arcos para fora, em volta do retângulo (sentido anti-horário, fechado).
pub fn contorno(de: V2, ate: V2) -> Vec<V2> {
    let cantos = [de, [ate[0], de[1]], ate, [de[0], ate[1]], de];
    let mut out = vec![de];
    for lado in cantos.windows(2) {
        let (a, b) = (lado[0], lado[1]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        if l < 1e-6 {
            continue;
        }
        let n = (l / 8.).ceil().max(1.) as usize;
        let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        // para fora de quem anda no sentido anti-horário: à direita
        let fora = [u[1], -u[0]];
        let r = l / n as f64 / 2.;
        for k in 0..n {
            let c = [a[0] + u[0] * r * (2 * k + 1) as f64, a[1] + u[1] * r * (2 * k + 1) as f64];
            for i in 1..=8 {
                let t = std::f64::consts::PI * (1. - i as f64 / 8.);
                out.push([c[0] + u[0] * r * t.cos() + fora[0] * r * t.sin(), c[1] + u[1] * r * t.cos() + fora[1] * r * t.sin()]);
            }
        }
    }
    out
}

/// Letra corrente: a da última linha da tabela de revisões.
pub fn letra_corrente(d: &Drawing) -> Option<String> {
    d.revisoes.last().map(|r| r.rev.clone())
}

/// A letra depois da corrente (A, B, … Z, AA…).
fn proxima_letra(atual: Option<&str>) -> String {
    let Some(atual) = atual.filter(|a| !a.is_empty() && a.chars().all(|c| c.is_ascii_uppercase())) else { return "A".into() };
    let mut letras: Vec<u8> = atual.bytes().collect();
    for i in (0..letras.len()).rev() {
        if letras[i] < b'Z' {
            letras[i] += 1;
            return String::from_utf8(letras).unwrap_or_default();
        }
        letras[i] = b'A';
    }
    format!("A{}", String::from_utf8(letras).unwrap_or_default())
}

/// Abre uma revisão nova na tabela e devolve a letra.
pub fn nova_revisao(d: &mut Drawing, descricao: &str) -> String {
    let rev = proxima_letra(letra_corrente(d).as_deref());
    d.revisoes.push(Revisao { rev: rev.clone(), descricao: descricao.into(), data: crate::today(), autor: String::new() });
    rev
}

/// Nuvem da revisão corrente em volta da caixa (abre a revisão A se não há nenhuma).
pub fn criar(d: &mut Drawing, folha: Id, caixa: (V2, V2)) -> Id {
    let rev = letra_corrente(d).unwrap_or_else(|| nova_revisao(d, ""));
    let id = d.alloc();
    d.nuvens.push(Nuvem { id, sheet: folha, de: [caixa.0[0] - 3., caixa.0[1] - 3.], ate: [caixa.1[0] + 3., caixa.1[1] + 3.], rev });
    id
}
