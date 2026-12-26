// SPDX-License-Identifier: LGPL-2.1-or-later
//! Isolar na montagem: a lista do que fica à mostra é guardada no momento do pedido e não segue mais
//! a seleção. O resto some ou, se a pessoa preferir, continua na vista translúcido. É só exibição:
//! não entra no arquivo nem no desfazer.

use crate::app::App;
use crate::i18n::tr;
use eframe::egui::{self, RichText};
use fenkra_core::{Document, Id};
use fenkra_montagem::{Assembly, NodeKind};

/// Transparência (%) do que está fora do isolamento, com a opção de manter o resto à vista.
const RESTO: u8 = 80;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Isolamento {
    pecas: Vec<Id>,
    /// o resto aparece translúcido em vez de sumir
    pub translucido: bool,
}

/// O nó é um dos isolados ou está dentro de um deles?
pub(crate) fn dentro(a: &Assembly, id: Id, pecas: &[Id]) -> bool {
    let mut cur = Some(id);
    for _ in 0..64 {
        let Some(c) = cur else { return false };
        if pecas.contains(&c) {
            return true;
        }
        cur = a.node(c).and_then(|n| n.parent);
    }
    false
}

impl Isolamento {
    /// Trava o que fica à mostra: a seleção inteira, se a peça pedida faz parte dela, ou só a peça.
    pub fn isolar(&mut self, pedida: Id, selecao: &[Id]) {
        self.pecas = if selecao.contains(&pedida) { selecao.to_vec() } else { vec![pedida] };
    }

    pub fn sair(&mut self) {
        self.pecas.clear();
    }

    /// Há isolamento em vigor? Apagadas todas as peças isoladas, ele deixa de valer.
    pub fn ativo(&self, a: &Assembly) -> bool {
        self.pecas.iter().any(|p| a.node(*p).is_some())
    }

    /// Peças que estão fora do isolamento.
    fn resto(&self, a: &Assembly) -> Vec<Id> {
        if !self.ativo(a) {
            return vec![];
        }
        a.nodes.iter().filter(|n| !matches!(n.kind, NodeKind::Group) && !dentro(a, n.id, &self.pecas)).map(|n| n.id).collect()
    }

    /// Esconde o resto na cópia da montagem que vai para a vista.
    pub fn na_montagem(&self, a: &mut Assembly) {
        if self.translucido {
            return;
        }
        for id in self.resto(a) {
            if let Some(n) = a.node_mut(id) {
                n.visible = false;
            }
        }
    }

    /// Deixa o resto translúcido no documento da vista.
    pub fn na_vista(&self, a: &Assembly, vista: &mut Document) {
        if !self.translucido {
            return;
        }
        for id in self.resto(a) {
            vista.set_transparencia(id, RESTO);
        }
    }

    fn titulo(&self, a: &Assembly) -> String {
        let vivas: Vec<Id> = self.pecas.iter().copied().filter(|p| a.node(*p).is_some()).collect();
        match vivas[..] {
            [so] => format!("{} {}", tr("Isolado:"), a.name_of(so)),
            _ => format!("{} {} {}", tr("Isolado:"), vivas.len(), tr("componentes")),
        }
    }
}

/// Faixa no alto da vista, só enquanto há isolamento.
pub fn faixa(app: &mut App, ui: &mut egui::Ui, rect: egui::Rect) {
    if !app.in_asm() {
        return;
    }
    let Some(st) = app.asm.as_mut() else { return };
    if !st.isolar.ativo(&st.asm) {
        return;
    }
    // com subconjunto aberto no lugar, a faixa do contexto ocupa a primeira linha
    let y = if crate::asm_ui::nivel_ativo(st) > 0 { 76. } else { 34. };
    let titulo = st.isolar.titulo(&st.asm);
    let mut translucido = st.isolar.translucido;
    let mut sair = false;
    egui::Area::new(egui::Id::unique("asm_isolamento_barra")).order(egui::Order::Foreground).pivot(egui::Align2::CENTER_TOP).fixed_pos(rect.center_top() + egui::vec2(0., y)).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(titulo).strong()).on_hover_text(tr("Clicar em outra peça não muda o que está isolado."));
                ui.checkbox(&mut translucido, tr("Resto translúcido")).on_hover_text(tr("Mostra as outras peças ao fundo, quase transparentes, em vez de escondê-las."));
                sair = ui.button(tr("Sair do isolamento")).clicked();
            });
        });
    });
    if translucido != st.isolar.translucido {
        st.isolar.translucido = translucido;
        st.dirty = true;
    }
    if sair {
        st.isolar.sair();
        st.dirty = true;
    }
}

/// `FENKRA_DEMO_ISOLAR=1` isola a última peça da montagem de exemplo; `=translucido` mantém o resto
/// ao fundo.
pub fn demo(st: &mut crate::asm_ui::AsmState) {
    let Ok(v) = std::env::var("FENKRA_DEMO_ISOLAR") else { return };
    if let Some(id) = st.asm.nodes.iter().rev().find(|n| !matches!(n.kind, NodeKind::Group)).map(|n| n.id) {
        st.isolar.isolar(id, &[]);
        st.isolar.translucido = v == "translucido";
        st.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asm_ui::AsmState;
    use fenkra_montagem::Placement;

    /// Grupo com A e B, e C solta.
    fn montagem() -> (Assembly, Id, [Id; 3]) {
        let mut a = Assembly::new("m");
        let g = a.add_group("G", None);
        let peca = |a: &mut Assembly, n: &str, p| a.add_component(n, NodeKind::Part { path: "p.fkp".into() }, Placement::default(), p);
        let x = peca(&mut a, "A", Some(g));
        let y = peca(&mut a, "B", Some(g));
        let z = peca(&mut a, "C", None);
        (a, g, [x, y, z])
    }

    fn visiveis(i: &Isolamento, a: &Assembly) -> Vec<Id> {
        let mut m = a.clone();
        i.na_montagem(&mut m);
        m.nodes.iter().filter(|n| !matches!(n.kind, NodeKind::Group) && n.visible).map(|n| n.id).collect()
    }

    #[test]
    fn o_isolado_fica_travado_quando_a_selecao_muda() {
        let (a, _, [x, y, z]) = montagem();
        let mut st = AsmState::new(a, None);
        st.sel = Some(x);
        st.isolar.isolar(x, &[x]);
        assert_eq!(visiveis(&st.isolar, &st.asm), [x]);
        st.sel = Some(z);
        st.multi = vec![y, z];
        assert_eq!(visiveis(&st.isolar, &st.asm), [x], "clicar noutra peça não troca o isolado");
        st.isolar.sair();
        assert_eq!(visiveis(&st.isolar, &st.asm), [x, y, z]);
    }

    #[test]
    fn a_selecao_inteira_entra_so_quando_a_pedida_faz_parte_dela() {
        let (a, _, [x, y, z]) = montagem();
        let mut i = Isolamento::default();
        i.isolar(y, &[y, z]);
        assert_eq!(visiveis(&i, &a), [y, z]);
        i.isolar(x, &[y, z]);
        assert_eq!(visiveis(&i, &a), [x]);
    }

    #[test]
    fn isolar_o_grupo_mostra_as_pecas_dele() {
        let (a, g, [x, y, _]) = montagem();
        let mut i = Isolamento::default();
        i.isolar(g, &[]);
        assert_eq!(visiveis(&i, &a), [x, y]);
    }

    #[test]
    fn resto_translucido_continua_na_vista() {
        let (a, _, [x, y, z]) = montagem();
        let mut i = Isolamento { translucido: true, ..Default::default() };
        let mut d = Document::new("v");
        i.na_vista(&a, &mut d);
        assert_eq!(d.transparencia(y), None, "sem isolamento nada muda");
        i.isolar(x, &[]);
        assert_eq!(visiveis(&i, &a), [x, y, z]);
        i.na_vista(&a, &mut d);
        assert_eq!((d.transparencia(x), d.transparencia(y), d.transparencia(z)), (None, Some(RESTO), Some(RESTO)));
    }

    #[test]
    fn apagar_a_isolada_devolve_o_resto() {
        let (mut a, _, [x, y, z]) = montagem();
        let mut i = Isolamento::default();
        i.isolar(x, &[]);
        a.delete(x);
        assert!(!i.ativo(&a));
        assert_eq!(visiveis(&i, &a), [y, z]);
    }

    #[test]
    fn textos_com_traducao() {
        for t in ["Isolado:", "componentes", "Resto translúcido", "Sair do isolamento", "Clicar em outra peça não muda o que está isolado.", "Mostra as outras peças ao fundo, quase transparentes, em vez de escondê-las."] {
            assert!(crate::i18n::tem_traducao(t), "{t}");
        }
    }
}
