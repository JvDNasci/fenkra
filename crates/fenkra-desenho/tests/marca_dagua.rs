// SPDX-License-Identifier: LGPL-2.1-or-later
//! Marca d'água em desenho não liberado.

use fenkra_desenho::layout::{sheet, Prim};
use fenkra_desenho::source::Models;
use fenkra_desenho::*;

#[test]
fn so_aparece_ligada_e_some_no_desenho_liberado() {
    let dir = std::env::temp_dir().join(format!("fenkra_marca_{}", std::process::id()));
    std::fs::create_dir_all(dir.join("desenhos")).unwrap();
    let mut d = Drawing::new("marca", Format::A4);
    d.uid.0 = "abc".into();
    let folha = d.sheets[0].id;
    let mut m = Models::new(Some(dir.join("desenhos")));
    let tem = |d: &Drawing, m: &mut Models, t: &str| sheet(d, folha, m).iter().any(|i| matches!(&i.prim, Prim::Text { text, .. } if text == t));
    assert!(!tem(&d, &mut m, "NÃO LIBERADO"), "desligada por padrão");
    d.marca_dagua = true;
    assert!(tem(&d, &mut m, "NÃO LIBERADO"));
    let indice = |estado: &str| std::fs::write(dir.join("projeto.fenkra.json"), format!(r#"{{"documents":[{{"uid":"abc","state":"{estado}"}}]}}"#)).unwrap();
    indice("EmTrabalho");
    assert!(tem(&d, &mut m, "EM TRABALHO"));
    indice("Liberado");
    assert!(!tem(&d, &mut m, "EM TRABALHO") && !tem(&d, &mut m, "NÃO LIBERADO"));
    assert!(Drawing::from_json(&d.to_json()).unwrap().marca_dagua);
    let _ = std::fs::remove_dir_all(dir);
}
