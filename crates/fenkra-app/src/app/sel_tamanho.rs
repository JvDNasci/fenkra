// SPDX-License-Identifier: LGPL-2.1-or-later
//! Selecionar por tamanho e inverter a seleção. Valem para os corpos da peça e para os componentes da
//! montagem; com faces escolhidas na peça, inverter troca pelas outras faces dos mesmos corpos.

use super::*;
use crate::picking::Pick;
use fenkra_montagem::lod::Caixa;

/// Janela de selecionar por tamanho, aberta só enquanto se escolhe.
pub(crate) struct PorTamanho {
    aberta: bool,
    limite: f64,
    maiores: bool,
}

impl Default for PorTamanho {
    fn default() -> Self {
        PorTamanho { aberta: false, limite: 10., maiores: false }
    }
}

/// Maior lado da caixa envolvente, em mm.
fn maior_lado(c: &Caixa) -> f64 {
    (0..3).map(|k| (c.1[k] - c.0[k]) as f64).fold(0., f64::max)
}

/// Itens cujo maior lado vai até `limite` (ou a partir dele, com `maiores`). Um milésimo de folga
/// absorve o arredondamento da malha: 10 mm conta como 10.
fn por_tamanho(itens: &[(Id, f64)], limite: f64, maiores: bool) -> Vec<Id> {
    itens.iter().filter(|(_, t)| if maiores { *t >= limite - 1e-3 } else { *t <= limite + 1e-3 }).map(|(id, _)| *id).collect()
}

/// O que não estava escolhido.
fn os_outros(todos: &[(Id, f64)], escolhidos: &[Id]) -> Vec<Id> {
    todos.iter().map(|x| x.0).filter(|id| !escolhidos.contains(id)).collect()
}

/// As outras faces dos corpos que têm face escolhida.
fn outras_faces(r: &RecomputeResult, picks: &[Pick]) -> Vec<Pick> {
    let mut corpos: Vec<usize> = vec![];
    let mut escolhidas = vec![];
    for p in picks {
        if let Pick::Face { body, face, .. } = *p {
            escolhidas.push((body, face));
            if !corpos.contains(&body) {
                corpos.push(body);
            }
        }
    }
    let mut out = vec![];
    for body in corpos {
        let Some(m) = crate::picking::mesh_of(r, body) else { continue };
        for (face, f) in m.face_info.iter().enumerate().filter(|(j, _)| !escolhidas.contains(&(body, *j))) {
            let owner = match r.bodies.get(body) {
                Some(b) => b.face_owner.get(face).copied().unwrap_or(b.collector),
                None => r.surfaces.get(body.wrapping_sub(crate::picking::SURF_BASE)).map_or(Id(0), |s| s.id),
            };
            out.push(Pick::Face { body, face, owner, point: f.point.map(|v| v as f32), normal: f.dir.map(|v| v as f32) });
        }
    }
    out
}

impl App {
    /// Corpos visíveis (ou componentes, na montagem) com o maior lado de cada um.
    fn tamanhos(&self) -> Vec<(Id, f64)> {
        if let Some(st) = self.asm.as_ref().filter(|_| self.in_asm()) {
            let Some(v) = &st.view else { return vec![] };
            // na montagem a caixa é a da própria peça: girar o parafuso não muda o tamanho dele
            let caixa = |k: usize| st.instancias.iter().find(|i| i.corpo == k).map(|i| i.prototipo.caixa).or_else(|| st.caixas.get(k).copied());
            return v.bodies.iter().enumerate().filter(|(_, b)| st.view_doc.collectors.iter().any(|c| c.id == b.collector && c.visible)).filter_map(|(k, b)| Some((b.collector, maior_lado(&caixa(k)?)))).collect();
        }
        let Some(r) = &self.result else { return vec![] };
        r.bodies.iter().filter(|b| self.open.doc.collectors.iter().any(|c| c.id == b.collector && c.visible)).filter_map(|b| Some((b.collector, maior_lado(&fenkra_montagem::lod::caixa_de(&b.mesh)?)))).collect()
    }

    /// Deixa escolhidos só estes corpos ou componentes.
    fn escolher_corpos(&mut self, ids: Vec<Id>) {
        let n = ids.len();
        self.limpar_toda_selecao();
        if self.in_asm() {
            if let Some(st) = self.asm.as_mut() {
                st.escolher_pecas(ids);
            }
        } else {
            if let [so] = ids[..] {
                self.sel = Sel::Collector(so);
            }
            *self.multi.borrow_mut() = ids;
        }
        self.scene_dirty = true;
        self.toast(format!("{n} {}", tr("elemento(s) na seleção")), false);
    }

    pub(crate) fn inverter_selecao(&mut self) {
        let todos = self.tamanhos();
        if let Some(st) = self.asm.as_ref().filter(|_| self.in_asm()) {
            // um grupo escolhido vale pelas peças dele
            let alvos = crate::asm_selecao::alvos(st, &self.picks);
            let escolhidos: Vec<Id> = todos.iter().map(|x| x.0).filter(|id| crate::asm_isolar::dentro(&st.asm, *id, &alvos)).collect();
            return self.escolher_corpos(os_outros(&todos, &escolhidos));
        }
        if self.picks.iter().any(|p| matches!(p, Pick::Face { .. })) {
            let novas = self.result.as_ref().map(|r| outras_faces(r, &self.picks)).unwrap_or_default();
            let n = novas.len();
            self.limpar_toda_selecao();
            self.picks = novas;
            self.toast(format!("{n} {}", tr("elemento(s) na seleção")), false);
            return;
        }
        let mut escolhidos = self.multi.borrow().clone();
        escolhidos.extend(controle_visual::corpo_da_selecao(&self.open.doc, self.sel));
        if !todos.iter().any(|(id, _)| escolhidos.contains(id)) {
            self.toast(tr("Escolha antes um corpo ou uma face: inverter troca pelo que não está escolhido."), false);
            return;
        }
        self.escolher_corpos(os_outros(&todos, &escolhidos));
    }

    pub(crate) fn abrir_sel_tamanho(&mut self) {
        self.sel_tamanho.aberta = true;
    }

    /// Esc com a janela aberta só a fecha.
    pub(super) fn esc_sel_tamanho(&mut self, ctx: &egui::Context) {
        if self.sel_tamanho.aberta && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.sel_tamanho.aberta = false;
        }
    }

    pub(super) fn janela_sel_tamanho(&mut self, ctx: &egui::Context) {
        if !self.sel_tamanho.aberta {
            return;
        }
        if self.settings.bench == crate::settings::Bench::Desenho {
            self.sel_tamanho.aberta = false;
            return;
        }
        let itens = self.tamanhos();
        let mut aberta = true;
        let mut escolher = None;
        egui::Window::new(tr("Selecionar por tamanho")).collapsible(false).resizable(false).open(&mut aberta).show(ctx, |ui| {
            let s = &mut self.sel_tamanho;
            ui.horizontal(|ui| {
                ui.radio_value(&mut s.maiores, false, tr("Até"));
                ui.radio_value(&mut s.maiores, true, tr("A partir de"));
                ui.add(crate::ui_ext::dv(&mut s.limite).range(0.0..=1e6).speed(0.5).suffix(" mm").dica(tr("Maior lado da caixa que envolve a peça. Exemplo: até 10 mm pega os parafusos pequenos.")));
            });
            let achados = por_tamanho(&itens, s.limite, s.maiores);
            ui.label(RichText::new(format!("{} {} {}", achados.len(), tr("de"), itens.len())).weak());
            if ui.add_enabled(!achados.is_empty(), egui::Button::new(tr("Selecionar"))).clicked() {
                escolher = Some(achados);
            }
        });
        self.sel_tamanho.aberta = aberta && escolher.is_none();
        if let Some(ids) = escolher {
            self.escolher_corpos(ids);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tamanho_e_o_maior_lado_e_o_limite_entra_nos_dois_sentidos() {
        assert_eq!(maior_lado(&([0., -2., 1.], [3., 5., 2.])), 7.);
        let itens = [(Id(1), 4.), (Id(2), 10.0004), (Id(3), 25.)];
        assert_eq!(por_tamanho(&itens, 10., false), [Id(1), Id(2)]);
        assert_eq!(por_tamanho(&itens, 10., true), [Id(2), Id(3)]);
        assert!(por_tamanho(&itens, 1., false).is_empty());
    }

    #[test]
    fn inverter_duas_vezes_volta_ao_mesmo() {
        let itens = [(Id(1), 1.), (Id(2), 1.), (Id(3), 1.)];
        let um = os_outros(&itens, &[Id(2)]);
        assert_eq!(um, [Id(1), Id(3)]);
        assert_eq!(os_outros(&itens, &um), [Id(2)]);
    }

    /// A caixa tem 6 faces: com 2 escolhidas sobram 4.
    #[test]
    fn inverter_faces_fica_no_mesmo_corpo() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let s = |x: &str| x.to_string();
        let mut d = Document::new("caixa");
        d.add_feature(FeatureKind::Primitive(Primitive { kind: PrimKind::Caixa, plane: PlaneRef::Origin(OriginPlane::XY), a: s("40"), b: s("20"), c: s("5"), d: s("0"), op: BoolOp::Add }));
        let r = fenkra_solidos::recompute(&d);
        let f = |face: usize| Pick::Face { body: 0, face, owner: Id(0), point: [0.; 3], normal: [0., 0., 1.] };
        let faces: Vec<usize> = outras_faces(&r, &[f(1), f(4)]).iter().map(|p| if let Pick::Face { face, .. } = p { *face } else { 99 }).collect();
        assert_eq!(faces, [0, 2, 3, 5]);
        assert_eq!(maior_lado(&fenkra_montagem::lod::caixa_de(&r.bodies[0].mesh).unwrap()).round(), 40.);
    }

    #[test]
    fn textos_com_traducao() {
        for t in [
            "Seleção",
            "Selecionar",
            "Selecionar por tamanho",
            "Selecionar por tamanho…",
            "Inverter a seleção",
            "Até",
            "A partir de",
            "Maior lado da caixa que envolve a peça. Exemplo: até 10 mm pega os parafusos pequenos.",
            "Escolha antes um corpo ou uma face: inverter troca pelo que não está escolhido.",
        ] {
            assert!(crate::i18n::tem_traducao(t), "{t}");
        }
    }
}
