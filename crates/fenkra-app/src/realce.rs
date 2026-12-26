// SPDX-License-Identifier: LGPL-2.1-or-later
//! B608: como o escolhido aparece no 3D. Contorno nítido, véu leve que não esconde o material e, no
//! escolhido, um contorno de apoio (distingue sem depender de cor). As cores são papéis de `estilo`.

use crate::estilo::{self, Entidade, Estado};
use crate::render::{Camera, LineVertex, Scene};
use eframe::egui::{self, epaint::Mesh as Malha2d, Color32, Pos2, Rect, Stroke};
use fenkra_kernel::Mesh;
use glam::Vec3;

/// Acima disso a face fica só no contorno: o véu não pode pesar a cada quadro (B361).
const MAX_TRIANGULOS_DO_VEU: usize = 6000;

fn com_alfa(c: Color32, a: f32) -> Color32 {
    crate::theme::cor_com_alfa([c.r(), c.g(), c.b()], (a * 255.).round() as u8)
}

/// Linha do realce: o contorno de apoio por baixo, quando há, e o traço na cor do papel.
pub fn linha(p: &egui::Painter, pts: Vec<Pos2>, e: Estado, o: Entidade) {
    if pts.len() < 2 {
        return;
    }
    let pal = estilo::atual();
    let largura = pal.largura(e, o);
    if let Some((halo, sobra)) = pal.halo(e) {
        p.add(egui::Shape::line(pts.clone(), Stroke::new(largura + sobra, halo)));
    }
    p.add(egui::Shape::line(pts, Stroke::new(largura, pal.cor(e))));
}

/// Cor do véu de uma entidade num estado.
pub fn cor_do_veu(e: Estado, o: Entidade) -> Color32 {
    let pal = estilo::atual();
    com_alfa(pal.cor(e), pal.veu(e, o))
}

/// Véu da face: só os triângulos virados para quem olha, para a face curva não escurecer em dobro.
pub fn veu_da_face(p: &egui::Painter, m: &Mesh, face: usize, cam: &Camera, rect: Rect, e: Estado) {
    let cor = cor_do_veu(e, Entidade::Face);
    let Some(&ini) = m.face_ranges.get(face) else { return };
    let fim = m.face_ranges.get(face + 1).map_or(m.indices.len(), |x| *x as usize).min(m.indices.len());
    let ini = (ini as usize).min(fim);
    if cor.a() == 0 || (fim - ini) / 3 > MAX_TRIANGULOS_DO_VEU {
        return;
    }
    let v3 = |a: &[f32], i: u32| Vec3::new(a[i as usize * 3], a[i as usize * 3 + 1], a[i as usize * 3 + 2]);
    let olho = cam.eye();
    let mut malha = Malha2d::default();
    for t in m.indices[ini..fim].chunks_exact(3) {
        if v3(&m.normals, t[0]).dot(olho - v3(&m.positions, t[0])) <= 0. {
            continue;
        }
        let tela: Vec<Pos2> = t.iter().filter_map(|i| cam.project(rect, v3(&m.positions, *i))).collect();
        if tela.len() == 3 {
            let n = malha.vertices.len() as u32;
            tela.into_iter().for_each(|q| malha.colored_vertex(q, cor));
            malha.add_triangle(n, n + 1, n + 2);
        }
    }
    if !malha.is_empty() {
        p.add(egui::Shape::mesh(malha));
    }
}

/// Face escolhida por um comando aberto, na cena: véu leve na cor do papel e o contorno dela. `erro`
/// troca a cor pela de erro e reforça o véu, para mostrar onde falhou.
pub fn face_escolhida(s: &mut Scene, m: &Mesh, fi: usize, erro: Option<[u8; 3]>) {
    let pal = estilo::atual();
    let cor = erro.unwrap_or(pal.referencia.cor);
    let alfa = if erro.is_some() { 0.2 } else { pal.veu(Estado::Referencia, Entidade::Face) };
    if alfa > 0. {
        crate::previa::face_fantasma_com(&mut s.ghost, m, fi, cor, alfa);
    }
    let mut laco = crate::realce_face::contorno_externo(m, fi);
    if laco.is_empty() {
        laco = crate::realce_face::contorno_da_malha(m, fi);
    }
    let col = estilo::linear(cor, 1.);
    // o traço cheio vai na linha grossa, com profundidade; o sempre visível fica bem fraco, para o
    // trecho escondido não atravessar o sólido como se estivesse na frente
    let escondido = estilo::linear(cor, if erro.is_some() { 0.45 } else { 0.18 });
    let largura = pal.largura(Estado::Referencia, Entidade::Face);
    for pol in &laco {
        for w in pol.windows(2) {
            s.overlay.push(LineVertex { pos: w[0], col: escondido });
            s.overlay.push(LineVertex { pos: w[1], col: escondido });
        }
        crate::render::push_wide(&mut s.wide, pol, col, largura, 0);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn veu_da_cena_deixa_o_material_visivel_e_o_contorno_existe() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let mut d = fenkra_core::Document::new("b");
        let mut dados = fenkra_core::SketchData::default();
        let mut al = || d.alloc();
        dados.add_rect(&mut al, [0., 0.], [40., 30.], false);
        let sk = d.add_feature(fenkra_core::FeatureKind::Sketch(fenkra_core::Sketch { plane: fenkra_core::PlaneRef::Origin(fenkra_core::OriginPlane::XY), data: dados }));
        d.add_feature(fenkra_core::FeatureKind::Extrude(fenkra_core::Extrude { sketch: sk, op: fenkra_core::BoolOp::Add, extent: fenkra_core::Extent::Blind("20".into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
        let r = fenkra_solidos::recompute(&d);
        let mut s = Scene::default();
        face_escolhida(&mut s, &r.bodies[0].mesh, 0, None);
        assert!(s.ghost.iter().all(|v| v.col[3] <= 0.12), "véu leve");
        assert!(!s.overlay.is_empty() && !s.wide.is_empty(), "contorno");
    }
}
