// SPDX-License-Identifier: LGPL-2.1-or-later
//! Janela "Equipe" (B215, B216): entrar no servidor, ver projetos, receber, enviar, reservar e ver
//! quem está em quê. A conversa com o servidor roda numa thread própria, para a tela não parar. A
//! senha só passa por aqui a caminho do servidor: não é gravada, nem vai para mensagem ou registro.

use super::*;
use fenkra_servidor::cliente::{anotar_base, ler_base, Base, Cliente};
use fenkra_servidor::protocolo::Pedido;
use serde_json::Value;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

/// O que se esperava quando a resposta chegar.
pub(crate) enum Acao {
    Entrou,
    Caiu,
    Projetos,
    CriarProjeto(String),
    Documentos,
    Presentes,
    Marcar,
    Reserva,
    Baixar { projeto: String, id: u64, arquivo: PathBuf },
    Enviar { projeto: String, arquivo: PathBuf },
    VivoCriada,
    VivoPedida,
    VivoCodigo,
    VivoVisao,
    VivoFeito,
}

struct Conexao {
    envia: Sender<(Acao, Pedido)>,
    recebe: Receiver<(Acao, Result<Value, String>)>,
}

fn ligar(endereco: String, autoridade: Option<PathBuf>, usuario: String, senha: String, ctx: egui::Context) -> Conexao {
    let (envia, pedidos) = channel::<(Acao, Pedido)>();
    let (respostas, recebe) = channel();
    std::thread::spawn(move || {
        let entrada = Cliente::conectar_com(&endereco, autoridade.as_deref()).and_then(|mut c| c.entrar(&usuario, &senha).map(move |_| c));
        drop(senha);
        let mut c = match entrada {
            Ok(c) => c,
            Err(e) => {
                let _ = respostas.send((Acao::Entrou, Err(e)));
                ctx.request_repaint();
                return;
            }
        };
        let _ = respostas.send((Acao::Entrou, Ok(Value::Null)));
        ctx.request_repaint();
        loop {
            match pedidos.recv_timeout(Duration::from_secs(60)) {
                Ok((acao, pedido)) => {
                    let r = c.pedir(&pedido);
                    if respostas.send((acao, r)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
                // o servidor desliga quem fica parado: um pedido vazio mantém a conexão
                Err(RecvTimeoutError::Timeout) => {
                    if let Err(e) = c.pedir(&Pedido::Projetos) {
                        let _ = respostas.send((Acao::Caiu, Err(e)));
                        ctx.request_repaint();
                        break;
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    });
    Conexao { envia, recebe }
}

struct Linha {
    id: u64,
    pn: String,
    nome: String,
    reservado: Option<String>,
}

#[derive(Default)]
pub(crate) struct Equipe {
    pub aberta: bool,
    endereco: String,
    usuario: String,
    senha: String,
    autoridade: String,
    con: Option<Conexao>,
    entrou: bool,
    projetos: Vec<String>,
    projeto: Option<String>,
    novo_projeto: String,
    documentos: Vec<Linha>,
    /// (quem, documento, computador)
    presentes: Vec<(String, u64, String)>,
    proxima_consulta: f64,
    proxima_marca: f64,
    mensagem: Option<(String, bool)>,
    pub(super) vivo: super::ao_vivo::Vivo,
}

impl Equipe {
    pub(super) fn aviso(&mut self, texto: &str, erro: bool) {
        self.mensagem = Some((texto.into(), erro));
    }

    pub(super) fn usuario(&self) -> &str {
        self.usuario.trim()
    }

    pub(super) fn projeto_aberto(&self) -> Option<String> {
        self.projeto.clone()
    }

    pub(super) fn pedir(&mut self, acao: Acao, pedido: Pedido) {
        if let Some(c) = &self.con {
            if c.envia.send((acao, pedido)).is_err() {
                self.sair();
                self.mensagem = Some((tr("A conexão com o servidor caiu.").into(), true));
            }
        }
    }

    fn sair(&mut self) {
        self.con = None;
        self.vivo.encerrar_local();
        self.entrou = false;
        self.projetos.clear();
        self.projeto = None;
        self.documentos.clear();
        self.presentes.clear();
    }

    fn atualizar(&mut self) {
        if let Some(projeto) = self.projeto.clone() {
            self.pedir(Acao::Documentos, Pedido::Documentos { projeto });
        }
    }
}

fn estacao() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "?".into())
}

fn texto(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

enum Clique {
    Entrar,
    Sair,
    Escolher,
    Atualizar,
    AbrirProjeto(String),
    Criar,
    Receber(u64, String),
    Enviar,
    Reservar(u64),
    Soltar(u64),
}

impl App {
    pub(super) fn janela_equipe(&mut self, ctx: &egui::Context) {
        self.respostas_da_equipe();
        self.quadro_ao_vivo(ctx);
        let agora = ctx.input(|i| i.time);
        self.consultas_da_equipe(agora);
        if self.equipe.con.is_some() {
            ctx.request_repaint_after(Duration::from_secs(5));
        }
        if !self.equipe.aberta {
            return;
        }
        if self.equipe.endereco.is_empty() {
            self.equipe.endereco = format!("127.0.0.1:{}", fenkra_servidor::PORTA);
        }
        let pode_enviar = !self.sem_peca_em_edicao() && self.open.frozen.is_none() && self.open.file.is_some();
        let mut aberta = true;
        let mut clique = None;
        let mut ao_vivo = None;
        let eq = &mut self.equipe;
        egui::Window::new(tr("Equipe")).open(&mut aberta).default_pos([360., 120.]).default_width(520.).show(ctx, |ui| {
            if let Some((m, erro)) = &eq.mensagem {
                let cor = if *erro { ui.visuals().error_fg_color } else { ui.visuals().text_color() };
                ui.colored_label(cor, crate::i18n::tr_msg(&m).to_string());
            }
            if !eq.entrou {
                egui::Grid::new("equipe_entrada").num_columns(2).show(ui, |ui| {
                    ui.label(tr("Servidor"));
                    ui.text_edit_singleline(&mut eq.endereco).on_hover_text(tr("nome ou número e porta. Sem certificado, só este computador ou a ponta de um túnel."));
                    ui.end_row();
                    ui.label(tr("Autoridade (TLS)"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut eq.autoridade).desired_width(220.)).on_hover_text(tr("arquivo autoridade.pem que confere o certificado do servidor; vazio = sem TLS"));
                        if ui.button(tr("Escolher…")).clicked() {
                            clique = Some(Clique::Escolher);
                        }
                    });
                    ui.end_row();
                    ui.label(tr("Usuário"));
                    ui.text_edit_singleline(&mut eq.usuario);
                    ui.end_row();
                    ui.label(tr("Senha"));
                    ui.add(egui::TextEdit::singleline(&mut eq.senha).password(true));
                    ui.end_row();
                });
                let pronto = eq.con.is_none() && !eq.usuario.is_empty() && !eq.senha.is_empty();
                if ui.add_enabled(pronto, egui::Button::new(tr("Entrar"))).clicked() {
                    clique = Some(Clique::Entrar);
                }
                if eq.con.is_some() {
                    ui.spinner();
                }
                return;
            }
            ao_vivo = App::secao_ao_vivo(ui, &mut eq.vivo, eq.projeto.is_some());
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("equipe_projeto").selected_text(eq.projeto.clone().unwrap_or_else(|| tr("Escolha um projeto").into())).show_ui(ui, |ui| {
                    for p in &eq.projetos {
                        if ui.selectable_label(eq.projeto.as_ref() == Some(p), p).clicked() {
                            clique = Some(Clique::AbrirProjeto(p.clone()));
                        }
                    }
                });
                if ui.button(tr("Atualizar")).clicked() {
                    clique = Some(Clique::Atualizar);
                }
                if ui.button(tr("Sair")).clicked() {
                    clique = Some(Clique::Sair);
                }
            });
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut eq.novo_projeto).hint_text(tr("Nome do projeto novo")).desired_width(220.));
                if ui.add_enabled(!eq.novo_projeto.trim().is_empty(), egui::Button::new(tr("Criar projeto"))).clicked() {
                    clique = Some(Clique::Criar);
                }
            });
            if eq.projeto.is_none() {
                return;
            }
            ui.separator();
            egui::Grid::new("equipe_docs").striped(true).num_columns(5).show(ui, |ui| {
                for t in ["PN", "Nome", "Reserva", "Quem está", ""] {
                    ui.label(RichText::new(tr(t)).strong());
                }
                ui.end_row();
                for d in &eq.documentos {
                    ui.label(&d.pn);
                    ui.label(&d.nome);
                    ui.label(d.reservado.as_deref().unwrap_or("-"));
                    let quem: Vec<String> = eq.presentes.iter().filter(|p| p.1 == d.id).map(|p| format!("{} ({})", p.0, p.2)).collect();
                    ui.label(if quem.is_empty() { "-".to_string() } else { quem.join(", ") });
                    ui.horizontal(|ui| {
                        if ui.button(tr("Receber")).on_hover_text(tr("Grava a versão atual num arquivo seu e abre.")).clicked() {
                            clique = Some(Clique::Receber(d.id, d.nome.clone()));
                        }
                        match &d.reservado {
                            None => {
                                if ui.button(tr("Reservar")).on_hover_text(tr("Só você grava este documento enquanto durar a reserva.")).clicked() {
                                    clique = Some(Clique::Reservar(d.id));
                                }
                            }
                            Some(q) if q.to_lowercase() == eq.usuario.to_lowercase() => {
                                if ui.button(tr("Soltar")).clicked() {
                                    clique = Some(Clique::Soltar(d.id));
                                }
                            }
                            Some(_) => {}
                        }
                    });
                    ui.end_row();
                }
            });
            ui.add_space(6.);
            if ui
                .add_enabled(pode_enviar, egui::Button::new(tr("Enviar a peça aberta")))
                .on_hover_text(tr("Envia como versão nova do documento de onde ela veio, ou como documento novo."))
                .on_disabled_hover_text(tr("Abra uma peça e salve num arquivo antes de enviar."))
                .clicked()
            {
                clique = Some(Clique::Enviar);
            }
        });
        self.equipe.aberta = aberta;
        if let Some(c) = clique {
            self.clique_da_equipe(ctx, c);
        }
        if let Some(transmitir) = ao_vivo {
            self.comecar_ao_vivo(transmitir);
        }
    }

    fn clique_da_equipe(&mut self, ctx: &egui::Context, clique: Clique) {
        match clique {
            Clique::Entrar => {
                let eq = &mut self.equipe;
                let autoridade = Some(eq.autoridade.trim()).filter(|a| !a.is_empty()).map(PathBuf::from);
                let senha = std::mem::take(&mut eq.senha);
                eq.mensagem = None;
                eq.con = Some(ligar(eq.endereco.trim().to_string(), autoridade, eq.usuario.trim().to_string(), senha, ctx.clone()));
            }
            Clique::Sair => self.equipe.sair(),
            Clique::Escolher => {
                if let Some(a) = crate::dialogo_dono::novo().add_filter("PEM", &["pem"]).pick_file() {
                    self.equipe.autoridade = a.display().to_string();
                }
            }
            Clique::Atualizar => {
                self.equipe.pedir(Acao::Projetos, Pedido::Projetos);
                self.equipe.atualizar();
            }
            Clique::AbrirProjeto(p) => {
                self.equipe.projeto = Some(p);
                self.equipe.documentos.clear();
                self.equipe.presentes.clear();
                self.equipe.proxima_consulta = 0.;
                self.equipe.atualizar();
            }
            Clique::Criar => {
                let p = self.equipe.novo_projeto.trim().to_string();
                self.equipe.pedir(Acao::CriarProjeto(p.clone()), Pedido::CriarProjeto { projeto: p });
            }
            Clique::Receber(id, nome) => {
                let Some(projeto) = self.equipe.projeto.clone() else { return };
                if self.open.modified && self.open.frozen.is_none() {
                    self.equipe.mensagem = Some((tr("Salve a peça aberta antes de receber outra.").into(), true));
                    return;
                }
                let Some(arquivo) = crate::dialogo_dono::novo().add_filter("Peça Fenkra", &["fkp"]).set_file_name(format!("{nome}.fkp")).save_file() else { return };
                let pedido = Pedido::Baixar { projeto: projeto.clone(), id, versao: None };
                self.equipe.pedir(Acao::Baixar { projeto, id, arquivo }, pedido);
            }
            Clique::Enviar => {
                let (Some(projeto), Some(arquivo)) = (self.equipe.projeto.clone(), self.open.file.clone()) else { return };
                let (id, base) = match ler_base(&arquivo) {
                    Ok(Some(b)) if b.projeto == projeto => (Some(b.id), Some(b.versao)),
                    Ok(Some(_)) => {
                        self.equipe.mensagem = Some((tr("Este arquivo foi recebido de outro projeto.").into(), true));
                        return;
                    }
                    Ok(None) => (None, None),
                    Err(e) => {
                        self.equipe.mensagem = Some((e, true));
                        return;
                    }
                };
                let pedido = Pedido::Enviar { projeto: projeto.clone(), id, base, conteudo: self.open.doc.to_json(), nota: "enviado pelo aplicativo".into() };
                self.equipe.pedir(Acao::Enviar { projeto, arquivo }, pedido);
            }
            Clique::Reservar(id) => {
                if let Some(projeto) = self.equipe.projeto.clone() {
                    self.equipe.pedir(Acao::Reserva, Pedido::Reservar { projeto, id });
                }
            }
            Clique::Soltar(id) => {
                if let Some(projeto) = self.equipe.projeto.clone() {
                    self.equipe.pedir(Acao::Reserva, Pedido::Soltar { projeto, id, forcar: false });
                }
            }
        }
    }

    /// Lista de presença a cada 10 s com a janela aberta; a própria presença a cada 30 s enquanto a
    /// peça aberta for de um documento do projeto escolhido.
    fn consultas_da_equipe(&mut self, agora: f64) {
        if !self.equipe.entrou {
            return;
        }
        let Some(projeto) = self.equipe.projeto.clone() else { return };
        if self.equipe.aberta && agora >= self.equipe.proxima_consulta {
            self.equipe.proxima_consulta = agora + 10.;
            let pedido = Pedido::Presenca { projeto: projeto.clone(), id: None, estacao: estacao(), ramo: String::new() };
            self.equipe.pedir(Acao::Presentes, pedido);
        }
        if agora >= self.equipe.proxima_marca {
            self.equipe.proxima_marca = agora + 30.;
            let base = self.open.file.as_deref().and_then(|a| ler_base(a).ok().flatten());
            if let Some(b) = base.filter(|b| b.projeto == projeto) {
                let ramo = self.open.ramo.clone().unwrap_or_default();
                self.equipe.pedir(Acao::Marcar, Pedido::Presenca { projeto, id: Some(b.id), estacao: estacao(), ramo });
            }
        }
    }

    fn respostas_da_equipe(&mut self) {
        loop {
            let Some((acao, r)) = self.equipe.con.as_ref().and_then(|c| c.recebe.try_recv().ok()) else { break };
            match (acao, r) {
                (Acao::Entrou, Err(e)) | (Acao::Caiu, Err(e)) => {
                    self.equipe.sair();
                    self.equipe.mensagem = Some((e, true));
                }
                (Acao::VivoVisao, Err(e)) => {
                    self.equipe.vivo.encerrar_local();
                    self.equipe.mensagem = Some((e, true));
                }
                (_, Err(e)) => self.equipe.mensagem = Some((e, true)),
                (Acao::Entrou, Ok(_)) => {
                    self.equipe.entrou = true;
                    self.equipe.pedir(Acao::Projetos, Pedido::Projetos);
                }
                (Acao::Projetos, Ok(v)) => {
                    self.equipe.projetos = v.as_array().map(|l| l.iter().map(texto).collect()).unwrap_or_default();
                }
                (Acao::CriarProjeto(p), Ok(_)) => {
                    self.equipe.novo_projeto.clear();
                    self.equipe.projeto = Some(p);
                    self.equipe.pedir(Acao::Projetos, Pedido::Projetos);
                    self.equipe.atualizar();
                }
                (Acao::Documentos, Ok(v)) => {
                    self.equipe.documentos = v
                        .as_array()
                        .map(|l| {
                            l.iter()
                                .filter_map(|d| {
                                    Some(Linha { id: d["id"].as_u64()?, pn: texto(&d["pn"]), nome: texto(&d["nome"]), reservado: d["reservado_por"].as_str().map(str::to_string) })
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                }
                (Acao::Presentes, Ok(v)) => {
                    self.equipe.presentes = v
                        .as_array()
                        .map(|l| l.iter().filter_map(|p| Some((texto(&p["quem"]), p["doc_id"].as_u64()?, texto(&p["estacao"])))).collect())
                        .unwrap_or_default();
                }
                (Acao::Marcar, Ok(v)) => {
                    // presença só avisa: nada é travado
                    let outros: Vec<String> = v.as_array().map(|l| l.iter().map(|p| texto(&p["quem"])).collect()).unwrap_or_default();
                    if !outros.is_empty() {
                        self.equipe.mensagem = Some((format!("{} {}", tr("Também estão neste documento:"), outros.join(", ")), false));
                    }
                }
                (Acao::Reserva, Ok(_)) => self.equipe.atualizar(),
                (Acao::Baixar { projeto, id, arquivo }, Ok(v)) => self.receber_da_equipe(projeto, id, arquivo, &v),
                (Acao::Enviar { projeto, arquivo }, Ok(v)) => {
                    let (Some(id), Some(versao)) = (v["id"].as_u64(), v["versao"].as_str()) else { continue };
                    self.equipe.mensagem = Some(match anotar_base(&arquivo, &Base { projeto, id, versao: versao.into() }) {
                        Ok(()) => (tr("Enviado ao servidor.").into(), false),
                        Err(e) => (e, true),
                    });
                    self.equipe.atualizar();
                }
                (Acao::Caiu, Ok(_)) | (Acao::VivoFeito, Ok(_)) => {}
                (Acao::VivoCriada, Ok(v)) => self.ao_vivo_criada(&v),
                (Acao::VivoPedida, Ok(v)) => self.ao_vivo_pedida(&v),
                (Acao::VivoCodigo, Ok(v)) => self.ao_vivo_codigo(&v),
                (Acao::VivoVisao, Ok(v)) => self.ao_vivo_visao(&v),
            }
        }
    }

    fn receber_da_equipe(&mut self, projeto: String, id: u64, arquivo: PathBuf, v: &Value) {
        let (Some(conteudo), Some(versao)) = (v["conteudo"].as_str(), v["versao"].as_str()) else {
            self.equipe.mensagem = Some((tr("O servidor não mandou o arquivo.").into(), true));
            return;
        };
        let gravado = fenkra_project::seguro::gravar_atomico(&arquivo, conteudo.as_bytes())
            .map_err(|e| e.to_string())
            .and_then(|()| anotar_base(&arquivo, &Base { projeto, id, versao: versao.into() }));
        match gravado {
            Ok(()) => {
                self.equipe.mensagem = Some((format!("{} {}", tr("Recebido em"), arquivo.display()), false));
                // a peça pode ter mudado enquanto o arquivo vinha: não descartar o trabalho
                if !self.open.modified || self.open.frozen.is_some() {
                    self.open_path(&arquivo);
                    self.equipe.proxima_marca = 0.;
                }
            }
            Err(e) => self.equipe.mensagem = Some((e, true)),
        }
    }
}
