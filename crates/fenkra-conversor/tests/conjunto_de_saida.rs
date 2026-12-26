// SPDX-License-Identifier: LGPL-2.1-or-later
//! Conjunto de saída: o que sai, o que é recusado e o que falha sem derrubar o resto.

use fenkra_conversor::saidas::{gerar, pasta_do_conjunto};
use fenkra_desenho::saidas::{nome_limpo, ConjuntoSaida};
use fenkra_desenho::source::Models;
use fenkra_desenho::{Drawing, Format};

#[test]
fn gera_pdf_e_dxf_recusa_pasta_cheia_e_avisa_lista_ausente() {
    let dir = std::env::temp_dir().join(format!("fenkra_saidas_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let d = Drawing::new("s", Format::A4);
    let arquivo = dir.join("eixo.fkd");
    let c = ConjuntoSaida::default();
    let mut m = Models::new(Some(dir.clone()));
    let g = gerar(&d, &mut m, &arquivo, &c, false).unwrap();
    let pasta = pasta_do_conjunto(&arquivo, &c);
    assert!(pasta.join("eixo.pdf").is_file() && pasta.join("eixo.dxf").is_file());
    assert_eq!(g.arquivos.len(), 2);
    assert!(g.falhas[0].starts_with("lista:"), "{:?}", g.falhas);
    assert!(gerar(&d, &mut m, &arquivo, &c, false).unwrap_err().contains("sobrescrever"));
    assert!(gerar(&d, &mut m, &arquivo, &c, true).is_ok());
    assert_eq!(nome_limpo("a/b:c"), "a_b_c");
    assert_eq!(nome_limpo(".."), "saida");
    let _ = std::fs::remove_dir_all(dir);
}
