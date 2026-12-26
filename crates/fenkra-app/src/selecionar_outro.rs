// SPDX-License-Identifier: LGPL-2.1-or-later
//! "Selecionar outro" em lista: o que está sob o ponto clicado, do mais próximo ao mais distante.
//! Passar o mouse numa linha realça o item na peça; clicar o escolhe, com as mesmas teclas do 3D. O
//! ciclo com Alt + roda (B95) continua igual e é o que vale com um comando aberto.

use crate::i18n::tr;
use crate::picking::{Filter, Pick};
use crate::render::Camera;
use eframe::egui::{self, Pos2, Rect, RichText};
use fenkra_core::Document;
use fenkra_solidos::RecomputeResult;

struct Lista {
    pos: Pos2,
    itens: Vec<Pick>,
    /// geração do cálculo em que os itens foram achados: depois de outro cálculo os índices mudam
    geracao: u64,
}

#[derive(Default)]
pub struct Outro {
    /// onde o botão direito foi apertado
    pub ponto: Option<Pos2>,
    pedido: bool,
    lista: Option<Lista>,
}

/// Aresta, vértice ou plano que o clique pegaria, seguido das faces empilhadas, sem repetir.
fn candidatos(direto: Option<Pick>, faces: Vec<Pick>) -> Vec<Pick> {
    direto.into_iter().filter(|p| !matches!(p, Pick::Face { .. }) || faces.is_empty()).chain(faces.iter().copied()).collect()
}

impl Outro {
    /// Abre a lista no próximo quadro, no ponto do botão direito.
    pub fn pedir(&mut self) {
        self.pedido = true;
    }

    /// Esc com a lista aberta só a fecha.
    pub fn esc(&mut self, ctx: &egui::Context) {
        if self.lista.is_some() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.lista = None;
        }
    }

    /// Desenha a lista, se aberta. Devolve o item clicado.
    pub fn mostrar(&mut self, ui: &egui::Ui, r: &RecomputeResult, doc: &Document, cam: &Camera, rect: Rect, f: &Filter, geracao: u64) -> Option<Pick> {
        self.demo(rect);
        let ctx = ui.ctx();
        let mut nova = false;
        if std::mem::take(&mut self.pedido) {
            if let Some(pos) = self.ponto.filter(|p| rect.contains(*p)) {
                let itens = candidatos(crate::picking::pick(r, doc, cam, rect, pos, f), crate::picking::pilha_de_faces(r, doc, cam, rect, pos, f));
                self.lista = (!itens.is_empty()).then_some(Lista { pos, itens, geracao });
                nova = true;
            }
        }
        let l = self.lista.as_ref()?;
        if l.geracao != geracao {
            self.lista = None;
            return None;
        }
        let (mut foco, mut escolhido) = (None, None);
        let area = egui::Area::new(egui::Id::unique("selecionar_outro")).order(egui::Order::Foreground).fixed_pos(l.pos + egui::vec2(14., 0.)).constrain_to(rect).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_max_width(320.);
                ui.label(RichText::new(tr("Sob o cursor, do mais próximo ao mais distante")).small().weak());
                egui::ScrollArea::vertical().max_height(260.).show(ui, |ui| {
                    for (k, p) in l.itens.iter().enumerate() {
                        let linha = ui.selectable_label(false, format!("{}  {}", k + 1, p.label(doc)));
                        if linha.hovered() {
                            foco = Some(*p);
                        }
                        if linha.clicked() {
                            escolhido = Some(*p);
                        }
                    }
                });
            });
        });
        if let Some(p) = foco {
            crate::picking::draw(&ui.painter_at(rect), r, cam, rect, &p, true);
        }
        let fora = !nova && ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|q| !area.response.rect.contains(q)));
        if fora || escolhido.is_some() {
            self.lista = None;
        }
        escolhido
    }

    /// `FENKRA_DEMO_OUTRO=1` abre a lista no meio da vista.
    fn demo(&mut self, rect: Rect) {
        static FEITO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if std::env::var("FENKRA_DEMO_OUTRO").is_ok() && crate::partida::quadros() > 60 && !FEITO.swap(true, std::sync::atomic::Ordering::Relaxed) {
            self.ponto = Some(rect.center());
            self.pedido = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fenkra_core::*;

    fn face(k: usize) -> Pick {
        Pick::Face { body: 0, face: k, owner: Id(1), point: [0.; 3], normal: [0., 0., 1.] }
    }

    #[test]
    fn a_aresta_vem_antes_das_faces_e_a_face_nao_se_repete() {
        let a = Pick::Edge { body: 0, edge: 2, mid: [0.; 3] };
        assert_eq!(candidatos(Some(a), vec![face(1), face(2)]), vec![a, face(1), face(2)]);
        assert_eq!(candidatos(Some(face(1)), vec![face(1), face(2)]), vec![face(1), face(2)]);
        assert_eq!(candidatos(None, vec![face(3)]), vec![face(3)]);
        assert!(candidatos(None, vec![]).is_empty());
    }

    /// Caixa 40 × 20 × 5 vista de cima: sob o centro há o topo e o fundo, nessa ordem.
    #[test]
    fn a_pilha_da_caixa_tem_topo_e_fundo() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let s = |x: &str| x.to_string();
        let mut d = Document::new("caixa");
        d.add_feature(FeatureKind::Primitive(Primitive { kind: PrimKind::Caixa, plane: PlaneRef::Origin(OriginPlane::XY), a: s("40"), b: s("20"), c: s("5"), d: s("0"), op: BoolOp::Add }));
        let r = fenkra_solidos::recompute(&d);
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let m = &r.bodies[0].mesh;
        let n = (m.positions.len() / 3) as f32;
        let centro = m.positions.chunks_exact(3).fold(glam::Vec3::ZERO, |a, p| a + glam::Vec3::from([p[0], p[1], p[2]])) / n;
        let mut cam = Camera { dist: 200., ..Default::default() };
        cam.look_along(glam::Vec3::Z, centro);
        let f = Filter { faces: true, edges: true, vertices: true, planes: false, hidden_env: false, exclude_sketch: None, fantasma: None, planos_origem: true, planos_ref: true };
        let c = candidatos(crate::picking::pick(&r, &d, &cam, rect, rect.center(), &f), crate::picking::pilha_de_faces(&r, &d, &cam, rect, rect.center(), &f));
        let z: Vec<f32> = c.iter().filter_map(|p| p.ponto_3d(Some(&r))).map(|p| p[2]).collect();
        assert_eq!(z.len(), 2);
        assert!((z[0] - z[1] - 5.).abs() < 1e-2, "{z:?}");
    }

    #[test]
    fn textos_com_traducao() {
        for t in ["Sob o cursor, do mais próximo ao mais distante", "Selecionar outro…"] {
            assert!(crate::i18n::tem_traducao(t), "{t}");
        }
    }
}
