// SPDX-License-Identifier: LGPL-2.1-or-later
//! B611: o painel do corte 3D e a etiqueta da régua.

use crate::corte3d::{self, Corte3d};
use crate::corte3d_planos::{Plano, MAX_PLANOS};
use crate::i18n::tr;
use eframe::egui::{self, Pos2, RichText};
use fenkra_core::Id;
use glam::Vec3;

/// Textos dos planos a mais, conferidos no teste de tradução.
#[cfg(test)]
pub const TEXTOS_PLANOS: &[&str] = &[
    "Edita este plano. A seta dele fica mais forte no 3D.",
    "Mais um plano",
    "Corta também por outro plano, até três.",
    "Tirar este",
    "Quarto de corte",
    "Dois planos em pé pelo meio: tira só o canto virado para você.",
    "Só o canto entre os planos",
    "Tira apenas o que todos os planos cortam. Desligado, cada plano tira o seu lado.",
];

/// Escolha do plano em edição, mais um, tirar e quarto de corte.
fn planos(ui: &mut egui::Ui, c: &mut Corte3d, limites: (Vec3, Vec3), olho: Vec3) {
    let total = c.lista().len();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(tr("Plano")).strong());
        if total > 1 {
            for k in 0..total {
                if ui.selectable_label(c.ativo == k, (k + 1).to_string()).on_hover_text(tr("Edita este plano. A seta dele fica mais forte no 3D.")).clicked() {
                    c.ativo = k;
                }
            }
            if ui.button(tr("Tirar este")).clicked() {
                c.tirar(c.ativo);
            }
        }
        if total < MAX_PLANOS && ui.button(tr("Mais um plano")).on_hover_text(tr("Corta também por outro plano, até três.")).clicked() {
            c.mais_um();
        }
        if total == 1 && ui.button(tr("Quarto de corte")).on_hover_text(tr("Dois planos em pé pelo meio: tira só o canto virado para você.")).clicked() {
            c.quarto_de_corte(limites, olho);
        }
    });
    if c.lista().len() > 1 && ui.checkbox(&mut c.quarto, tr("Só o canto entre os planos")).on_hover_text(tr("Tira apenas o que todos os planos cortam. Desligado, cada plano tira o seu lado.")).changed() {
        c.pontos.clear();
    }
}

/// Etiqueta sobre o 3D: fundo do tema e texto legível.
pub fn etiqueta(pintor: &egui::Painter, em: Pos2, texto: &str) {
    let v = pintor.ctx().global_style().visuals.clone();
    let g = pintor.layout_no_wrap(texto.to_string(), egui::FontId::proportional(crate::acessibilidade::fonte_3d(12.)), v.text_color());
    let area = egui::Rect::from_min_size(em - egui::vec2(0., g.size().y / 2.), g.size()).expand2(egui::vec2(8., 4.));
    pintor.rect(area, 4., v.extreme_bg_color.gamma_multiply(0.95), egui::Stroke::new(1., v.selection.stroke.color), egui::StrokeKind::Outside);
    pintor.galley(area.min + egui::vec2(8., 4.), g, v.text_color());
}

/// Etiqueta que desce até não cobrir as que já estão em `ocupados`. `cor` troca a do texto (aprovado,
/// reprovado); sem ela, vale a do tema.
pub fn etiqueta_livre(pintor: &egui::Painter, em: Pos2, texto: &str, cor: Option<egui::Color32>, ocupados: &mut Vec<egui::Rect>) {
    let v = pintor.ctx().global_style().visuals.clone();
    let cor = cor.unwrap_or(v.text_color());
    let g = pintor.layout_no_wrap(texto.to_string(), egui::FontId::proportional(crate::acessibilidade::fonte_3d(12.)), cor);
    let tam = g.size() + egui::vec2(10., 4.);
    let mut area = egui::Rect::from_min_size(em, tam);
    for _ in 0..12 {
        match ocupados.iter().find(|o| o.intersects(area)) {
            Some(o) => area = egui::Rect::from_min_size(egui::pos2(em.x, o.bottom() + 2.), tam),
            None => break,
        }
    }
    ocupados.push(area);
    pintor.rect(area, 4., v.extreme_bg_color.gamma_multiply(0.92), egui::Stroke::new(1., v.widgets.noninteractive.bg_stroke.color), egui::StrokeKind::Outside);
    pintor.galley(area.min + egui::vec2(5., 2.), g, cor);
}

/// Devolve `true` quando a pessoa pede para guardar o ponto de vista.
pub fn painel(ui: &mut egui::Ui, c: &mut Corte3d, limites: (Vec3, Vec3), face: Option<(Vec3, Vec3)>, corpos: &[(Id, String)], olho: Vec3) -> bool {
    planos(ui, c, limites, olho);
    let antes = c.lista()[c.ativo.min(c.extras.len())];
    let mut p = antes;
    ui.horizontal_wrapped(|ui| {
        for (nome, n, dica) in [("XY", Vec3::Z, "Corte deitado: tira o que está acima."), ("XZ", Vec3::Y, "Corte em pé, de frente para o plano XZ."), ("YZ", Vec3::X, "Corte em pé, de lado, no plano YZ.")] {
            if ui.selectable_label(p.normal.abs_diff_eq(n, 1e-4), nome).on_hover_text(tr(dica)).clicked() {
                // a posição antiga não vale em outro eixo
                p = Plano { normal: n, pos: None, ..p };
            }
        }
        let b = ui.add_enabled(face.is_some(), egui::Button::new(tr("Pela face"))).on_hover_text(tr("Clique numa face plana da peça e depois aqui: o corte nasce nela.")).on_disabled_hover_text(tr("Clique primeiro numa face plana da peça."));
        if let (true, Some((ponto, n))) = (b.clicked(), face) {
            let n = n.normalize_or(Vec3::Z);
            p = Plano { normal: n, pos: Some(ponto.dot(n)), ..p };
        }
    });
    let (lo, hi) = corte3d::faixa(limites, p.normal);
    let mut pos = p.posicao(limites);
    ui.horizontal(|ui| {
        ui.label(tr("Posição"));
        let campo = ui.add(crate::ui_ext::dv(&mut pos).range(lo..=hi).speed((hi - lo) / 300.).suffix(" mm"));
        if campo.on_hover_text(tr("Onde o plano corta, em milímetros ao longo do eixo. Exemplo: 12 corta a 12 mm da origem.")).changed() {
            p.pos = Some(pos);
        }
    });
    ui.spacing_mut().slider_width = (crate::ui_ext::sobra(ui) - 16.).clamp(60., 220.);
    if ui.add(crate::ui_ext::slider(&mut pos, lo..=hi).show_value(false)).on_hover_text(tr("Arraste aqui, ou a seta no 3D.")).changed() {
        p.pos = Some(pos);
    }
    crate::inverter::botao(ui, &mut p.inverte);
    if p != antes {
        c.trocar(c.ativo, p);
    }
    ui.separator();
    if ui.checkbox(&mut c.medir, tr("Medir na face cortada")).on_hover_text(tr("Clique em dois pontos da face hachurada. O clique gruda nos cantos e no contorno.")).changed() {
        c.pontos.clear();
    }
    if c.medir {
        let texto = match c.pontos[..] {
            [] => tr("Clique no primeiro ponto.").to_string(),
            [_] => tr("Clique no segundo ponto.").to_string(),
            [a, b, ..] => crate::ui_ext::dec(format!("{}: {:.2} mm", tr("Distância"), a.distance(b))),
        };
        ui.add(egui::Label::new(texto).wrap());
    }
    if c.secoes.is_empty() {
        ui.add(egui::Label::new(RichText::new(tr("O plano não atravessa nenhum sólido: arraste-o para dentro da peça.")).weak()).wrap());
    } else {
        ui.add(egui::Label::new(crate::ui_ext::dec(format!("{}: {:.1} mm²", tr("Área cortada"), c.area()))).wrap());
    }
    if corpos.len() > 1 {
        egui::CollapsingHeader::new(tr("Peças que não cortam")).id_salt("corte3d_livres").default_open(!c.nao_cortam.is_empty()).show(ui, |ui| {
            for (id, nome) in corpos {
                let mut livre = c.nao_cortam.contains(id);
                if ui.add(egui::Checkbox::new(&mut livre, nome.as_str())).on_hover_text(tr("Fica inteira: parafusos, eixos e pinos costumam ficar assim.")).changed() {
                    if livre {
                        c.nao_cortam.push(*id);
                    } else {
                        c.nao_cortam.retain(|x| x != id);
                    }
                }
            }
        });
    }
    ui.separator();
    ui.button(tr("Guardar ponto de vista")).on_hover_text(tr("Guarda a câmera e o corte na lista de vistas (barra de espaço).")).clicked()
}
