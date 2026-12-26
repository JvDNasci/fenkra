// SPDX-License-Identifier: LGPL-2.1-or-later
//! B597 pelo caminho real do ponteiro e do teclado: arrastar aba, arrastar comando entre grupos (na
//! janela e na barra), Alt+seta, Ctrl+Z.

use super::arvore_arraste_testes::Cena;
use super::*;
use crate::barras_layout::ChaveBarra;
use crate::personaliza::{self, IdAba};
use crate::settings::{Bench, Group, Settings};
use egui::{pos2, vec2, Event, Pos2};

fn cena() -> Cena {
    let mut c = Cena::nova();
    let limpo = Settings::default();
    c.app.settings.custom = limpo.custom;
    c.app.settings.barras.clear();
    c.app.settings.bench = Bench::Solidos;
    c.app.settings.aba_propria = None;
    c.app.settings.english = false;
    quadros(&mut c, 3);
    c
}

fn quadros(c: &mut Cena, n: usize) {
    for _ in 0..n {
        c.passo(vec![]);
    }
}

fn botao(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }
}

fn arrastar(c: &mut Cena, de: Pos2, ate: Pos2) {
    c.passo(vec![Event::PointerMoved(de)]);
    c.passo(vec![botao(de, true)]);
    for k in 1..=8 {
        c.passo(vec![Event::PointerMoved(de + (ate - de) * (k as f32 / 8.))]);
    }
    c.passo(vec![botao(ate, false)]);
    quadros(c, 2);
}

fn abas(c: &Cena) -> Vec<(IdAba, egui::Rect)> {
    c.ctx.data(|d| d.get_temp(egui::Id::unique("abas_caixas"))).expect("abas desenhadas")
}

fn linha(c: &Cena, b: &ChaveBarra, chave: &str) -> egui::Rect {
    let id = egui::Id::unique(("linha_cmd", format!("{b:?}"), chave));
    c.ctx.read_response(id).unwrap_or_else(|| panic!("linha de {chave} em {b:?} não está na tela")).rect
}

#[test]
fn arrastar_a_aba_reordena_e_para_fora_esconde() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut c = cena();
    let v = abas(&c);
    assert_eq!(v.len(), BANCADAS.len());
    // caixas iguais e alinhadas
    assert!(v.iter().all(|(_, r)| r.size() == v[0].1.size() && r.top() == v[0].1.top()), "{v:?}");
    let (desenho, r) = v[v.len() - 1].clone();
    arrastar(&mut c, r.center(), v[0].1.left_center() + vec2(2., 0.));
    assert_eq!(c.app.settings.abas_visiveis()[0], desenho, "a aba arrastada foi para o começo");
    let v = abas(&c);
    assert_ne!(v[2].0, c.app.settings.aba_ativa());
    arrastar(&mut c, v[2].1.center(), v[2].1.center() + vec2(0., 160.));
    assert_eq!(c.app.settings.abas_visiveis().len(), BANCADAS.len() - 1, "arrastar para fora esconde");
    // um clique continua escolhendo a bancada, sem mexer em nada
    let v = abas(&c);
    let antes = c.app.settings.custom.clone();
    let p = v[2].1.center();
    c.passo(vec![Event::PointerMoved(p)]);
    c.passo(vec![botao(p, true)]);
    c.passo(vec![botao(p, false)]);
    quadros(&mut c, 2);
    assert_eq!(c.app.settings.aba_ativa(), v[2].0);
    assert_eq!(c.app.settings.custom, antes);
    let depois = abas(&c);
    assert_eq!(depois.iter().map(|x| x.1).collect::<Vec<_>>(), v.iter().map(|x| x.1).collect::<Vec<_>>(), "trocar de bancada não move as abas");
}

fn arrasto_entre_grupos(na_barra: bool) {
    let mut c = cena();
    // destino perto do topo da lista: na ordem do ADR 0158 o Acabamento fica abaixo da dobra da janela
    let (solidos, refs) = (ChaveBarra::Grupo(Group::Solidos), ChaveBarra::Grupo(Group::Referencias));
    // grupo pequeno de origem e destino próprios, para as duas listas caberem na tela
    let caixa = ChaveBarra::Minha(c.app.settings.criar_caixa("Destino", false));
    let chave = personaliza::chaves(&c.app.settings, &solidos)[0].clone();
    if na_barra {
        c.app.personaliza.na_barra = true;
        c.app.settings.custom.abas.minhas.push(crate::personaliza::MinhaAba { nome: "T".into(), icone: "furo".into(), base: Bench::Solidos, grupos: vec![caixa.clone(), solidos.clone()] });
        c.app.settings.ativar_aba(&IdAba::Minha("T".into()));
        quadros(&mut c, 4);
        let de = linha(&c, &solidos, &chave).left_center() + vec2(40., 0.);
        // solta na área vazia da caixa de destino, logo acima do nome do grupo seguinte
        let primeiro = linha(&c, &solidos, &chave);
        let ate = pos2(primeiro.center().x, primeiro.top() - 45.);
        arrastar(&mut c, de, ate);
    } else {
        c.app.abrir_personalizar(None);
        c.app.personaliza.grupo = Some(solidos.clone());
        quadros(&mut c, 4);
        let id = egui::Id::unique(("pers_grupo", format!("{refs:?}")));
        let onde = |c: &Cena| c.ctx.read_response(id).expect("grupo de destino na lista").rect;
        let janela = |c: &Cena| c.ctx.memory(|m| m.area_rect(egui::Id::unique("janela_personalizar"))).expect("janela aberta");
        let (antes, lugar) = (onde(&c), janela(&c));
        quadros(&mut c, 8);
        assert_eq!((onde(&c), janela(&c)), (antes, lugar), "a janela não anda sozinha");
        assert!(lugar.bottom() <= 800., "a janela cabe na tela: {lugar:?}");
        let de = linha(&c, &solidos, &chave).left_center() + vec2(40., 0.);
        arrastar(&mut c, de, antes.center());
        assert_eq!(onde(&c).min, antes.min, "o destino fica parado sob o mouse");
    }
    let destino = if na_barra { caixa } else { refs };
    assert!(personaliza::chaves(&c.app.settings, &destino).contains(&chave), "chegou em {destino:?}");
    assert!(!personaliza::chaves(&c.app.settings, &solidos).contains(&chave), "saiu da origem");
}

#[test]
fn arrastar_comando_entre_grupos_na_janela() {
    if fenkra_kernel::AVAILABLE {
        arrasto_entre_grupos(false);
    }
}

#[test]
fn arrastar_comando_entre_grupos_na_barra() {
    if fenkra_kernel::AVAILABLE {
        arrasto_entre_grupos(true);
    }
}

#[test]
fn alt_seta_move_e_ctrl_z_desfaz_so_a_personalizacao() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut c = cena();
    let solidos = ChaveBarra::Grupo(Group::Solidos);
    let antes = personaliza::chaves(&c.app.settings, &solidos);
    let doc = c.app.open.doc.clone();
    c.app.abrir_personalizar(None);
    c.app.personaliza.grupo = Some(solidos.clone());
    quadros(&mut c, 4);
    let id = egui::Id::unique(("linha_cmd", format!("{solidos:?}"), antes[0].as_str()));
    c.ctx.memory_mut(|m| m.request_focus(id));
    quadros(&mut c, 2);
    let tecla = |key, modifiers| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
    c.passo(vec![tecla(egui::Key::ArrowDown, egui::Modifiers::ALT)]);
    quadros(&mut c, 3);
    assert_eq!(personaliza::chaves(&c.app.settings, &solidos)[1], antes[0], "Alt+seta desce");
    c.passo(vec![tecla(egui::Key::Z, egui::Modifiers::COMMAND)]);
    quadros(&mut c, 3);
    assert_eq!(personaliza::chaves(&c.app.settings, &solidos), antes, "Ctrl+Z desfaz a personalização");
    assert!(c.app.open.doc == doc, "o documento não foi desfeito junto");
    c.passo(vec![tecla(egui::Key::Z, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT)]);
    quadros(&mut c, 3);
    assert_eq!(personaliza::chaves(&c.app.settings, &solidos)[1], antes[0], "refaz");
}

#[test]
fn icones_de_aba_existem_na_familia_em_uso() {
    for i in super::personaliza_janela::ICONES_DE_ABA {
        assert!(crate::icons::tem_modelo(i), "sem ícone: {i}");
    }
}
