// SPDX-License-Identifier: LGPL-2.1-or-later
//! B195: "Quanto este cálculo erra?". Roda no computador da pessoa os casos de resposta conhecida e mostra
//! o erro medido ao lado do limite aceito. Nenhum número vem gravado.

use crate::i18n::tr;
use crate::simulacao_ui::{fraco, n3};
use eframe::egui::{self, RichText};
use fenkra_simulacao::validacao::{Caso, Medido};
use fenkra_simulacao::{Controle, ErroSim};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

type Linha = Result<Medido, ErroSim>;

#[derive(Default)]
pub(crate) struct Conferencia {
    linhas: Vec<Option<Linha>>,
    rodando: Option<(Controle, Receiver<(usize, Linha)>)>,
    /// abre a seção sozinha uma vez (demonstração)
    pub abrir: bool,
}

impl Conferencia {
    pub fn iniciar(&mut self, ctx: &egui::Context) {
        if self.rodando.is_some() {
            return;
        }
        self.linhas = vec![None; Caso::TODOS.len()];
        let ctl = Controle::default();
        let (tx, rx) = channel();
        let (c, ctx) = (ctl.clone(), ctx.clone());
        std::thread::spawn(move || {
            for (i, caso) in Caso::TODOS.into_iter().enumerate() {
                let r = caso.rodar(&c);
                let fim = r == Err(ErroSim::Cancelado);
                if tx.send((i, r)).is_err() || fim {
                    return;
                }
                ctx.request_repaint();
            }
        });
        self.rodando = Some((ctl, rx));
    }

    /// Recolhe o que o fio terminou.
    fn recolher(&mut self) {
        let Some((_, rx)) = &self.rodando else { return };
        loop {
            match rx.try_recv() {
                Ok((i, r)) => {
                    if let Some(l) = self.linhas.get_mut(i) {
                        *l = Some(r);
                    }
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => break,
            }
        }
        self.rodando = None;
    }

    pub fn painel(&mut self, ui: &mut egui::Ui) {
        self.recolher();
        let abrir = std::mem::take(&mut self.abrir).then_some(true);
        egui::CollapsingHeader::new(tr("Quanto este cálculo erra?")).id_salt("sim_confere").open(abrir).show(ui, |ui| {
            fraco(ui, tr("Casos com resposta conhecida, resolvidos agora pelo mesmo cálculo da sua peça. O erro é a diferença para a conta à mão."));
            egui::Grid::new("sim_confere_t").num_columns(4).spacing([8., 2.]).striped(true).show(ui, |ui| {
                for t in ["Caso", "Conta à mão", "Calculado", "Erro"] {
                    fraco(ui, tr(t));
                }
                ui.end_row();
                for (i, c) in Caso::TODOS.into_iter().enumerate() {
                    ui.label(tr(c.nome())).on_hover_text(tr(c.conta()));
                    ui.label(format!("{} {}", n3(c.referencia()), c.unidade()));
                    match self.linhas.get(i).and_then(Option::as_ref) {
                        Some(Ok(m)) => {
                            ui.label(n3(m.calculado));
                            let cor = if m.aceito { crate::theme::st_ok() } else { crate::theme::st_err() };
                            ui.label(RichText::new(format!("{} {}", sinal(m.erro), if m.aceito { "✔" } else { "✖" })).color(cor)).on_hover_text(format!("{} ±{} %", tr("Limite aceito:"), n3(c.limite() * 100.)));
                        }
                        Some(Err(ErroSim::Cancelado)) => {
                            ui.label(tr("cancelado"));
                            ui.label("");
                        }
                        Some(Err(_)) => {
                            ui.label(RichText::new(tr("não terminou")).color(crate::theme::st_err()));
                            ui.label("");
                        }
                        None => {
                            ui.label(if self.rodando.is_some() { "…" } else { "—" });
                            ui.label("");
                        }
                    }
                    ui.end_row();
                }
            });
            if self.linhas.iter().flatten().any(|l| matches!(l, Ok(m) if !m.aceito) || matches!(l, Err(e) if *e != ErroSim::Cancelado)) {
                ui.label(RichText::new(tr("Um caso saiu do limite: não confie nos resultados deste computador e avise o projeto.")).small().color(crate::theme::st_err()));
            }
            fraco(ui, tr("Limite aceito: 1 % no deslocamento e na frequência, 2 % na tensão de viga, 3 % na flambagem e 0,5 % no calor; 5 % na tira que descola e no pico do furo, com elemento de até metade do raio. Na sua peça o erro pode ser maior: diminua o elemento e veja se a resposta muda."));
            ui.horizontal(|ui| match &self.rodando {
                Some((ctl, _)) => {
                    ui.spinner();
                    if ui.button(tr("Cancelar")).on_hover_text(tr("Para a conferência.")).clicked() {
                        ctl.cancelar();
                    }
                }
                None => {
                    if ui.button(tr("Conferir agora")).on_hover_text(tr("Resolve todos os casos. Você pode continuar trabalhando.")).clicked() {
                        let ctx = ui.ctx().clone();
                        self.iniciar(&ctx);
                    }
                }
            });
        });
    }
}

/// Erro em %, sempre com sinal: abaixo da conta à mão é contra a segurança.
fn sinal(e: f64) -> String {
    crate::app::loc(format!("{:+.2} %", e * 100.))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn erro_sai_com_sinal() {
        assert_eq!(sinal(-0.0056).replace(',', "."), "-0.56 %");
        assert_eq!(sinal(0.012).replace(',', "."), "+1.20 %");
    }

    /// A tabela enche na ordem e o fio encerra sozinho.
    #[test]
    fn conferencia_termina_com_todos_os_casos() {
        let ctx = egui::Context::default();
        let mut c = Conferencia::default();
        c.iniciar(&ctx);
        let t = std::time::Instant::now();
        while c.rodando.is_some() && t.elapsed().as_secs() < 600 {
            c.recolher();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(c.linhas.len() == Caso::TODOS.len() && c.linhas.iter().all(|l| matches!(l, Some(Ok(m)) if m.aceito)), "{:?}", c.linhas);
    }

    #[test]
    fn casos_tem_traducao() {
        for c in Caso::TODOS {
            assert!(crate::i18n::tem_traducao(c.nome()) && crate::i18n::tem_traducao(c.conta()), "{c:?}");
        }
    }
}
