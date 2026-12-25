// SPDX-License-Identifier: LGPL-2.1-or-later
//! B493: escolher na extrusão quais regiões do esboço usar. A lista fica no painel; passar o mouse
//! (na lista ou no 3D) realça a região, e o clique liga e desliga.

use crate::app::{fmt, App};
use crate::estilo::{self, Entidade, Estado};
use crate::i18n::tr;
use crate::render::Camera;
use eframe::egui::{self, Pos2, Rect, Stroke};
use fenkra_core::{Document, FeatureKind, Id, RegiaoEsboco};
use fenkra_solidos::regioes_esboco::RegiaoViz;
use fenkra_solidos::RecomputeResult;
use glam::Vec3;
use std::sync::Arc;

/// Regiões do esboço da extrusão aberta, para o painel (que não vê o resultado do cálculo).
#[derive(Clone)]
struct Dados {
    sketch: Id,
    regioes: Arc<Vec<RegiaoViz>>,
    /// base do plano do esboço: origem, X e Y
    base: [Vec3; 3],
}

fn chave() -> egui::Id {
    egui::Id::new("regioes_da_extrusao")
}

fn chave_mouse() -> egui::Id {
    egui::Id::new("regiao_sob_o_mouse")
}

fn dados(r: &RecomputeResult, sketch: Id) -> Option<Dados> {
    let s = r.perfil(sketch).filter(|s| s.regioes.len() >= 2)?;
    let v = |p: [f64; 3]| Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32);
    let y = fenkra_kernel::cross(s.frame.normal, s.frame.x);
    Some(Dados { sketch, regioes: Arc::new(s.regioes.clone()), base: [v(s.frame.origin), v(s.frame.x), v(y)] })
}

/// Comando aberto que escolhe regiões: extrusão (sem texto) ou revolução.
fn comando_aberto(app: &App) -> Option<(Id, Id, &[RegiaoEsboco])> {
    let id = app.session.as_ref()?.id;
    match &app.open.doc.feature(id)?.kind {
        FeatureKind::Extrude(e) if e.ends.texto.is_none() => Some((id, e.sketch, &e.ends.regioes)),
        FeatureKind::Revolve(r) => Some((id, r.sketch, &r.regioes)),
        _ => None,
    }
}

fn no_triangulo(t: &[[f32; 3]], p: Vec3) -> bool {
    let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(t[i]));
    let n = (b - a).cross(c - a);
    [(a, b), (b, c), (c, a)].iter().all(|(u, v)| (*v - *u).cross(p - *u).dot(n) >= -1e-6 * n.length_squared())
}

/// Qual região da lista corresponde à escolha gravada.
fn indice(d: &Dados, e: &RegiaoEsboco) -> Option<usize> {
    let p = d.base[0] + d.base[1] * e.ponto[0] as f32 + d.base[2] * e.ponto[1] as f32;
    let contem = |i: &usize| d.regioes[*i].triangulos.chunks_exact(3).any(|t| no_triangulo(t, p));
    if e.curvas.is_empty() {
        return (0..d.regioes.len()).find(contem);
    }
    // a mesma regra do cálculo: o que o painel marca é o que vira sólido
    let lista: Vec<(&RegiaoEsboco, &[Vec<Id>])> = d.regioes.iter().map(|r| (&r.id, r.contornos.as_slice())).collect();
    let iguais = fenkra_solidos::regioes_esboco::candidatas(&lista, e);
    let longe = |i: &usize| {
        let q = d.regioes[*i].id.ponto;
        (q[0] - e.ponto[0]).powi(2) + (q[1] - e.ponto[1]).powi(2)
    };
    iguais.iter().copied().find(contem).or_else(|| iguais.iter().copied().min_by(|a, b| longe(a).total_cmp(&longe(b))))
}

fn marcadas(d: &Dados, escolhas: &[RegiaoEsboco]) -> Vec<usize> {
    escolhas.iter().filter_map(|r| indice(d, r)).collect()
}

/// Liga ou desliga a região `i`; escolha perdida sai da lista junto.
fn alternar(d: &Dados, escolhas: &mut Vec<RegiaoEsboco>, i: usize) {
    let mut m = marcadas(d, escolhas);
    match m.iter().position(|x| *x == i) {
        Some(k) => {
            m.remove(k);
        }
        None => m.push(i),
    }
    m.sort_unstable();
    m.dedup();
    *escolhas = m.into_iter().map(|k| d.regioes[k].id.clone()).collect();
}

/// Trecho do painel da extrusão e da revolução. Só aparece quando o esboço tem o que escolher.
pub fn secao(ui: &mut egui::Ui, sketch: Id, escolhas: &mut Vec<RegiaoEsboco>) {
    let Some(d) = ui.data(|m| m.get_temp::<Dados>(chave())).filter(|d| d.sketch == sketch) else { return };
    crate::editor::section(ui, "Regiões");
    let m = marcadas(&d, escolhas);
    let dica = tr("Cada região é um pedaço fechado do sketch. Passe o mouse para ver qual é; marque as que viram sólido. Também vale clicar nela no 3D. Exemplo: marque só a parte comum de um círculo com um retângulo.");
    for (i, r) in d.regioes.iter().enumerate() {
        let mut on = m.contains(&i);
        let resp = ui.checkbox(&mut on, format!("{} {} · {} mm²", tr("Região"), i + 1, fmt(r.area))).on_hover_text(dica);
        if resp.hovered() {
            ui.data_mut(|x| x.insert_temp(chave_mouse(), (i, ui.ctx().cumulative_frame_nr())));
        }
        if resp.changed() {
            alternar(&d, escolhas, i);
        }
    }
    if escolhas.is_empty() {
        ui.label(egui::RichText::new(tr("Nenhuma marcada: vale o perfil inteiro.")).weak().small());
    } else if ui.button(tr("Usar o perfil inteiro")).clicked() {
        escolhas.clear();
    }
}

/// Região sob o ponteiro no 3D (a mais perto da câmera).
pub fn regiao_sob(app: &App, cam: &Camera, rect: Rect, pos: Pos2) -> Option<(Id, usize)> {
    let (id, sketch, _) = comando_aberto(app)?;
    let d = dados(app.result.as_ref()?, sketch)?;
    let (o, dir) = cam.ray(rect, pos);
    let mut melhor: Option<(f32, f32, usize)> = None;
    for (i, r) in d.regioes.iter().enumerate() {
        for t in r.triangulos.chunks_exact(3) {
            if let Some(dist) = crate::picking::ray_tri(o, dir, t[0].into(), t[1].into(), t[2].into()) {
                if melhor.is_none_or(|x| dist < x.0 - 1e-4 || (dist < x.0 + 1e-4 && (r.area as f32) < x.1)) {
                    melhor = Some((dist, r.area as f32, i));
                }
            }
        }
    }
    melhor.map(|x| (id, x.2))
}

/// Clique no 3D sobre a região `i`.
pub fn clicar(doc: &mut Document, r: &RecomputeResult, id: Id, i: usize) {
    let Some(f) = doc.feature_mut(id) else { return };
    let (sketch, escolhas) = match &mut f.kind {
        FeatureKind::Extrude(e) => (e.sketch, &mut e.ends.regioes),
        FeatureKind::Revolve(v) => (v.sketch, &mut v.regioes),
        _ => return,
    };
    if let Some(d) = dados(r, sketch) {
        alternar(&d, escolhas, i);
    }
}

/// Publica as regiões para o painel e pinta no 3D as marcadas e a que está sob o mouse.
pub fn overlay(app: &App, ui: &mut egui::Ui, rect: Rect, cam: &Camera) {
    let aberta = comando_aberto(app).and_then(|(_, sketch, escolhas)| Some((escolhas, dados(app.result.as_ref()?, sketch)?)));
    let Some((escolhas, d)) = aberta else {
        ui.data_mut(|x| x.remove::<Dados>(chave()));
        return;
    };
    ui.data_mut(|x| x.insert_temp(chave(), d.clone()));
    let quadro = ui.ctx().cumulative_frame_nr();
    let na_lista = ui.data(|x| x.get_temp::<(usize, u64)>(chave_mouse())).filter(|x| x.1 + 1 >= quadro).map(|x| x.0);
    let no_3d = ui.input(|i| i.pointer.hover_pos()).filter(|p| rect.contains(*p)).and_then(|p| regiao_sob(app, cam, rect, p)).map(|x| x.1);
    let m = marcadas(&d, escolhas);
    let paleta = estilo::atual();
    let painter = ui.painter_at(rect);
    for (i, r) in d.regioes.iter().enumerate() {
        let estado = if m.contains(&i) {
            Estado::Selecionado
        } else if na_lista == Some(i) || no_3d == Some(i) {
            Estado::Mouse
        } else {
            continue;
        };
        let cor = paleta.cor(estado);
        let veu = crate::theme::cor_com_alfa(paleta.traco(estado).cor, (paleta.veu(estado, Entidade::Face) * 255.) as u8);
        for t in r.triangulos.chunks_exact(3) {
            let p: Vec<Pos2> = t.iter().filter_map(|q| cam.project(rect, Vec3::from(*q))).collect();
            if p.len() == 3 {
                painter.add(egui::Shape::convex_polygon(p, veu, Stroke::NONE));
            }
        }
        let largura = match (paleta.alto_contraste, estado) {
            (true, _) => 3.,
            (false, Estado::Selecionado) => 2.,
            _ => 1.5,
        };
        for s in r.contorno.chunks_exact(2) {
            if let (Some(a), Some(b)) = (cam.project(rect, Vec3::from(s[0])), cam.project(rect, Vec3::from(s[1]))) {
                painter.line_segment([a, b], Stroke::new(largura, cor));
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn quadrado(x: f32) -> RegiaoViz {
        let p = |a: f32, b: f32| [x + a, b, 0.];
        RegiaoViz { id: RegiaoEsboco { ponto: [x as f64 + 0.5, 0.5], curvas: vec![Id(x as u64 + 1)] }, area: 1., triangulos: vec![p(0., 0.), p(1., 0.), p(1., 1.), p(0., 0.), p(1., 1.), p(0., 1.)], contorno: vec![], contornos: vec![vec![Id(x as u64 + 1)]] }
    }

    #[test]
    fn marcar_desmarcar_e_achar_so_pelo_ponto() {
        let d = Dados { sketch: Id(1), regioes: Arc::new(vec![quadrado(0.), quadrado(2.)]), base: [Vec3::ZERO, Vec3::X, Vec3::Y] };
        let mut e: Vec<RegiaoEsboco> = vec![];
        alternar(&d, &mut e, 1);
        assert_eq!(marcadas(&d, &e), vec![1]);
        alternar(&d, &mut e, 0);
        assert_eq!(marcadas(&d, &e), vec![0, 1]);
        alternar(&d, &mut e, 1);
        assert_eq!(marcadas(&d, &e), vec![0]);
        assert_eq!(indice(&d, &RegiaoEsboco { ponto: [2.5, 0.5], curvas: vec![] }), Some(1));
        assert_eq!(indice(&d, &RegiaoEsboco { ponto: [9., 9.], curvas: vec![] }), None);
        // o contorno ganhou uma curva: a escolha antiga continua marcada
        let mut com_filete = quadrado(0.);
        com_filete.id.curvas.push(Id(50));
        com_filete.contornos[0].push(Id(50));
        let d = Dados { regioes: Arc::new(vec![com_filete, quadrado(2.)]), ..d };
        assert_eq!(marcadas(&d, &e), vec![0]);
    }
}
