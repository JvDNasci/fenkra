// SPDX-License-Identifier: LGPL-2.1-or-later
//! Peça protegida: a sombra, vista do fuso, de tudo que a peça tem acima de uma altura.
//!
//! Uma ferramenta com a ponta em Z só pode varrer o que está fora da sombra acima de Z. Num sólido
//! fechado, a vertical que atravessa material acima de Z sai dele por uma face virada para cima, então
//! bastam os triângulos virados para cima, cortados em Z e somados.

use crate::geo::{self, Regiao, P3};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub struct Protecao {
    cima: Vec<[P3; 3]>,
    cache: RefCell<HashMap<i64, Rc<Regiao>>>,
}

impl Protecao {
    /// `tris` já nas coordenadas da máquina, com a normal para fora.
    pub fn nova(tris: &[[P3; 3]]) -> Self {
        let cima = tris.iter().copied().filter(|t| geo::area_laco(&t.map(|p| [p[0], p[1]])) > 1e-9).collect();
        Protecao { cima, cache: Default::default() }
    }

    /// Sombra da peça acima de `z`.
    pub fn acima(&self, z: f64) -> Rc<Regiao> {
        let k = (z * 1e4).round() as i64;
        if let Some(r) = self.cache.borrow().get(&k) {
            return r.clone();
        }
        let pol: Vec<_> = self.cima.iter().filter_map(|t| corta(t, z)).collect();
        let r = Rc::new(geo::somar(&pol));
        self.cache.borrow_mut().insert(k, r.clone());
        r
    }
}

/// Parte do triângulo acima de `z`, projetada em XY.
fn corta(t: &[P3; 3], z: f64) -> Option<Vec<[f64; 2]>> {
    if t.iter().all(|p| p[2] <= z) {
        return None;
    }
    let mut out = vec![];
    for i in 0..3 {
        let (a, b) = (t[i], t[(i + 1) % 3]);
        if a[2] > z {
            out.push([a[0], a[1]]);
        }
        if (a[2] > z) != (b[2] > z) {
            let k = (z - a[2]) / (b[2] - a[2]);
            out.push([a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]);
        }
    }
    (out.len() >= 3).then_some(out)
}
