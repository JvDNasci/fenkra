// SPDX-License-Identifier: LGPL-2.1-or-later
//! Interface 3D da chapa (B243 e B249): alças de ângulo, raio, largura e recuos, e a linha de dobra
//! desenhada na face com face fixa. As regras estão em `chapa_manip.rs`; aqui só se desenha e se lê
//! o mouse. Cores só do tema.

use crate::app::{fmt, App};
use crate::chapa_manip::{self, Forma, Manip};
use crate::i18n::tr;
use crate::picking::{Filter, Pick};
use crate::render::Camera;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use fenkra_core::*;
use fenkra_solidos::chapa_linha;
use fenkra_solidos::geo3d::{self, V3};
use glam::Vec3;

fn v3(p: V3) -> Vec3 {
    Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32)
}

fn d3(p: Vec3) -> V3 {
    [p.x as f64, p.y as f64, p.z as f64]
}

/// Estado do desenho da linha enquanto o comando está sem linha.
#[derive(Clone, Debug, Default)]
struct Desenho {
    /// ponto da face fixa e normal dela
    fixo: Option<(V3, V3)>,
    /// primeira ponta já marcada
    primeiro: Option<V3>,
}

fn cores(ui: &egui::Ui) -> (Color32, Color32) {
    (crate::theme::accent(ui.visuals()), crate::theme::st_warn())
}

/// Chamado pela viewport com o comando aberto (`id`): alças de chapa e linha de dobra.
pub fn overlay(app: &mut App, ui: &mut egui::Ui, rect: Rect, cam: &Camera, id: Id) {
    let Some(kind) = app.open.doc.feature(id).map(|f| f.kind.clone()) else { return };
    let linha = matches!(&kind, FeatureKind::SmBend(b) if b.sketch.is_none()) || matches!(&kind, FeatureKind::SmJoggle(j) if j.plane.is_none()) || matches!(&kind, FeatureKind::SmLouver(_));
    if linha {
        if !linha_overlay(app, ui, rect, cam, id, &kind) {
            // ainda sem linha: só o desenho dela
            return;
        }
    }
    let Some(r) = app.result.as_ref() else { return };
    let vars = app.vars();
    let lista = chapa_manip::manipuladores(&app.open.doc, r, id, &vars);
    for (i, m) in lista.into_iter().enumerate() {
        alca(app, ui, rect, cam, id, i, m, &vars);
    }
}

/// Uma alça: seta arrastável ou arco de ângulo, com rótulo do valor e clique para digitar.
#[allow(clippy::too_many_arguments)]
fn alca(app: &mut App, ui: &mut egui::Ui, rect: Rect, cam: &Camera, id: Id, nth: usize, m: Manip, vars: &std::collections::HashMap<String, f64>) {
    let Ok(val) = fenkra_core::expr::eval_str(&m.expr, vars) else { return };
    let (normal, quente) = cores(ui);
    let painter = ui.painter_at(rect);
    let hid = egui::Id::new(("chapa_alca", id.0, nth));
    let (ponta, rot_pos) = match &m.forma {
        Forma::Seta { base, dir, k } => {
            let tip = geo3d::add(*base, geo3d::mul(*dir, val / *k as f64));
            let (Some(sb), Some(st)) = (cam.project(rect, v3(*base)), cam.project(rect, v3(tip))) else { return };
            let Some(s1) = cam.project(rect, v3(geo3d::add(*base, *dir))) else { return };
            let ppm = (s1 - sb).length().max(1e-3);
            let eixo = (s1 - sb) / ppm;
            let hr = ui.interact(Rect::from_center_size(st, egui::vec2(crate::handles::PEGA, crate::handles::PEGA)), hid, egui::Sense::click_and_drag());
            let c = if hr.hovered() || hr.dragged() { quente } else { normal };
            painter.line_segment([sb, st], Stroke::new(2.5, c));
            painter.circle_filled(sb, 3.5, c);
            painter.circle_stroke(st, crate::handles::PEGA / 2., Stroke::new(1.5, c));
            painter.circle_filled(st, 4., c);
            if hr.dragged() {
                if let Some(mouse) = ui.input(|i| i.pointer.interact_pos()) {
                    let t = (mouse - sb).dot(eixo) / ppm;
                    let passo = crate::ui_ext::passo_3d(ui, ppm) * *k;
                    let v = ((t as f64 * *k) / passo).round() * passo;
                    if v >= 0. {
                        chapa_manip::aplicar(&mut app.open.doc, id, m.campo, v, vars);
                    }
                }
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            }
            (st, st + egui::vec2(16., -22.))
        }
        Forma::Arco { centro, .. } => {
            let max_a = match &m.forma {
                Forma::Arco { max, .. } => *max,
                _ => 180.,
            };
            let a = val.clamp(0., max_a);
            let pts: Vec<Pos2> = (0..=40).filter_map(|i| chapa_manip::ponto_do_arco(&m.forma, a * i as f64 / 40.).and_then(|p| cam.project(rect, v3(p)))).collect();
            let Some(tip) = chapa_manip::ponto_do_arco(&m.forma, a).and_then(|p| cam.project(rect, v3(p))) else { return };
            let Some(c0) = cam.project(rect, v3(*centro)) else { return };
            let hr = ui.interact(Rect::from_center_size(tip, egui::vec2(crate::handles::PEGA, crate::handles::PEGA)), hid, egui::Sense::click_and_drag());
            let c = if hr.hovered() || hr.dragged() { quente } else { normal };
            painter.add(egui::Shape::line(pts, Stroke::new(2.5, c)));
            painter.line_segment([c0, tip], Stroke::new(1., c.gamma_multiply(0.5)));
            painter.circle_stroke(tip, 9., Stroke::new(1.5, c));
            painter.circle_filled(tip, 4., c);
            if hr.dragged() {
                if let Some(mouse) = ui.input(|i| i.pointer.interact_pos()) {
                    let proj = |p: V3| cam.project(rect, v3(p)).map(|q| [q.x, q.y]);
                    if let Some(ang) = chapa_manip::angulo_mais_perto(&m.forma, [mouse.x, mouse.y], &proj) {
                        let passo = if ui.input(|i| i.modifiers.shift) { 5. } else { 1. };
                        let v = ((ang / passo).round() * passo).clamp(1., max_a);
                        chapa_manip::aplicar(&mut app.open.doc, id, m.campo, v, vars);
                    }
                }
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            }
            (tip, tip + egui::vec2(14., -10.))
        }
    };
    // rótulo com o valor (e a expressão, se tiver variável); clique para digitar no próprio 3D
    let numerico = m.expr.trim().replace(',', ".").parse::<f64>().is_ok();
    let txt = if numerico { format!("{} {}{}", tr(m.campo.rotulo()), fmt(val), m.campo.unidade()) } else { format!("{} = {}{}", m.expr.trim(), fmt(val), m.campo.unidade()) };
    let fundo = ui.visuals().extreme_bg_color;
    let tcol = ui.visuals().text_color();
    let g = painter.layout_no_wrap(txt, egui::FontId::proportional(crate::acessibilidade::fonte_3d(12.)), tcol);
    let lr = Rect::from_min_size(rot_pos, g.size() + egui::vec2(10., 6.));
    let id_rotulo = egui::Id::unique(("chapa_rotulo", id.0, nth));
    let usando = ui.ctx().data(|d| d.get_temp::<String>(egui::Id::unique(("chapa_edita", id.0, nth)))).is_some();
    let arrastando = ui.ctx().dragged_id().is_some() && ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| (p - rot_pos).length() < crate::handles::PEGA * 1.5);
    let mostra = crate::etiquetas3d::visivel(ui, id_rotulo, rot_pos, usando, arrastando, if nth == 0 { 2 } else { 1 });
    let lr = if mostra { reserva_rotulo(ui, lr, rect) } else { lr };
    if mostra {
        pinta_rotulo(lr, fundo, Stroke::new(1., normal), g, tcol);
        crate::etiquetas3d::posta(ui, id_rotulo, lr);
    }
    let resp = ui.interact(if mostra { lr } else { Rect::NOTHING }, id_rotulo, egui::Sense::click());
    let chave = egui::Id::new(("chapa_edita", id.0, nth));
    let mut editando: Option<String> = ui.ctx().data(|d| d.get_temp(chave));
    if resp.clicked() {
        editando = Some(m.expr.clone());
    }
    if let Some(mut texto) = editando.take() {
        let mut fim: Option<bool> = None;
        egui::Area::new(egui::Id::new(("chapa_area", id.0, nth))).fixed_pos(lr.left_bottom() + egui::vec2(0., 4.)).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(egui::RichText::new(tr(m.campo.rotulo())).small());
                let r = ui.add(egui::TextEdit::singleline(&mut texto).desired_width(110.));
                r.request_focus();
                let ok = fenkra_core::expr::eval_str(&texto, vars).is_ok();
                if !ok {
                    ui.label(egui::RichText::new(tr("expressão inválida")).small().color(crate::theme::st_err()));
                }
                let (enter, esc) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
                if enter && ok {
                    fim = Some(true);
                } else if esc {
                    fim = Some(false);
                }
            });
        });
        match fim {
            Some(true) => {
                let _ = chapa_manip::digitar(&mut app.open.doc, id, m.campo, &texto, vars);
                ui.ctx().data_mut(|d| d.remove::<String>(chave));
            }
            Some(false) => {
                ui.ctx().data_mut(|d| d.remove::<String>(chave));
            }
            None => {
                ui.ctx().data_mut(|d| d.insert_temp(chave, texto));
            }
        }
    }
    let _ = ponta;
}

/// B411: dois rótulos de alça nunca se cobrem. O que chega depois desce até achar lugar livre; a lista
/// guarda só os rótulos desta passada de desenho (recomeça quando o número da passada muda). Também
/// é usada pelo rótulo das setas lineares (`handles.rs`), que desenha depois das alças da chapa.
pub fn reserva_rotulo(ui: &egui::Ui, lr: Rect, viewport: Rect) -> Rect {
    reserva_rotulo_em(ui.ctx(), lr, viewport)
}

/// `reserva_rotulo` para quem só tem o pintor (`pintor.ctx()`, `pintor.clip_rect()`).
pub fn reserva_rotulo_em(ctx: &egui::Context, lr: Rect, viewport: Rect) -> Rect {
    let chave = egui::Id::new("chapa_rotulos");
    let passada = ctx.cumulative_pass_nr();
    let (nr, mut usados): (u64, Vec<Rect>) = ctx.data(|d| d.get_temp(chave)).unwrap_or_default();
    if nr != passada {
        usados.clear();
    }
    let livre = afasta_rotulo(lr, &usados, viewport);
    usados.push(livre);
    ctx.data_mut(|d| d.insert_temp(chave, (passada, usados)));
    livre
}

thread_local! {
    /// B411: rótulos das alças desta passada, pintados por cima de todas as setas e anéis no fim dela.
    static ROTULOS: std::cell::RefCell<Vec<egui::Shape>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// B411: guarda o rótulo (fundo, borda e texto) para `descarrega_rotulos` pintar no fim da passada. Pintado
/// na hora, a seta ou o anel de uma alça desenhada depois passava por cima do texto ("Recuo do fim" cortado
/// pela seta de "Comprimento da aba").
pub fn pinta_rotulo(lr: Rect, fundo: Color32, borda: Stroke, texto: std::sync::Arc<egui::Galley>, cor: Color32) {
    ROTULOS.with(|r| {
        let mut r = r.borrow_mut();
        r.push(egui::Shape::rect_filled(lr, 4., fundo));
        r.push(egui::Shape::rect_stroke(lr, 4., borda, egui::StrokeKind::Inside));
        r.push(egui::Shape::galley(lr.min + egui::vec2(5., 3.), texto, cor));
    });
}

/// B411: pinta os rótulos guardados nesta passada, depois de todas as alças, e esvazia a lista.
pub fn descarrega_rotulos(ui: &egui::Ui, viewport: Rect) {
    let formas = ROTULOS.with(|r| std::mem::take(&mut *r.borrow_mut()));
    if !formas.is_empty() {
        ui.painter_at(viewport).extend(formas);
    }
}

/// B411: desce `lr` até que não cubra nenhum rótulo já posto (`usados`), sem sair da viewport. Quando a
/// coluna de baixo acaba, sobe a partir do original; o espaçamento é de 3 px.
pub(crate) fn afasta_rotulo(lr: Rect, usados: &[Rect], viewport: Rect) -> Rect {
    const FOLGA: f32 = 3.;
    let cobre = |r: Rect| usados.iter().any(|u| u.expand(FOLGA / 2.).intersects(r));
    let mut r = lr;
    for _ in 0..usados.len() + 1 {
        match usados.iter().find(|u| u.expand(FOLGA / 2.).intersects(r)) {
            Some(u) => r = r.translate(egui::vec2(0., u.bottom() + FOLGA - r.top())),
            None => break,
        }
    }
    if r.bottom() > viewport.bottom() || cobre(r) {
        r = lr;
        for _ in 0..usados.len() + 1 {
            match usados.iter().find(|u| u.expand(FOLGA / 2.).intersects(r)) {
                Some(u) => r = r.translate(egui::vec2(0., u.top() - FOLGA - r.bottom())),
                None => break,
            }
        }
    }
    r
}

/// Candidatos de encaixe da face: vértices e meios de aresta que caem no plano dela.
fn candidatos(app: &App, body: usize, origem: V3, n: V3) -> Vec<V3> {
    let Some(r) = app.result.as_ref() else { return vec![] };
    let Some(b) = r.bodies.get(body) else { return vec![] };
    let no_plano = |p: V3| geo3d::dot(geo3d::sub(p, origem), n).abs() < 1e-3;
    let mut out: Vec<V3> = b.mesh.vertices.chunks_exact(3).map(|p| [p[0] as f64, p[1] as f64, p[2] as f64]).filter(|p| no_plano(*p)).collect();
    for e in 0..b.mesh.edge_ranges.len() {
        let l = crate::picking::edge_polyline(r, body, e);
        if l.len() >= 2 && l.iter().all(|p| no_plano(*p)) {
            out.push(l[l.len() / 2]);
        }
    }
    out
}

/// Ponto do plano (origem, n) sob o mouse, encaixado nos candidatos a até 10 px.
fn ponto_no_plano(ui: &egui::Ui, rect: Rect, cam: &Camera, mouse: Pos2, origem: V3, n: V3, cands: &[V3]) -> Option<(V3, bool)> {
    let (o, d) = cam.ray(rect, mouse);
    let (o, d) = (d3(o), d3(d));
    let den = geo3d::dot(d, n);
    if den.abs() < 1e-9 {
        return None;
    }
    let t = geo3d::dot(geo3d::sub(origem, o), n) / den;
    let p = geo3d::add(o, geo3d::mul(d, t));
    let _ = ui;
    let mut melhor: Option<(f32, V3)> = None;
    for c in cands {
        if let Some(s) = cam.project(rect, v3(*c)) {
            let dist = (s - mouse).length();
            if dist < 10. && melhor.is_none_or(|(bd, _)| dist < bd) {
                melhor = Some((dist, *c));
            }
        }
    }
    Some(match melhor {
        Some((_, c)) => (c, true),
        None => (p, false),
    })
}

fn seta(painter: &egui::Painter, a: Pos2, b: Pos2, cor: Color32) {
    painter.line_segment([a, b], Stroke::new(2., cor));
    let d = (b - a).normalized();
    painter.extend(crate::seta3d::cone(b, d, cor, 0.7));
}

/// Desenha e edita a linha de dobra do comando. Devolve `true` quando a linha existe (as demais
/// alças só aparecem depois dela).
fn linha_overlay(app: &mut App, ui: &mut egui::Ui, rect: Rect, cam: &Camera, id: Id, kind: &FeatureKind) -> bool {
    let (a, b, flip) = match kind {
        FeatureKind::SmBend(x) => (x.a, x.b, x.flip),
        FeatureKind::SmJoggle(x) => (x.a, x.b, x.flip),
        FeatureKind::SmLouver(x) => (x.a, x.b, x.flip),
        _ => return false,
    };
    let (normal_cor, quente) = cores(ui);
    let painter = ui.painter_at(rect);
    let chave = egui::Id::new(("chapa_linha_desenho", id.0));
    let mut est: Desenho = ui.ctx().data(|d| d.get_temp(chave)).unwrap_or_default();

    if geo3d::dist(a, b) < 1e-6 {
        // sem linha ainda: 1) clicar a face fixa, 2) clicar as duas pontas da linha
        let mouse = ui.input(|i| i.pointer.hover_pos()).filter(|p| rect.contains(*p));
        let dica;
        match est.fixo {
            None => {
                dica = tr("Clique na face fixa: a linha nasce no meio dela e o lado do clique fica parado.");
                if let (Some(m), Some(r)) = (mouse, app.result.as_ref()) {
                    let f = Filter { faces: true, edges: false, vertices: false, planes: false, hidden_env: false, exclude_sketch: None, fantasma: Some(id), planos_origem: true, planos_ref: true };
                    if let Some(p @ Pick::Face { body, point, normal, .. }) = crate::picking::pick(r, &app.open.doc, cam, rect, m, &f) {
                        crate::picking::draw(&painter, r, cam, rect, &p, false);
                        if ui.input(|i| i.pointer.primary_clicked()) {
                            let (fixo, n) = (point.map(|x| x as f64), normal.map(|x| x as f64));
                            // B469: a linha nasce no meio da face clicada, com o lado do clique parado;
                            // as pontas se ajustam arrastando, e ✎ desenha outra à mão
                            let fracao = match kind {
                                FeatureKind::SmBend(x) if x.cega.is_some() => FRACAO_CEGA,
                                // a veneziana corta na linha: de borda a borda partiria a chapa
                                FeatureKind::SmLouver(_) => 0.5,
                                _ => 1.,
                            };
                            match linha_padrao(r, body, fixo, n, fracao) {
                                Some((a, b)) => {
                                    let flip = chapa_linha::flip_para_fixo(a, b, n, fixo).unwrap_or(false);
                                    escreve_linha(&mut app.open.doc, id, a, b, Some(flip));
                                    est = Desenho::default();
                                }
                                None => est.fixo = Some((fixo, n)),
                            }
                        }
                    }
                }
            }
            Some((fixo, n)) => {
                dica = tr("Clique nas duas pontas da linha de dobra na face (encaixa em vértices e meios de aresta). Esc recomeça.");
                let corpo = app.result.as_ref().and_then(|r| r.bodies.iter().position(|b| b.collector == app.open.doc.feature(id).map(|f| f.target).unwrap_or(Id(0))));
                let cands = corpo.map(|c| candidatos(app, c, fixo, n)).unwrap_or_default();
                let atual = mouse.and_then(|m| ponto_no_plano(ui, rect, cam, m, fixo, n, &cands));
                if let Some((p, preso)) = atual {
                    if let Some(sp) = cam.project(rect, v3(p)) {
                        painter.circle_stroke(sp, if preso { 8. } else { 5. }, Stroke::new(1.5, quente));
                    }
                    if let Some(p0) = est.primeiro {
                        if let (Some(s0), Some(s1)) = (cam.project(rect, v3(p0)), cam.project(rect, v3(p))) {
                            painter.extend(egui::Shape::dashed_line(&[s0, s1], Stroke::new(2., quente), 8., 5.));
                        }
                    }
                    if ui.input(|i| i.pointer.primary_clicked()) {
                        match est.primeiro {
                            None => est.primeiro = Some(p),
                            Some(p0) if geo3d::dist(p0, p) > 1e-3 => {
                                let novo_flip = chapa_linha::flip_para_fixo(p0, p, n, fixo).unwrap_or(false);
                                escreve_linha(&mut app.open.doc, id, p0, p, Some(novo_flip));
                                est = Desenho::default();
                            }
                            _ => {}
                        }
                    }
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    est = Desenho::default();
                }
            }
        }
        crate::faixa_instrucao::propor(ui.ctx(), crate::faixa_instrucao::Prioridade::Instrucao, dica.to_string(), Some(normal_cor));
        ui.ctx().data_mut(|d| d.insert_temp(chave, est));
        return false;
    }

    // linha pronta: metades coloridas, linha tracejada com setas de sentido, pontas arrastáveis
    let Some(r) = app.result.as_ref() else { return true };
    let alvo = app.open.doc.feature(id).map(|f| f.target).unwrap_or(Id(0));
    let mid = geo3d::lerp(a, b, 0.5);
    // a normal é a da face onde a linha foi desenhada (o lado fixo continua nela); no meio da linha,
    // depois da dobra, já está o arco, cuja normal é inclinada
    let plana = r.bodies.iter().find(|x| x.collector == alvo).and_then(|x| normal_do_plano_da_linha(&x.mesh, a, b));
    let Some(n) = plana.or_else(|| chapa_manip::normal_perto(r, alvo, mid)) else { return true };
    // metades coloridas: os triângulos da peça no plano da face da linha (a face fixa e, na
    // veneziana, a móvel também), recortados pela linha. Depois da dobra o lado móvel saiu do plano;
    // aí ele aparece como uma faixa no lugar de onde saiu, para as duas metades sempre se verem.
    let (cor_fixa, cor_movel) = (crate::theme::st_ok().gamma_multiply(0.35), normal_cor.gamma_multiply(0.4));
    let pinta = |poly: &[V3], cor: Color32| {
        let pts: Vec<Pos2> = poly.iter().filter_map(|p| cam.project(rect, v3(*p))).collect();
        if pts.len() >= 3 && pts.len() == poly.len() {
            painter.add(egui::Shape::convex_polygon(pts, cor, Stroke::NONE));
        }
    };
    let mut area_movel = 0.;
    if let Some(m) = r.bodies.iter().find(|x| x.collector == alvo).map(|x| &x.mesh) {
        let no_plano = |p: V3| geo3d::dot(geo3d::sub(p, mid), n).abs() < 1e-3;
        for t in m.indices.chunks_exact(3) {
            let tri: Vec<V3> = t.iter().map(|i| [m.positions[*i as usize * 3] as f64, m.positions[*i as usize * 3 + 1] as f64, m.positions[*i as usize * 3 + 2] as f64]).collect();
            if !tri.iter().all(|p| no_plano(*p)) {
                continue;
            }
            let (fixa, movel) = chapa_linha::recorta_metades(&tri, a, b, n, flip);
            if movel.len() >= 3 {
                area_movel += geo3d::norm(fenkra_kernel::cross(geo3d::sub(movel[1], movel[0]), geo3d::sub(movel[2], movel[0])));
            }
            pinta(&fixa, cor_fixa);
            pinta(&movel, cor_movel);
        }
    }
    if area_movel < 1e-6 {
        if let Some(sl) = chapa_linha::lado_movel(a, b, n, flip) {
            let fundo = geo3d::mul(sl, geo3d::dist(a, b) * 0.35);
            pinta(&[a, b, geo3d::add(b, fundo), geo3d::add(a, fundo)], cor_movel);
        }
    }
    let (Some(sa), Some(sb)) = (cam.project(rect, v3(a)), cam.project(rect, v3(b))) else { return true };
    painter.extend(egui::Shape::dashed_line(&[sa, sb], Stroke::new(2.5, quente), 10., 5.));
    for (p, q) in chapa_linha::setas_de_sentido(a, b, n, flip, (geo3d::dist(a, b) * 0.12).clamp(4., 20.)) {
        if let (Some(p), Some(q)) = (cam.project(rect, v3(p)), cam.project(rect, v3(q))) {
            seta(&painter, p, q, normal_cor);
        }
    }
    // pontas arrastáveis: ficam sempre no plano da face
    let cands = r.bodies.iter().position(|x| x.collector == alvo).map(|c| candidatos(app, c, mid, n)).unwrap_or_default();
    let mut novo: Option<(V3, V3)> = None;
    for (ponta, (sp, p)) in [(sa, a), (sb, b)].into_iter().enumerate() {
        let hr = ui.interact(Rect::from_center_size(sp, egui::vec2(crate::handles::PEGA, crate::handles::PEGA)), egui::Id::new(("chapa_ponta", id.0, ponta)), egui::Sense::drag());
        let c = if hr.hovered() || hr.dragged() { quente } else { normal_cor };
        painter.circle_filled(sp, 5., c);
        painter.circle_stroke(sp, 9., Stroke::new(1.5, c));
        let _ = p;
        if hr.dragged() {
            if let Some(m) = ui.input(|i| i.pointer.interact_pos()) {
                if let Some((q, _)) = ponto_no_plano(ui, rect, cam, m, mid, n, &cands) {
                    novo = Some(chapa_linha::move_ponta(a, b, ponta as u8, q, mid, n));
                }
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
    }
    if let Some((na, nb)) = novo {
        escreve_linha(&mut app.open.doc, id, na, nb, None);
    }
    // inverter o lado móvel e, na dobra, a posição da linha
    // o menu fica além da ponta final, fora do caminho dos rótulos das alças, que nascem no meio
    let dir = (sb - sa).normalized();
    let dir = if dir.is_finite() { dir } else { egui::vec2(1., 0.) };
    let pos = sb + dir * 30. + egui::vec2(0., -14.);
    let posicao = match kind {
        FeatureKind::SmBend(bd) => Some(bd.position),
        _ => None,
    };
    let acao = minibarra(ui.ctx(), id, pos, posicao);
    if acao.trocar_lado {
        escreve_linha(&mut app.open.doc, id, a, b, Some(!flip));
    }
    if acao.redesenhar {
        // volta ao estado sem linha (as duas pontas iguais), já com a face fixa de agora: o lado
        // parado continua o mesmo e faltam só as duas pontas
        escreve_linha(&mut app.open.doc, id, a, a, None);
        let parado = chapa_linha::lado_movel(a, b, n, flip).map_or(mid, |s| geo3d::sub(mid, geo3d::mul(s, geo3d::dist(a, b).max(1.) * 0.25)));
        ui.ctx().data_mut(|d| d.insert_temp(chave, Desenho { fixo: Some((parado, n)), primeiro: None }));
    }
    if let Some(i) = acao.posicao {
        if let Some(FeatureKind::SmBend(x)) = app.open.doc.feature_mut(id).map(|f| &mut f.kind) {
            x.position = i;
        }
    }
    true
}

/// Fração da largura da face que a linha padrão da dobra cega ocupa (a aba que gira fica no meio).
const FRACAO_CEGA: f64 = 0.6;

/// B469: linha padrão no meio da face clicada do corpo `body` (ver `chapa_linha::linha_no_meio`).
pub(crate) fn linha_padrao(r: &fenkra_solidos::RecomputeResult, body: usize, ponto: V3, n: V3, fracao: f64) -> Option<(V3, V3)> {
    let m = &r.bodies.get(body)?.mesh;
    let p = |i: u32| [m.positions[i as usize * 3] as f64, m.positions[i as usize * 3 + 1] as f64, m.positions[i as usize * 3 + 2] as f64];
    let tris: Vec<[V3; 3]> = m.indices.chunks_exact(3).map(|t| [p(t[0]), p(t[1]), p(t[2])]).collect();
    let bordas: Vec<[V3; 2]> = (0..m.edge_ranges.len()).flat_map(|e| crate::picking::edge_polyline(r, body, e).windows(2).map(|w| [w[0], w[1]]).collect::<Vec<_>>()).collect();
    chapa_linha::linha_no_meio(&tris, &bordas, ponto, n, fracao)
}

/// O que a minibarra da linha pediu neste quadro.
#[derive(Default, Debug, PartialEq)]
pub(crate) struct AcaoMinibarra {
    pub trocar_lado: bool,
    pub redesenhar: bool,
    pub posicao: Option<u8>,
    /// onde ficou o botão das posições (para os testes clicarem nele)
    pub botao_posicao: Option<Rect>,
}

/// Minibarra da linha de dobra, além da ponta final: trocar o lado, desenhar de novo e, na dobra por
/// linha, a posição da linha na zona da dobra.
///
/// B469: as quatro posições ficavam abertas numa lista fixa sobre a vista, que segurava os cliques
/// no 3D por baixo dela. Agora ficam num menu ▾ que abre só quando pedido e fecha ao escolher ou ao
/// clicar fora; fechado, a minibarra é uma linha de três botões.
pub(crate) fn minibarra(ctx: &egui::Context, id: Id, pos: Pos2, posicao: Option<u8>) -> AcaoMinibarra {
    let mut acao = AcaoMinibarra::default();
    egui::Area::new(egui::Id::new(("chapa_linha_menu", id.0))).fixed_pos(pos).order(egui::Order::Foreground).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.small_button("⇄").on_hover_text(tr("Trocar o lado que se move (a face fixa passa a ser a outra).")).clicked() {
                    acao.trocar_lado = true;
                }
                if ui.small_button("✎").on_hover_text(tr("Desenhar a linha de novo: clique nas duas pontas (o lado parado continua o mesmo).")).clicked() {
                    acao.redesenhar = true;
                }
                if let Some(p) = posicao {
                    let atual = fenkra_core::SM_BEND_POSITIONS[p.min(3) as usize];
                    let r = ui.menu_button(format!("{} ▾", tr(atual)), |ui| {
                        for (i, nome) in fenkra_core::SM_BEND_POSITIONS.iter().enumerate() {
                            if ui.selectable_label(p as usize == i, tr(nome)).clicked() {
                                acao.posicao = Some(i as u8);
                                ui.close();
                            }
                        }
                    });
                    acao.botao_posicao = Some(r.response.rect);
                    r.response.on_hover_text(tr("Posição da linha na zona da dobra"));
                }
            });
        });
    });
    acao
}

/// Normal (externa, pela ordem dos vértices) da maior área plana da malha cujo plano contém a linha
/// `a`–`b`: a face em que a linha foi desenhada. `None` se nenhum triângulo contém a linha.
pub(crate) fn normal_do_plano_da_linha(m: &fenkra_kernel::Mesh, a: V3, b: V3) -> Option<V3> {
    let mut melhor: Option<(f64, V3)> = None;
    for t in m.indices.chunks_exact(3) {
        let p: Vec<V3> = t.iter().map(|i| [m.positions[*i as usize * 3] as f64, m.positions[*i as usize * 3 + 1] as f64, m.positions[*i as usize * 3 + 2] as f64]).collect();
        let c = fenkra_kernel::cross(geo3d::sub(p[1], p[0]), geo3d::sub(p[2], p[0]));
        let area = geo3d::norm(c);
        let Some(nt) = geo3d::unit(c) else { continue };
        if geo3d::dot(geo3d::sub(a, p[0]), nt).abs() > 1e-3 || geo3d::dot(geo3d::sub(b, p[0]), nt).abs() > 1e-3 {
            continue;
        }
        let soma = melhor.map_or(0., |(s, _)| s);
        // soma a área dos triângulos de mesma normal; troca quando outra normal junta mais área
        match melhor {
            Some((s, n)) if geo3d::dot(n, nt) > 0.999 => melhor = Some((s + area, n)),
            _ if area > soma => melhor = Some((area, nt)),
            _ => {}
        }
    }
    melhor.map(|(_, n)| n)
}

/// Grava a linha (e o lado móvel, se vier) no comando.
fn escreve_linha(doc: &mut Document, id: Id, a: V3, b: V3, flip: Option<bool>) {
    let Some(f) = doc.feature_mut(id) else { return };
    match &mut f.kind {
        FeatureKind::SmBend(x) => {
            (x.a, x.b) = (a, b);
            if let Some(v) = flip {
                x.flip = v;
            }
        }
        FeatureKind::SmJoggle(x) => {
            (x.a, x.b) = (a, b);
            if let Some(v) = flip {
                x.flip = v;
            }
        }
        FeatureKind::SmLouver(x) => {
            (x.a, x.b) = (a, b);
            if let Some(v) = flip {
                x.flip = v;
            }
        }
        _ => {}
    }
}

#[cfg(test)]
#[path = "chapa_minibarra_tests.rs"]
mod testes_minibarra;

#[cfg(test)]
mod testes_rotulos {
    use super::*;

    /// B243: a linha no meio da zona dobrada usa a normal da face onde foi desenhada (a de cima da
    /// placa), não a do arco; triângulos fora do plano não entram.
    #[test]
    fn normal_vem_da_face_da_linha() {
        let mut m = fenkra_kernel::Mesh::default();
        // placa de cima (z = 2), dois triângulos, e um triângulo inclinado (o arco)
        m.positions = vec![0., 0., 2., 50., 0., 2., 50., 60., 2., 0., 60., 2., 50., 0., 2., 60., 0., 8., 60., 60., 8.];
        m.indices = vec![0, 1, 2, 0, 2, 3, 4, 5, 6];
        let n = normal_do_plano_da_linha(&m, [20., 0., 2.], [20., 60., 2.]).unwrap();
        assert!((n[2] - 1.).abs() < 1e-9, "{n:?}");
        assert!(normal_do_plano_da_linha(&m, [20., 0., 5.], [20., 60., 5.]).is_none());
    }

    fn r(x: f32, y: f32) -> Rect {
        Rect::from_min_size(Pos2::new(x, y), egui::vec2(120., 22.))
    }

    /// K-26: "Recuo do início" caía sobre "Comprimento da aba"; o segundo rótulo agora desce.
    #[test]
    fn rotulos_sobrepostos_ficam_separados() {
        let vp = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let a = r(100., 100.);
        let b = afasta_rotulo(r(110., 105.), &[a], vp);
        assert!(!a.intersects(b), "{a:?} {b:?}");
        let c = afasta_rotulo(r(105., 100.), &[a, b], vp);
        assert!(!a.intersects(c) && !b.intersects(c));
        // longe um do outro nada muda
        assert_eq!(afasta_rotulo(r(400., 300.), &[a], vp), r(400., 300.));
    }

    #[test]
    fn rotulo_no_fim_da_viewport_sobe_em_vez_de_sair() {
        let vp = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let a = r(100., 570.);
        let b = afasta_rotulo(r(100., 572.), &[a], vp);
        assert!(!a.intersects(b));
        assert!(b.bottom() <= vp.bottom());
    }
}
