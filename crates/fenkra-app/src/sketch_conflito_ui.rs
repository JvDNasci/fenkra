// SPDX-License-Identifier: LGPL-2.1-or-later
//! B617: a restrição nova não cabe. O cartão diz quais das que já existem repetem ou contrariam a nova
//! e deixa tirar uma delas, desfazer a nova ou guardá-la só como medida.
//!
//! Antes a cota de sobra virava referência com um aviso que não dizia o motivo, e a restrição de sobra
//! ficava no sketch em vermelho. Quem procura as que sobram é `SketchData::quem_sobra`.

use crate::i18n::tr;
use eframe::egui::{self, Pos2, Rect, RichText};
use fenkra_core::sketch::Constraint;
use fenkra_core::{Id, SketchData};
use std::collections::HashMap;

type Vars = HashMap<String, f64>;

/// Cartão aberto.
#[derive(Clone, Debug, PartialEq)]
pub struct Conflito {
    pub nova: Id,
    /// as que podem sair no lugar dela
    pub sobram: Vec<Id>,
    /// valor de antes, quando a nova é uma cota editada
    pub antigo: Option<String>,
    /// não há forma que cumpra todas; falso quando a nova só repete o que as outras já dizem
    pub contraria: bool,
    pos: Pos2,
    /// linha do cartão sob o mouse: realçada no desenho
    pub sob: Option<Id>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Acao {
    Tirar(Id),
    Referencia,
    Desfazer,
}

impl Conflito {
    /// `None` se a restrição cabe. A cota que o editor já rebaixou a referência conta como a que não coube.
    pub fn de(sk: &SketchData, nova: Id, antigo: Option<String>, vars: &Vars, pos: Pos2) -> Option<Self> {
        let mut g = sk.clone();
        let c = g.constraints.iter_mut().find(|c| c.id == nova)?;
        let rebaixada = std::mem::replace(&mut c.reference, false);
        if !rebaixada && !g.nao_cabe(nova, vars) {
            return None;
        }
        let contraria = !g.clone().solve(vars, &[]).converged;
        Some(Conflito { nova, sobram: g.quem_sobra(nova, vars), antigo, contraria, pos, sob: None })
    }

    /// Cumpre a escolha no sketch.
    pub fn aplicar(&self, sk: &mut SketchData, a: Acao) {
        match a {
            Acao::Tirar(id) => {
                sk.constraints.retain(|c| c.id != id);
                if let Some(c) = sk.constraints.iter_mut().find(|c| c.id == self.nova) {
                    c.reference = false;
                }
            }
            Acao::Referencia => {
                if let Some(c) = sk.constraints.iter_mut().find(|c| c.id == self.nova && c.kind.is_dimension()) {
                    c.reference = true;
                }
            }
            Acao::Desfazer => match &self.antigo {
                Some(t) => {
                    if let Some(v) = sk.constraints.iter_mut().find(|c| c.id == self.nova).and_then(|c| c.kind.value_mut()) {
                        *v = t.clone();
                    }
                }
                None => sk.constraints.retain(|c| c.id != self.nova),
            },
        }
    }

    /// Mostra o cartão perto de onde a restrição nasceu, dentro da vista.
    pub fn mostrar(&mut self, ctx: &egui::Context, vista: Rect, sk: &SketchData) -> Option<Acao> {
        let nova = sk.constraints.iter().find(|c| c.id == self.nova)?;
        let cota = nova.kind.is_dimension();
        let mut acao = None;
        self.sob = None;
        let area = egui::Area::new(egui::Id::unique("sk_conflito")).default_pos(self.pos + egui::vec2(18., 18.)).constrain_to(vista.shrink(8.)).order(egui::Order::Foreground);
        area.show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_max_width(320.);
                let titulo = match (self.antigo.is_some(), cota, self.contraria) {
                    (true, ..) => "Este valor não cabe",
                    (_, true, true) => "Esta cota contraria o que já está definido",
                    (_, true, false) => "Esta cota repete o que já está definido",
                    (_, false, true) => "Esta restrição contraria o que já está definido",
                    (_, false, false) => "Esta restrição repete o que já está definido",
                };
                ui.label(RichText::new(format!("⚠ {}", tr(titulo))).strong().color(ui.visuals().warn_fg_color));
                ui.label(descreve(sk, nova));
                ui.separator();
                if self.sobram.is_empty() {
                    ui.label(RichText::new(tr("Nenhuma troca de uma restrição só resolve.")).weak());
                } else {
                    ui.label(RichText::new(tr("Tire uma destas para a nova valer:")).weak().small());
                }
                for id in &self.sobram {
                    let Some(c) = sk.constraints.iter().find(|c| c.id == *id) else { continue };
                    let linha = ui.horizontal(|ui| {
                        if ui.button(tr("Remover")).on_hover_text(tr("Tira esta restrição e a nova passa a comandar.")).clicked() {
                            acao = Some(Acao::Tirar(*id));
                        }
                        ui.label(descreve(sk, c));
                    });
                    if linha.response.contains_pointer() {
                        self.sob = Some(*id);
                    }
                }
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if cota && ui.button(tr("Deixar como referência")).on_hover_text(tr("A cota nova só mede, entre parênteses, e não comanda a geometria.")).clicked() {
                        acao = Some(Acao::Referencia);
                    }
                    if ui.button(tr(if self.antigo.is_some() { "Voltar ao valor de antes" } else { "Desfazer a nova" })).clicked() {
                        acao = Some(Acao::Desfazer);
                    }
                });
            });
        });
        acao
    }
}

/// "Comprimento 80 · Linha.2": o que a restrição diz e de quem.
pub fn descreve(sk: &SketchData, c: &Constraint) -> String {
    let valor = c.kind.clone().value_mut().map(|v| format!(" {v}")).unwrap_or_default();
    let mut nomes: Vec<String> = vec![];
    for r in c.kind.refs() {
        let n = if sk.curve(r).is_some() {
            crate::sketch_arvore::nome(sk, r)
        } else {
            // o ponto se reconhece pela curva em que está
            let dona = sk.curves.iter().find(|k| SketchData::curve_points(&k.geom).contains(&r));
            dona.map_or(tr("Ponto").to_string(), |k| format!("{} {}", tr("ponta de"), crate::sketch_arvore::nome(sk, k.id)))
        };
        if !nomes.contains(&n) {
            nomes.push(n);
        }
    }
    format!("{}{valor} · {}", tr(c.kind.label()), nomes.join(", "))
}

#[cfg(test)]
pub const TEXTOS_USADOS: &[&str] = &[
    "Este valor não cabe", "Esta cota repete o que já está definido", "Esta cota contraria o que já está definido", "Esta restrição repete o que já está definido", "Esta restrição contraria o que já está definido", "Nenhuma troca de uma restrição só resolve.", "Tire uma destas para a nova valer:", "Remover", "Tira esta restrição e a nova passa a comandar.",
    "Deixar como referência", "A cota nova só mede, entre parênteses, e não comanda a geometria.", "Voltar ao valor de antes", "Desfazer a nova", "ponta de", "Ponto",
];
