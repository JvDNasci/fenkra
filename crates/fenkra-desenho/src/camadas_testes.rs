// SPDX-License-Identifier: LGPL-2.1-or-later
use super::*;
use crate::{Dir, Drawing, Format, Source, ViewKind};

fn linha(owner: Option<Id>, estilo: Style) -> Item {
    Item { owner, prim: Prim::Line { pts: vec![[0., 0.], [10., 0.]], style: estilo }, color: None, width: None, bold: false, alert: false, camada: None }
}

#[test]
fn dez_camadas_mudam_juntas_e_o_estado_volta() {
    let mut d = Drawing::new("d", Format::A3);
    garantir_padrao(&mut d);
    d.camadas.push(Camada::nova("Solda"));
    d.camadas.push(Camada::nova("Furos"));
    assert_eq!(d.camadas.len(), 10);
    let antes = d.clone();
    guardar_estado(&mut d, "limpo");
    let todas = filtrar(&d, "");
    let m = Mudanca { espessura: Some(Some(0.35)), cor: Some(Some([10, 20, 30])), ..Default::default() };
    assert_eq!(editar(&mut d, &todas, &m), 10);
    // uma chamada só: o desfazer do app guarda o desenho de antes inteiro, um passo
    assert!(d.camadas.iter().all(|c| c.estilo.espessura == Some(0.35)));
    assert_eq!(editar(&mut d, &todas, &m), 0);
    assert!(aplicar_estado(&mut d, "limpo"));
    assert_eq!(d.camadas, antes.camadas);
    assert_eq!(filtrar(&d, "fur"), vec!["Furos".to_string()]);
}

#[test]
fn camada_da_cor_some_desligada_e_nao_imprime() {
    let mut d = Drawing::new("d", Format::A3);
    let base = vec![linha(None, Style::Thick), linha(Some(Id(99)), Style::Hidden), linha(Some(Id(98)), Style::Visible)];
    // sem camadas nada muda
    let mut it = base.clone();
    aplicar(&d, &mut it);
    assert_eq!(it, base);
    garantir_padrao(&mut d);
    mover_para(&mut d, &[Id(98)], "Finas");
    editar(&mut d, &["Finas".into()], &Mudanca { cor: Some(Some([1, 2, 3])), ..Default::default() });
    editar(&mut d, &["Ocultas".into()], &Mudanca { ligada: Some(false), ..Default::default() });
    editar(&mut d, &["Moldura".into()], &Mudanca { imprime: Some(false), ..Default::default() });
    let mut it = base.clone();
    aplicar(&d, &mut it);
    assert_eq!(it.len(), 2, "a oculta está desligada");
    assert_eq!((it[1].camada.as_deref(), it[1].color), (Some("Finas"), Some([1, 2, 3])));
    so_o_que_imprime(&d, &mut it);
    assert_eq!(it.len(), 1, "a moldura não imprime");
    // o DXF leva o nome da camada
    let dxf = crate::export::dxf(&it);
    assert!(dxf.contains("\nFinas\n"), "camada própria no arquivo");
    editar(&mut d, &["Finas".into()], &Mudanca { travada: Some(true), ..Default::default() });
    assert!(item_travado(&d, Id(98)));
    let volta = Drawing::from_json(&d.to_json()).unwrap();
    assert_eq!(volta, d);
}

/// Cinco peças iguais lado a lado: uma em destaque, o resto em cinza fino, e continua assim depois de
/// a peça mudar de tamanho.
#[test]
fn destaque_segue_a_peca_depois_de_ela_mudar() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    use fenkra_montagem::{Assembly, NodeKind, Placement};
    let dir = std::env::temp_dir().join(format!("fenkra_destaque_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut peca = fenkra_solidos::example_document();
    std::fs::write(dir.join("placa.fkp"), peca.to_json()).unwrap();
    let mut a = Assembly::new("conjunto");
    let mut ids = vec![];
    for k in 0..5 {
        // afastadas 200 mm em X: a placa tem 120 mm, então não se tapam na vista de topo
        let onde = Placement { origin: [200. * k as f64, 0., 0.], ..Default::default() };
        ids.push(a.add_component(&format!("P{k}"), NodeKind::Part { path: "placa.fkp".into() }, onde, None).0);
    }
    std::fs::write(dir.join("c.fka"), a.to_json()).unwrap();
    let mut d = Drawing::new("t", Format::A0);
    let s = d.sheets[0].id;
    let fonte = Source { path: "c.fka".into(), display_state: String::new(), hidden: vec![] };
    let v = d.add_view(s, fonte.clone(), ViewKind::Standard(Dir::Topo), [400., 300.], 0.5);
    destacar_peca(d.views.iter_mut().find(|x| x.id == v).unwrap(), ids[2]);
    let conferir = |d: &Drawing| {
        let mut m = Models::new(Some(dir.clone()));
        assert_eq!(m.componentes(&fonte).len(), 5);
        let itens = crate::layout::view_items(d, v, &mut m);
        let grossas: Vec<f64> = itens
            .iter()
            .filter(|i| i.width == Some(0.7))
            .filter_map(|i| if let Prim::Line { pts, .. } = &i.prim { Some(pts[0][0]) } else { None })
            .collect();
        let finas = itens.iter().filter(|i| i.width == Some(0.18) && i.color == Some([150, 150, 150])).count();
        assert!(!grossas.is_empty() && finas >= 3 * grossas.len(), "grossas {} finas {finas}", grossas.len());
        // a peça do meio fica no centro da vista (x = 400): metade da largura de 120 mm a 1:2 é 30 mm
        assert!(grossas.iter().all(|x| (x - 400.).abs() <= 30.5), "{grossas:?}");
    };
    conferir(&d);
    peca.params.iter_mut().find(|p| p.name == "W").unwrap().expr = "L*0.4".into();
    std::fs::write(dir.join("placa.fkp"), peca.to_json()).unwrap();
    conferir(&d);
    tirar_destaque(d.views.iter_mut().find(|x| x.id == v).unwrap());
    assert!(d.view(v).unwrap().aparencia.vazia());
    let _ = std::fs::remove_dir_all(dir);
}
