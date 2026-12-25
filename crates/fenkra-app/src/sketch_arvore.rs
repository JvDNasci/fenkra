// SPDX-License-Identifier: LGPL-2.1-or-later
//! B578: a subárvore do sketch, com Geometrias, Restrições e Domínios.
//!
//! Clicar numa curva a escolhe como um clique no 3D: com o sketch aberto ela entra na seleção dele; com
//! um comando aberto ela vai para o campo ativo; sem nada aberto ela acende no 3D. Um domínio se escolhe
//! pela linha dele e responde como se fosse um sketch: vira perfil da extrusão ou guia da varredura.

use crate::app::{App, Sel, TreeAction};
use crate::i18n::tr;
use crate::picking::Pick;
use crate::sketch_ui::Ent;
use eframe::egui::{self, RichText};
use fenkra_core::sketch::Kind;
use fenkra_core::sketch_dominio::tipo_curva;
use fenkra_core::{Document, Feature, FeatureKind, Id, SketchData};
use fenkra_solidos::RecomputeResult;

/// Linhas mostradas por grupo: um desenho importado com milhares de curvas não trava a árvore.
const LINHAS: usize = 400;

#[derive(Clone, Debug)]
pub enum Acao {
    /// escolher itens do sketch; o último campo soma à seleção (Ctrl)
    Escolher { sketch: Id, itens: Vec<Ent>, soma: bool },
    Agrupar { sketch: Id, curvas: Vec<Id> },
    /// curvas entram no domínio ou saem dele
    Mudar { dominio: Id, curvas: Vec<Id>, tirar: bool },
    Visivel(Id, bool),
    /// apaga curvas ou restrições do sketch, aberto ou fechado
    Excluir { sketch: Id, itens: Vec<Ent> },
}

fn dados(f: &Feature) -> Option<&SketchData> {
    match &f.kind {
        FeatureKind::Sketch(s) => Some(&s.data),
        _ => None,
    }
}

/// Curvas que a pessoa vê como geometria do sketch: os eixos dele ficam de fora.
fn curvas(sk: &SketchData) -> impl Iterator<Item = &fenkra_core::sketch::SkCurve> {
    sk.curves.iter().filter(|c| !sk.e_eixo(c.id))
}

/// O sketch tem o que mostrar na subárvore?
pub fn tem(f: &Feature) -> bool {
    dados(f).is_some_and(|s| curvas(s).next().is_some())
}

/// Nome da curva no idioma da interface; o nome dado pela pessoa fica como está.
pub fn nome(sk: &SketchData, id: Id) -> String {
    let n = sk.nome_curva(id);
    match sk.curve(id).filter(|_| sk.nome_proprio(id).is_none()) {
        Some(c) => {
            let t = tipo_curva(&c.geom);
            n.replacen(t, tr(t), 1)
        }
        None => n,
    }
}

fn icone_da_curva(g: &fenkra_core::sketch::Curve) -> &'static str {
    use fenkra_core::sketch::Curve::*;
    match g {
        Line { .. } => "sk_linha",
        Circle { .. } => "sk_circulo",
        Arc { .. } => "sk_arco3",
        Point { .. } => "sk_ponto",
        Spline { .. } => "sk_spline",
        Ellipse { .. } => "sk_elipse",
    }
}

fn icone_da_restricao(k: &Kind) -> &'static str {
    match k {
        Kind::Coincident(..) | Kind::PointOnCurve(..) => "r_coincidente",
        Kind::Horizontal(_) | Kind::HorizontalPts(..) => "r_horizontal",
        Kind::Vertical(_) | Kind::VerticalPts(..) => "r_vertical",
        Kind::Parallel(..) => "r_paralela",
        Kind::Colinear(..) => "r_colinear",
        Kind::Perpendicular(..) => "r_perpendicular",
        Kind::Equal(..) => "r_igual",
        Kind::Tangent(..) => "r_tangente",
        Kind::Concentric(..) => "r_concentrica",
        Kind::Midpoint(..) => "r_ponto_medio",
        Kind::Fixed(_) => "r_fixa",
        Kind::Symmetric(..) => "r_simetrica",
        Kind::Radius(..) => "cota_raio",
        Kind::Diameter(..) => "cota_diametro",
        Kind::Angle(..) | Kind::AngleSupp(..) | Kind::LineAngle(..) => "cota_angulo",
        Kind::DistanceX(..) => "cota_horizontal",
        Kind::DistanceY(..) => "cota_vertical",
        Kind::Distance(..) | Kind::Length(..) | Kind::PointLineDistance(..) => "sk_cota",
    }
}

/// Domínios de um sketch na lista de perfis de um comando.
pub fn opcoes_de_dominio(ui: &mut egui::Ui, f: &Feature, s: &mut Id) {
    for d in dados(f).into_iter().flat_map(|k| &k.dominios) {
        ui.selectable_value(s, d.id, format!("    {} · {}", f.name, d.nome));
    }
}

/// O domínio como um clique no 3D: uma guia só, com o id dele no lugar da curva.
pub fn pick_do_dominio(doc: &Document, r: Option<&RecomputeResult>, id: Id) -> Option<Pick> {
    let (sketch, d) = doc.dominio(id)?;
    Some(Pick::SkCurve { sketch, curve: id, at: meio(r, sketch, *d.curvas.first()?)? })
}

/// Ponto do meio da curva, no espaço da peça.
fn meio(r: Option<&RecomputeResult>, sketch: Id, curva: Id) -> Option<[f32; 3]> {
    let sk = r?.sketches.iter().find(|s| s.feature == sketch)?;
    let (_, _, p) = sk.ents.iter().find(|(c, ..)| *c == curva)?;
    p.get(p.len() / 2).copied()
}

/// O que se destaca de um sketch na cena, curva a curva.
pub struct Realce {
    pub acesas: Vec<Id>,
    pub ocultas: Vec<Id>,
}

impl Realce {
    pub fn novo(doc: &Document, sketch: Id, acesos: &std::collections::HashSet<Id>, ents: &[(Id, bool, Vec<[f32; 3]>)]) -> Self {
        let mut acesas: Vec<Id> = ents.iter().map(|e| e.0).filter(|c| acesos.contains(c)).collect();
        let mut ocultas = vec![];
        if let Some(s) = doc.dados_do_sketch(sketch).filter(|s| !s.dominios.is_empty()) {
            acesas.extend(s.dominios.iter().filter(|d| acesos.contains(&d.id)).flat_map(|d| d.curvas.iter().copied()));
            ocultas = ents.iter().map(|e| e.0).filter(|c| doc.curva_em_dominio_oculto(sketch, *c)).collect();
        }
        Self { acesas, ocultas }
    }
    /// Nada separa uma curva das outras: o sketch se desenha de uma vez.
    pub fn inteiro(&self) -> bool {
        self.acesas.is_empty() && self.ocultas.is_empty()
    }
}

/// Itens do sketch já escolhidos, no sketch aberto ou no 3D.
fn escolhidos(app: &App, sketch: Id) -> Vec<Ent> {
    if let Some(e) = app.sketch.as_ref().filter(|e| e.feature == sketch) {
        return e.sel.clone();
    }
    app.picks.iter().filter_map(|p| matches!(p, Pick::SkCurve { sketch: s, .. } if *s == sketch).then(|| if let Pick::SkCurve { curve, .. } = p { Ent::Cv(*curve) } else { unreachable!() })).collect()
}

fn so_curvas(sel: &[Ent]) -> Vec<Id> {
    sel.iter().filter_map(|e| if let Ent::Cv(c) = e { Some(*c) } else { None }).collect()
}

/// Uma linha de item: rótulo, ou o campo de texto quando está sendo renomeado.
fn rotulo(app: &App, ui: &mut egui::Ui, id: Id, texto: String, marcado: bool, fraco: bool, actions: &mut Vec<TreeAction>) -> Option<egui::Response> {
    if app.renaming() == Some(id) {
        app.row_label(ui, id, &texto, false, RichText::new(&texto), actions);
        return None;
    }
    let mut t = RichText::new(texto).small();
    if fraco {
        t = t.weak();
    }
    let r = ui.selectable_label(marcado, t);
    if r.hovered() {
        app.set_tree_hover(Some(id));
    }
    Some(r)
}

/// Clique com Ctrl soma, com Shift pega a faixa desde o último, sem tecla troca.
fn clique(ui: &egui::Ui, sketch: Id, ordem: &[Ent], i: usize, actions: &mut Vec<TreeAction>) {
    let (ctrl, shift) = ui.input(|x| (x.modifiers.command, x.modifiers.shift));
    let chave = egui::Id::unique(("ancora_sk", sketch.0));
    let de = ui.ctx().data(|m| m.get_temp::<usize>(chave)).filter(|a| shift && *a < ordem.len()).unwrap_or(i);
    if !shift {
        ui.ctx().data_mut(|m| m.insert_temp(chave, i));
    }
    let itens = ordem[de.min(i)..=de.max(i)].to_vec();
    actions.push(TreeAction::NoSketch(Acao::Escolher { sketch, itens, soma: ctrl }));
}

fn resto(ui: &mut egui::Ui, n: usize) {
    if n > LINHAS {
        crate::tree_ui::marca(ui);
        ui.label(RichText::new(format!("+ {} {}", n - LINHAS, tr("itens fora da lista"))).weak().small());
    }
}

/// Os três grupos, dentro da linha do sketch.
pub fn nos(app: &App, ui: &mut egui::Ui, f: &Feature, new_sel: &mut Option<Sel>, actions: &mut Vec<TreeAction>) {
    let Some(sk) = dados(f).filter(|_| tem(f)) else { return };
    let sel = escolhidos(app, f.id);
    let ordem: Vec<Ent> = curvas(sk).map(|c| Ent::Cv(c.id)).collect();
    // fechado: o sketch que guarda recursos já nasce aberto na árvore, e as curvas dele a tomariam
    let g = crate::tree_ui::grupo(ui, ("sk_geo", f.id.0), Some("sk_polilinha"), RichText::new(format!("{} ({})", tr("Geometrias"), ordem.len())).small(), crate::sketch_demo::sketch_fechado(&app.open.doc));
    g.corpo(ui, |ui| {
        for (i, c) in curvas(sk).take(LINHAS).enumerate() {
            crate::tree_ui::marca(ui);
            let r = ui
                .horizontal(|ui| {
                    crate::tree_ui::icone(ui, icone_da_curva(&c.geom));
                    rotulo(app, ui, c.id, nome(sk, c.id), sel.contains(&Ent::Cv(c.id)), c.construction, actions)
                })
                .inner;
            let Some(r) = r else { continue };
            if r.clicked() {
                clique(ui, f.id, &ordem, i, actions);
            }
            if r.double_clicked() {
                actions.push(TreeAction::EditSketch(f.id));
            }
            r.context_menu(|ui| {
                crate::acabamento_ui::menu(ui);
                menu_da_curva(ui, sk, f.id, c.id, &sel, actions)
            });
        }
        resto(ui, ordem.len());
    });
    if !sk.constraints.is_empty() {
        let ordem: Vec<Ent> = sk.constraints.iter().map(|c| Ent::Cs(c.id)).collect();
        let g = crate::tree_ui::grupo(ui, ("sk_rest", f.id.0), Some("r_perpendicular"), RichText::new(format!("{} ({})", tr("Restrições"), ordem.len())).small(), false);
        g.corpo(ui, |ui| {
            for (i, c) in sk.constraints.iter().take(LINHAS).enumerate() {
                crate::tree_ui::marca(ui);
                let texto = sk.nome_proprio(c.id).map_or_else(|| crate::sketch_conflito_ui::descreve(sk, c), str::to_string);
                let r = ui
                    .horizontal(|ui| {
                        crate::tree_ui::icone(ui, icone_da_restricao(&c.kind));
                        rotulo(app, ui, c.id, texto, sel.contains(&Ent::Cs(c.id)), c.reference, actions)
                    })
                    .inner;
                let Some(r) = r else { continue };
                if r.clicked() {
                    clique(ui, f.id, &ordem, i, actions);
                }
                if r.double_clicked() {
                    actions.push(TreeAction::EditSketch(f.id));
                }
                r.context_menu(|ui| {
                    if ui.button(tr("✎ Renomear   F2")).clicked() {
                        actions.push(TreeAction::StartRename(c.id));
                        ui.close();
                    }
                    botao_excluir(ui, f.id, Ent::Cs(c.id), &sel, actions);
                });
            }
            resto(ui, ordem.len());
        });
    }
    if sk.dominios.is_empty() {
        return;
    }
    let g = crate::tree_ui::grupo(ui, ("sk_dom", f.id.0), Some("sk_dominio"), RichText::new(format!("{} ({})", tr("Domínios"), sk.dominios.len())).small(), true);
    g.corpo(ui, |ui| {
        for d in &sk.dominios {
            crate::tree_ui::marca(ui);
            let r = ui
                .horizontal(|ui| {
                    if crate::app::eye_button(ui, d.oculto) {
                        actions.push(TreeAction::NoSketch(Acao::Visivel(d.id, d.oculto)));
                    }
                    crate::tree_ui::icone(ui, "sk_dominio");
                    let texto = RichText::new(format!("{} ({})", d.nome, d.curvas.len())).small();
                    let texto = if d.oculto { texto.italics().weak() } else { texto };
                    app.row_label(ui, d.id, &d.nome, app.sel == Sel::Feature(d.id), texto, actions)
                })
                .inner
                .on_hover_text(tr("Grupo de curvas do sketch. Escolha-o e chame Extrudar, ou clique nele com o campo de perfil ou de guia do comando esperando: só estas curvas entram."));
            if r.clicked() {
                // com o sketch aberto, a linha escolhe as curvas dele sem fechar o desenho
                if app.sketch.as_ref().is_some_and(|e| e.feature == f.id) {
                    actions.push(TreeAction::NoSketch(Acao::Escolher { sketch: f.id, itens: d.curvas.iter().map(|c| Ent::Cv(*c)).collect(), soma: ui.input(|i| i.modifiers.command) }));
                } else {
                    *new_sel = Some(Sel::Feature(d.id));
                }
            }
            r.context_menu(|ui| {
                ui.label(RichText::new(&d.nome).strong());
                if ui.button(tr("⬆ Extrudar só este domínio")).clicked() {
                    actions.push(TreeAction::Select(d.id, crate::app::Cmd::Extrude));
                    ui.close();
                }
                if ui.button(tr("✎ Renomear   F2")).clicked() {
                    actions.push(TreeAction::StartRename(d.id));
                    ui.close();
                }
                if ui.button(if d.oculto { tr("Mostrar   H") } else { tr("Ocultar   H") }).clicked() {
                    actions.push(TreeAction::NoSketch(Acao::Visivel(d.id, d.oculto)));
                    ui.close();
                }
                ui.separator();
                if ui.button(tr("Desfazer o grupo")).on_hover_text(tr("Apaga só o domínio; as curvas continuam no sketch.")).clicked() {
                    actions.push(TreeAction::Delete(d.id));
                    ui.close();
                }
            });
        }
    });
}

fn menu_da_curva(ui: &mut egui::Ui, sk: &SketchData, sketch: Id, curva: Id, sel: &[Ent], actions: &mut Vec<TreeAction>) {
    // o menu vale para a seleção quando a linha clicada faz parte dela
    let mut alvo = so_curvas(sel);
    if !alvo.contains(&curva) {
        alvo = vec![curva];
    }
    ui.label(RichText::new(if alvo.len() > 1 { format!("{} {}", alvo.len(), tr("curvas")) } else { nome(sk, curva) }).strong());
    if ui.button(tr("Agrupar como domínio")).on_hover_text(tr("As curvas escolhidas viram um grupo com nome, que os comandos usam no lugar do sketch inteiro. Ctrl e Shift escolhem várias.")).clicked() {
        actions.push(TreeAction::NoSketch(Acao::Agrupar { sketch, curvas: alvo.clone() }));
        ui.close();
    }
    for d in &sk.dominios {
        let dentro = alvo.iter().all(|c| d.curvas.contains(c));
        let texto = if dentro { tr("Tirar de") } else { tr("Pôr em") };
        if ui.button(format!("{texto} {}", d.nome)).clicked() {
            actions.push(TreeAction::NoSketch(Acao::Mudar { dominio: d.id, curvas: alvo.clone(), tirar: dentro }));
            ui.close();
        }
    }
    if ui.button(tr("✎ Renomear   F2")).clicked() {
        actions.push(TreeAction::StartRename(curva));
        ui.close();
    }
    botao_excluir(ui, sketch, Ent::Cv(curva), sel, actions);
}

/// Apaga o item clicado ou, se ele faz parte da seleção, a seleção do mesmo grupo.
fn botao_excluir(ui: &mut egui::Ui, sketch: Id, item: Ent, sel: &[Ent], actions: &mut Vec<TreeAction>) {
    if !ui.button(tr("✖  Excluir")).clicked() {
        return;
    }
    let mesmo_grupo = |e: &&Ent| std::mem::discriminant(*e) == std::mem::discriminant(&item);
    let itens = if sel.contains(&item) { sel.iter().filter(mesmo_grupo).copied().collect() } else { vec![item] };
    actions.push(TreeAction::NoSketch(Acao::Excluir { sketch, itens }));
    ui.close();
}

impl App {
    pub(crate) fn acao_no_sketch(&mut self, a: Acao) {
        match a {
            Acao::Escolher { sketch, itens, soma } => {
                if let Some(e) = self.sketch.as_mut().filter(|e| e.feature == sketch) {
                    if !soma {
                        e.sel.clear();
                    }
                    for i in itens {
                        match e.sel.iter().position(|x| *x == i) {
                            Some(k) if soma => {
                                e.sel.remove(k);
                            }
                            Some(_) => {}
                            None => e.sel.push(i),
                        }
                    }
                    return;
                }
                // sketch fechado: a restrição acende as curvas que ela prende
                let mut ids: Vec<Id> = vec![];
                if let Some(s) = self.open.doc.dados_do_sketch(sketch) {
                    for i in itens {
                        match i {
                            Ent::Cv(c) => ids.push(c),
                            Ent::Cs(c) => {
                                for r in s.constraints.iter().filter(|k| k.id == c).flat_map(|k| k.kind.refs()) {
                                    ids.extend(s.curves.iter().filter(|k| !s.e_eixo(k.id) && (k.id == r || SketchData::curve_points(&k.geom).contains(&r))).map(|k| k.id));
                                }
                            }
                            Ent::Pt(_) => {}
                        }
                    }
                }
                let novos: Vec<Pick> = ids.into_iter().filter_map(|c| Some(Pick::SkCurve { sketch, curve: c, at: meio(self.result.as_ref(), sketch, c)? })).collect();
                let mesma = |a: &Pick, b: &Pick| matches!((a, b), (Pick::SkCurve { curve: x, .. }, Pick::SkCurve { curve: y, .. }) if x == y);
                if !soma {
                    self.picks.clear();
                    if self.session.is_none() {
                        self.sel = Sel::None;
                    }
                    self.multi.borrow_mut().clear();
                }
                for p in novos {
                    match self.picks.iter().position(|x| mesma(x, &p)) {
                        Some(k) if soma => {
                            self.picks.remove(k);
                        }
                        Some(_) => {}
                        None => self.picks.push(p),
                    }
                }
            }
            Acao::Agrupar { sketch, curvas } => {
                if let Some(d) = self.open.doc.add_dominio(sketch, &curvas) {
                    if self.sketch.is_none() && self.session.is_none() {
                        self.picks.clear();
                        self.sel = Sel::Feature(d);
                    }
                    self.set_renaming(Some(d));
                }
            }
            Acao::Mudar { dominio, curvas, tirar } => {
                let dono = self.open.doc.sketch_dono(dominio);
                if let Some(s) = self.open.doc.dados_do_sketch_mut(dono) {
                    let curvas = s.com_eixos_da_elipse(&curvas);
                    if let Some(d) = s.dominio_mut(dominio) {
                        d.curvas.retain(|c| !curvas.contains(c));
                        if !tirar {
                            d.curvas.extend(curvas);
                        }
                    }
                }
            }
            Acao::Visivel(d, v) => {
                self.open.doc.dominio_visivel(d, v);
            }
            Acao::Excluir { sketch, itens } => {
                let vars = self.vars();
                let Some(s) = self.open.doc.dados_do_sketch_mut(sketch) else { return };
                crate::sketch_ui::delete_selection(s, &itens);
                // aberto, o estado mostrado é o do desenho sem o que saiu
                if let Some(e) = self.sketch.as_mut().filter(|e| e.feature == sketch) {
                    e.sel.retain(|x| !itens.contains(x));
                    e.report = s.solve(&vars, &[]);
                }
                let sumiu = |p: &Pick| matches!(p, Pick::SkCurve { sketch: k, curve, .. } if *k == sketch && itens.contains(&Ent::Cv(*curve)));
                self.picks.retain(|p| !sumiu(p));
            }
        }
        self.scene_dirty = true;
    }
}

#[cfg(test)]
#[path = "sketch_arvore_testes.rs"]
mod testes;
