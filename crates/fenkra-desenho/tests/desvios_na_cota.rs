// SPDX-License-Identifier: LGPL-2.1-or-later
//! Cota com classe de ajuste mostrando os desvios (ISO 286, pelo `fenkra-tolerancias`).

use fenkra_desenho::layout::dim_text;
use fenkra_desenho::*;

/// Ø25 H7: furo base, IT7 na faixa de 18 a 30 mm = 21 µm → +0,021/0.
#[test]
fn diametro_25_h7_mostra_os_desvios() {
    let d = Drawing::new("ajuste", Format::A4);
    let mut dm = Dim { kind: DimKind::Diameter, tol: "H7".into(), ..Default::default() };
    assert_eq!(dim_text(&d, &dm, 25.), "Ø25 H7");
    dm.opcoes.ajuste = 1;
    assert_eq!(dim_text(&d, &dm, 25.), "Ø25 +0,021/0");
    dm.opcoes.ajuste = 2;
    assert_eq!(dim_text(&d, &dm, 25.), "Ø25 H7 (+0,021/0)");
    // texto que não é classe fica como está
    dm.tol = "±0,1".into();
    assert_eq!(dim_text(&d, &dm, 25.), "Ø25 ±0,1");
}
