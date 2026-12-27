// SPDX-License-Identifier: LGPL-2.1-or-later
//! B102: "Variar por configuração", dentro do campo de valor da cota do esboço.
//!
//! O valor digitado vai para a configuração com o nome dado, em vez de trocar o valor base. A troca de
//! cota para parâmetro e a coluna na tabela são de `fenkra_core::config_cota`; aqui ficam o campo do
//! nome e a conferência de que o esboço ainda se resolve com o valor novo.

use crate::app::App;
use crate::i18n::tr;
use eframe::egui::{self, RichText};
use fenkra_core::{FeatureKind, Id};

pub const ABRE: &str = "Variar por configuração…";
const DICA_ABRE: &str = "Guarda este valor numa configuração da peça. O valor base da cota não muda.";
const NOME: &str = "Nome da configuração";
const CRIAR: &str = "Criar configuração";
const TROCAR: &str = "Guardar nesta configuração";
const NAO_FECHA: &str = "com esse valor o esboço não se resolve: confira a cota e as restrições";
const CRIADA: &str = "configuração criada e ativa";
const ATUALIZADA: &str = "configuração atualizada e ativa";

/// Campo do nome aberto para uma cota.
#[derive(Clone, PartialEq, Debug)]
pub struct ConfigDaCota {
    pub cota: Id,
    pub nome: String,
    pub(crate) focado: bool,
}

impl ConfigDaCota {
    pub fn nova(cota: Id) -> Self {
        ConfigDaCota { cota, nome: String::new(), focado: false }
    }
}

/// Linha do nome, sob o campo do valor. `nomes`: configurações que já existem. `ok`: o valor se calcula.
/// Devolve o nome quando a pessoa confirma.
pub fn campo(ui: &mut egui::Ui, aberto: &mut Option<ConfigDaCota>, cota: Id, nomes: &[String], ok: bool, enter: bool) -> Option<String> {
    let Some(c) = aberto.as_mut().filter(|c| c.cota == cota) else {
        if ui.add(egui::Button::new(RichText::new(tr(ABRE)).small()).frame(false)).on_hover_text(tr(DICA_ABRE)).clicked() {
            *aberto = Some(ConfigDaCota::nova(cota));
        }
        return None;
    };
    ui.label(RichText::new(tr(NOME)).small());
    let r = ui.add(egui::TextEdit::singleline(&mut c.nome).desired_width(120.));
    if !c.focado {
        r.request_focus();
        c.focado = true;
    }
    if !nomes.is_empty() {
        ui.horizontal_wrapped(|ui| {
            for n in nomes {
                if ui.selectable_label(c.nome.trim() == n, n).clicked() {
                    c.nome = n.clone();
                }
            }
        });
    }
    let nome = c.nome.trim().to_string();
    let existe = nomes.contains(&nome);
    let pronto = ok && !nome.is_empty();
    let clicou = ui.add_enabled(pronto, egui::Button::new(tr(if existe { TROCAR } else { CRIAR }))).on_hover_text(tr(DICA_ABRE)).on_disabled_hover_text(tr(fenkra_core::config_cota::SEM_NOME)).clicked();
    (pronto && (clicou || enter)).then_some(nome)
}

/// Grava o valor da cota na configuração e resolve o esboço com ela. Se não se resolve, nada muda.
pub fn aplicar(app: &mut App, sketch: Id, cota: Id, valor: &str, nome: &str) {
    let antes = app.open.doc.clone();
    let feito = match app.open.doc.configura_cota(sketch, cota, valor, nome) {
        Ok(f) => f,
        Err(m) => return app.toast(crate::i18n::tr_msg(&m).to_string(), true),
    };
    let mut vars = app.vars();
    match app.open.doc.efetivo().ok().and_then(|d| d.eval_params().ok()) {
        Some(v) => vars.extend(v),
        // peça ligada a outra: o parâmetro da cota basta para resolver o esboço
        None => {
            if let Ok(x) = fenkra_core::expr::eval_str(&feito.valor, &vars) {
                vars.insert(feito.parametro.clone(), x);
            }
        }
    }
    let r = match app.open.doc.feature_mut(sketch).map(|f| &mut f.kind) {
        Some(FeatureKind::Sketch(s)) => s.data.solve(&vars, &[]),
        _ => Default::default(),
    };
    if !r.converged {
        app.open.doc = antes;
        return app.toast(tr(NAO_FECHA).to_string(), true);
    }
    if let Some(e) = app.sketch.as_mut() {
        e.report = r;
    }
    app.toast(format!("{nome}: {} ({} = {})", tr(if feito.nova { CRIADA } else { ATUALIZADA }), feito.parametro, feito.valor), false);
}

#[cfg(test)]
pub const TEXTOS_USADOS: &[&str] = {
    use fenkra_core::config_cota as c;
    &[ABRE, DICA_ABRE, NOME, CRIAR, TROCAR, NAO_FECHA, CRIADA, ATUALIZADA, c::SEM_NOME, c::SEM_COTA, c::SO_MEDE, c::SEGUE_MEDIDA, c::NAO_CALCULA]
};

#[cfg(test)]
mod testes {
    /// Chapa de 80 × 40 × 10: na configuração, a largura cotada vira 120. O volume vai de 32000 a 48000, e
    /// sem configuração ativa volta ao valor base.
    #[test]
    fn a_configuracao_da_cota_muda_o_solido() {
        use fenkra_core::sketch::Kind;
        use fenkra_core::*;
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let mut n = 1000;
        let mut al = || {
            n += 1;
            Id(n)
        };
        let mut data = SketchData::default();
        let (p, l) = data.add_rect(&mut al, [0., 0.], [80., 40.], false);
        data.add_constraint(&mut al, Kind::Fixed(p[0]));
        let largura = data.add_constraint(&mut al, Kind::Length(l[0], "80".into()));
        data.add_constraint(&mut al, Kind::Length(l[1], "40".into()));
        let mut doc = Document::new("Teste");
        doc.reserve_ids(2000);
        let sketch = doc.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
        doc.add_feature(FeatureKind::Extrude(Extrude { sketch, op: BoolOp::Add, extent: Extent::Blind("10".into()), reverse: false, taper: "0".into(), thin: None, thin_side: 0, dir: None, ends: Default::default() }));
        let volume = |d: &Document| fenkra_solidos::recompute(d).bodies.iter().map(|b| b.mass.volume).sum::<f64>();
        doc.configura_cota(sketch, largura, "120", "Longa").unwrap();
        assert!((volume(&doc) - 48000.).abs() < 1e-3);
        doc.tabela.ativa.clear();
        assert!((volume(&doc) - 32000.).abs() < 1e-3);
    }

    #[test]
    fn textos_traduzidos() {
        for x in super::TEXTOS_USADOS {
            assert!(crate::i18n::tem_traducao(x), "{x}");
        }
    }
}
