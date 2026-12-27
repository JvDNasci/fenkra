// SPDX-License-Identifier: LGPL-2.1-or-later
//! B154: painel da forma livre por polos. Grau, peso do polo escolhido, fileira que anda junto e
//! "Inserir polo", que acrescenta polos sem mudar a forma. O arraste no 3D mora em `sup_spline`.

use crate::i18n::tr;
use crate::sup_spline::{edicao, guardar};
use crate::ui_ext::dv;
use eframe::egui::{self, RichText};
use fenkra_core::polos::{self, ControleCurva, GradePolos, GRAU_MAX, PESO_MAX, PESO_MIN};
use fenkra_core::{Id, PointRef, RefKind};

/// Mais polos que isto numa direção já não se editam à mão.
const POLOS_MAX: usize = 24;

/// Grade nova: folha plana de 60 × 60 mm em volta da origem, com 4 × 4 polos.
pub fn grade_inicial() -> RefKind {
    let points = (0..4).flat_map(|i| (0..4).map(move |j| PointRef::Fixed([f64::from(i) * 20. - 30., f64::from(j) * 20. - 30., 0.]))).collect();
    RefKind::SurfPolos { points, grade: GradePolos { n: [4, 4], grau: [3, 3], pesos: vec![], nos: Default::default() } }
}

/// Caso de `FENKRA_DEMO_PREVIA=sup_polos`: a folha com os quatro polos do meio levantados e um pesado.
pub fn exemplo() -> RefKind {
    let mut k = grade_inicial();
    if let RefKind::SurfPolos { points, grade } = &mut k {
        for i in [5, 6, 9, 10] {
            if let PointRef::Fixed(p) = &mut points[i] {
                p[2] = 40.;
            }
        }
        polos::definir_peso(&mut grade.pesos, 16, 5, 4.);
    }
    k
}

/// Posições dos polos quando nenhum depende de outra referência.
fn soltos(points: &[PointRef]) -> Option<Vec<[f64; 3]>> {
    points
        .iter()
        .map(|p| match p {
            PointRef::Fixed(q) if *p != crate::slots::point() => Some(*q),
            _ => None,
        })
        .collect()
}

fn campo_grau(ui: &mut egui::Ui, rotulo: &str, grau: &mut usize, polos: usize) -> bool {
    let teto = GRAU_MAX.min(polos.saturating_sub(1)).max(1);
    let antes = *grau;
    let dica = tr("Grau 1 dá trechos retos, 2 parábolas e 3 a curva lisa de costume. Mudar o grau muda a forma.");
    ui.add(dv(grau).rotulo(tr(rotulo)).speed(0.05).range(1..=teto).padrao(3usize.min(teto) as f64).dica(dica));
    *grau != antes
}

fn campo_peso(ui: &mut egui::Ui, pesos: &mut Vec<f64>, n: usize, escolhido: Option<usize>) {
    let Some(i) = escolhido.filter(|i| *i < n) else {
        ui.label(RichText::new(tr("Clique num polo no 3D para arrastá-lo e mudar o peso.")).weak().small());
        return;
    };
    let mut w = polos::peso(pesos, i);
    ui.label(format!("{} {}", tr("Polo escolhido:"), i + 1));
    let dica = tr("Peso maior puxa a forma para perto do polo; 1 é o normal.");
    if ui.add(dv(&mut w).rotulo(tr("Peso")).speed(0.02).range(PESO_MIN..=PESO_MAX).padrao(1.).dica(dica)).changed() {
        polos::definir_peso(pesos, n, i, w.clamp(PESO_MIN, PESO_MAX));
    }
}

/// Botão que insere polos; desligado, diz por quê.
fn botao_inserir(ui: &mut egui::Ui, rotulo: &str, dica: &str, impede: Option<&str>) -> bool {
    let r = ui.add_enabled(impede.is_none(), egui::Button::new(tr(rotulo)));
    match impede {
        Some(m) => {
            r.on_disabled_hover_text(crate::i18n::tr_msg(&m).to_string());
            false
        }
        None => r.on_hover_text(tr(dica)).clicked(),
    }
}

const PRESO: &str = "Um polo segue outra referência: solte-o antes de inserir.";
const CHEIO: &str = "Esta direção já tem o máximo de polos.";

/// Grau, pesos e inserção na spline pelo polígono de controle.
pub fn curva(ui: &mut egui::Ui, id: Id, points: &mut Vec<PointRef>, fechada: bool, nurbs: &mut Option<ControleCurva>) {
    let mut proprio = nurbs.is_some();
    if ui.checkbox(&mut proprio, tr("grau e peso por polo")).on_hover_text(tr("Liga o controle completo da curva. Desligado, vale a curva de grau 3 com pesos iguais.")).changed() {
        *nurbs = proprio.then(|| ControleCurva { grau: 3usize.min(points.len().saturating_sub(1)).max(1), ..Default::default() });
    }
    let Some(c) = nurbs else { return };
    if campo_grau(ui, "Grau", &mut c.grau, points.len()) {
        c.nos.clear();
    }
    let mut e = edicao(ui.ctx(), id);
    campo_peso(ui, &mut c.pesos, points.len(), e.ponto);
    let posicoes = soltos(points);
    let impede = if fechada {
        Some("Abra a curva para inserir sem mudar a forma.")
    } else if posicoes.is_none() {
        Some(PRESO)
    } else if points.len() >= POLOS_MAX {
        Some(CHEIO)
    } else {
        None
    };
    if botao_inserir(ui, "Inserir polo", "Acrescenta um polo no trecho mais longo, sem mudar a curva.", impede) {
        match posicoes.ok_or_else(|| PRESO.to_string()).and_then(|p| polos::inserir_na_curva(&p, c)) {
            Ok((p, novo)) => {
                *points = p.into_iter().map(PointRef::Fixed).collect();
                *c = novo;
                e.ponto = None;
                guardar(ui.ctx(), id, e);
            }
            Err(m) => {
                ui.label(RichText::new(crate::i18n::tr_msg(&m).to_string()).color(crate::theme::st_warn()));
            }
        }
    }
}

/// Painel da superfície por polos.
pub fn superficie(ui: &mut egui::Ui, id: Id, points: &mut Vec<PointRef>, g: &mut GradePolos) {
    let mut e = edicao(ui.ctx(), id);
    ui.label(format!("{}: {} × {}", tr("Polos"), g.n[0], g.n[1]));
    for (d, rotulo) in ["Grau em u", "Grau em v"].into_iter().enumerate() {
        if campo_grau(ui, rotulo, &mut g.grau[d], g.n[d]) {
            g.nos[d].clear();
        }
    }
    ui.separator();
    campo_peso(ui, &mut g.pesos, points.len(), e.ponto);
    ui.label(tr("O arraste leva"));
    ui.horizontal_wrapped(|ui| {
        for (v, nome) in [(0, "só o polo"), (1, "a fileira em u"), (2, "a fileira em v")] {
            ui.selectable_value(&mut e.fileira, v, tr(nome));
        }
    });
    ui.separator();
    ui.label(RichText::new(tr("Inserir acrescenta uma fileira inteira e não muda a forma.")).weak().small());
    let posicoes = soltos(points);
    for (d, rotulo) in ["Inserir fileira em u", "Inserir fileira em v"].into_iter().enumerate() {
        let impede = if posicoes.is_none() {
            Some(PRESO)
        } else if g.n[d] >= POLOS_MAX {
            Some(CHEIO)
        } else {
            None
        };
        if botao_inserir(ui, rotulo, "Acrescenta uma fileira no trecho mais longo desta direção.", impede) {
            match soltos(points).ok_or_else(|| PRESO.to_string()).and_then(|p| polos::inserir_na_superficie(&p, g, d)) {
                Ok((p, novo)) => {
                    *points = p.into_iter().map(PointRef::Fixed).collect();
                    *g = novo;
                    e.ponto = None;
                }
                Err(m) => {
                    ui.label(RichText::new(crate::i18n::tr_msg(&m).to_string()).color(crate::theme::st_warn()));
                }
            }
        }
    }
    guardar(ui.ctx(), id, e);
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn painel_desenha_sem_mudar_a_forma() {
        let RefKind::SurfPolos { mut points, mut grade } = exemplo() else { panic!() };
        let antes = (points.clone(), grade.clone());
        let mut nurbs = Some(ControleCurva { grau: 2, pesos: vec![1., 3., 1.], nos: vec![] });
        let mut pts: Vec<PointRef> = [[0., 0., 0.], [10., 20., 0.], [20., 0., 0.]].map(PointRef::Fixed).to_vec();
        let ctx = egui::Context::default();
        let mut saida = ctx.run_ui(Default::default(), |ui| {
            superficie(ui, Id(1), &mut points, &mut grade);
            curva(ui, Id(2), &mut pts, false, &mut nurbs);
        });
        saida.textures_delta.clear();
        assert_eq!((points, grade), antes);
        assert_eq!(nurbs, Some(ControleCurva { grau: 2, pesos: vec![1., 3., 1.], nos: vec![] }));
    }

    #[test]
    fn polo_ligado_ou_vazio_impede_a_insercao() {
        assert!(soltos(&[PointRef::Fixed([1.; 3])]).is_some());
        assert!(soltos(&[PointRef::Ref(Id(3))]).is_none());
        assert!(soltos(&[crate::slots::point()]).is_none());
    }
}
