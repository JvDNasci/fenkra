// SPDX-License-Identifier: LGPL-2.1-or-later
//! Cotas e anotações que perderam a referência, em todas as folhas, na ordem das folhas.

use crate::source::Models;
use crate::{layout, Drawing};
use fenkra_core::Id;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Solta {
    pub folha: Id,
    pub id: Id,
    pub nota: bool,
}

pub fn listar(d: &Drawing, m: &mut Models) -> Vec<Solta> {
    let mut out = vec![];
    for dm in &d.dims {
        let Some(v) = d.view(dm.view) else { continue };
        let p = m.proj(d, v.id);
        if p.error.is_some() {
            continue;
        }
        let (atual, erro) = crate::pontos::viva(dm, &v.source, m);
        let quebrada = erro.is_some() || (!dm.loose && !layout::dim_anchors_ok(&atual, &p).iter().all(|ok| *ok));
        if quebrada {
            out.push(Solta { folha: v.sheet, id: dm.id, nota: false });
        }
    }
    for n in d.notes.iter().filter(|n| n.snapped) {
        let (Some(v), Some(a3)) = (n.view, n.anchor3) else { continue };
        let p = m.proj(d, v);
        if p.error.is_none() && !layout::point_on_geometry(&p, a3) {
            out.push(Solta { folha: n.sheet, id: n.id, nota: true });
        }
    }
    let ordem = |s: &Solta| d.sheets.iter().position(|x| x.id == s.folha).unwrap_or(usize::MAX);
    out.sort_by_key(ordem);
    out
}

/// A seguinte depois de `atual` (volta ao começo); a primeira se `atual` não está na lista.
pub fn proxima(lista: &[Solta], atual: Option<Id>) -> Option<Solta> {
    let i = atual.and_then(|a| lista.iter().position(|s| s.id == a)).map_or(0, |i| (i + 1) % lista.len().max(1));
    lista.get(i).copied()
}
