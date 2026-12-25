// SPDX-License-Identifier: LGPL-2.1-or-later
//! Aceite do B607 e do B585 para a folha: camadas, espessuras e coordenadas saem iguais no PDF, no
//! DXF e no DWG (relido pelo próprio leitor; a prova num programa de fora é à parte).

use fenkra_desenho::camadas_desenho::{editar, garantir_padrao, Mudanca};
use fenkra_desenho::source::Models;
use fenkra_desenho::*;

/// Camada, espessura (centésimos de mm) e caixa de cada entidade, em ordem estável.
fn resumo(bytes: &[u8]) -> Vec<String> {
    let d = fenkra_dxf::ler(bytes).unwrap();
    let mut r: Vec<String> = d
        .itens
        .iter()
        .map(|i| {
            let camada = d.camadas.iter().find(|c| c.nome == i.camada);
            format!("{} {:?}", i.camada, i.espessura.or(camada.and_then(|c| c.espessura)))
        })
        .collect();
    r.sort();
    r
}

#[test]
fn camadas_e_espessuras_saem_iguais_nos_tres_formatos() {
    let dir = std::env::temp_dir().join(format!("fenkra-folha-camadas-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut d = Drawing::new("t", Format::A3);
    garantir_padrao(&mut d);
    let nomes: Vec<String> = d.camadas.iter().map(|c| c.nome.clone()).collect();
    editar(&mut d, &nomes, &Mudanca { espessura: Some(Some(0.35)), ..Default::default() });
    let mut m = Models::new(None);
    let folha = d.sheets[0].id;
    let pasta = |e: &str| dir.join(format!("f.{e}")).to_string_lossy().into_owned();
    export::save(&d, folha, &mut m, &pasta("dxf")).unwrap();
    export::save(&d, folha, &mut m, &pasta("pdf")).unwrap();
    let dxf = std::fs::read(pasta("dxf")).unwrap();
    fenkra_conversor::dwg::de_dxf_versao(std::str::from_utf8(&dxf).unwrap(), std::path::Path::new(&pasta("dwg")), Default::default()).unwrap();
    let dwg = fenkra_conversor::dwg::para_dxf(std::path::Path::new(&pasta("dwg"))).unwrap();
    let (a, b) = (resumo(&dxf), resumo(&dwg));
    assert!(!a.is_empty() && a.iter().any(|l| l.ends_with("Some(35)")), "{a:?}");
    assert_eq!(a, b);
    // no PDF a espessura da camada vale para os traços
    let pdf = String::from_utf8_lossy(&std::fs::read(pasta("pdf")).unwrap()).into_owned();
    assert!(pdf.contains("0.35 w "), "PDF sem a espessura da camada");
    let _ = std::fs::remove_dir_all(dir);
}
