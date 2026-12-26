// SPDX-License-Identifier: LGPL-2.1-or-later
//! B611: o corte 3D dentro do aplicativo: ligar, painel, plano arrastável, régua na face cortada e
//! ponto de vista. A geometria está em `crate::corte3d`.

use super::App;
use crate::corte3d::{self, Corte3d};
use crate::corte3d_planos::{self, Plano};
use crate::i18n::tr;
use crate::render::{Camera, ViewStyle, Viewport};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke};
use eframe::egui_wgpu;
use fenkra_core::{Document, Id};
use fenkra_solidos::RecomputeResult;
use glam::{Vec2, Vec3};

fn rgb(c: Color32) -> [u8; 3] {
    [c.r(), c.g(), c.b()]
}

/// Chamado a cada quadro, depois dos outros cortes (casca, sketch, análise), que têm a vez.
pub(super) fn no_quadro(c: &mut Corte3d, vp: &mut Viewport, rs: &egui_wgpu::RenderState, style: &mut ViewStyle, ctx: &egui::Context, doc: &Document, r: Option<&RecomputeResult>) {
    let planos = if style.secao.is_none() { c.equacoes(vp.bounds) } else { vec![] };
    let (Some(primeiro), Some(r), Some(limites)) = (planos.first(), r, vp.bounds) else {
        corte3d::publicar(None);
        if c.chave.take().is_some() {
            vp.set_tampa(rs, &[], &[]);
        }
        return;
    };
    let quarto = c.so_o_canto();
    style.secao = Some(*primeiro);
    style.mais_secoes = [planos.get(1).copied(), planos.get(2).copied()];
    style.secao_quarto = quarto;
    let v = ctx.global_style().visuals.clone();
    let (texto, campo) = (rgb(v.text_color()), rgb(v.extreme_bg_color));
    let chave = corte3d::Chave { cena: vp.montagens, planos: planos.iter().map(|p| p.map(f32::to_bits)).collect(), quarto, cores: [texto, campo] };
    let livres: Vec<usize> = r.bodies.iter().enumerate().filter(|(_, b)| c.nao_cortam.contains(&b.collector)).map(|(i, _)| i).collect();
    if c.chave.as_ref() != Some(&chave) {
        let tema = crate::theme::piece_colors().0;
        let corpos: Vec<corte3d::Corpo> = r
            .bodies
            .iter()
            .filter(|b| !c.nao_cortam.contains(&b.collector))
            .filter_map(|b| {
                let col = doc.collectors.iter().find(|x| x.id == b.collector).filter(|x| doc.corpo_mostrado(x))?;
                let cor = doc.aparencia_do_coletor(col).color;
                let cor = if cor == crate::theme::PECA_PADRAO { tema.unwrap_or(cor) } else { cor };
                Some(corte3d::Corpo { id: b.collector, cor, posicoes: &b.mesh.positions, indices: &b.mesh.indices })
            })
            .collect();
        let (secoes, faces, linhas) = corte3d_planos::tampar(&corpos, &planos, quarto, (limites.1 - limites.0).length(), texto, campo);
        c.secoes = secoes;
        vp.set_tampa(rs, &faces, &linhas);
        c.chave = Some(chave);
    }
    corte3d::publicar(Some(corte3d::Mascara { planos, quarto, livres, tampas: c.secoes.iter().map(|s| (s.plano, s.segs.clone())).collect() }));
}

/// Ponto da face cortada sob o ponteiro, já encaixado num canto ou no contorno.
fn ponto_na_tampa(c: &Corte3d, limites: (Vec3, Vec3), cam: &Camera, rect: Rect, pos: Pos2) -> Option<Vec3> {
    let (o, d) = cam.ray(rect, pos);
    // com mais de um plano vale a tampa mais perto de quem olha
    let achados = c.equacoes(Some(limites)).into_iter().enumerate().filter_map(|(k, p)| ponto_no_plano(c, k, p, (o, d), cam, rect));
    achados.min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
}

/// Distância pelo raio e ponto na tampa do plano `k`.
fn ponto_no_plano(c: &Corte3d, k: usize, p: [f32; 4], (o, d): (Vec3, Vec3), cam: &Camera, rect: Rect) -> Option<(f32, Vec3)> {
    let n = Vec3::new(p[0], p[1], p[2]);
    let dn = d.dot(n);
    if dn.abs() < 1e-6 {
        return None;
    }
    let t = (p[3] - o.dot(n)) / dn;
    let q = o + d * t;
    let (u, v) = corte3d::base(n);
    let uv = Vec2::new(q.dot(u), q.dot(v));
    let alcance = 10. / cam.px_por_mm((q - cam.eye()).length(), rect.height());
    let s = c.secoes.iter().filter(|s| s.plano == k).find(|s| corte3d::contem(&s.segs, uv) || corte3d::encaixar(&s.segs, uv, alcance) != uv)?;
    let e = corte3d::encaixar(&s.segs, uv, alcance);
    Some((t, u * e.x + v * e.y + n * q.dot(n)))
}

/// Contorno do plano `k` e a seta que o arrasta.
fn alca_do_plano(ui: &mut egui::Ui, rect: Rect, cam: &Camera, limites: (Vec3, Vec3), c: &mut Corte3d, k: usize) {
    let Some(&plano) = c.lista().get(k) else { return };
    let n = plano.normal;
    let pos = plano.posicao(limites);
    let (u, v) = corte3d::base(n);
    let meio = (limites.0 + limites.1) / 2.;
    let centro = meio + n * (pos - meio.dot(n));
    let (ua, ub) = corte3d::faixa(limites, u);
    let (va, vb) = corte3d::faixa(limites, v);
    let folga = (limites.1 - limites.0).length() * 0.04;
    let canto = |a: f32, b: f32| centro + u * (a - centro.dot(u)) + v * (b - centro.dot(v));
    let quadro = [canto(ua - folga, va - folga), canto(ub + folga, va - folga), canto(ub + folga, vb + folga), canto(ua - folga, vb + folga)];
    // com vários planos, o que o painel edita fica mais forte
    let cor = ui.visuals().selection.stroke.color.gamma_multiply(if c.ativo == k { 1. } else { 0.5 });
    let pintor = ui.painter_at(rect);
    let tela: Vec<Pos2> = quadro.iter().filter_map(|p| cam.project(rect, *p)).collect();
    if tela.len() == 4 {
        pintor.add(egui::Shape::closed_line(tela, Stroke::new(1.5, cor)));
    }
    // alça: seta na borda do quadro, para não ficar em cima da peça
    let pe = canto(ub + folga, (va + vb) / 2.);
    let por_mm = cam.px_por_mm((pe - cam.eye()).length(), rect.height());
    let ponta = pe + n * (48. / por_mm);
    if let (Some(a), Some(b)) = (cam.project(rect, pe), cam.project(rect, ponta)) {
        // olhando de topo para o plano a seta some: arrasta-se para cima e para baixo
        let de_topo = (b - a).length() < 12.;
        let b = if de_topo { a + egui::vec2(0., -48.) } else { b };
        let area = Rect::from_center_size(b, egui::Vec2::splat(24.));
        let alca = ui.interact(area.union(Rect::from_center_size(a, egui::Vec2::splat(14.))), egui::Id::unique(("corte3d_alca", k)), egui::Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab);
        let forte = if alca.hovered() || alca.dragged() { 3.5 } else { 2.5 };
        let dir = (b - a).normalized();
        let lado = egui::vec2(-dir.y, dir.x);
        pintor.line_segment([a, b - dir * 8.], Stroke::new(forte, cor));
        pintor.add(egui::Shape::convex_polygon(vec![b + dir * 3., b - dir * 10. + lado * 7., b - dir * 10. - lado * 7.], cor, Stroke::NONE));
        pintor.circle_filled(a, 4., cor);
        if alca.dragged() {
            let delta = alca.drag_delta();
            let mm = if de_topo {
                -delta.y / por_mm
            } else {
                let v = b - a;
                delta.dot(v) / v.length_sq() * (48. / por_mm)
            };
            let (lo, hi) = corte3d::faixa(limites, n);
            c.ativo = k;
            c.trocar(k, Plano { pos: Some((pos + mm).clamp(lo, hi)), ..plano });
            ui.ctx().request_repaint();
        }
        if alca.hovered() || alca.dragged() {
            crate::corte3d_ui::etiqueta(&pintor, b + egui::vec2(10., -8.), &crate::ui_ext::dec(format!("{pos:.2} mm")));
        }
    }
}

impl App {
    pub(crate) fn corte3d_alternar(&mut self) {
        if self.corte3d.ligado {
            self.corte3d_desligar();
        } else {
            self.corte3d.ligado = true;
            self.scene_dirty = true;
        }
    }

    fn corte3d_desligar(&mut self) {
        self.corte3d.desligar();
        self.scene_dirty = true;
    }

    /// Plano desenhado com a alça que o arrasta, e a régua.
    pub(super) fn corte3d_na_vista(&mut self, ui: &mut egui::Ui, rect: Rect, cam: &Camera, resp: &egui::Response) {
        if !self.corte3d.ligado {
            return;
        }
        let Some(limites) = self.viewport.as_ref().and_then(|v| v.bounds) else { return };
        let c = &mut self.corte3d;
        for k in 0..c.lista().len() {
            alca_do_plano(ui, rect, cam, limites, c, k);
        }
        let cor = ui.visuals().selection.stroke.color;
        let pintor = ui.painter_at(rect);
        if !c.medir {
            return;
        }
        if resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos().and_then(|m| ponto_na_tampa(c, limites, cam, rect, m)) {
                if c.pontos.len() >= 2 {
                    c.pontos.clear();
                }
                c.pontos.push(p);
            }
        }
        let sob = resp.hover_pos().and_then(|m| ponto_na_tampa(c, limites, cam, rect, m));
        let marcas: Vec<Vec3> = c.pontos.iter().copied().chain(sob).collect();
        for p in &marcas {
            if let Some(s) = cam.project(rect, *p) {
                pintor.circle(s, 4., Color32::TRANSPARENT, Stroke::new(2., cor));
            }
        }
        if let [a, b] = c.pontos[..] {
            if let (Some(sa), Some(sb)) = (cam.project(rect, a), cam.project(rect, b)) {
                pintor.line_segment([sa, sb], Stroke::new(2., cor));
                crate::corte3d_ui::etiqueta(&pintor, sa.lerp(sb, 0.5), &crate::ui_ext::dec(format!("{:.2} mm", a.distance(b))));
            }
        }
    }

    /// Painel do corte, aberto enquanto ele estiver ligado.
    pub(super) fn corte3d_painel(&mut self, ctx: &egui::Context) {
        if !self.corte3d.ligado || self.settings.bench == crate::settings::Bench::Desenho {
            return;
        }
        let Some(limites) = self.viewport.as_ref().and_then(|v| v.bounds) else { return };
        let asm = self.asm.as_ref().filter(|_| self.in_asm());
        let doc = asm.map_or(&self.open.doc, |s| &s.view_doc);
        let corpos: Vec<(Id, String)> = doc.collectors.iter().filter(|c| doc.corpo_mostrado(c)).map(|c| (c.id, c.name.clone())).collect();
        // face plana escolhida no 3D: o plano de corte pode nascer dela
        let face = self.picks.iter().rev().find_map(|p| match *p {
            crate::picking::Pick::Face { body, face, point, normal, .. } => {
                let r = asm.map_or(self.result.as_ref(), |s| s.view.as_ref())?;
                let plana = crate::picking::mesh_of(r, body)?.face_info.get(face)?.kind == 0;
                plana.then_some((Vec3::from(point), Vec3::from(normal)))
            }
            _ => None,
        });
        let olho = self.viewport.as_ref().map_or(Vec3::ZERO, |v| v.camera.eye());
        let mut aberto = true;
        let antes = self.corte3d.nao_cortam.clone();
        let c = &mut self.corte3d;
        let guardar = crate::paineis::encaixado(ctx, "corte3d", tr("Corte 3D"), &mut aberto, 260., |ui| crate::corte3d_ui::painel(ui, c, limites, face, &corpos, olho));
        if antes != self.corte3d.nao_cortam {
            self.corte3d.chave = None;
            self.scene_dirty = true;
        }
        if guardar == Some(true) {
            self.corte3d_guardar_vista();
        }
        if !aberto {
            self.corte3d_desligar();
        }
    }

    /// Guarda a câmera e o corte como um ponto de vista da peça (ou da montagem aberta).
    pub(crate) fn corte3d_guardar_vista(&mut self) {
        let Some(vp) = self.viewport.as_ref() else { return };
        let nome = format!("{} {}", tr("Corte"), self.open.doc.views.len() + 1);
        let mut v = crate::cena_ui::vista_de(nome.clone(), &vp.camera);
        v.corte = self.corte3d.salvo(vp.bounds);
        self.open.doc.views.push(v);
        self.open.modified = true;
        self.toast(format!("{}: {nome}. {}", tr("Ponto de vista guardado"), tr("Espaço abre a lista das vistas.")), false);
    }

    /// `FENKRA_DEMO_CORTE3D="eixo:z,pos:12,inverte,nao:0,medir:u:v:u:v"` (capturas sem mouse).
    /// `mais:x:40` ou `mais:y:10:inverte` soma um plano; `quarto` tira só o canto entre eles.
    pub(super) fn corte3d_demo(&mut self, spec: &str) {
        let ids: Vec<Id> = match &self.asm {
            Some(s) => s.asm.nodes.iter().filter(|n| !matches!(n.kind, fenkra_montagem::NodeKind::Group)).map(|n| n.id).collect(),
            None => self.open.doc.collectors.iter().map(|c| c.id).collect(),
        };
        let c = &mut self.corte3d;
        c.ligado = true;
        for parte in spec.split(',') {
            let v: Vec<&str> = parte.split(':').collect();
            let num = |i: usize| v.get(i).and_then(|x| x.parse::<f32>().ok()).unwrap_or(0.);
            match v[0] {
                "eixo" => c.normal = match v.get(1) {
                    Some(&"x") => Vec3::X,
                    Some(&"y") => Vec3::Y,
                    _ => Vec3::Z,
                },
                "pos" => c.pos = Some(num(1)),
                "inverte" => c.inverte = true,
                "mais" => {
                    let normal = match v.get(1) {
                        Some(&"x") => Vec3::X,
                        Some(&"y") => Vec3::Y,
                        _ => Vec3::Z,
                    };
                    let mut lista = c.lista();
                    lista.push(Plano { normal, pos: v.get(2).map(|_| num(2)), inverte: v.get(3) == Some(&"inverte") });
                    c.por_lista(&lista);
                }
                "quarto" => c.quarto = true,
                "nao" => c.nao_cortam.extend(ids.get(num(1) as usize)),
                "medir" => {
                    c.medir = true;
                    if v.len() == 5 {
                        let p = c.pos.unwrap_or(0.);
                        let (u, w) = corte3d::base(c.normal);
                        c.pontos = vec![u * num(1) + w * num(2) + c.normal * p, u * num(3) + w * num(4) + c.normal * p];
                    }
                }
                _ => {}
            }
        }
    }
}
