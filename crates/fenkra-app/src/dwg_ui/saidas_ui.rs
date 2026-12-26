// SPDX-License-Identifier: LGPL-2.1-or-later
//! Conjuntos de saída do desenho: marcar o que sai e gerar tudo com um clique.

use super::*;
use fenkra_desenho::saidas::ConjuntoSaida;

/// Devolve a mensagem a mostrar (texto, é erro).
pub(super) fn secao(ui: &mut egui::Ui, st: &mut DwgState) {
    egui::CollapsingHeader::new(tr("Conjuntos de saída")).id_salt("dwg_saidas").show(ui, |ui| {
        let mut apagar = None;
        let mut gerar = None;
        for (i, c) in st.d.saidas.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                ui.text_edit_singleline(&mut c.nome);
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut c.pdf, "PDF");
                    ui.checkbox(&mut c.dxf, "DXF");
                    ui.checkbox(&mut c.dwg, "DWG");
                    crate::editor::check(ui, &mut c.lista, "Lista");
                });
                ui.horizontal(|ui| {
                    if ui.button(tr("Gerar")).on_hover_text(tr("Grava na pasta saida, ao lado do desenho, por cima do que houver")).clicked() {
                        gerar = Some(c.clone());
                    }
                    if ui.button(tr("Apagar")).clicked() {
                        apagar = Some(i);
                    }
                });
                ui.separator();
            });
        }
        if ui.button(tr("Novo conjunto")).clicked() {
            st.d.saidas.push(ConjuntoSaida::default());
        }
        if let Some(i) = apagar {
            st.d.saidas.remove(i);
        }
        if let Some(c) = gerar {
            st.aviso_saida = Some(match st.path.clone() {
                None => (tr("Salve o desenho antes de gerar").to_string(), true),
                Some(p) => match fenkra_conversor::saidas::gerar(&st.d, &mut st.models, &p, &c, true) {
                    Ok(g) => {
                        let mut t = format!("{} {}", tr("Exportado:"), g.arquivos.join(", "));
                        if !g.falhas.is_empty() {
                            t = format!("{t}\n{}", g.falhas.join("\n"));
                        }
                        (t, !g.falhas.is_empty())
                    }
                    Err(e) => (e, true),
                },
            });
        }
        if let Some((t, erro)) = &st.aviso_saida {
            let cor = if *erro { ui.visuals().warn_fg_color } else { ui.visuals().text_color() };
            ui.label(RichText::new(t).color(cor).small());
        }
    });
}
