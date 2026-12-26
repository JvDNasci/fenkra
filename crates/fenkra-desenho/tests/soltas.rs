// SPDX-License-Identifier: LGPL-2.1-or-later
//! Lista das cotas sem referência em todas as folhas.

use fenkra_core::Id;
use fenkra_desenho::soltas::{proxima, Solta};

#[test]
fn a_proxima_da_a_volta() {
    let s = |i| Solta { folha: Id(1), id: Id(i), nota: false };
    let lista = [s(10), s(11)];
    assert_eq!(proxima(&lista, None), Some(s(10)));
    assert_eq!(proxima(&lista, Some(Id(10))), Some(s(11)));
    assert_eq!(proxima(&lista, Some(Id(11))), Some(s(10)));
    assert_eq!(proxima(&lista, Some(Id(99))), Some(s(10)));
    assert_eq!(proxima(&[], None), None);
}
