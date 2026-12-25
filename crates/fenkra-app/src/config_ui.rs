// SPDX-License-Identifier: LGPL-2.1-or-later
//! Blocos da página "Perfis e documentos" e das integrações (B100, B365, B389): perfil de interface,
//! camadas de empresa e projeto e associação de arquivos.

use crate::ajuste_ui as ui_a;
use crate::config_camadas as cc;
use crate::i18n::tr;
use crate::settings::Settings;
use eframe::egui::{self, RichText};

/// Exportar e importar o perfil de interface.
pub fn perfil(ui: &mut egui::Ui, s: &mut Settings, nome: &str, ajuda: &str) {
    let msg_key = egui::Id::unique("config_camadas_msg");
    ui_a::bloco(ui, nome, ajuda, |ui| {
        ui_a::nota(ui, tr("Não leva gráficos, arquivos recentes nem o que depende deste computador."));
        ui.horizontal_wrapped(|ui| {
            if ui_a::botao(ui, tr("Exportar perfil…"), true).clicked() {
                if let Some(p) = crate::dialogo_dono::novo().set_file_name("perfil-fenkra.json").add_filter("Perfil Fenkra", &["json"]).save_file() {
                    let m = match std::fs::write(&p, cc::exportar_perfil(s)) {
                        Ok(()) => format!("{} {}", tr("Perfil gravado em"), p.display()),
                        Err(e) => format!("{}: {e}", tr("Não consegui gravar o perfil")),
                    };
                    ui.ctx().data_mut(|d| d.insert_temp(msg_key, m));
                }
            }
            if ui_a::botao(ui, tr("Importar perfil…"), false).clicked() {
                if let Some(p) = crate::dialogo_dono::novo().add_filter("Perfil Fenkra", &["json"]).pick_file() {
                    let m = match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| cc::importar_perfil(&t, s)) {
                        Ok(r) => {
                            let mut m = format!("{} {}", r.aplicadas, tr("opções importadas"));
                            if !r.travadas.is_empty() {
                                m += &format!(" · {} {}", r.travadas.len(), tr("travadas pela empresa ou projeto ficaram de fora"));
                            }
                            if !r.ignoradas.is_empty() {
                                m += &format!(" · {} {}", r.ignoradas.len(), tr("ignoradas (não são de interface)"));
                            }
                            if let Some(a) = r.aviso {
                                m += &format!(" · {a}");
                            }
                            m
                        }
                        Err(e) => e,
                    };
                    ui.ctx().data_mut(|d| d.insert_temp(msg_key, m));
                }
            }
        });
        if let Some(m) = ui.ctx().data(|d| d.get_temp::<String>(msg_key)) {
            ui_a::nota(ui, &m);
        }
    });
}

/// De onde vem cada ajuste e o que está travado. Recolhido: é assunto de quem administra.
pub fn camadas(ui: &mut egui::Ui, nome: &str, ajuda: &str, abrir: bool) {
    ui_a::bloco(ui, "", "", |ui| {
        egui::CollapsingHeader::new(nome).id_salt("config_camadas").open(abrir.then_some(true)).show(ui, |ui| {
            ui_a::nota(ui, ajuda);
            ui_a::nota(ui, tr("Da mais fraca para a mais forte: programa, empresa, projeto, usuário. Uma camada pode travar uma opção: dali para cima ninguém muda o valor."));
            let (tem_empresa, tem_projeto) = cc::camadas_presentes();
            let linha = |ui: &mut egui::Ui, nome: &str, onde: String, ativa: bool| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tr(nome)).strong());
                    ui.label(tr(if ativa { "em uso" } else { "não encontrada" }));
                });
                ui_a::nota(ui, &onde);
            };
            linha(ui, "Empresa", cc::caminho_empresa().map(|p| p.display().to_string()).unwrap_or_default(), tem_empresa);
            linha(ui, "Projeto", tr("pasta .fenkra do projeto aberto").to_string(), tem_projeto);
            linha(ui, "Usuário", cc::caminho_usuario().map(|p| p.display().to_string()).unwrap_or_default(), true);
            let travadas = cc::travadas();
            if travadas.is_empty() {
                ui_a::nota(ui, tr("Nenhuma opção travada."));
            } else {
                ui.label(RichText::new(tr("Opções travadas")).strong());
                for (k, quem) in &travadas {
                    ui.label(format!("🔒 {}: {} {}", crate::app::nome_da_opcao(k), tr("travada pela camada"), tr(quem)));
                }
            }
        });
    });
}

/// Associar o `.fkv` (B365) ou os documentos (B389) ao Fenkra: só com clique, em HKCU, e com desfazer.
pub fn associacao(ui: &mut egui::Ui, fkv: bool, nome: &str, ajuda: &str, msg_key: egui::Id) {
    let ligado = if fkv { crate::assoc_fkv::registrado() } else { crate::assoc_docs::registrado() };
    let estado = match (fkv, ligado) {
        (true, true) => "O .fkv abre pelo Fenkra com duplo clique.",
        (true, false) => "O .fkv não está associado ao Fenkra.",
        (false, true) => "Os arquivos do Fenkra abrem pelo programa com duplo clique.",
        (false, false) => "Os arquivos do Fenkra não estão associados ao programa.",
    };
    ui_a::bloco(ui, nome, ajuda, |ui| {
        ui_a::nota(ui, tr(estado));
        ui.horizontal_wrapped(|ui| {
            let associar = ui.add_enabled_ui(cfg!(windows), |ui| ui_a::botao(ui, tr(if fkv { "Associar o .fkv ao Fenkra" } else { "Associar arquivos do Fenkra" }), !ligado)).inner;
            if associar.on_hover_text(tr(if fkv { "Grava duas chaves em HKCU\\Software\\Classes. Só acontece com este clique." } else { "Grava seis chaves em HKCU\\Software\\Classes (três extensões e três classes). Só acontece com este clique." })).clicked() {
                let r = if fkv { crate::assoc_fkv::registrar() } else { crate::assoc_docs::registrar() };
                let m = match r {
                    Ok(()) => tr("Associação feita.").to_string(),
                    Err(e) => format!("{}: {e}", tr("Não consegui mudar a associação")),
                };
                ui.ctx().data_mut(|d| d.insert_temp(msg_key, m));
            }
            if ligado && ui_a::botao(ui, tr("Desfazer a associação"), false).on_hover_text(tr("Apaga as chaves que o botão ao lado criou.")).clicked() {
                let r = if fkv { crate::assoc_fkv::desfazer() } else { crate::assoc_docs::desfazer() };
                let m = match r {
                    Ok(()) => tr("Associação desfeita.").to_string(),
                    Err(e) => format!("{}: {e}", tr("Não consegui mudar a associação")),
                };
                ui.ctx().data_mut(|d| d.insert_temp(msg_key, m));
            }
        });
        if let Some(m) = ui.ctx().data(|d| d.get_temp::<String>(msg_key)) {
            ui_a::nota(ui, &m);
        }
    });
}
