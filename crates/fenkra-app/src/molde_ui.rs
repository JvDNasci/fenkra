// SPDX-License-Identifier: LGPL-2.1-or-later
//! B129: painel do comando Molde (cavidade e macho).
//!
//! O comando lê um corpo e grava dois, cada um no seu coletor, criados junto com ele. A análise que
//! ajuda a escolher a direção (mapa de saída, contra-saídas e linha de partição) é a do mapa de
//! inclinação, em `saida_faces`. A conta está em `fenkra_solidos::molde`.

use crate::editor::{check, expr, section};
use crate::i18n::tr;
use crate::previa::DemoPrevia;
use eframe::egui::{self, RichText};
use fenkra_core::molde::Molde;
use fenkra_core::*;
use std::collections::HashMap;

type Vars = HashMap<String, f64>;

/// Cria os coletores das duas metades e o comando. O coletor ativo continua sendo o da peça.
pub fn criar(doc: &mut Document, peca: Id) -> Id {
    let n = doc.features.iter().filter(|f| matches!(f.kind, FeatureKind::Molde(_))).count() + 1;
    let nome = |t: &str| if n == 1 { tr(t).to_string() } else { format!("{} {n}", tr(t)) };
    let cavidade = doc.add_collector(&nome("Cavidade"));
    let macho = doc.add_collector(&nome("Macho"));
    doc.active_collector = cavidade;
    let f = doc.add_feature(FeatureKind::Molde(Molde::novo(peca, macho)));
    doc.active_collector = peca;
    f
}

fn nota(ui: &mut egui::Ui, t: &str) {
    ui.label(RichText::new(tr(t)).weak().small());
}

pub fn painel(ui: &mut egui::Ui, doc: &Document, m: &mut Molde, vars: &Vars) {
    section(ui, "Peça");
    let corpos: Vec<(Id, String)> = doc.collectors.iter().filter(|c| c.id != m.macho).map(|c| (c.id, c.name.clone())).collect();
    crate::campo_unico::um_de(ui, "molde_peca", "Peça a moldar", &mut m.peca, &corpos);
    section(ui, "Abertura");
    for (e, t) in m.direcao.iter_mut().zip(["Direção X", "Direção Y", "Direção Z"]) {
        expr(ui, t, e, vars, "");
    }
    let mut invertida = m.direcao.iter().any(|e| fenkra_core::expr::sinal_negativo(e));
    if crate::inverter::botao(ui, &mut invertida) {
        m.direcao.iter_mut().for_each(|e| *e = fenkra_core::expr::negar(e));
    }
    nota(ui, "A cavidade fica do lado para onde a direção aponta. O mapa de inclinação mostra as contra-saídas de cada direção.");
    let mut manual = !m.altura.trim().is_empty();
    if check(ui, &mut manual, "digitar a altura da partição").changed() {
        m.altura = if manual { "0".into() } else { String::new() };
    }
    if manual {
        expr(ui, "Altura da partição", &mut m.altura, vars, "mm");
        nota(ui, "Medida da origem da peça, ao longo da direção.");
    } else {
        nota(ui, "A altura sai da silhueta da peça. Quando o contorno não é plano, o comando pede a altura.");
    }
    section(ui, "Material");
    expr(ui, "Contração do material", &mut m.contracao, vars, "%");
    nota(ui, "Quanto o plástico encolhe ao esfriar. Use o valor da ficha do material: ele muda com o tipo e o reforço.");
    section(ui, "Bloco");
    expr(ui, "Margem em volta", &mut m.margem, vars, "mm");
    expr(ui, "Bloco da cavidade", &mut m.acima, vars, "mm");
    expr(ui, "Bloco do macho", &mut m.abaixo, vars, "mm");
    section(ui, "Mostrar");
    if m.abertura.trim().is_empty() {
        m.abertura = "0".into();
    }
    expr(ui, "Afastar as metades", &mut m.abertura, vars, "mm");
    nota(ui, "Só muda a posição, para ver dentro. Deixe em 0 antes de exportar o molde fechado.");
}

/// Captura sem mouse: `FENKRA_DEMO_PREVIA=molde` (pote com paredes inclinadas, metades afastadas).
pub fn demo(nome: &str, doc: &mut Document) -> Option<DemoPrevia> {
    if nome != "molde" {
        return None;
    }
    let s = |t: &str| t.to_string();
    *doc = Document::new("Pote");
    let peca = doc.active_collector;
    let xy = PlaneRef::Origin(OriginPlane::XY);
    doc.add_feature(FeatureKind::Primitive(Primitive { kind: PrimKind::Cone, plane: xy, a: s("28"), b: s("32"), c: s("40"), d: s("0"), op: BoolOp::Add }));
    let piso = PlaneRef::Datum(doc.add_offset_plane(xy, "3"));
    doc.add_feature(FeatureKind::Primitive(Primitive { kind: PrimKind::Cone, plane: piso, a: s("25"), b: s("29"), c: s("40"), d: s("0"), op: BoolOp::Cut }));
    let cavidade = doc.add_collector(tr("Cavidade"));
    let macho = doc.add_collector(tr("Macho"));
    doc.active_collector = cavidade;
    Some(DemoPrevia::Comando(FeatureKind::Molde(Molde { abertura: s("90"), ..Molde::novo(peca, macho) })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn criar_faz_dois_coletores_e_deixa_a_peca_ativa() {
        let mut d = Document::new("t");
        let peca = d.active_collector;
        let f = criar(&mut d, peca);
        assert_eq!(d.active_collector, peca);
        let Some(FeatureKind::Molde(m)) = d.feature(f).map(|x| x.kind.clone()) else { panic!("sem molde") };
        let destino = d.feature(f).unwrap().target;
        assert_eq!(m.peca, peca);
        assert!(destino != peca && m.macho != peca && destino != m.macho);
        // o segundo molde não repete os nomes
        criar(&mut d, peca);
        let mut nomes: Vec<&str> = d.collectors.iter().map(|c| c.name.as_str()).collect();
        let n = nomes.len();
        nomes.sort();
        nomes.dedup();
        assert_eq!(nomes.len(), n);
    }

    #[test]
    fn demonstracao_calcula() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let mut d = Document::new("t");
        let Some(DemoPrevia::Comando(k)) = demo("molde", &mut d) else { panic!("sem demonstração") };
        let f = d.add_feature(k);
        let r = fenkra_solidos::recompute(&d);
        assert_eq!(r.status[&f], fenkra_solidos::Status::Ok);
        assert_eq!(r.bodies.len(), 3);
    }

    #[test]
    fn painel_desenha_com_a_altura_da_silhueta_e_digitada() {
        let ctx = egui::Context::default();
        let mut d = Document::new("t");
        let peca = d.active_collector;
        let f = criar(&mut d, peca);
        let Some(FeatureKind::Molde(mut m)) = d.feature(f).map(|x| x.kind.clone()) else { panic!("sem molde") };
        for altura in ["", "12"] {
            m.altura = altura.into();
            let mut saida = ctx.run_ui(egui::RawInput::default(), |ui| painel(ui, &d, &mut m, &HashMap::new()));
            saida.textures_delta.clear();
            assert_eq!(m.altura, altura, "desenhar não muda o comando");
        }
    }
}
