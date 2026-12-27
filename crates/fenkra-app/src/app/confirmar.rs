// SPDX-License-Identifier: LGPL-2.1-or-later
//! B568: Concluir espera o cálculo inteiro antes de fechar o painel.
//!
//! Com o comando aberto, os comandos pesados rodam na versão leve (só linhas), que não passa pelo
//! kernel: um raio que não cabe só falhava depois de o painel fechar. Aqui o Concluir pede o cálculo
//! inteiro ao fio de trás com o comando ainda aberto. A vista fica parada atrás de uma janela de
//! andamento; se o comando falhar, o painel continua aberto com os valores e a mensagem; se der
//! certo, fecha como antes. `conclude_session` segue imediato para quem conclui por código.

use super::*;

/// O que fazer quando o cálculo pedido pelo Concluir der certo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Depois {
    Concluir,
    /// "Aplicar e continuar"
    Continuar,
}

impl App {
    /// O comando aberto está esperando o cálculo inteiro para fechar?
    pub fn confirmando(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.confirmando.is_some())
    }

    /// O Concluir da pessoa (botão, Enter e ✔ perto da alça).
    pub fn confirmar_sessao(&mut self) {
        self.confirmar(Depois::Concluir);
    }

    /// O "Aplicar e continuar" da pessoa.
    pub fn confirmar_e_continuar(&mut self) {
        self.confirmar(Depois::Continuar);
    }

    fn confirmar(&mut self, depois: Depois) {
        let Some(id) = self.session.as_ref().filter(|s| s.confirmando.is_none()).map(|s| s.id) else { return };
        let em_dia = !self.calculando() && !self.needs_recompute();
        if em_dia && self.falha_do_comando(id).is_some() {
            self.avisar_falha();
            return;
        }
        if em_dia && self.avisar_falta() {
            return;
        }
        if em_dia && (!self.tem_previa_leve(id) || self.leve_da_sessao().is_none()) {
            self.fechar_confirmado(depois);
            return;
        }
        if let Some(s) = self.session.as_mut() {
            s.confirmando = Some(depois);
        }
        // com `confirmando` ligado o pedido sai sem a marca de prévia leve
        self.request_recompute();
    }

    /// Chamado depois de receber os resultados do cálculo.
    pub(super) fn confirmacao_chegou(&mut self) {
        let Some((id, depois)) = self.session.as_ref().and_then(|s| s.confirmando.map(|d| (s.id, d))) else { return };
        if self.calculando() {
            return;
        }
        // o documento mudou depois do pedido (um campo gravado no mesmo quadro do clique)
        if self.needs_recompute() {
            self.request_recompute();
            return;
        }
        if let Some(s) = self.session.as_mut() {
            s.confirmando = None;
        }
        if self.falha_do_comando(id).is_some() {
            // o resultado inteiro fica na tela: a prévia leve não pode trocar o erro por um "ok"
            let doc = self.open.doc.clone();
            if let Some(s) = self.session.as_mut() {
                s.inteiro = Some(doc);
            }
            self.scene_dirty = true;
            self.avisar_falha();
        } else if !self.avisar_falta() {
            self.fechar_confirmado(depois);
        }
    }

    fn fechar_confirmado(&mut self, depois: Depois) {
        match depois {
            Depois::Concluir => self.conclude_session(),
            Depois::Continuar => crate::continuar::aplicar_e_continuar(self),
        }
        self.scene_dirty = true;
    }

    fn avisar_falha(&mut self) {
        self.toast(tr("O comando não fechou. Veja a mensagem no painel."), true);
    }

    /// ADR 0158: com uma entrada por escolher o comando não fecha; a mensagem diz qual é.
    fn avisar_falta(&mut self) -> bool {
        let (Some(m), _) = self.andamento_do_comando(&[]) else { return false };
        self.toast(m, true);
        true
    }

    /// O motivo que mantém o Concluir desligado e a linha do que fazer agora. `caixas` são as do painel.
    pub fn andamento_do_comando(&self, caixas: &[crate::fluxo_cmd::CaixaVista]) -> (Option<String>, String) {
        let Some(id) = self.session.as_ref().map(|s| s.id) else { return (None, String::new()) };
        let em_dia = !self.calculando() && !self.needs_recompute();
        let spec = crate::contrato::spec_do(&self.open.doc, id);
        let falha = self.falha_do_comando(id).filter(|_| em_dia);
        // aviso não basta: "escolha as faces, até lá nada é aplicado" também chega como aviso
        let valeu = em_dia && matches!(self.status_of(id), Some(Status::Ok));
        let s = crate::fluxo_cmd::Situacao { spec: spec.as_ref(), caixas, valeu, falha: falha.as_deref() };
        (crate::fluxo_cmd::impedimento(&s), crate::fluxo_cmd::agora(&s))
    }

    /// A mesma linha na faixa da vista, para quem olha a peça e não o painel.
    pub(super) fn linha_do_comando(&self, ctx: &egui::Context) -> String {
        let caixas = self.session.as_ref().map(|s| crate::campos::caixas(ctx, s.id.0)).unwrap_or_default();
        self.andamento_do_comando(&caixas).1
    }

    /// Desiste de esperar e volta à edição, com o painel e os valores como estavam.
    pub fn cancelar_confirmacao(&mut self) {
        if !self.confirmando() {
            return;
        }
        self.worker.cancelar();
        if let Some(s) = self.session.as_mut() {
            s.confirmando = None;
            s.inteiro = None;
        }
        self.request_recompute();
    }

    /// Mensagem do erro do próprio comando. Erro herdado de um comando de antes não segura o painel.
    pub(super) fn falha_do_comando(&self, id: Id) -> Option<String> {
        let Some(Status::Error(m)) = self.status_of(id) else { return None };
        let herdado = self.result.as_ref().is_some_and(|r| matches!(r.tipos_de_erro(&self.open.doc).get(&id), Some(fenkra_solidos::erro::ErrorKind::PaiFalhou { .. })));
        (!herdado).then(|| m.clone())
    }

    fn tem_previa_leve(&self, id: Id) -> bool {
        self.open.doc.feature(id).is_some_and(|f| fenkra_solidos::rosca_furo::modelada(&f.kind) || fenkra_solidos::previa_leve::cobre_no(&self.open.doc, f))
    }

    /// Comando que o cálculo deve rodar na versão leve: nenhum enquanto o Concluir espera, nem
    /// enquanto o resultado inteiro pedido (ou a falha dele) ainda vale para o documento.
    pub(super) fn leve_da_sessao(&self) -> Option<Id> {
        let s = self.session.as_ref()?;
        let inteiro = s.confirmando.is_some() || s.inteiro.as_ref().is_some_and(|d| geo_stale_from(&self.open.doc, d).is_none());
        (!inteiro).then_some(s.id)
    }

    /// Enquanto espera, o teclado não mexe em nada; o Esc volta à edição. O mouse é barrado pela
    /// janela de andamento, que é modal.
    pub(super) fn teclas_na_confirmacao(&mut self, ctx: &egui::Context) {
        if !self.confirmando() {
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.cancelar_confirmacao();
        }
        ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_))));
    }

    /// Janela de andamento do Concluir.
    pub(super) fn janela_de_confirmacao(&mut self, ctx: &egui::Context) {
        if !self.confirmando() {
            return;
        }
        let andamento = self.worker.progresso().filter(|p| p.1 > 0);
        let mut voltar = false;
        egui::Modal::new(egui::Id::new("fenkra_confirmando")).show(ctx, |ui| {
            ui.set_width(300.);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(tr("Calculando o comando…")).strong());
            });
            if let Some((feitos, total)) = andamento {
                ui.add(egui::ProgressBar::new(feitos as f32 / total as f32).desired_height(6.));
            }
            voltar = ui.button(tr("✖ Voltar à edição")).on_hover_text(tr("Esc")).clicked();
        });
        if voltar {
            self.cancelar_confirmacao();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    /// Abaixo da barra do comando: a correção do erro (B500) e as opções da prévia (B487).
    pub(super) fn opcoes_do_calculo(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.session.as_ref().map(|s| s.id) else { return };
        let Some(kind) = self.open.doc.feature(id).map(|f| f.kind.clone()) else { return };
        let correcoes = self.falha_do_comando(id).filter(|_| !self.calculando()).map(|m| crate::correcao::correcoes(&kind, &m)).unwrap_or_default();
        let mut aplicar = None;
        let problema: Vec<[f64; 3]> = correcoes.iter().flat_map(|c| c.arestas.iter().copied()).collect();
        if !problema.is_empty() {
            crate::caixa_selecao::publicar_problema(ui.ctx(), problema);
        }
        for c in correcoes {
            ui.horizontal_wrapped(|ui| {
                if ui.button(format!("💡 {}", c.rotulo)).clicked() {
                    aplicar = Some(c.novo);
                }
            });
        }
        if let (Some(novo), Some(f)) = (aplicar, self.open.doc.feature_mut(id)) {
            f.kind = novo;
        }
        let (mut atualizar, mut inteiro) = (false, false);
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.settings.previa_automatica, tr("Prévia automática")).on_hover_text(tr("Refaz a prévia a cada mudança de campo; desligada, só pelo botão"));
            if !self.settings.previa_automatica && !self.calculando() && self.needs_recompute() {
                atualizar = ui.button(tr("⟳ Atualizar prévia")).clicked();
            }
            if self.tem_previa_leve(id) && self.leve_da_sessao().is_some() {
                // a prévia leve só mostra a caixa do comando; parado, e se a peça calcula rápido, o resultado
                // de verdade entra sozinho no lugar dela
                let rapida = self.result.as_ref().is_some_and(|r| r.elapsed_ms < 400. && r.previas.iter().any(|x| x.feature == id));
                if rapida && self.settings.previa_automatica && !self.calculando() && !self.needs_recompute() {
                    const PARADO: std::time::Duration = std::time::Duration::from_millis(350);
                    let ha = self.polir.parado_ha();
                    if ha >= PARADO && !ui.input(|i| i.pointer.any_down()) {
                        inteiro = true;
                    } else {
                        ui.ctx().request_repaint_after(PARADO.saturating_sub(ha).max(std::time::Duration::from_millis(30)));
                    }
                }
                inteiro |= ui.button(tr("Ver resultado completo")).on_hover_text(tr("Calcula a peça pronta sem fechar o comando")).clicked();
            }
        });
        if inteiro {
            let doc = self.open.doc.clone();
            if let Some(s) = self.session.as_mut() {
                s.inteiro = Some(doc);
            }
        }
        if inteiro || atualizar {
            self.request_recompute();
        }
    }
}

/// Textos novos (inglês), somados à tabela de `i18n.rs`.
pub static TEXTOS: &[(&str, &str)] = &[
    ("Calculando o comando…", "Calculating the command…"),
    ("✖ Voltar à edição", "✖ Back to editing"),
    ("O comando não fechou. Veja a mensagem no painel.", "The command did not complete. See the message in the panel."),
    ("Prévia automática", "Automatic preview"),
    ("Refaz a prévia a cada mudança de campo; desligada, só pelo botão", "Rebuilds the preview on every field change; when off, only with the button"),
    ("⟳ Atualizar prévia", "⟳ Update preview"),
    ("Ver resultado completo", "Show full result"),
    ("Calcula a peça pronta sem fechar o comando", "Calculates the finished part without closing the command"),
];

#[cfg(test)]
mod testes {
    use super::super::desselecionar_testes::Cena;
    use super::*;
    use crate::pmi_nota_cmd::tests::SERIE;
    use fenkra_core::{EdgeMode, EdgeOp, Extent, Extrude, Shell};

    /// Bloco de 40 × 30 × 20: volume 24000.
    fn bloco() -> Document {
        let mut d = Document::new("bloco");
        let mut dados = fenkra_core::SketchData::default();
        dados.add_rect(&mut || d.alloc(), [-20., -15.], [20., 15.], false);
        let sk = d.add_feature(FeatureKind::Sketch(fenkra_core::Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: dados }));
        d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: fenkra_core::BoolOp::Add, extent: Extent::Blind("20".into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
        d
    }

    /// Filete na aresta de cima da frente (40 mm de comprimento).
    fn filete(raio: &str) -> FeatureKind {
        FeatureKind::Fillet(EdgeOp { value: raio.into(), edges: EdgeSel::Edges(vec![[0., -15., 20.]]), mode: EdgeMode::Constant, prop: Default::default(), keys: vec![], extra: Default::default() })
    }

    fn casca(e: &str) -> FeatureKind {
        FeatureKind::Shell(Shell { espessuras: vec![], faces: vec![[0., 0., 20.]], thickness: e.into(), outward: false, face_keys: vec![], closed: false, regras: vec![] })
    }

    fn esperar(c: &mut Cena) {
        for _ in 0..1000 {
            c.passo(vec![]);
            if c.app.gen_done >= c.app.gen_sent && !c.app.confirmando() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        c.passo(vec![]);
    }

    fn abrir(k: FeatureKind) -> (Cena, Id) {
        let mut c = Cena::nova();
        c.app.settings.previa_automatica = true;
        c.app.load_doc_pub(bloco(), None);
        c.app.request_recompute();
        esperar(&mut c);
        let antes = c.app.open.doc.clone();
        let id = c.app.open.doc.add_feature(k);
        c.app.push_undo_pub(antes.clone());
        c.app.start_session(id, true, Some(antes));
        c.app.request_recompute();
        esperar(&mut c);
        (c, id)
    }

    fn volume(c: &Cena) -> f64 {
        c.app.result.as_ref().map_or(0., |r| r.bodies.iter().map(|b| b.mass.volume).sum())
    }

    #[test]
    fn filete_que_nao_cabe_mantem_o_painel_e_a_correcao_conclui() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
        let (mut c, id) = abrir(filete("50"));
        c.app.confirmar_sessao();
        assert!(c.app.confirmando(), "o filete leve precisa do cálculo inteiro");
        esperar(&mut c);
        assert!(c.app.session.is_some(), "falhou: o painel continua aberto");
        assert!(c.app.falha_do_comando(id).is_some());
        assert!(matches!(c.app.open.doc.feature(id).map(|f| &f.kind), Some(FeatureKind::Fillet(o)) if o.value == "50"), "os valores ficam");
        assert!((volume(&c) - 24000.).abs() < 0.1, "nenhum corpo pela metade: {}", volume(&c));
        // um segundo Concluir nem pede cálculo
        let antes = c.app.gen_sent;
        c.app.confirmar_sessao();
        assert!(!c.app.confirmando() && c.app.session.is_some());
        assert_eq!(c.app.gen_sent, antes);
        // a correção da janela: raio no máximo que cabe
        let msg = c.app.falha_do_comando(id).unwrap();
        let novo = crate::correcao::correcoes(&filete("50"), &msg).remove(0).novo;
        let FeatureKind::Fillet(o) = &novo else { panic!() };
        let r: f64 = o.value.parse().unwrap();
        c.app.open.doc.feature_mut(id).unwrap().kind = novo.clone();
        esperar(&mut c);
        c.app.confirmar_sessao();
        esperar(&mut c);
        assert!(c.app.session.is_none(), "concluiu: {:?}", c.app.status_of(id));
        // o filete tira (1 - π/4) r² de área da seção, ao longo dos 40 mm; a caixa não muda
        let esperado = 24000. - (1. - std::f64::consts::FRAC_PI_4) * r * r * 40.;
        assert!((volume(&c) - esperado).abs() < 1., "{} != {esperado}", volume(&c));
        let (lo, hi) = caixa(&c);
        assert!((hi[0] - lo[0] - 40.).abs() < 0.05 && (hi[1] - lo[1] - 30.).abs() < 0.05 && (hi[2] - lo[2] - 20.).abs() < 0.05);
        let volta = Document::from_json(&c.app.open.doc.to_json()).unwrap();
        assert_eq!(volta.feature(id).map(|f| &f.kind), c.app.open.doc.feature(id).map(|f| &f.kind));
    }

    fn caixa(c: &Cena) -> ([f64; 3], [f64; 3]) {
        let p = &c.app.result.as_ref().unwrap().bodies[0].mesh.positions;
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for q in p.chunks_exact(3) {
            for i in 0..3 {
                lo[i] = lo[i].min(q[i] as f64);
                hi[i] = hi[i].max(q[i] as f64);
            }
        }
        (lo, hi)
    }

    #[test]
    fn filete_que_cabe_espera_e_fecha() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
        let (mut c, _) = abrir(filete("3"));
        c.app.confirmar_sessao();
        assert!(c.app.session.is_some(), "não fecha antes do resultado");
        esperar(&mut c);
        assert!(c.app.session.is_none());
        let esperado = 24000. - (1. - std::f64::consts::FRAC_PI_4) * 9. * 40.;
        assert!((volume(&c) - esperado).abs() < 1., "{}", volume(&c));
        c.app.undo();
        esperar(&mut c);
        assert!((volume(&c) - 24000.).abs() < 0.1, "desfazer tira o filete");
        c.app.redo();
        esperar(&mut c);
        assert!((volume(&c) - esperado).abs() < 1.);
    }

    #[test]
    fn voltar_a_edicao_no_meio_da_espera_mantem_o_comando() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
        let (mut c, id) = abrir(filete("3"));
        c.app.confirmar_sessao();
        c.app.cancelar_confirmacao();
        assert!(!c.app.confirmando());
        esperar(&mut c);
        assert!(c.app.session.as_ref().is_some_and(|s| s.id == id));
    }

    #[test]
    fn entrada_invalida_da_erro_antes_do_concluir() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
        for k in [casca("50"), filete("0")] {
            let (mut c, id) = abrir(k);
            assert!(c.app.falha_do_comando(id).is_some(), "a prévia leve já acusa: {:?}", c.app.status_of(id));
            c.app.confirmar_sessao();
            assert!(!c.app.confirmando() && c.app.session.is_some());
        }
    }

    /// ADR 0158: sem aresta ou face escolhida o comando não fecha e diz o que falta; a casca toda
    /// fechada não pede face; escolhida a aresta, o mesmo comando conclui.
    #[test]
    fn sem_a_entrada_o_concluir_nao_fecha_e_diz_o_que_falta() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
        let mut vazio = filete("3");
        if let FeatureKind::Fillet(o) = &mut vazio {
            o.edges = EdgeSel::Edges(vec![]);
        }
        let (mut c, id) = abrir(vazio);
        assert_eq!(c.app.andamento_do_comando(&[]).0.as_deref(), Some("Falta escolher: Arestas"));
        c.app.confirmar_sessao();
        esperar(&mut c);
        assert!(c.app.session.is_some(), "continua aberto");
        c.app.open.doc.feature_mut(id).unwrap().kind = filete("3");
        esperar(&mut c);
        assert_eq!(c.app.andamento_do_comando(&[]).0, None);
        c.app.confirmar_sessao();
        esperar(&mut c);
        assert!(c.app.session.is_none());
        // (1 - π/4) · 3² · 40 mm a menos
        let esperado = 24000. - (1. - std::f64::consts::FRAC_PI_4) * 9. * 40.;
        assert!((volume(&c) - esperado).abs() < 1., "{}", volume(&c));

        let FeatureKind::Shell(mut s) = casca("2") else { unreachable!() };
        s.faces.clear();
        assert!(crate::contrato::incompleto(crate::contrato::Alvo::Feature(&FeatureKind::Shell(s.clone()))));
        s.closed = true;
        assert!(!crate::contrato::incompleto(crate::contrato::Alvo::Feature(&FeatureKind::Shell(s))));
    }

    #[test]
    fn sem_previa_automatica_o_campo_nao_recalcula_e_o_concluir_calcula() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let _g = SERIE.lock().unwrap_or_else(|e| e.into_inner());
        let (mut c, id) = abrir(filete("3"));
        c.app.settings.previa_automatica = false;
        let antes = c.app.gen_sent;
        c.app.open.doc.feature_mut(id).unwrap().kind = filete("4");
        c.passo(vec![]);
        c.passo(vec![]);
        assert_eq!(c.app.gen_sent, antes, "só pelo botão");
        c.app.confirmar_sessao();
        esperar(&mut c);
        assert!(c.app.session.is_none());
        let esperado = 24000. - (1. - std::f64::consts::FRAC_PI_4) * 16. * 40.;
        assert!((volume(&c) - esperado).abs() < 1., "{}", volume(&c));
    }
}
