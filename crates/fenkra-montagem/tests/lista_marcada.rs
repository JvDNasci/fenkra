// SPDX-License-Identifier: LGPL-2.1-or-later
//! Componente fora da lista de peças e marca de comprado ou fabricado.

use fenkra_montagem::bom::{bom, fornecimento, BomLevel};
use fenkra_montagem::{Assembly, NodeKind};

/// Três instâncias de chapa (uma fora da lista) e um parafuso comprado: a lista conta 2 chapas e 1
/// parafuso; tirando o parafuso da lista sobra só a chapa.
#[test]
fn fora_da_lista_nao_conta_e_comprado_e_lembrado() {
    let peca = |p: &str| NodeKind::Part { path: p.into() };
    let mut a = Assembly::new("Geral");
    let chapas: Vec<_> = (0..3).map(|i| a.add_component(&format!("Chapa {i}"), peca("chapa.fkp"), Default::default(), None)).collect();
    let parafuso = a.add_component("Parafuso", peca("parafuso.fkp"), Default::default(), None);
    a.node_mut(chapas[2]).unwrap().fora_da_lista = true;
    a.node_mut(parafuso).unwrap().comprado = Some(true);
    let linhas = bom(&a, None, BomLevel::Topo);
    assert_eq!(linhas.iter().map(|r| r.qty).collect::<Vec<_>>(), vec![2, 1]);
    assert_eq!(fornecimento(&a, None).values().collect::<Vec<_>>(), vec![&true]);
    // vai e volta pelo arquivo
    let lida = Assembly::from_json(&a.to_json()).unwrap();
    assert!(lida.node(chapas[2]).unwrap().fora_da_lista);
    assert_eq!(lida.node(parafuso).unwrap().comprado, Some(true));
    a.node_mut(parafuso).unwrap().fora_da_lista = true;
    assert_eq!(bom(&a, None, BomLevel::Pecas).len(), 1);
}
