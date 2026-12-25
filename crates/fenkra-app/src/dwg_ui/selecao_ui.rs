// SPDX-License-Identifier: LGPL-2.1-or-later
//! B607: vários objetos de camada de uma vez (Shift+clique) e aparência de uma linha avulsa.

use super::*;
use fenkra_desenho::camadas::{Aparencia, TipoTraco};
use fenkra_desenho::camadas_desenho as cd;

#[derive(Default)]
pub struct Estado {
    /// objetos marcados com Shift+clique
    pub marcados: Vec<Id>,
    /// vista e estilo à espera do clique na linha
    pub armado: Option<(Id, Aparencia)>,
    /// estilo escolhido no painel para a próxima linha
    estilo: Option<Aparencia>,
}

/// Shift+clique: põe ou tira o objeto da lista.
pub fn marcar(st: &mut DwgState, id: Id) {
    let m = &mut st.lote.marcados;
    match m.iter().position(|x| *x == id) {
        Some(i) => {
            m.remove(i);
        }
        None => m.push(id),
    }
}

fn existe(d: &Drawing, id: Id) -> bool {
    d.view(id).is_some() || d.dims.iter().any(|x| x.id == id) || d.notes.iter().any(|x| x.id == id) || d.tables.iter().any(|x| x.id == id) || d.esbocos.iter().any(|x| x.id == id)
}

/// Lote de objetos (painel do desenho, quando há camadas).
pub(super) fn lote(ui: &mut egui::Ui, st: &mut DwgState) {
    if st.d.camadas.is_empty() {
        return;
    }
    let folha = st.sheet;
    st.lote.marcados.retain(|i| existe(&st.d, *i));
    egui::CollapsingHeader::new(tr("Camada de vários objetos")).id_salt("camada_lote").default_open(!st.lote.marcados.is_empty()).show(ui, |ui| {
        ui.label(RichText::new(tr("Shift+clique na folha marca e desmarca; os botões marcam tudo de um tipo.")).weak().small());
        let vistas: Vec<Id> = st.d.views.iter().filter(|v| v.sheet == folha).map(|v| v.id).collect();
        ui.horizontal_wrapped(|ui| {
            let mut juntar = vec![];
            if ui.small_button(tr("Cotas")).clicked() {
                juntar = st.d.dims.iter().filter(|x| vistas.contains(&x.view)).map(|x| x.id).collect();
            }
            if ui.small_button(tr("Anotações")).clicked() {
                juntar = st.d.notes.iter().filter(|x| x.sheet == folha).map(|x| x.id).collect();
            }
            if ui.small_button(tr("Tabelas")).clicked() {
                juntar = st.d.tables.iter().filter(|x| x.sheet == folha).map(|x| x.id).collect();
            }
            if ui.small_button(tr("Vistas")).clicked() {
                juntar = vistas.clone();
            }
            for id in juntar {
                if !st.lote.marcados.contains(&id) {
                    st.lote.marcados.push(id);
                }
            }
            if ui.small_button(tr("Nenhuma")).clicked() {
                st.lote.marcados.clear();
            }
        });
        let n = st.lote.marcados.len();
        ui.label(format!("{}: {n}", tr("Objetos marcados")));
        let mut destino = None;
        ui.add_enabled_ui(n > 0, |ui| {
            egui::ComboBox::from_id_salt("lote_camada").selected_text(tr("Mover para a camada…")).show_ui(ui, |ui| {
                if ui.selectable_label(false, tr("automática")).clicked() {
                    destino = Some(String::new());
                }
                for c in &st.d.camadas {
                    if ui.selectable_label(false, tr(&c.nome)).clicked() {
                        destino = Some(c.nome.clone());
                    }
                }
            });
        });
        if let Some(c) = destino {
            // uma mudança só: um passo de desfazer
            cd::mover_para(&mut st.d, &st.lote.marcados, &c);
        }
    });
}

/// Estilo de uma linha da vista selecionada: escolhe o traço e depois clica na linha.
pub(super) fn linha(ui: &mut egui::Ui, st: &mut DwgState, vista: Id) {
    let mut e = st.lote.estilo.unwrap_or(Aparencia { cor: Some([215, 40, 40]), espessura: Some(0.7), tipo: None });
    egui::CollapsingHeader::new(tr("Uma linha desta vista")).id_salt(("linha_vista", vista.0)).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (nome, cor) in camadas_ui::CORES {
                let r = ui.scope(|ui| camadas_ui::amostra(ui, cor)).response.interact(egui::Sense::click()).on_hover_text(tr(nome));
                if r.clicked() {
                    e.cor = cor;
                }
            }
        });
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("linha_esp").width(90.).selected_text(e.espessura.map_or_else(|| tr("Padrão").to_string(), |w| format!("{} mm", camadas_ui::st_num(w)))).show_ui(ui, |ui| {
                ui.selectable_value(&mut e.espessura, None, tr("Padrão"));
                for w in camadas_ui::ESPESSURAS {
                    ui.selectable_value(&mut e.espessura, Some(w), format!("{} mm", camadas_ui::st_num(w)));
                }
            });
            egui::ComboBox::from_id_salt("linha_tipo").width(110.).selected_text(tr(e.tipo.map_or("Padrão", |t| t.label()))).show_ui(ui, |ui| {
                ui.selectable_value(&mut e.tipo, None, tr("Padrão"));
                for t in TipoTraco::TODOS {
                    ui.selectable_value(&mut e.tipo, Some(t), tr(t.label()));
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Aplicar numa linha")).on_hover_text(tr("Clique depois na linha; o estilo fica nela mesmo que a peça mude")).clicked() {
                st.lote.armado = Some((vista, e));
            }
            if ui.button(tr("Tirar de uma linha")).on_hover_text(tr("Clique depois na linha que volta ao normal")).clicked() {
                st.lote.armado = Some((vista, Aparencia::default()));
            }
        });
        if st.lote.armado.is_some() {
            ui.label(RichText::new(tr("Clique na linha. Esc cancela.")).strong());
        }
    });
    st.lote.estilo = Some(e);
}

/// Clique na folha com um estilo de linha esperando.
pub(super) fn clique(st: &mut DwgState, p: V2) {
    let Some((vista, estilo)) = st.lote.armado else { return };
    // erro o alvo: continua armado
    if cd::estilizar_linha(&mut st.d, vista, &mut st.models, p, estilo) {
        st.lote.armado = None;
        st.items = None;
    }
}

/// Esc: cancela a escolha da linha ou solta os marcados.
pub fn esc(st: &mut DwgState) -> bool {
    if st.lote.armado.take().is_some() {
        return true;
    }
    let tinha = !st.lote.marcados.is_empty();
    st.lote.marcados.clear();
    tinha
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn varios_objetos_mudam_de_camada_de_uma_vez() {
        let mut st = DwgState::new(Drawing::new("D", Format::A3), None);
        cd::garantir_padrao(&mut st.d);
        let folha = st.sheet;
        let ids: Vec<Id> = (0..3).map(|_| st.d.alloc()).collect();
        for id in &ids {
            st.d.notes.push(Note { id: *id, sheet: folha, kind: NoteKind::Text, pos: [50., 50.], text: "n".into(), ..Default::default() });
            marcar(&mut st, *id);
        }
        marcar(&mut st, ids[2]);
        assert_eq!(st.lote.marcados, ids[..2]);
        cd::mover_para(&mut st.d, &st.lote.marcados, "Finas");
        assert_eq!(st.d.camada_do_item.len(), 2);
        assert!(esc(&mut st) && st.lote.marcados.is_empty() && !esc(&mut st));
    }

    #[test]
    fn textos_do_lote_tem_traducao() {
        crate::i18n::set_english(true);
        let mut faltam = vec![];
        for fonte in [include_str!("selecao_ui.rs"), include_str!("balao_manual.rs")] {
            let mut resto = &fonte[..fonte.find("#[cfg(test)]").unwrap()];
            while let Some(i) = resto.find("tr(\"") {
                let depois = &resto[i + 4..];
                let fim = depois.find('"').unwrap();
                if !crate::i18n::tem_traducao(&depois[..fim]) {
                    faltam.push(depois[..fim].to_string());
                }
                resto = &depois[fim..];
            }
        }
        crate::i18n::set_english(false);
        assert!(faltam.is_empty(), "sem tradução: {faltam:?}");
    }
}
