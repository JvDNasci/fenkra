// SPDX-License-Identifier: LGPL-2.1-or-later
//! Interface do coletor de membros (B490): subárvore com um nó por linha, soltar e incorporar por
//! arraste ou menu, destaque da linha no 3D e a multiedição de perfil. As regras moram em
//! `fenkra_solidos::st_coletor`.

use crate::app::{App, Sel, TreeAction};
use crate::i18n::tr;
use crate::render::Camera;
use eframe::egui::{self, RichText};
use fenkra_core::{CurveRef, Document, FeatureKind, Id, StructMember};
use fenkra_solidos::st_coletor::{self, Recusa};

/// Linha do coletor em arraste na árvore.
#[derive(Clone, Copy)]
pub struct DragLinha {
    pub membro: Id,
    pub item: usize,
}

#[derive(Clone, Debug)]
pub enum Acao {
    /// destacar a linha (comando, item de `paths`); com Ctrl soma
    Destacar(Id, usize, bool),
    Soltar(Id, usize),
    /// (origem, destino): o membro inteiro entra no coletor
    Incorporar(Id, Id),
    /// uma linha passa de um coletor para outro
    Mover(Id, usize, Id),
    EditarVarios(Vec<Id>),
}

/// Estado da interface (não vai para o arquivo).
#[derive(Default)]
pub struct Estado {
    /// linhas destacadas
    pub linhas: Vec<(Id, usize)>,
    /// contorno calculado para (linhas, documento)
    cache: Option<(Vec<(Id, usize)>, Document, Vec<Vec<[f64; 3]>>)>,
    /// janela de multiedição: membros e o perfil em escolha
    varios: Option<(Vec<Id>, StructMember)>,
}

fn membro(doc: &Document, id: Id) -> Option<&StructMember> {
    match doc.feature(id).map(|f| &f.kind) {
        Some(FeatureKind::StructMember(m)) => Some(m),
        _ => None,
    }
}

/// É um coletor: membro com duas linhas ou mais.
pub fn coletor(doc: &Document, id: Id) -> bool {
    st_coletor::itens_das_linhas(doc, id).len() >= 2
}

pub fn motivo(e: &Recusa) -> String {
    let d = e.detalhe();
    if d.is_empty() {
        tr(e.texto()).to_string()
    } else {
        format!("{} {d}", tr(e.texto()))
    }
}

/// Alvo de soltura: `sobre` é o comando da linha da árvore (`None` = nó do corpo). Sobre outro
/// membro, a linha passa para ele; sobre o resto, é solta.
pub fn alvo(ui: &egui::Ui, r: &egui::Response, doc: &Document, sobre: Option<Id>, actions: &mut Vec<TreeAction>) {
    let Some(p) = r.dnd_hover_payload::<DragLinha>() else { return };
    let destino = sobre.filter(|id| membro(doc, *id).is_some());
    if destino == Some(p.membro) {
        return;
    }
    ui.painter().rect_stroke(r.rect.expand(2.), 3., egui::Stroke::new(1.5, crate::theme::accent(ui.visuals())), egui::StrokeKind::Outside);
    if let Some(p) = r.dnd_release_payload::<DragLinha>() {
        let acao = match destino {
            Some(d) => Acao::Mover(p.membro, p.item, d),
            None => Acao::Soltar(p.membro, p.item),
        };
        actions.push(TreeAction::Coletor(acao));
    }
}

/// Um nó por linha, dentro da subárvore do coletor.
pub fn nos(app: &App, ui: &mut egui::Ui, doc: &Document, id: Id, actions: &mut Vec<TreeAction>) {
    let linhas = st_coletor::itens_das_linhas(doc, id);
    let Some(m) = membro(doc, id).filter(|_| linhas.len() >= 2) else { return };
    for (k, itens) in linhas.iter().enumerate() {
        let item = itens[0];
        let mut texto = format!("{} {} · {} {}", tr("Linha"), k + 1, m.family, m.designation);
        if let Some(CurveRef::Ref(r)) = m.paths.get(item) {
            texto.push_str(&format!(" · {}", doc.name_of(*r)));
        }
        crate::tree_ui::marca(ui);
        let marcada = app.coletor.linhas.contains(&(id, item));
        let r = ui.selectable_label(marcada, RichText::new(texto).small()).interact(egui::Sense::click_and_drag());
        r.dnd_set_drag_payload(DragLinha { membro: id, item });
        if r.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if r.clicked() {
            actions.push(TreeAction::Coletor(Acao::Destacar(id, item, ui.input(|i| i.modifiers.command))));
        }
        if r.double_clicked() {
            actions.push(TreeAction::EditSketch(id));
        }
        alvo(ui, &r, doc, Some(id), actions);
        // um membro arrastado para cima de uma linha entra no coletor
        crate::arvore_soltura_ui::ligar(ui, &r, doc, crate::arvore_soltura_ui::Alvo::Depois(id), actions);
        r.on_hover_text(tr("Clique para destacar no 3D; arraste para o nó do corpo para soltar.")).context_menu(|ui| {
            let b = ui.button(tr("Soltar membro")).on_hover_text(tr("A linha vira um membro independente, com os parâmetros atuais e os cantos como estão. Também dá para arrastar para fora, sobre o nó do corpo."));
            if b.clicked() {
                actions.push(TreeAction::Coletor(Acao::Soltar(id, item)));
                ui.close();
            }
        });
    }
}

/// Itens do menu de contexto da linha de um membro.
pub fn menu(ui: &mut egui::Ui, doc: &Document, id: Id, multi: &[Id], actions: &mut Vec<TreeAction>) {
    if membro(doc, id).is_none() {
        return;
    }
    let outros: Vec<Id> = doc.features.iter().filter(|f| f.id != id && matches!(f.kind, FeatureKind::StructMember(_))).map(|f| f.id).collect();
    if !outros.is_empty() {
        let dica = tr("O membro passa a ser uma linha do outro e herda a configuração dele. Também dá para arrastar para dentro de um coletor.");
        ui.menu_button(tr("Incorporar em"), |ui| {
            for o in outros {
                if ui.button(doc.name_of(o)).on_hover_text(dica).clicked() {
                    actions.push(TreeAction::Coletor(Acao::Incorporar(id, o)));
                    ui.close();
                }
            }
        });
    }
    let varios: Vec<Id> = multi.iter().copied().filter(|x| membro(doc, *x).is_some()).collect();
    if varios.len() >= 2 && varios.contains(&id) && ui.button(tr("Editar o perfil dos membros selecionados…")).clicked() {
        actions.push(TreeAction::Coletor(Acao::EditarVarios(varios)));
        ui.close();
    }
}

impl App {
    pub(crate) fn acao_coletor(&mut self, a: Acao) {
        if let Acao::Destacar(id, item, soma) = a {
            if !soma {
                self.coletor.linhas.clear();
                self.sel = Sel::None;
                self.multi.borrow_mut().clear();
                self.picks.clear();
            }
            match self.coletor.linhas.iter().position(|x| *x == (id, item)) {
                Some(i) => {
                    self.coletor.linhas.remove(i);
                }
                None => self.coletor.linhas.push((id, item)),
            }
            return;
        }
        if self.session.is_some() {
            self.toast(tr("Conclua o comando aberto primeiro"), true);
            return;
        }
        let antes = self.open.doc.clone();
        let d = &mut self.open.doc;
        let r = match a {
            Acao::Soltar(id, item) => st_coletor::soltar(d, id, item).map(|_| ()),
            Acao::Incorporar(origem, destino) => st_coletor::incorporar(d, origem, destino),
            Acao::Mover(id, item, destino) => {
                let origem = if coletor(d, id) { st_coletor::soltar(d, id, item) } else { Ok(id) };
                origem.and_then(|o| st_coletor::incorporar(d, o, destino))
            }
            Acao::EditarVarios(ids) => {
                if let Some(m) = ids.first().and_then(|x| membro(d, *x)) {
                    self.coletor.varios = Some((ids.clone(), m.clone()));
                }
                Ok(())
            }
            Acao::Destacar(..) => Ok(()),
        };
        match r {
            Ok(()) => {
                if self.open.doc != antes {
                    self.concluir_coletor();
                }
            }
            Err(e) => {
                self.open.doc = antes;
                self.toast(motivo(&e), true);
            }
        }
    }

    /// Cada operação do coletor é um passo próprio do desfazer.
    fn concluir_coletor(&mut self) {
        self.coletor.linhas.clear();
        self.sel = Sel::None;
        self.multi.borrow_mut().clear();
        self.novo_passo_de_desfazer();
        self.request_recompute();
        self.scene_dirty = true;
    }
}

/// Janela da multiedição.
pub fn janela(app: &mut App, ctx: &egui::Context) {
    let Some((ids, mut modelo)) = app.coletor.varios.take() else { return };
    let fams = crate::st_ui::families(&app.settings);
    let (mut aberta, mut aplicar) = (true, false);
    egui::Window::new(tr("Perfil de vários membros")).id(egui::Id::unique("st_varios")).open(&mut aberta).show(ctx, |ui| {
        ui.label(format!("{} {}", ids.len(), tr("membros selecionados")));
        crate::st_painel::seletor(ui, &fams, &mut modelo);
        aplicar = ui.button(tr("Aplicar a todos")).on_hover_text(tr("Troca família e medida de todos de uma vez; um único desfazer volta tudo.")).clicked();
    });
    if aplicar {
        if let Some(f) = fams.iter().find(|f| f.name == modelo.family) {
            let i = f.sizes.iter().position(|(n, _)| *n == modelo.designation).unwrap_or(0);
            if app.session.is_some() {
                app.toast(tr("Conclua o comando aberto primeiro"), true);
            } else if st_coletor::aplicar_perfil_em(&mut app.open.doc, &ids, f, i) > 0 {
                app.concluir_coletor();
            }
        }
    }
    if aberta && !aplicar {
        app.coletor.varios = Some((ids, modelo));
    }
}

/// Destaca no 3D as linhas escolhidas na subárvore. Qualquer outra seleção desfaz o destaque.
pub fn realce(app: &mut App, ui: &mut egui::Ui, rect: egui::Rect, cam: &Camera) {
    if app.coletor.linhas.is_empty() {
        app.coletor.cache = None;
        return;
    }
    let outra = !matches!(app.sel, Sel::None) || !app.multi.borrow().is_empty() || !app.picks.is_empty() || app.session.is_some();
    if outra || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.coletor.linhas.clear();
        return;
    }
    let vale = app.coletor.cache.as_ref().is_some_and(|c| c.0 == app.coletor.linhas && c.1 == app.open.doc);
    if !vale {
        let cont = st_coletor::contornos(&app.open.doc, &app.coletor.linhas);
        app.coletor.cache = Some((app.coletor.linhas.clone(), app.open.doc.clone(), cont));
    }
    let traco = egui::Stroke::new(2.5, crate::theme::accent(ui.visuals()));
    let painter = ui.painter_at(rect);
    for linha in app.coletor.cache.iter().flat_map(|c| &c.2) {
        let tela: Vec<egui::Pos2> = linha.iter().filter_map(|p| cam.project(rect, glam::Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32))).collect();
        painter.add(egui::Shape::line(tela, traco));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::historico::Historico;
    use fenkra_core::{CornerMode, PointRef, RefKind, SectionKind};
    use fenkra_solidos::structural;

    fn quatro() -> (Document, Id) {
        let mut d = Document::new("t");
        let s = |x: &str| x.to_string();
        let paths = (0..4)
            .map(|i| {
                let x = i as f64 * 200.;
                CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed([x, 0., 0.]), b: PointRef::Fixed([x, 0., 500.]), start: s("0"), end: s("0") }))
            })
            .collect();
        let m = StructMember {
            paths,
            family: s("Tubo quadrado"),
            designation: s("40x3"),
            kind: SectionKind::TuboQuadrado,
            dims: vec![s("40"), s("3")],
            anchor: 0,
            angle: s("0"),
            off_x: s("0"),
            off_y: s("0"),
            ext1: s("0"),
            ext2: s("0"),
            corner: CornerMode::MeiaEsquadria,
            gap: s("0"),
            joints: vec![],
            material: String::new(),
            mirror: false,
            tube_bend: None,
            fit: Default::default(),
        };
        let f = d.add_feature(FeatureKind::StructMember(m));
        (d, f)
    }

    #[test]
    fn cada_passo_volta_no_desfazer() {
        let (mut d, f) = quatro();
        let mut h = Historico::new(0);
        let mut estados = vec![d.clone()];
        let fams = structural::builtin();
        let ret = fams.iter().find(|x| x.kind == SectionKind::TuboRetangular).unwrap();
        // grupo, soltar, incorporar, multiedição
        let antes = d.clone();
        assert_eq!(st_coletor::aplicar_perfil_em(&mut d, &[f], ret, 0), 1);
        h.registrar(antes, &d);
        estados.push(d.clone());
        let antes = d.clone();
        let solto = st_coletor::soltar(&mut d, f, 1).unwrap();
        h.registrar(antes, &d);
        estados.push(d.clone());
        let antes = d.clone();
        let outro = st_coletor::soltar(&mut d, f, 0).unwrap();
        h.registrar(antes, &d);
        estados.push(d.clone());
        let antes = d.clone();
        st_coletor::incorporar(&mut d, solto, f).unwrap();
        h.registrar(antes, &d);
        estados.push(d.clone());
        let antes = d.clone();
        assert_eq!(st_coletor::aplicar_perfil_em(&mut d, &[f, outro], ret, 1), 2);
        h.registrar(antes, &d);
        assert!(membro(&d, outro).unwrap().designation == ret.sizes[1].0);
        for esperado in estados.iter().rev() {
            let (volta, _) = h.desfazer(d).unwrap();
            d = volta;
            assert!(d == *esperado);
        }
        assert!(!h.pode_desfazer());
    }

    #[test]
    fn textos_novos_tem_traducao() {
        for (pt, _) in crate::textos_coletor::TEXTOS {
            assert!(crate::i18n::tem_traducao(pt), "{pt}");
        }
        for e in [Recusa::NaoEMembro, Recusa::LinhaUnica, Recusa::LinhaNaoExiste, Recusa::OutroCorpo, Recusa::Ordem(String::new()), Recusa::Guia(String::new())] {
            assert!(crate::i18n::tem_traducao(e.texto()), "{}", e.texto());
        }
    }
}
