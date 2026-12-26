// SPDX-License-Identifier: LGPL-2.1-or-later
//! B171: janela "Máquinas e ferramentas". Edita a biblioteca de `fenkra_core::ferramental` numa cópia;
//! só o que foi salvo vale para a sequência de dobra, a tocha e a sequência de montagem. O arquivo é
//! JSON, ao lado das preferências, e cada gravação guarda a revisão anterior.

use crate::i18n::tr;
use eframe::egui::{self, RichText};
use fenkra_core::ferramental::{nome_livre, Ferramental, Item};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Categoria {
    #[default]
    Dobradeira,
    Puncao,
    Matriz,
    Tocha,
    Soquete,
    Chave,
}

const CATEGORIAS: [(Categoria, &str); 6] = [
    (Categoria::Dobradeira, "Dobradeiras"),
    (Categoria::Puncao, "Punções"),
    (Categoria::Matriz, "Matrizes"),
    (Categoria::Tocha, "Tochas"),
    (Categoria::Soquete, "Soquetes"),
    (Categoria::Chave, "Chaves"),
];

#[derive(Default)]
struct Estado {
    aberta: bool,
    categoria: Categoria,
    sel: usize,
    /// a que vale para os cálculos; `None` até a primeira leitura
    salva: Option<Rc<Ferramental>>,
    /// a que está na janela
    edicao: Option<Ferramental>,
    aviso: Option<(String, bool)>,
}

thread_local! {
    static ST: RefCell<Estado> = RefCell::new(Estado::default());
}

/// Biblioteca da pessoa, ao lado das preferências.
fn arquivo() -> Option<PathBuf> {
    // os testes não leem nem gravam a biblioteca de quem roda
    if cfg!(test) {
        return None;
    }
    std::env::var_os("APPDATA").or_else(|| std::env::var_os("HOME")).map(|a| PathBuf::from(a).join("Fenkra").join("ferramental").join("ferramental.json"))
}

impl Estado {
    fn salva(&mut self) -> Rc<Ferramental> {
        if self.salva.is_none() {
            let (b, e) = arquivo().map_or((Ferramental::default(), None), |a| Ferramental::carregar(&a));
            if let Some(e) = e {
                self.aviso = Some((format!("{} {e}", tr("A sua biblioteca não abriu; usando a de fábrica.")), true));
            }
            self.salva = Some(Rc::new(b));
        }
        self.salva.clone().unwrap_or_default()
    }
}

/// A biblioteca salva, para as outras telas.
pub fn em_uso() -> Rc<Ferramental> {
    ST.with(|s| s.borrow_mut().salva())
}

pub fn abrir(c: Categoria) {
    ST.with(|s| {
        let mut e = s.borrow_mut();
        if e.categoria != c {
            e.sel = 0;
        }
        (e.aberta, e.categoria) = (true, c);
    });
}

/// Lista para escolher um item da biblioteca em outra tela, com o atalho para editá-la no fim.
pub fn escolher<T: Item + Clone>(ui: &mut egui::Ui, id: &str, atual: &str, lista: &[T], c: Categoria) -> Option<T> {
    let mut r = None;
    egui::ComboBox::from_id_salt(id).selected_text(if atual.is_empty() { tr("Escolha…") } else { atual }).width(170.).show_ui(ui, |ui| {
        for x in lista {
            let t = if x.sugestao() { format!("{} ({})", x.nome(), tr("sugestão")) } else { x.nome().to_string() };
            if ui.selectable_label(x.nome() == atual, t).clicked() {
                r = Some(x.clone());
            }
        }
        ui.separator();
        if ui.button(tr("Editar a biblioteca…")).clicked() {
            abrir(c);
            ui.close();
        }
    });
    r
}

/// Lista e campos de uma categoria. `extra` desenha o que não é medida. Devolve se mudou.
fn categoria<T: Item + Clone>(ui: &mut egui::Ui, v: &mut Vec<T>, modelo: Option<&T>, sel: &mut usize, extra: impl FnOnce(&mut egui::Ui, &mut T) -> bool) -> bool {
    let mut mudou = false;
    for (i, x) in v.iter().enumerate() {
        ui.horizontal(|ui| {
            if ui.selectable_label(*sel == i, x.nome()).clicked() {
                *sel = i;
            }
            if x.sugestao() {
                ui.label(RichText::new(tr("sugestão")).small().weak()).on_hover_text(tr("Medida de exemplo, sem fonte. Confira com a sua ferramenta antes de confiar no resultado."));
            }
        });
    }
    if v.is_empty() {
        ui.label(RichText::new(tr("Nenhum item. Use Novo para cadastrar o primeiro.")).weak());
    }
    *sel = (*sel).min(v.len().saturating_sub(1));
    ui.horizontal(|ui| {
        let base = v.get(*sel).cloned();
        if ui.add_enabled(modelo.is_some(), egui::Button::new(tr("Novo"))).on_hover_text(tr("Acrescenta um item com medidas de exemplo, para você trocar pelas suas.")).clicked() {
            if let Some(m) = modelo {
                let mut x = m.clone();
                *x.nome_mut() = nome_livre(v, tr("Item novo"));
                v.push(x);
                *sel = v.len() - 1;
                mudou = true;
            }
        }
        if ui.add_enabled(base.is_some(), egui::Button::new(tr("Duplicar"))).on_hover_text(tr("Copia o item escolhido, para cadastrar um parecido.")).clicked() {
            if let Some(mut x) = base {
                let n = nome_livre(v, x.nome());
                *x.nome_mut() = n;
                v.push(x);
                *sel = v.len() - 1;
                mudou = true;
            }
        }
        if ui.add_enabled(!v.is_empty(), egui::Button::new(tr("Excluir"))).on_hover_text(tr("Tira o item da lista. Descartar traz de volta enquanto você não salvar.")).clicked() {
            v.remove(*sel);
            *sel = (*sel).min(v.len().saturating_sub(1));
            mudou = true;
        }
    });
    let Some(x) = v.get_mut(*sel) else { return mudou };
    crate::editor::section(ui, "Medidas");
    egui::Grid::new("ferramental_campos").num_columns(2).show(ui, |ui| {
        ui.label(tr("Nome"));
        mudou |= ui.add(egui::TextEdit::singleline(x.nome_mut()).desired_width(200.)).changed();
        ui.end_row();
        for m in x.medidas() {
            ui.label(tr(m.nome));
            mudou |= ui.add(crate::ui_ext::dv(m.valor).speed(0.5).range(m.min..=m.max).suffix(if m.unidade == "mm" { " mm" } else { "°" }).max_decimals(2)).changed();
            ui.end_row();
        }
    });
    mudou |= extra(ui, x);
    if x.sugestao() && ui.button(tr("Conferi estas medidas")).on_hover_text(tr("Tira a marca de sugestão deste item: as medidas são as da sua ferramenta.")).clicked() {
        x.conferido();
        mudou = true;
    }
    mudou
}

fn corpo(ui: &mut egui::Ui, st: &mut Estado) {
    let salva = st.salva();
    let mut e = st.edicao.take().unwrap_or_else(|| (*salva).clone());
    ui.label(RichText::new(tr("As suas máquinas e ferramentas, usadas na sequência de dobra, na tocha de solda e na sequência de montagem.")).small().weak());
    ui.horizontal_wrapped(|ui| {
        for (c, nome) in CATEGORIAS {
            if ui.selectable_label(st.categoria == c, tr(nome)).clicked() {
                (st.categoria, st.sel) = (c, 0);
            }
        }
    });
    ui.separator();
    let f = Ferramental::default();
    let sel = &mut st.sel;
    let mudou = match st.categoria {
        Categoria::Dobradeira => categoria(ui, &mut e.dobradeiras, f.dobradeiras.first(), sel, |_, _| false),
        Categoria::Puncao => categoria(ui, &mut e.puncoes, f.puncoes.first(), sel, |_, _| false),
        Categoria::Matriz => categoria(ui, &mut e.matrizes, f.matrizes.first(), sel, |_, _| false),
        Categoria::Tocha => categoria(ui, &mut e.tochas, f.tochas.first(), sel, |ui, x| {
            ui.horizontal(|ui| {
                ui.label(tr("Processo"));
                ui.add(egui::TextEdit::singleline(&mut x.processo).desired_width(120.)).changed()
            })
            .inner
        }),
        Categoria::Soquete => categoria(ui, &mut e.soquetes, f.soquetes.first(), sel, |ui, x| {
            ui.checkbox(&mut x.interno, tr("Entra na cabeça (sextavado interno)")).on_hover_text(tr("Ligado, a ponta trabalha acima da cabeça. Desligado, o soquete abraça a cabeça até o apoio.")).changed()
        }),
        Categoria::Chave => categoria(ui, &mut e.chaves, f.chaves.first(), sel, |_, _| false),
    };
    if mudou {
        st.aviso = None;
    }
    ui.separator();
    let sujo = e != *salva;
    let mut fechar_edicao = false;
    ui.horizontal(|ui| {
        if ui.add_enabled(sujo, egui::Button::new(tr("Salvar"))).on_hover_text(tr("Grava a biblioteca e passa a usá-la. A versão anterior fica na pasta historico.")).clicked() {
            let r = arquivo().ok_or_else(|| tr("não achei a pasta de preferências").to_string()).and_then(|a| e.gravar(&a));
            st.aviso = Some(match r {
                Ok(_) => {
                    st.salva = Some(Rc::new(e.clone()));
                    (format!("{} {}", tr("Biblioteca salva. Revisão"), e.revisao), false)
                }
                Err(x) => (format!("{} {x}", tr("Não salvei:")), true),
            });
        }
        if ui.add_enabled(sujo, egui::Button::new(tr("Descartar"))).on_hover_text(tr("Volta ao que está salvo.")).clicked() {
            fechar_edicao = true;
            st.aviso = None;
        }
        ui.menu_button(tr("Arquivo"), |ui| {
            if ui.button(tr("Importar…")).on_hover_text(tr("Traz a biblioteca de um arquivo JSON para esta janela. Só vale depois de salvar.")).clicked() {
                if let Some(p) = crate::dialogo_dono::novo().add_filter("JSON", &["json"]).pick_file() {
                    match std::fs::read_to_string(&p).map_err(|x| x.to_string()).and_then(|t| Ferramental::ler(&t)) {
                        Ok(b) => {
                            // a revisão segue a contagem deste computador
                            e = Ferramental { revisao: e.revisao, ..b };
                            st.aviso = Some((tr("Biblioteca lida. Confira e salve.").to_string(), false));
                        }
                        Err(x) => st.aviso = Some((format!("{}: {x}", p.display()), true)),
                    }
                }
                ui.close();
            }
            if ui.button(tr("Exportar…")).on_hover_text(tr("Grava um arquivo JSON com a biblioteca desta janela, para levar a outro computador.")).clicked() {
                if let Err(x) = e.validar() {
                    st.aviso = Some((x, true));
                } else if let Some(p) = crate::dialogo_dono::novo().add_filter("JSON", &["json"]).set_file_name("ferramental.json").save_file() {
                    st.aviso = Some(match std::fs::write(&p, e.para_json()) {
                        Ok(()) => (format!("{}: {}", tr("Exportado"), p.display()), false),
                        Err(x) => (format!("{}: {x}", p.display()), true),
                    });
                }
                ui.close();
            }
            if ui.button(tr("Voltar à de fábrica")).on_hover_text(tr("Põe na janela os exemplos do programa. A sua só é trocada ao salvar, e a anterior fica guardada.")).clicked() {
                e = Ferramental { revisao: e.revisao, ..Ferramental::default() };
                ui.close();
            }
        });
        ui.label(RichText::new(format!("{} {}{}", tr("revisão"), salva.revisao, if sujo { " •" } else { "" })).small().weak());
    });
    if let Some((t, erro)) = &st.aviso {
        let t = RichText::new(t).small();
        ui.label(if *erro { t.color(ui.visuals().error_fg_color) } else { t });
    }
    st.edicao = (!fechar_edicao).then_some(e);
}

/// Janela da biblioteca. Chamada a cada quadro; só desenha quando aberta.
pub fn janela(ctx: &egui::Context) {
    if let Ok(c) = std::env::var("FENKRA_DEMO_FERRAMENTAL") {
        let k = egui::Id::new("ferramental_demo_feito");
        if !ctx.data(|m| m.get_temp::<bool>(k)).unwrap_or(false) {
            ctx.data_mut(|m| m.insert_temp(k, true));
            abrir(match c.as_str() {
                "puncao" => Categoria::Puncao,
                "matriz" => Categoria::Matriz,
                "tocha" => Categoria::Tocha,
                "soquete" => Categoria::Soquete,
                "chave" => Categoria::Chave,
                _ => Categoria::Dobradeira,
            });
        }
    }
    // o estado sai do RefCell enquanto desenha: quem chamar `em_uso` ou `abrir` no meio não trava
    let mut st = ST.with(|s| s.take());
    let mut aberta = st.aberta;
    if aberta {
        crate::paineis::encaixado(ctx, "ferramental", tr("Máquinas e ferramentas"), &mut aberta, 380., |ui| corpo(ui, &mut st));
        st.aberta = aberta;
    }
    ST.with(|s| s.replace(st));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_janela_desenha_as_seis_categorias_e_os_nomes_tem_traducao() {
        let ctx = egui::Context::default();
        for (c, nome) in CATEGORIAS {
            abrir(c);
            let mut saida = ctx.run_ui(Default::default(), |ui| janela(ui.ctx()));
            saida.textures_delta.clear();
            assert!(crate::i18n::tem_traducao(nome), "{nome}");
        }
        assert!(!em_uso().puncoes.is_empty());
        let mut f = Ferramental::default();
        let nomes: Vec<&str> = f.dobradeiras[0].medidas().into_iter().map(|m| m.nome).chain(f.puncoes[0].medidas().into_iter().map(|m| m.nome)).chain(f.matrizes[0].medidas().into_iter().map(|m| m.nome)).chain(f.tochas[0].medidas().into_iter().map(|m| m.nome)).chain(f.soquetes[0].medidas().into_iter().map(|m| m.nome)).chain(f.chaves[0].medidas().into_iter().map(|m| m.nome)).collect();
        for n in nomes {
            assert!(crate::i18n::tem_traducao(n), "{n}");
        }
        ST.with(|s| s.take());
    }
}
