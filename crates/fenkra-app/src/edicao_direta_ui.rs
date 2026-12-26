// SPDX-License-Identifier: LGPL-2.1-or-later
//! Painel da edição direta de faces (B33): mover, apagar com cura, deslocar e trocar o raio de um
//! filete. O painel mostra só os campos que valem para a operação escolhida; a prévia no 3D e as
//! setas ficam em `previa.rs` e `handles/solidos.rs`.

use crate::editor::{expr, icon_choice, section, Vars};
use crate::i18n::tr;
use eframe::egui::{self, RichText};
use fenkra_core::{carry_keys, DirectEdit, OpDireta};

/// Ícone da operação (árvore e barra de ferramentas).
pub fn icone(op: OpDireta) -> &'static str {
    match op {
        OpDireta::Mover => "edit_mover_face",
        OpDireta::Apagar => "edit_apagar_face",
        OpDireta::Deslocar => "edit_deslocar_face",
        OpDireta::RaioFilete => "edit_raio_filete",
        OpDireta::Substituir => "edit_substituir_face",
    }
}

fn dica(op: OpDireta) -> &'static str {
    match op {
        OpDireta::Mover => "Escolha as faces de um relevo (as paredes e o fundo de um furo, ou o lado e o topo de um boss) e digite quanto ele anda em X, Y e Z. O volume não muda.",
        OpDireta::Apagar => "Escolha as faces a tirar: o corpo se fecha estendendo as vizinhas, como se aquele detalhe nunca tivesse existido.",
        OpDireta::Deslocar => "Escolha as faces e a distância: positiva acrescenta material (a face sai), negativa tira. Em cilindro e esfera, muda o raio.",
        OpDireta::RaioFilete => "Escolha a face curva de UM filete e dê o raio novo; zero desfaz o filete. Só filetes de raio constante (cilíndricos).",
        OpDireta::Substituir => "Escolha faces de um mesmo plano e a superfície, a face ou o plano que toma o lugar delas: o corpo cresce ou recua até lá. A distância afasta a face do destino; negativa aproxima.",
    }
}

/// Campos que a operação pede: só Substituir tem a superfície de destino, vazia até o clique, e ela começa rente.
pub fn preparar(e: &mut DirectEdit) {
    let troca = e.op == OpDireta::Substituir;
    if troca && e.alvo.is_none() {
        e.value = "0".into();
    }
    e.alvo = troca.then(|| e.alvo.unwrap_or_else(crate::slots::surf));
}

/// Substituir com as faces escolhidas e sem destino: o próximo clique é a superfície de destino.
pub fn espera_destino(k: &fenkra_core::FeatureKind) -> bool {
    matches!(k, fenkra_core::FeatureKind::DirectEdit(e) if !e.faces.is_empty() && e.alvo == Some(crate::slots::surf()))
}

/// Painel do comando aberto.
pub fn painel(ui: &mut egui::Ui, doc: &fenkra_core::Document, me: fenkra_core::Id, e: &mut DirectEdit, vars: &Vars, picked: &[[f64; 3]], seed: &crate::geo_ui::Seed) {
    section(ui, "Operação");
    let opts: Vec<(&str, &str, &str, bool)> = OpDireta::ALL.iter().map(|o| (icone(*o), o.rotulo(), dica(*o), *o == e.op)).collect();
    if let Some(i) = icon_choice(ui, &opts) {
        e.op = OpDireta::ALL[i];
        preparar(e);
    }
    section(ui, "Valores");
    // Substituir pede primeiro as faces e depois o destino: as caixas seguem essa ordem, de cima para baixo
    if e.op == OpDireta::Substituir {
        lista_de_faces(ui, doc, e, picked);
    }
    match e.op {
        OpDireta::Mover => {
            expr(ui, "Deslocamento X", &mut e.delta[0], vars, "mm");
            expr(ui, "Deslocamento Y", &mut e.delta[1], vars, "mm");
            expr(ui, "Deslocamento Z", &mut e.delta[2], vars, "mm");
        }
        OpDireta::Deslocar => expr(ui, "Distância", &mut e.value, vars, "mm"),
        OpDireta::RaioFilete => expr(ui, "Raio novo", &mut e.value, vars, "mm"),
        OpDireta::Apagar => {}
        OpDireta::Substituir => {
            let alvo = e.alvo.get_or_insert_with(crate::slots::surf);
            crate::geo_ui::surf_slot(ui, "ed_alvo", "Trocar por", doc, me, alvo, seed);
            expr(ui, "Distância", &mut e.value, vars, "mm");
        }
    }
    ui.label(RichText::new(tr(dica(e.op))).weak().small());
    if e.op != OpDireta::Substituir {
        lista_de_faces(ui, doc, e, picked);
    }
}

fn lista_de_faces(ui: &mut egui::Ui, doc: &fenkra_core::Document, e: &mut DirectEdit, picked: &[[f64; 3]]) {
    crate::selecao_regras::regra_faces_ui(ui, doc, &mut e.regras, &e.faces, &e.face_keys);
    let before = e.faces.clone();
    crate::feat_ui::faces_ui(ui, doc, &mut e.faces, &e.face_keys, picked);
    if before != e.faces {
        e.face_keys = carry_keys(&before, &e.face_keys, &e.faces);
    }
    crate::selecao_regras::acompanhar_sementes(&mut e.regras, &before, &e.faces);
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn clicar_nas_faces_enche_a_lista_e_o_campo_ativo_avanca() {
        let mut k = fenkra_core::FeatureKind::DirectEdit(DirectEdit::novo(OpDireta::Apagar));
        assert!(crate::feat_ui::wants_faces(&k));
        assert_eq!(crate::entradas::campo_ativo(&k), Some(crate::entradas::Espera::Face));
        assert_eq!(crate::entradas::contagem(&k), Some((crate::entradas::Espera::Face, 0)));
        crate::feat_ui::add_face(&mut k, [1., 2., 3.]);
        assert_eq!(crate::entradas::campo_ativo(&k), None);
        assert_eq!(crate::feat_ui::face_marks(&k), vec![[1., 2., 3.]]);
        // clicar de novo na mesma face tira da lista
        crate::feat_ui::toggle_face(&mut k, [1., 2., 3.], None, |a, b| a == b);
        assert!(crate::feat_ui::face_marks(&k).is_empty());
    }

    /// Substituir: faces, depois o destino; trocar de operação tira o destino e o comando não fica esperando.
    #[test]
    fn substituir_pede_a_face_e_depois_o_destino() {
        use crate::entradas::{campo_ativo, Espera};
        let mut e = DirectEdit::novo(OpDireta::Substituir);
        preparar(&mut e);
        assert_eq!(e.value, "0");
        let mut k = fenkra_core::FeatureKind::DirectEdit(e);
        assert_eq!(campo_ativo(&k), Some(Espera::Face));
        assert!(!espera_destino(&k));
        crate::feat_ui::add_face(&mut k, [0., 0., 20.]);
        assert!(espera_destino(&k));
        assert_eq!(campo_ativo(&k), Some(Espera::Superficie));
        let fenkra_core::FeatureKind::DirectEdit(e) = &mut k else { panic!() };
        e.op = OpDireta::Deslocar;
        preparar(e);
        assert!(e.alvo.is_none());
        assert_eq!(campo_ativo(&k), None);
    }

    #[test]
    fn toda_operacao_tem_icone_proprio_e_dica() {
        let mut nomes: Vec<_> = OpDireta::ALL.iter().map(|o| icone(*o)).collect();
        nomes.sort();
        nomes.dedup();
        assert_eq!(nomes.len(), OpDireta::ALL.len());
        assert!(OpDireta::ALL.iter().all(|o| !dica(*o).is_empty()));
    }
}
