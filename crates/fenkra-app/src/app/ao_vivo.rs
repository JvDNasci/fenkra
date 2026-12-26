// SPDX-License-Identifier: LGPL-2.1-or-later
//! Sessão ao vivo só para assistir (B217): o dono transmite a câmera e as versões da peça (não a
//! tela); o convidado vê no próprio 3D, só para leitura, e a cópia some ao sair. Há sempre um aviso
//! na tela enquanto a sessão está aberta, com o botão de parar.
//!
//! B218: o convidado pode pedir o controle da **câmera** (o dono concede e retoma) e todos podem
//! conversar por texto. Ninguém além do dono edita a peça.
//!
//! Quem só assiste não salva, não exporta e não copia, salvo se o dono permitir. A trava segue a marca do
//! documento, não a sessão: a cópia esquecida numa aba de fundo continua travada depois de sair. O
//! limite é honesto e está na tela: a geometria chega ao computador de quem assiste, e outra ferramenta
//! pode extraí-la da memória.

use super::equipe::Acao;
use super::*;
use fenkra_servidor::protocolo::{Camera, Pedido};
use serde_json::Value;

/// marca do documento recebido ao vivo (somente leitura)
pub(super) const MARCA: &str = "ao vivo";
const INTERVALO: f64 = 0.4;
const INTERVALO_PECA: f64 = 1.5;

enum Papel {
    Dono {
        codigo: String,
        uid: String,
        nome: String,
        versao: u64,
        enviado: String,
        proxima_peca: f64,
        /// outra peça na tela: nada é enviado
        pausado: bool,
    },
    Convidado {
        dono: String,
        tenho: u64,
        esperando: bool,
    },
}

struct Sessao {
    id: String,
    papel: Papel,
}

#[derive(Default)]
pub(super) struct Vivo {
    sessao: Option<Sessao>,
    pub(super) codigo_digitado: String,
    dentro: Vec<String>,
    esperando: Vec<String>,
    seguir: bool,
    proxima: f64,
    /// há um acompanhamento sem resposta: não empilha outro
    voando: bool,
    /// a peça recebida precisa sair da tela
    apagar: bool,
    /// quem está com o controle e quem pediu
    controle: Option<String>,
    pede: Option<String>,
    conversa: Vec<(String, String)>,
    fala: String,
    /// o dono deixa salvar e exportar a peça assistida
    pub(super) copia: bool,
}

/// Mensagem única de toda gravação recusada.
pub(super) const SO_ASSISTIR: &str = "Você está só assistindo a esta peça: salvar, exportar e copiar estão bloqueados. Peça a quem transmite para ligar Permitir cópia.";
pub(super) const LIMITE_DA_COPIA: &str = "O bloqueio vale dentro do Fenkra. Quem recebe a geometria no próprio computador ainda pode extraí-la com outras ferramentas: convide só quem você confia.";

impl Vivo {
    pub(super) fn ativa(&self) -> bool {
        self.sessao.is_some()
    }

    pub(super) fn encerrar_local(&mut self) {
        if matches!(self.sessao.as_ref().map(|s| &s.papel), Some(Papel::Convidado { .. })) {
            self.apagar = true;
        }
        self.sessao = None;
        self.dentro.clear();
        self.esperando.clear();
        self.voando = false;
        self.controle = None;
        self.pede = None;
        self.conversa.clear();
        self.fala.clear();
        self.copia = false;
    }
}

enum Clique {
    Parar,
    Convite,
    Responder(String, bool),
    Falar(String),
    PedirControle,
    Controle(Option<String>),
    Copia(bool),
}

fn nomes(v: &Value) -> Vec<String> {
    v.as_array().map(|l| l.iter().filter_map(|n| n.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

impl App {
    /// A peça da frente é de outra pessoa e o dono não permitiu cópia.
    pub(crate) fn copia_travada(&self) -> bool {
        self.open.frozen.as_deref() == Some(MARCA) && !self.equipe.vivo.copia
    }

    /// Antes de tudo que grava, exporta ou copia a peça: recusa com a explicação na tela.
    pub(crate) fn pode_copiar(&mut self) -> bool {
        let travada = self.copia_travada();
        if travada {
            self.toast(tr(SO_ASSISTIR), true);
        }
        !travada
    }

    /// Repassa a trava aos diálogos de arquivo, por onde saem todos os exportadores.
    pub(crate) fn sincronizar_trava_de_copia(&self) {
        crate::dialogo_dono::travar_gravacao(self.copia_travada());
    }

    /// Ctrl+S na peça assistida: recusa ou, com permissão, grava uma cópia sem mexer no que está na
    /// tela. Devolve `true` se tratou o pedido.
    pub(crate) fn copia_ao_vivo_ao_salvar(&mut self) -> bool {
        if self.open.frozen.as_deref() != Some(MARCA) {
            return false;
        }
        if !self.pode_copiar() {
            return true;
        }
        let Some(caminho) = crate::dialogo_dono::novo().add_filter(tr("Peça Fenkra"), &["fkp"]).set_file_name(format!("{}.fkp", self.open.doc.name)).save_file() else { return true };
        match fenkra_project::seguro::gravar_atomico(&caminho, self.open.doc.to_json().as_bytes()) {
            Ok(()) => self.toast(format!("{}: {}", tr("Cópia gravada"), caminho.display()), false),
            Err(e) => self.toast(format!("{}: {e}", tr("Não foi possível gravar a cópia")), true),
        }
        true
    }

    /// Botões de começar ou pedir para assistir, dentro da janela Equipe.
    pub(super) fn secao_ao_vivo(ui: &mut egui::Ui, vivo: &mut Vivo, tem_projeto: bool) -> Option<bool> {
        if vivo.ativa() {
            return None;
        }
        let mut escolha = None;
        ui.separator();
        ui.label(RichText::new(tr("Sessão ao vivo")).strong());
        ui.horizontal(|ui| {
            if ui
                .add_enabled(tem_projeto, egui::Button::new(tr("Transmitir esta peça")))
                .on_hover_text(tr("Quem você aceitar vê a câmera e a peça enquanto você modela. Nada é gravado no computador de quem assiste."))
                .clicked()
            {
                escolha = Some(true);
            }
            ui.add(egui::TextEdit::singleline(&mut vivo.codigo_digitado).hint_text(tr("Código do convite")).desired_width(120.));
            if ui.add_enabled(!vivo.codigo_digitado.trim().is_empty(), egui::Button::new(tr("Pedir para assistir"))).clicked() {
                escolha = Some(false);
            }
        });
        escolha
    }

    pub(super) fn comecar_ao_vivo(&mut self, transmitir: bool) {
        if transmitir {
            if self.sem_peca_em_edicao() || self.open.frozen.is_some() {
                self.equipe.aviso(tr("Abra uma peça de trabalho para transmitir."), true);
            } else if let Some(projeto) = self.equipe.projeto_aberto() {
                self.equipe.pedir(Acao::VivoCriada, Pedido::AoVivoCriar { projeto });
            }
        } else if self.open.modified && self.open.frozen.is_none() {
            self.equipe.aviso(tr("Salve a peça aberta antes de assistir: ela sai da tela."), true);
        } else {
            let codigo = self.equipe.vivo.codigo_digitado.trim().to_string();
            self.equipe.pedir(Acao::VivoPedida, Pedido::AoVivoPedir { codigo });
        }
    }

    pub(super) fn ao_vivo_criada(&mut self, v: &Value) {
        let (Some(id), Some(codigo)) = (v["sessao"].as_str(), v["codigo"].as_str()) else { return };
        let papel = Papel::Dono {
            codigo: codigo.into(),
            uid: self.open.doc.uid.0.clone(),
            nome: self.open.doc.name.clone(),
            versao: 0,
            enviado: String::new(),
            proxima_peca: 0.,
            pausado: false,
        };
        self.equipe.vivo.sessao = Some(Sessao { id: id.into(), papel });
        self.equipe.vivo.proxima = 0.;
    }

    pub(super) fn ao_vivo_pedida(&mut self, v: &Value) {
        let (Some(id), Some(dono)) = (v["sessao"].as_str(), v["anfitriao"].as_str()) else { return };
        let papel = Papel::Convidado { dono: dono.into(), tenho: 0, esperando: true };
        let vivo = &mut self.equipe.vivo;
        vivo.sessao = Some(Sessao { id: id.into(), papel });
        vivo.codigo_digitado.clear();
        vivo.seguir = true;
        vivo.apagar = false;
        vivo.proxima = 0.;
    }

    pub(super) fn ao_vivo_codigo(&mut self, v: &Value) {
        if let (Some(Sessao { papel: Papel::Dono { codigo, .. }, .. }), Some(c)) = (self.equipe.vivo.sessao.as_mut(), v["codigo"].as_str()) {
            *codigo = c.into();
        }
    }

    /// Resposta do acompanhamento.
    pub(super) fn ao_vivo_visao(&mut self, v: &Value) {
        self.equipe.vivo.voando = false;
        self.equipe.vivo.dentro = nomes(&v["dentro"]);
        // servidor antigo não manda o campo: continua bloqueado
        self.equipe.vivo.copia = v["copia"].as_bool().unwrap_or(false);
        self.sincronizar_trava_de_copia();
        self.equipe.vivo.esperando = nomes(&v["esperando"]);
        self.equipe.vivo.controle = v["controle"].as_str().map(str::to_string);
        self.equipe.vivo.pede = v["pede_controle"].as_str().map(str::to_string);
        self.equipe.vivo.conversa = serde_json::from_value(v["conversa"].clone()).unwrap_or_default();
        let com_controle = self.equipe.vivo.controle.as_deref().is_some_and(|c| c.to_lowercase() == self.equipe.usuario().to_lowercase());
        // quem está com o controle move a própria câmera; os demais seguem
        let seguir = self.equipe.vivo.seguir && !com_controle;
        // o dono acompanha a câmera de quem recebeu o controle
        if matches!(self.equipe.vivo.sessao.as_ref().map(|s| &s.papel), Some(Papel::Dono { pausado: false, .. })) && self.equipe.vivo.controle.is_some() {
            self.aplicar_camera(&v["camera_controle"]);
        }
        let Some(Sessao { papel: Papel::Convidado { tenho, esperando, .. }, .. }) = self.equipe.vivo.sessao.as_mut() else { return };
        *esperando = v["estado"] == "aguardando";
        if *esperando {
            return;
        }
        let tenho_antes = *tenho;
        let na_tela = self.open.frozen.as_deref() == Some(MARCA);
        // a primeira peça só entra sem trabalho por salvar; as seguintes, só por cima da própria
        let pode = if tenho_antes == 0 { na_tela || !self.open.modified || self.open.frozen.is_some() } else { na_tela };
        let mut chegou = None;
        if pode {
            if let (Some(texto), Some(versao)) = (v["documento"].as_str(), v["versao"].as_u64()) {
                if let Ok(d) = Document::from_json(texto) {
                    *tenho = versao;
                    chegou = Some(d);
                }
            }
        }
        if let Some(d) = chegou {
            let camera = self.camera_get();
            self.load_doc(d, None, Some(MARCA.into()));
            self.started = true;
            if tenho_antes > 0 {
                if let Some(c) = camera {
                    self.camera_set(c);
                    self.fit_pending = false;
                }
            }
        }
        if seguir && self.open.frozen.as_deref() == Some(MARCA) {
            self.aplicar_camera(&v["camera"]);
        }
    }

    fn aplicar_camera(&mut self, v: &Value) {
        let Ok(c) = serde_json::from_value::<Camera>(v.clone()) else { return };
        self.camera_set(fenkra_montagem::display::Cam { target: c.alvo.map(f64::from), yaw: c.yaw.into(), pitch: c.pitch.into(), dist: c.dist.into(), ortho: c.ortho });
        self.fit_pending = false;
    }

    /// A cada quadro: envia ou acompanha, tira a peça de quem saiu e mostra o aviso.
    pub(super) fn quadro_ao_vivo(&mut self, ctx: &egui::Context) {
        if self.equipe.vivo.apagar && self.open.frozen.as_deref() == Some(MARCA) {
            self.load_doc(Document::new("Peça"), None, None);
        }
        self.sincronizar_trava_de_copia();
        if crate::dialogo_dono::recusou_gravacao() {
            self.toast(tr(SO_ASSISTIR), true);
        }
        if !self.equipe.vivo.ativa() {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(INTERVALO));
        let agora = ctx.input(|i| i.time);
        if agora >= self.equipe.vivo.proxima && !self.equipe.vivo.voando {
            self.equipe.vivo.proxima = agora + INTERVALO;
            self.acompanhar(agora);
        }
        self.aviso_ao_vivo(ctx);
    }

    fn acompanhar(&mut self, agora: f64) {
        let camera = self.camera_get();
        let pausa = self.sem_peca_em_edicao() || self.open.frozen.is_some();
        let eu = self.equipe.usuario().to_lowercase();
        let com_controle = self.equipe.vivo.controle.as_deref().is_some_and(|c| c.to_lowercase() == eu);
        let Some(sessao) = self.equipe.vivo.sessao.as_mut() else { return };
        let id = sessao.id.clone();
        let mut publicar = None;
        let tenho = match &mut sessao.papel {
            Papel::Convidado { tenho, .. } => {
                if let Some(c) = camera.filter(|_| com_controle) {
                    let camera = Camera { alvo: c.target.map(|x| x as f32), yaw: c.yaw as f32, pitch: c.pitch as f32, dist: c.dist as f32, ortho: c.ortho };
                    publicar = Some(Pedido::AoVivoMover { sessao: id.clone(), camera });
                }
                *tenho
            }
            Papel::Dono { uid, nome, versao, enviado, proxima_peca, pausado, .. } => {
                let doc = &self.open.doc;
                // só a peça com que a sessão começou: trocar de aba não transmite outra
                let mesma = if uid.is_empty() { doc.name == *nome } else { doc.uid.0 == *uid };
                *pausado = pausa || !mesma;
                if let Some(c) = camera.filter(|_| !*pausado) {
                    let mut documento = None;
                    if agora >= *proxima_peca {
                        *proxima_peca = agora + INTERVALO_PECA;
                        let atual = doc.to_json();
                        if atual != *enviado {
                            *versao += 1;
                            enviado.clone_from(&atual);
                            documento = Some(atual);
                        }
                    }
                    let camera = Camera {
                        alvo: c.target.map(|x| x as f32),
                        yaw: c.yaw as f32,
                        pitch: c.pitch as f32,
                        dist: c.dist as f32,
                        ortho: c.ortho,
                    };
                    publicar = Some(Pedido::AoVivoPublicar { sessao: id.clone(), camera, versao: *versao, documento });
                }
                0
            }
        };
        if let Some(p) = publicar {
            self.equipe.pedir(Acao::VivoFeito, p);
        }
        self.equipe.vivo.voando = true;
        self.equipe.pedir(Acao::VivoVisao, Pedido::AoVivoVer { sessao: id, tenho });
    }

    fn aviso_ao_vivo(&mut self, ctx: &egui::Context) {
        let mut clique = None;
        let vivo = &mut self.equipe.vivo;
        let Some(sessao) = &vivo.sessao else { return };
        let dentro_da_sessao = !matches!(sessao.papel, Papel::Convidado { esperando: true, .. });
        egui::Area::new(egui::Id::new("fenkra_ao_vivo")).anchor(egui::Align2::CENTER_TOP, [0., 96.]).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                let aviso = ui.visuals().warn_fg_color;
                match &sessao.papel {
                    Papel::Dono { codigo, pausado, .. } => {
                        ui.horizontal(|ui| {
                            let t = if *pausado { tr("AO VIVO em pausa: outra peça na tela") } else { tr("AO VIVO: transmitindo esta peça") };
                            ui.label(RichText::new(t).color(aviso).strong());
                            if ui.button(tr("Encerrar")).clicked() {
                                clique = Some(Clique::Parar);
                            }
                        });
                        ui.horizontal(|ui| {
                            if codigo.is_empty() {
                                ui.label(tr("Código usado."));
                            } else {
                                ui.label(tr("Código do convite"));
                                ui.monospace(codigo.as_str());
                            }
                            if ui.button(tr("Novo código")).on_hover_text(tr("Cada código vale uma vez, por 10 minutos.")).clicked() {
                                clique = Some(Clique::Convite);
                            }
                        });
                        for q in &vivo.esperando {
                            ui.horizontal(|ui| {
                                ui.label(format!("{q} {}", tr("quer assistir")));
                                if ui.button(tr("Aceitar")).clicked() {
                                    clique = Some(Clique::Responder(q.clone(), true));
                                }
                                if ui.button(tr("Recusar")).clicked() {
                                    clique = Some(Clique::Responder(q.clone(), false));
                                }
                            });
                        }
                        for q in &vivo.dentro {
                            ui.horizontal(|ui| {
                                ui.label(format!("{q} {}", tr("está assistindo")));
                                if ui.button(tr("Tirar")).clicked() {
                                    clique = Some(Clique::Responder(q.clone(), false));
                                }
                                if vivo.controle.as_ref() == Some(q) {
                                    if ui.button(tr("Retomar o controle")).clicked() {
                                        clique = Some(Clique::Controle(None));
                                    }
                                } else {
                                    let rotulo = if vivo.pede.as_ref() == Some(q) { tr("Conceder o controle pedido") } else { tr("Passar o controle da câmera") };
                                    if ui.button(rotulo).clicked() {
                                        clique = Some(Clique::Controle(Some(q.clone())));
                                    }
                                }
                            });
                        }
                        let mut copia = vivo.copia;
                        if ui.checkbox(&mut copia, tr("Permitir cópia")).on_hover_text(format!("{} {}", tr("Desligado, quem assiste não salva, não exporta e não copia a peça."), tr(LIMITE_DA_COPIA))).changed() {
                            clique = Some(Clique::Copia(copia));
                        }
                    }
                    Papel::Convidado { dono, esperando, .. } => {
                        ui.horizontal(|ui| {
                            let t = if *esperando { tr("Esperando o aceite de") } else { tr("Assistindo ao vivo a") };
                            ui.label(RichText::new(format!("{t} {dono}")).color(aviso).strong());
                            if ui.button(tr("Sair da sessão")).clicked() {
                                clique = Some(Clique::Parar);
                            }
                        });
                        ui.checkbox(&mut vivo.seguir, tr("Seguir a câmera"));
                        if !*esperando {
                            let t = if vivo.copia { tr("Cópia permitida por quem transmite") } else { tr("Só assistir: salvar e exportar bloqueados") };
                            ui.label(RichText::new(t).weak().small()).on_hover_text(tr(LIMITE_DA_COPIA));
                        }
                        if !*esperando && ui.button(tr("Pedir o controle da câmera")).clicked() {
                            clique = Some(Clique::PedirControle);
                        }
                    }
                }
                if let Some(c) = &vivo.controle {
                    ui.label(format!("{} {c}", tr("Controle da câmera com")));
                }
                if dentro_da_sessao {
                    ui.collapsing(tr("Conversa"), |ui| {
                        egui::ScrollArea::vertical().max_height(160.).stick_to_bottom(true).show(ui, |ui| {
                            for (quem, texto) in &vivo.conversa {
                                ui.label(format!("{quem}: {texto}"));
                            }
                        });
                        ui.horizontal(|ui| {
                            let campo = ui.add(egui::TextEdit::singleline(&mut vivo.fala).desired_width(220.).char_limit(500));
                            let enter = campo.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if (ui.button(tr("Enviar")).clicked() || enter) && !vivo.fala.trim().is_empty() {
                                clique = Some(Clique::Falar(std::mem::take(&mut vivo.fala)));
                            }
                        });
                    });
                }
            });
        });
        let id = sessao.id.clone();
        match clique {
            Some(Clique::Parar) => {
                self.equipe.pedir(Acao::VivoFeito, Pedido::AoVivoSair { sessao: id });
                self.equipe.vivo.encerrar_local();
            }
            Some(Clique::Convite) => self.equipe.pedir(Acao::VivoCodigo, Pedido::AoVivoConvidar { sessao: id }),
            Some(Clique::Responder(usuario, aceitar)) => {
                // o código foi gasto por quem pediu
                if let Some(Sessao { papel: Papel::Dono { codigo, .. }, .. }) = self.equipe.vivo.sessao.as_mut() {
                    codigo.clear();
                }
                self.equipe.pedir(Acao::VivoFeito, Pedido::AoVivoResponder { sessao: id, usuario, aceitar });
            }
            Some(Clique::Falar(texto)) => self.equipe.pedir(Acao::VivoFeito, Pedido::AoVivoFalar { sessao: id, texto }),
            Some(Clique::PedirControle) => self.equipe.pedir(Acao::VivoFeito, Pedido::AoVivoPedirControle { sessao: id }),
            Some(Clique::Controle(usuario)) => self.equipe.pedir(Acao::VivoFeito, Pedido::AoVivoControle { sessao: id, usuario }),
            Some(Clique::Copia(permitir)) => {
                self.equipe.vivo.copia = permitir;
                // a versão guardada no servidor vai enxuta quando a cópia é proibida: publica de novo
                if let Some(Sessao { papel: Papel::Dono { enviado, .. }, .. }) = self.equipe.vivo.sessao.as_mut() {
                    enviado.clear();
                }
                self.equipe.pedir(Acao::VivoFeito, Pedido::AoVivoPermitirCopia { sessao: id, permitir });
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    /// App com a peça de outra pessoa na tela, como o convidado a recebe.
    fn assistindo(copia: Value) -> App {
        std::env::set_var("FENKRA_DEMO_TESTE", "1");
        let mut app = App::new(&eframe::CreationContext::_new_kittest(egui::Context::default()));
        app.ao_vivo_pedida(&json!({ "sessao": "s1", "anfitriao": "dono" }));
        app.ao_vivo_visao(&json!({ "estado": "aguardando" }));
        let mut v = json!({ "estado": "dentro", "dentro": ["visita"], "versao": 1, "documento": Document::new("Placa ao vivo").to_json(), "conversa": [] });
        v["copia"] = copia;
        app.ao_vivo_visao(&v);
        assert_eq!(app.open.doc.name, "Placa ao vivo");
        app.toasts.clear();
        app
    }

    fn recusou(app: &mut App, caminho: &str) {
        assert!(app.toasts.iter().any(|t| t.2 && t.0 == tr(SO_ASSISTIR)), "{caminho}: sem aviso, {:?}", app.toasts);
        app.toasts.clear();
    }

    #[test]
    fn quem_so_assiste_nao_grava_nem_copia_por_nenhum_caminho() {
        let _g = crate::pmi_nota_cmd::tests::SERIE.lock().unwrap_or_else(|e| e.into_inner());
        let mut app = assistindo(json!(false));
        let ctx = egui::Context::default();
        app.save();
        recusou(&mut app, "salvar");
        app.salvar_ativo();
        recusou(&mut app, "Ctrl+S");
        app.abrir_salvar_como(&ctx);
        recusou(&mut app, "salvar como");
        app.abrir_empacotar(&ctx);
        recusou(&mut app, "empacotar");
        app.export("stl", fenkra_core::PresetStl::TODOS[0]);
        recusou(&mut app, "STL");
        app.abrir_painel_exportar(fenkra_conversor::Formato::Step);
        recusou(&mut app, "STEP");
        app.exportar_visualizacao(false);
        recusou(&mut app, "visualização");
        assert!(app.visualizacao_dialogo.is_none());
        app.exportar_arvore();
        recusou(&mut app, "árvore");
        app.abrir_painel_lote();
        recusou(&mut app, "lote");
        assert!(app.lote_painel.is_none());
        app.abrir_impressao();
        recusou(&mut app, "impressão");
        assert!(app.impressao.is_none());
        app.act(Act::CopiarVista(false));
        recusou(&mut app, "copiar a vista");
        assert!(app.copiar_vista.is_none());
        // qualquer outro exportador passa pelo diálogo, que volta vazio sem abrir
        assert_eq!(crate::dialogo_dono::novo().save_file(), None);
        assert_eq!(crate::dialogo_dono::novo().pick_folder(), None);
        assert_eq!(app.open.doc.name, "Placa ao vivo");
        crate::dialogo_dono::travar_gravacao(false);
    }

    #[test]
    fn servidor_antigo_que_nao_fala_de_copia_deixa_bloqueado() {
        let _g = crate::pmi_nota_cmd::tests::SERIE.lock().unwrap_or_else(|e| e.into_inner());
        let app = assistindo(Value::Null);
        assert!(app.copia_travada());
        crate::dialogo_dono::travar_gravacao(false);
    }

    #[test]
    fn com_permissao_libera_e_sair_da_sessao_trava_de_novo_a_copia_esquecida() {
        let _g = crate::pmi_nota_cmd::tests::SERIE.lock().unwrap_or_else(|e| e.into_inner());
        let mut app = assistindo(json!(true));
        assert!(app.pode_copiar());
        app.exportar_visualizacao(false);
        assert!(app.visualizacao_dialogo.is_some());
        app.equipe.vivo.encerrar_local();
        assert!(!app.pode_copiar(), "a peça ainda na tela não pertence a quem assistiu");
        // peça própria: nada muda
        app.load_doc(Document::new("Minha"), None, None);
        assert!(app.pode_copiar());
        crate::dialogo_dono::travar_gravacao(false);
    }
}
