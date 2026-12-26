// SPDX-License-Identifier: LGPL-2.1-or-later
//! B498: submenu "Graus livres" do componente, na árvore e no 3D. Lista o que a peça ainda faz e abre a
//! restrição que falta. A conta é de `fenkra_montagem::graus`.

use crate::i18n::tr;
use eframe::egui::{self, RichText};
use fenkra_core::Id;
use fenkra_montagem::graus::{self, Grau, Movimento};
use fenkra_montagem::Assembly;

/// Ações do componente (`node_action`): abrir a restrição que tira um giro, a que tira um deslize, e a
/// automática, para a peça ainda sem nenhuma.
pub const ACAO_GIRO: u8 = 48;
pub const ACAO_DESLIZE: u8 = 49;
pub const ACAO_COMECAR: u8 = 50;

/// O que cada ação abre.
pub fn restricao_da_acao(k: u8) -> Option<crate::asm_ui::MateCmd> {
    use crate::asm_ui::MateCmd;
    match k {
        ACAO_GIRO => Some(MateCmd::Angle),
        ACAO_DESLIZE => Some(MateCmd::Distance),
        ACAO_COMECAR => Some(MateCmd::Auto),
        _ => None,
    }
}

/// "Gira em torno de Z", "Desliza ao longo de (0,71; 0,71; 0,00)".
pub fn frase(g: &Grau) -> String {
    let verbo = match g.tipo {
        Movimento::Girar if g.passo != 0. => tr("Gira e avança em"),
        Movimento::Girar => tr("Gira em torno de"),
        Movimento::Mover => tr("Desliza ao longo de"),
    };
    format!("{verbo} {}", g.eixo().map_or_else(|| crate::app::p3(g.dir, 2), String::from))
}

fn dica(g: &Grau) -> String {
    let mut t = String::new();
    if let Some(p) = g.ponto {
        t += &format!("{} {} mm\n", tr("Eixo por"), crate::app::p3(p, 1));
    }
    if g.passo != 0. {
        t += &format!("{}: {:.2} mm\n", tr("Avanço por volta"), g.passo.abs());
    }
    t + tr(g.falta())
}

/// Resultado guardado enquanto o menu está aberto: a conta não se repete a cada quadro.
#[derive(Clone)]
struct Aberto {
    comp: Id,
    visto: f64,
    lista: Option<Vec<Grau>>,
}

/// O submenu. Devolve a ação escolhida.
pub fn menu(ui: &mut egui::Ui, a: &Assembly, id: Id) -> Option<u8> {
    let mut acao = None;
    ui.menu_button(tr("Graus livres"), |ui| acao = conteudo(ui, a, id));
    acao
}

fn conteudo(ui: &mut egui::Ui, a: &Assembly, id: Id) -> Option<u8> {
    let chave = egui::Id::unique("asm_graus_livres");
    let agora = ui.input(|i| i.time);
    let guardado = ui.ctx().data(|m| m.get_temp::<Aberto>(chave)).filter(|x| x.comp == id && agora - x.visto < 0.5);
    let lista = guardado.map_or_else(|| graus::livres(a, id), |x| x.lista);
    ui.ctx().data_mut(|m| m.insert_temp(chave, Aberto { comp: id, visto: agora, lista: lista.clone() }));
    // com o mouse parado não há quadro novo, e o resultado venceria com o menu aberto
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
    let mut acao = None;
    match lista.as_deref() {
        None => {
            ui.label(tr("Peça fixa: nenhum movimento livre"));
        }
        Some([]) => {
            ui.label(tr("Nenhum: a peça está totalmente restringida"));
        }
        Some(l) => {
            for g in l {
                if ui.button(frase(g)).on_hover_text(dica(g)).clicked() {
                    acao = Some(if g.tipo == Movimento::Girar { ACAO_GIRO } else { ACAO_DESLIZE });
                    ui.close();
                }
            }
            ui.separator();
            if l.len() == 6 {
                if ui.button(tr("Sem restrições: começar pela automática")).clicked() {
                    acao = Some(ACAO_COMECAR);
                    ui.close();
                }
            } else {
                ui.label(RichText::new(tr("Clique num movimento para abrir a restrição que o trava.")).weak().small());
            }
        }
    }
    acao
}

#[cfg(test)]
mod testes {
    use super::*;
    use fenkra_montagem::{Geom, MateKind, MateRef, NodeKind, Placement};

    /// Eixo no eixo e face na face: a lista tem uma linha só, o giro em Z.
    #[test]
    fn componente_com_uma_rotacao_livre_mostra_so_ela() {
        let mut a = Assembly::new("m");
        let f = a.add_component("base", NodeKind::Part { path: "a.fkp".into() }, Placement::default(), None);
        let m = a.add_component("roda", NodeKind::Part { path: "b.fkp".into() }, Placement::default(), None);
        let r = |comp, geom| MateRef { comp, geom, pick: None, viva: None };
        let z = [0., 0., 1.];
        a.add_mate(MateKind::Coincident { flip: false }, r(f, Geom::Axis { p: [0.; 3], d: z }), r(m, Geom::Axis { p: [0.; 3], d: z }));
        a.add_mate(MateKind::Contact, r(f, Geom::Plane { p: [0.; 3], n: z }), r(m, Geom::Plane { p: [0.; 3], n: [0., 0., -1.] }));
        let l = graus::livres(&a, m).unwrap();
        assert_eq!(l.iter().map(frase).collect::<Vec<_>>(), [format!("{} Z", tr("Gira em torno de"))]);
        assert!(dica(&l[0]).ends_with(tr(l[0].falta())));
        // desenhar o conteúdo não escolhe nada
        let ctx = egui::Context::default();
        for id in [f, m] {
            let mut acao = Some(0);
            let mut saida = ctx.run_ui(egui::RawInput::default(), |ui| acao = conteudo(ui, &a, id));
            saida.textures_delta.clear();
            assert_eq!(acao, None);
        }
    }

    #[test]
    fn cada_acao_abre_uma_restricao() {
        assert!([ACAO_GIRO, ACAO_DESLIZE, ACAO_COMECAR].iter().all(|k| restricao_da_acao(*k).is_some()));
        assert!(restricao_da_acao(crate::asm_reuso::ACAO_ATUALIZAR).is_none());
    }
}
