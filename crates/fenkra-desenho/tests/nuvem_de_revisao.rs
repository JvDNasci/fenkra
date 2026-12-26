// SPDX-License-Identifier: LGPL-2.1-or-later
//! Nuvem de revisão ligada à tabela de revisões.

use fenkra_desenho::layout::{sheet, Prim};
use fenkra_desenho::nuvem::{criar, nova_revisao};
use fenkra_desenho::source::Models;
use fenkra_desenho::*;

/// Caixa de 40 × 20 vira nuvem de 46 × 26 (3 mm de folga); os arcos saem até meio passo para fora.
#[test]
fn nuvem_abre_a_revisao_a_salva_e_apaga() {
    let mut d = Drawing::new("nuvem", Format::A4);
    let folha = d.sheets[0].id;
    let id = criar(&mut d, folha, ([50., 50.], [90., 70.]));
    assert_eq!(d.revisoes.len(), 1);
    assert_eq!((d.nuvens[0].rev.as_str(), d.nuvens[0].de, d.nuvens[0].ate), ("A", [47., 47.], [93., 73.]));
    assert_eq!(nova_revisao(&mut d, "furo"), "B");
    let mut m = Models::new(None);
    let itens = sheet(&d, folha, &mut m);
    assert!(itens.iter().any(|i| i.owner == Some(id) && matches!(&i.prim, Prim::Text { text, .. } if text == "A")));
    let Some(Prim::Line { pts, .. }) = itens.iter().find(|i| i.owner == Some(id)).map(|i| &i.prim) else { panic!("sem contorno") };
    assert!(pts.iter().all(|q| q[0] > 42. && q[0] < 98. && q[1] > 42. && q[1] < 78.));
    assert!(pts.iter().any(|q| q[1] < 46.5), "arco para fora");
    // só a revisão corrente: a nuvem A some
    d.nuvens_so_correntes = true;
    assert!(!sheet(&d, folha, &mut m).iter().any(|i| i.owner == Some(id)));
    let lido = Drawing::from_json(&d.to_json()).unwrap();
    assert_eq!(lido.nuvens, d.nuvens);
    d.delete(id);
    assert!(d.nuvens.is_empty());
}
