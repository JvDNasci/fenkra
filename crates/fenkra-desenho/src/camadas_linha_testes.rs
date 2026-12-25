// SPDX-License-Identifier: LGPL-2.1-or-later
use super::*;
use crate::{Dir, Drawing, Format, Source, ViewKind};

#[test]
fn direcao_nao_depende_do_sentido() {
    assert_eq!(direcao([0., 0.], [-3., -4.]), Some([0.6, 0.8]));
    assert_eq!(direcao([0., 5.], [0., 0.]), Some([0., 1.]));
    assert_eq!(direcao([1., 1.], [1., 1.]), None);
}

/// A borda de baixo de uma placa fica vermelha, e continua sendo a borda de baixo depois de a placa
/// ficar mais larga.
#[test]
fn linha_avulsa_segue_a_borda_depois_de_a_peca_mudar() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = std::env::temp_dir().join(format!("fenkra_linha_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut peca = fenkra_solidos::example_document();
    std::fs::write(dir.join("placa.fkp"), peca.to_json()).unwrap();
    let mut d = Drawing::new("t", Format::A2);
    let s = d.sheets[0].id;
    let fonte = Source { path: "placa.fkp".into(), display_state: String::new(), hidden: vec![] };
    let v = d.add_view(s, fonte.clone(), ViewKind::Standard(Dir::Topo), [200., 200.], 1.);
    let mut m = Models::new(Some(dir.clone()));
    // topo: L = 120 e W = L*0.6 = 72 centrados em (200, 200); a borda de baixo está em y = 200 - 36
    let vermelho = Aparencia { cor: Some([200, 0, 0]), ..Default::default() };
    assert!(estilizar_linha(&mut d, v, &mut m, [200., 164.5], vermelho));
    assert!(!estilizar_linha(&mut d, v, &mut m, [200., 120.], vermelho), "longe de qualquer linha");
    let vermelhas = |d: &Drawing| {
        let mut m = Models::new(Some(dir.clone()));
        crate::layout::view_items(d, v, &mut m)
            .into_iter()
            .filter(|i| i.color == Some([200, 0, 0]))
            .filter_map(|i| if let Prim::Line { pts, .. } = i.prim { Some(pts[0][1]) } else { None })
            .collect::<Vec<_>>()
    };
    let antes = vermelhas(&d);
    assert_eq!(antes.len(), 1, "{antes:?}");
    assert!((antes[0] - 164.).abs() < 0.1, "{antes:?}");
    // W = L*0.4 = 48: a borda de baixo passa para 200 - 24
    peca.params.iter_mut().find(|p| p.name == "W").unwrap().expr = "L*0.4".into();
    std::fs::write(dir.join("placa.fkp"), peca.to_json()).unwrap();
    let depois = vermelhas(&d);
    assert_eq!(depois.len(), 1, "{depois:?}");
    assert!((depois[0] - 176.).abs() < 0.1, "{depois:?}");
    assert_eq!(Drawing::from_json(&d.to_json()).unwrap(), d);
    // aparência vazia tira
    let mut m = Models::new(Some(dir.clone()));
    assert!(estilizar_linha(&mut d, v, &mut m, [200., 176.], Aparencia::default()));
    assert!(d.view(v).unwrap().aparencia.vazia());
    let _ = std::fs::remove_dir_all(dir);
}

/// Uma peça com um corpo só lista um corpo, e escondê-lo na vista esvazia a projeção.
#[test]
fn corpos_da_peca_sao_componentes_da_vista() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = std::env::temp_dir().join(format!("fenkra_corpos_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let peca = fenkra_solidos::example_document();
    std::fs::write(dir.join("placa.fkp"), peca.to_json()).unwrap();
    let fonte = Source { path: "placa.fkp".into(), display_state: String::new(), hidden: vec![] };
    let mut m = Models::new(Some(dir.clone()));
    let corpos = m.componentes(&fonte);
    assert_eq!(corpos.len(), peca.collectors.iter().filter(|c| c.visible).count());
    let mut d = Drawing::new("t", Format::A2);
    let s = d.sheets[0].id;
    let escondida = Source { hidden: corpos.iter().map(|c| c.0).collect(), ..fonte };
    let v = d.add_view(s, escondida, ViewKind::Standard(Dir::Topo), [200., 200.], 1.);
    assert!(m.proj(&d, v).lines.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}
