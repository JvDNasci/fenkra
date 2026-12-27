// SPDX-License-Identifier: LGPL-2.1-or-later
//! B602: tabelas prontas (peças, corte, furos, dobras, solda e revisões), agrupamento, soma e estilos
//! guardados. A tabela nova já nasce num lugar livre da folha, sem tocar no carimbo.

use super::*;
use fenkra_desenho::{ocupacao, tabela};

const PRONTAS: [TableKind; 6] = [TableKind::Bom, TableKind::CutList, TableKind::Holes, TableKind::Bends, TableKind::Solda, TableKind::Revisoes];

/// Precisa de peça ou montagem de origem?
fn do_modelo(t: &TableKind) -> bool {
    !matches!(t, TableKind::Solda | TableKind::Revisoes)
}

/// Põe a tabela na folha atual, no alto à esquerda, e a acomoda se ali não couber.
pub(super) fn inserir(st: &mut DwgState, kind: TableKind) -> bool {
    let source = match (&st.source, do_modelo(&kind)) {
        (Some(s), true) => s.clone(),
        (None, true) => return false,
        _ => inspecao_ui::origem_vazia(),
    };
    let Some(sh) = st.d.sheet(st.sheet).cloned() else { return false };
    let (lo, hi) = ocupacao::moldura_da_folha(&st.d, &sh);
    let id = st.d.alloc();
    st.d.tables.push(Table { id, sheet: sh.id, kind, source, pos: [lo[0] + 5., hi[1] - 5.], level: Default::default(), cfg: Default::default() });
    // procura um canto livre (sem cobrir vistas); o que não couber fica onde está, com o aviso
    if let Some(p) = ocupacao::posicao_livre(&mut st.models, &st.d, id) {
        if let Some(t) = st.d.tables.last_mut() {
            t.pos = p;
        }
    } else {
        acomodar(st, id);
    }
    st.sel = Some(id);
    true
}

/// Troca de lado ou divide a tabela. `false` quando nem assim cabe.
pub(super) fn acomodar(st: &mut DwgState, id: Id) -> bool {
    let Some((pos, linhas)) = ocupacao::acomodar_tabela(&mut st.models, &st.d, id) else { return false };
    if let Some(t) = st.d.tables.iter_mut().find(|t| t.id == id) {
        t.pos = pos;
        t.cfg.dividir = linhas;
        t.cfg.em_folhas = false;
    }
    true
}

/// Lista das tabelas prontas (painel do desenho, sem nada selecionado).
pub(super) fn prontas(ui: &mut egui::Ui, st: &mut DwgState) {
    let mut escolhida = None;
    egui::ComboBox::from_id_salt("tabela_pronta").selected_text(tr("▦ Tabela pronta…")).show_ui(ui, |ui| {
        for k in PRONTAS {
            let pode = st.source.is_some() || !do_modelo(&k);
            if ui.add_enabled(pode, egui::Button::selectable(false, tr(k.label()))).on_disabled_hover_text(tr("Escolha antes a peça ou montagem de origem")).clicked() {
                escolhida = Some(k);
            }
        }
    });
    if let Some(k) = escolhida {
        inserir(st, k);
    }
}

/// Junção, soma e estilos da tabela selecionada. `todas` são os cabeçalhos da tabela mostrada.
pub(super) fn juntar_e_guardar(ui: &mut egui::Ui, t: &mut Table, todas: &[String]) {
    egui::CollapsingHeader::new(tr("Agrupar e somar")).id_salt(("tab_grupo", t.id.0)).default_open(!t.cfg.agrupar.is_empty() || !t.cfg.somar.is_empty()).show(ui, |ui| {
        for (rotulo, dica, lista) in [
            (tr("Juntar linhas iguais em"), tr("Linhas com o mesmo valor nestas colunas viram uma, com a quantidade somada"), &mut t.cfg.agrupar),
            (tr("Total no fim"), tr("Soma a coluna numa última linha"), &mut t.cfg.somar),
        ] {
            ui.label(rotulo).on_hover_text(dica);
            ui.horizontal_wrapped(|ui| {
                for c in todas {
                    let mut on = lista.contains(c);
                    if ui.checkbox(&mut on, tr(c)).changed() {
                        if on {
                            lista.push(c.clone());
                        } else {
                            lista.retain(|x| x != c);
                        }
                    }
                }
            });
        }
    });
    let chave = egui::Id::new(("tab_estilo_nome", t.id.0));
    egui::CollapsingHeader::new(tr("Estilos guardados")).id_salt(("tab_estilo", t.id.0)).show(ui, |ui| {
        let Some(pasta) = tabela::pasta_estilos() else { return };
        let tipo = t.kind.clone();
        for e in tabela::listar_estilos(&pasta).into_iter().filter(|e| e.tipo == tipo) {
            if ui.button(&e.nome).on_hover_text(tr("Aplica as colunas, a ordem, o agrupamento, a soma e a divisão")).clicked() {
                e.aplicar(t);
            }
        }
        let mut nome: String = ui.data(|d| d.get_temp(chave)).unwrap_or_default();
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut nome).hint_text(tr("nome do estilo")).desired_width(130.));
            if ui.add_enabled(!nome.trim().is_empty(), egui::Button::new(tr("Guardar estilo"))).clicked() {
                let arq = pasta.join(mf_nome(&nome));
                let r = std::fs::create_dir_all(&pasta).map_err(|e| e.to_string()).and_then(|_| tabela::EstiloTabela::de(nome.trim(), t).gravar(&arq));
                ui.data_mut(|d| d.insert_temp(chave.with("r"), r.err().unwrap_or_default()));
            }
        });
        ui.data_mut(|d| d.insert_temp(chave, nome));
        let erro: String = ui.data(|d| d.get_temp(chave.with("r"))).unwrap_or_default();
        if !erro.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, crate::i18n::tr_msg(&erro).to_string());
        }
    });
}

/// Nome de arquivo do estilo: o mesmo tratamento dos modelos de folha, com a outra extensão.
fn mf_nome(nome: &str) -> String {
    let base = fenkra_desenho::modelo_folha::nome_de_arquivo(nome);
    std::path::Path::new(&base).with_extension(tabela::EXTENSAO_ESTILO).to_string_lossy().to_string()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tabela_pronta_nasce_fora_do_carimbo_importado() {
        let mut st = DwgState::new(Drawing::new("D", Format::A3), None);
        carimbo_ui::importar_bytes(&mut st, "oficina", carimbo_ui::dxf_de_exemplo()).unwrap();
        carimbo_ui::concluir(&mut st);
        for i in 0..5 {
            st.d.revisoes.push(fenkra_desenho::modelo_folha::Revisao { rev: i.to_string(), ..Default::default() });
        }
        assert!(!inserir(&mut st, TableKind::Bom), "sem origem não há lista de peças");
        assert!(inserir(&mut st, TableKind::Revisoes));
        assert!(ocupacao::avisos_de_tabelas(&mut st.models, &st.d).is_empty());
    }
}
