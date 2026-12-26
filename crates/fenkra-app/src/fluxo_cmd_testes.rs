// SPDX-License-Identifier: LGPL-2.1-or-later
//! Aceite do ADR 0158 sem janela: número das caixas na ordem de uso, avanço ao escolher e Concluir
//! desligado com o motivo.

use super::*;
use crate::contrato::{Cardinalidade, Entrada, TipoEntrada};

fn vista(numero: usize, salt: &str, rotulo: &str, vazia: bool, varios: bool, ativa: bool) -> CaixaVista {
    CaixaVista { numero, salt: salt.into(), rotulo: rotulo.into(), vazia, varios, ativa }
}

fn spec(perfil: usize, eixo: usize) -> FeatureSpec {
    FeatureSpec {
        entradas: vec![
            Entrada::nova("g_pf", "Perfil", TipoEntrada::Curva, Cardinalidade::Varios { min: 1, max: None }, perfil),
            Entrada::nova("g_ax", "Eixo", TipoEntrada::Eixo, Cardinalidade::Um, eixo),
        ],
    }
}

#[test]
fn concluir_desligado_diz_a_caixa_que_falta_e_liga_quando_da() {
    let caixas = [vista(1, "g_pf", "Perfil", false, true, false), vista(2, "g_ax7", "Eixo", true, false, true)];
    // perfil escolhido, eixo não: falta a caixa 2
    let sp = spec(1, 0);
    let s = Situacao { spec: Some(&sp), caixas: &caixas, ..Default::default() };
    assert_eq!(impedimento(&s).as_deref(), Some("Falta escolher: 2 · Eixo"));
    assert!(agora(&s).starts_with("2 · Eixo: "), "{}", agora(&s));
    // sem as caixas na tela (Enter antes do primeiro quadro) o nome sai do descritor
    let s = Situacao { spec: Some(&sp), ..Default::default() };
    assert_eq!(impedimento(&s).as_deref(), Some("Falta escolher: Eixo"));
    // tudo escolhido: liga
    let sp = spec(1, 1);
    let s = Situacao { spec: Some(&sp), caixas: &caixas, ..Default::default() };
    assert_eq!(impedimento(&s), None);
    // tudo escolhido, mas o cálculo falhou: o motivo é a mensagem dele
    let s = Situacao { falha: Some("mensagem do cálculo"), ..s };
    assert_eq!(impedimento(&s).as_deref(), Some("mensagem do cálculo"));
}

#[test]
fn comando_que_deu_certo_nao_fica_preso_no_descritor() {
    // o descritor espera um perfil, mas o cálculo em dia deu certo sem ele (junção só de curvas)
    let sp = spec(0, 1);
    let s = Situacao { spec: Some(&sp), valeu: true, ..Default::default() };
    assert_eq!(impedimento(&s), None);
}

#[test]
fn marcador_sem_caixa_propria_usa_a_primeira_vazia() {
    let e = Entrada { declarada: false, ..Entrada::nova("marcador_ponto", "Ponto", TipoEntrada::Ponto, Cardinalidade::Um, 0) };
    let sp = FeatureSpec { entradas: vec![e] };
    let caixas = [vista(1, "a", "Início", false, false, false), vista(2, "b", "Fim", true, false, true)];
    let s = Situacao { spec: Some(&sp), caixas: &caixas, ..Default::default() };
    assert_eq!(impedimento(&s).as_deref(), Some("Falta escolher: 2 · Fim"));
}

#[test]
fn com_lista_ativa_a_linha_oferece_somar_mais() {
    let caixas = [vista(1, "g_pf", "Perfil", false, true, true)];
    let sp = spec(1, 1);
    let s = Situacao { spec: Some(&sp), caixas: &caixas, ..Default::default() };
    assert!(agora(&s).ends_with("1 · Perfil."), "{}", agora(&s));
    let s = Situacao { spec: Some(&sp), ..Default::default() };
    assert_eq!(agora(&s), "Confira a prévia. Enter conclui, Esc cancela.");
}

/// Um quadro do painel com três caixas de um elemento, desenhadas fora da ordem declarada.
fn quadro(ctx: &egui::Context, cheias: &[&str], eventos: Vec<egui::Event>) -> Vec<Option<usize>> {
    use crate::campos as c;
    let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400., 400.))), events: eventos, ..Default::default() };
    let mut numeros = vec![];
    let mut saida = ctx.run_ui(raw, |ui| {
        numeros.clear();
        c::inicio(ui.ctx(), 9, 0);
        c::definir_contrato(ui.ctx(), None);
        c::definir_ordem(ui.ctx(), vec!["perfil", "eixo", "guia"]);
        for salt in ["perfil", "guia", "eixo"] {
            let id = egui::Id::new(("fluxo", salt));
            c::nomear(ui.ctx(), id, salt);
            c::rotular(ui.ctx(), id, salt);
            let e = c::selecao_campo(ui.ctx(), id, !cheias.contains(&salt), false);
            numeros.push(e.numero);
        }
        c::fim(ui.ctx());
    });
    saida.textures_delta.clear();
    numeros
}

#[test]
fn caixas_numeradas_na_ordem_declarada_e_avanco_sozinho() {
    let ctx = egui::Context::default();
    quadro(&ctx, &[], vec![]);
    // desenhadas perfil, guia, eixo; o comando declara perfil, eixo, guia
    assert_eq!(quadro(&ctx, &[], vec![]), vec![Some(1), Some(3), Some(2)]);
    let ativa = |ctx: &egui::Context| crate::campos::caixas(ctx, 9).into_iter().find(|c| c.ativa).map(|c| (c.numero, c.salt));
    assert_eq!(ativa(&ctx), Some((1, "perfil".into())));
    let ordem: Vec<String> = crate::campos::caixas(&ctx, 9).into_iter().map(|c| c.salt).collect();
    assert_eq!(ordem, ["perfil", "eixo", "guia"]);
    // escolheu o perfil: a vez passa sozinha à caixa 2 (eixo), e depois à 3
    quadro(&ctx, &["perfil"], vec![]);
    assert_eq!(ativa(&ctx), Some((2, "eixo".into())));
    quadro(&ctx, &["perfil", "eixo"], vec![]);
    assert_eq!(ativa(&ctx), Some((3, "guia".into())));
    // painel de outro comando não empresta as caixas
    assert!(crate::campos::caixas(&ctx, 10).is_empty());
}

#[test]
fn tab_segue_os_numeros() {
    let ctx = egui::Context::default();
    quadro(&ctx, &[], vec![]);
    quadro(&ctx, &[], vec![]);
    let tab = egui::Event::Key { key: egui::Key::Tab, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
    quadro(&ctx, &[], vec![tab]);
    let c = crate::campos::caixas(&ctx, 9);
    assert_eq!(c.iter().find(|c| c.ativa).map(|c| c.salt.as_str()), Some("eixo"), "{c:?}");
}

#[test]
fn textos_com_traducao() {
    for t in ["Falta escolher", "Corrija o que a mensagem diz, ou cancele com Esc.", "Enter conclui. Para somar mais, clique no 3D:", "Confira a prévia. Enter conclui, Esc cancela.", "Falta escolher a peça.", "Falta escolher o plano.", "Falta escolher a direção ou o eixo.", "Falta escolher ao menos um furo.", "Faltam escolhas, ou a prévia não coube. Veja as caixas abaixo."] {
        assert!(crate::i18n::tem_traducao(t), "{t}");
    }
}
