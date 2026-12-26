// SPDX-License-Identifier: LGPL-2.1-or-later
//! Seleção na viewport: faces, arestas, vértices e planos (com filtro de seleção).
//! Prioridade: vértice > aresta > face/plano, respeitando o que está na frente.

use crate::render::Camera;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use glam::Vec3;
use fenkra_core::{Document, Id, OriginPlane, PlaneRef};
use fenkra_solidos::RecomputeResult;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pick {
    Face { body: usize, face: usize, owner: Id, point: [f32; 3], normal: [f32; 3] },
    Edge { body: usize, edge: usize, mid: [f32; 3] },
    Vertex { body: usize, pos: [f32; 3] },
    Plane(PlaneRef),
    /// ponto, linha ou curva de referência
    Geo(Id),
    /// curva de um sketch (subelemento)
    SkCurve { sketch: Id, curve: Id, at: [f32; 3] },
    /// ponto de um sketch (subelemento)
    SkPoint { sketch: Id, point: Id, pos: [f32; 3] },
    /// vértice de uma linha/polilinha/spline de referência
    CurveVtx { curve: Id, index: usize, pos: [f32; 3] },
}

impl Pick {
    /// Ponto 3D do que foi escolhido (para o centro da órbita, B542): o ponto do clique na face, o
    /// vértice, o meio da aresta, o ponto do sketch ou de referência. Plano e curva de referência
    /// inteira não têm um ponto só.
    pub fn ponto_3d(&self, r: Option<&RecomputeResult>) -> Option<[f32; 3]> {
        match *self {
            Pick::Face { point, .. } => Some(point),
            Pick::Vertex { pos, .. } | Pick::SkPoint { pos, .. } | Pick::CurveVtx { pos, .. } => Some(pos),
            Pick::Edge { mid, .. } => Some(mid),
            Pick::SkCurve { at, .. } => Some(at),
            Pick::Geo(id) => r?.points.iter().find(|p| p.id == id).map(|p| p.p.map(|v| v as f32)),
            Pick::Plane(_) => None,
        }
    }

    /// Nome do que foi escolhido (B577): "Dono · Face n", "Dono · Face n · Aresta m" ou "... · Vértice k",
    /// pela hierarquia de nomes do último cálculo; nunca o índice nem a coordenada (essa fica na dica,
    /// ver [`Pick::dica`]).
    pub fn label(&self, doc: &Document) -> String {
        let tr = |s: &str| crate::i18n::tr(s).to_string();
        let tabela = crate::ref_nome::tabela();
        match self {
            Pick::Face { body, face, owner, .. } => match tabela.as_ref().and_then(|t| t.face_de(*body, *face).map(|f| t.nome_da_face(doc, f, &tr))) {
                Some(n) => n,
                None => format!("{} {}", crate::i18n::tr("Face de"), doc.name_of(*owner)),
            },
            Pick::Edge { body, edge, .. } => match tabela.as_ref().and_then(|t| t.aresta_de(*body, *edge).map(|a| t.nome_da_aresta(doc, a, &tr))) {
                Some(n) => n,
                None if *body >= SURF_BASE => crate::i18n::tr("Aresta de superfície").into(),
                None => crate::i18n::tr("Aresta").into(),
            },
            Pick::Vertex { body, pos } => match tabela.as_ref().and_then(|t| t.aresta_com_ponta(*body, *pos).map(|(a, k)| t.nome_do_vertice(doc, a, k, &tr))) {
                Some(n) => n,
                None => crate::i18n::tr("Vértice").into(),
            },
            Pick::Plane(p) => crate::scene::plane_ref_name(doc, p),
            Pick::Geo(id) => doc.name_of(*id),
            Pick::SkCurve { sketch, curve, .. } => doc.nome_no_sketch(*sketch, *curve),
            Pick::SkPoint { sketch, point, .. } => crate::ref_nome::ponto_do_sketch(doc, *sketch, *point),
            Pick::CurveVtx { curve, index, .. } => format!("{} · vértice {}", doc.name_of(*curve), index + 1),
        }
    }
}

impl Pick {
    /// Dica do nome (B577): a posição do elemento, que é só informação e nunca identidade.
    pub fn dica(&self) -> Option<String> {
        match self {
            Pick::Face { point, .. } => Some(crate::app::p3(point, 1)),
            Pick::Edge { mid, .. } => Some(crate::app::p3(mid, 1)),
            Pick::Vertex { pos, .. } => Some(crate::app::p3(pos, 1)),
            _ => None,
        }
    }
}

pub struct Filter {
    pub faces: bool,
    pub edges: bool,
    pub vertices: bool,
    pub planes: bool,
    /// ambiente de ocultos: só o que está oculto é selecionável
    pub hidden_env: bool,
    /// sketch em edição (as curvas dele não entram como subelementos)
    pub exclude_sketch: Option<Id>,
    /// comando aberto: o que só existe na prévia dele não entra na seleção
    pub fantasma: Option<Id>,
    /// B467: os planos da Origem desligados em Exibir não entram na seleção por clique
    pub planos_origem: bool,
    /// B467: idem para os planos de referência
    pub planos_ref: bool,
}

/// O que sai da seleção em um corpo com prévia: faces do comando aberto, arestas que só tocam
/// nelas e vértices que só essas arestas usam. Aresta entre fantasma e peça continua valendo,
/// porque ela já era da peça.
struct Mascara {
    faces: Vec<bool>,
    arestas: Vec<bool>,
    vertices: Vec<bool>,
}

impl Mascara {
    fn de(m: &fenkra_kernel::Mesh, owners: &[Id], id: Id) -> Option<Self> {
        let faces: Vec<bool> = (0..m.face_ranges.len()).map(|i| owners.get(i) == Some(&id)).collect();
        if !faces.iter().any(|x| *x) {
            return None;
        }
        let fant = |k: u32| faces.get(k as usize).copied();
        let arestas: Vec<bool> = m.edge_faces.iter().map(|[a, b]| fant(*a).unwrap_or(true) && fant(*b).unwrap_or(true)).collect();
        // ponta de aresta que fica: o vértice dela fica também
        let grade = |p: &[f32]| [(p[0] * 1000.).round() as i64, (p[1] * 1000.).round() as i64, (p[2] * 1000.).round() as i64];
        let nseg = m.edges.len() / 6;
        let mut ficam = std::collections::HashSet::new();
        for e in (0..m.edge_ranges.len()).filter(|e| !arestas.get(*e).copied().unwrap_or(false)) {
            let s0 = m.edge_ranges[e] as usize;
            let s1 = m.edge_ranges.get(e + 1).map(|x| *x as usize).unwrap_or(nseg);
            if s1 > s0 {
                ficam.insert(grade(&m.edges[s0 * 6..s0 * 6 + 3]));
                ficam.insert(grade(&m.edges[(s1 - 1) * 6 + 3..s1 * 6]));
            }
        }
        let vertices = m.vertices.chunks_exact(3).map(|p| !ficam.contains(&grade(p))).collect();
        Some(Mascara { faces, arestas, vertices })
    }
    fn tri(&self, m: &fenkra_kernel::Mesh, ti: usize) -> bool {
        self.faces[m.face_ranges.partition_point(|&x| x as usize <= ti * 3).saturating_sub(1)]
    }
}

/// Máscara de cada corpo em parte fantasma (o corpo todo fantasma nem chega em `pickable`).
fn mascaras(r: &RecomputeResult, f: &Filter) -> std::collections::HashMap<usize, Mascara> {
    let Some(id) = f.fantasma else { return Default::default() };
    r.bodies.iter().enumerate().filter_map(|(bi, b)| Mascara::de(&b.mesh, &b.face_owner, id).map(|x| (bi, x))).collect()
}

/// Índice de "corpo" das superfícies de referência nas seleções (faces/arestas/vértices de
/// superfície usam `body = SURF_BASE + índice em r.surfaces`).
pub const SURF_BASE: usize = 1 << 20;

/// Malha do corpo ou da superfície de referência indicada.
pub fn mesh_of(r: &RecomputeResult, body: usize) -> Option<&fenkra_kernel::Mesh> {
    if body >= SURF_BASE {
        r.surfaces.get(body - SURF_BASE).map(|s| &s.mesh)
    } else {
        r.bodies.get(body).map(|b| &b.mesh)
    }
}

/// Posição atual de um ponto de entrada (no resultado do último cálculo).
pub fn point_pos(r: &RecomputeResult, p: &fenkra_core::PointRef) -> Option<[f64; 3]> {
    use fenkra_core::PointRef as P;
    match *p {
        P::Origin => Some([0.; 3]),
        P::Fixed(q) => Some(q),
        P::Vertex { point, .. } | P::Center { point, .. } | P::OnFace { point, .. } => Some(point),
        P::Ref(id) => r.points.iter().find(|x| x.id == id).map(|x| x.p),
        P::SketchPoint { sketch, point } => {
            let s = r.sketches.iter().find(|s| s.feature == sketch)?;
            s.pt_ids.iter().find(|(i, _)| *i == point).map(|(_, q)| q.map(|v| v as f64))
        }
        P::CurveVertex { curve, index } => {
            let c = r.curves.iter().find(|c| c.id == curve)?;
            c.verts.get(index).copied().or_else(|| c.pts.get(c.pts.len() / 2).copied())
        }
    }
}

/// Polilinha atual de uma curva de entrada.
pub fn curve_pts(r: &RecomputeResult, c: &fenkra_core::CurveRef) -> Option<Vec<[f64; 3]>> {
    use fenkra_core::CurveRef as C;
    match c {
        C::Axis(a) => {
            let d = fenkra_solidos::origin_axis(*a);
            Some(vec![d.map(|x| -100. * x), d.map(|x| 100. * x)])
        }
        C::Ref(id) => r.curves.iter().find(|x| x.id == *id).map(|x| x.pts.clone()),
        C::Edge(p) | C::BodyEdge { pts: p, .. } => Some(p.clone()),
        C::SketchLine { sketch, entity } | C::SketchCurve { sketch, curve: entity } => {
            let s = r.sketches.iter().find(|s| s.feature == *sketch)?;
            // B578: um domínio no lugar da curva: as curvas dele na ordem do percurso
            if let Some(d) = s.dominios.iter().find(|d| d.feature == *entity) {
                let p = |q: &[f32; 3]| q.map(|v| v as f64);
                return Some(d.lines.first().map(p).into_iter().chain(d.lines.iter().skip(1).step_by(2).map(p)).collect());
            }
            s.ents.iter().find(|(i, ..)| i == entity).map(|(_, _, p)| p.iter().map(|q| q.map(|v| v as f64)).collect())
        }
        C::Segment { curve, index } => {
            let c = r.curves.iter().find(|x| x.id == *curve)?;
            Some(vec![*c.verts.get(*index)?, *c.verts.get(*index + 1)?])
        }
    }
}

/// Superfície de referência de uma seleção (se for de superfície).
pub fn surface_of(r: &RecomputeResult, body: usize) -> Option<Id> {
    if body >= SURF_BASE {
        r.surfaces.get(body - SURF_BASE).map(|s| s.id)
    } else {
        None
    }
}

fn v3(p: &[f32]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}

fn seg_dist(p: Pos2, a: Pos2, b: Pos2) -> (f32, f32) {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0., 1.);
    ((a + ab * t - p).length(), t)
}

/// Interseção raio–triângulo (Möller–Trumbore).
pub(crate) fn ray_tri(o: Vec3, d: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    let (e1, e2) = (b - a, c - a);
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1. / det;
    let s = o - a;
    let u = s.dot(p) * inv;
    if !(0. ..=1.).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = d.dot(q) * inv;
    if v < 0. || u + v > 1. {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t > 0.).then_some(t)
}

/// Tamanho de referência dos planos (igual ao usado na cena).
pub fn plane_size(r: &RecomputeResult) -> f32 {
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    for b in &r.bodies {
        for p in b.mesh.positions.chunks_exact(3) {
            lo = lo.min(v3(p));
            hi = hi.max(v3(p));
        }
    }
    if lo.x > hi.x {
        60.
    } else {
        (hi - lo).max_element().max(20.) * 0.6
    }
}

/// Malhas selecionáveis agora: corpos e superfícies de referência visíveis (no ambiente de
/// ocultos, as ocultas), com o código de "corpo" e a superfície dona (se for de superfície).
fn pickable<'a>(r: &'a RecomputeResult, doc: &Document, f: &Filter) -> Vec<(usize, &'a fenkra_kernel::Mesh, Option<Id>)> {
    let mut out = vec![];
    for (bi, b) in r.bodies.iter().enumerate() {
        let vis = doc.collectors.iter().find(|c| c.id == b.collector).is_none_or(|c| doc.corpo_mostrado(c));
        let todo_fantasma = f.fantasma.is_some_and(|id| !b.face_owner.is_empty() && b.face_owner.iter().all(|w| *w == id));
        if vis != f.hidden_env && !todo_fantasma && !doc.camada_trava(b.collector) {
            out.push((bi, &b.mesh, None));
        }
    }
    {
        for (si, sf) in r.surfaces.iter().enumerate() {
            // B511: a forma livre aberta é superfície de resultado: escolhível mesmo sem o filtro de referências
            if !f.planes && doc.reference(sf.id).is_some() {
                continue;
            }
            let vis = doc.superficie_mostrada(sf.id);
            if vis != f.hidden_env && f.fantasma != Some(sf.id) && !doc.camada_trava(sf.id) {
                out.push((SURF_BASE + si, &sf.mesh, Some(sf.id)));
            }
        }
    }
    out
}

pub fn pick(r: &RecomputeResult, doc: &Document, cam: &Camera, rect: Rect, pos: Pos2, f: &Filter) -> Option<Pick> {
    pick_com_caixas(r, doc, cam, rect, pos, f, None)
}

#[cfg(test)]
mod testes_caixas {
    use super::*;

    #[test]
    fn raio_reconhece_a_caixa_e_a_folga() {
        let c = ([0., 0., 0.], [10., 10., 10.]);
        let baixo = Vec3::new(0., 0., -1.);
        assert!(raio_na_caixa(Vec3::new(5., 5., 100.), baixo, &c, 0.));
        assert!(!raio_na_caixa(Vec3::new(15., 5., 100.), baixo, &c, 0.));
        assert!(raio_na_caixa(Vec3::new(15., 5., 100.), baixo, &c, 6.), "aresta a poucos pixels da caixa");
        assert!(!raio_na_caixa(Vec3::new(5., 5., -100.), baixo, &c, 0.), "a caixa ficou atrás do raio");
    }

    #[test]
    fn caixas_nao_mudam_o_que_a_selecao_acha() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let r = fenkra_solidos::recompute(&fenkra_solidos::example_document());
        let d = fenkra_solidos::example_document();
        let cx: Vec<_> = r.bodies.iter().filter_map(|b| fenkra_montagem::lod::caixa_de(&b.mesh)).collect();
        let cam = Camera { dist: 400., ..Default::default() };
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let f = Filter { faces: true, edges: true, vertices: true, planes: false, hidden_env: false, exclude_sketch: None, fantasma: None, planos_origem: true, planos_ref: true };
        let mut achou = 0;
        for x in (0..800).step_by(53) {
            for y in (0..600).step_by(47) {
                let p = Pos2::new(x as f32, y as f32);
                let a = pick(&r, &d, &cam, rect, p, &f);
                achou += a.is_some() as u32;
                assert_eq!(a, pick_com_caixas(&r, &d, &cam, rect, p, &f, Some(&cx)));
            }
        }
        assert!(achou > 0);
    }
}

/// Ao criar sketch (B59): planos oferecidos antes das faces. Se o ponteiro está sobre um plano
/// visível, ele vence a face da peça na frente; senão `None` e vale a seleção normal.
/// O plano vale mesmo atrás da peça: ele é desenhado translúcido por cima dela.
pub fn plano_primeiro(r: &RecomputeResult, doc: &Document, cam: &Camera, rect: Rect, pos: Pos2, f: &Filter) -> Option<Pick> {
    let (o, d) = cam.ray(rect, pos);
    let ref_ok = |id: Id| doc.reference(id).is_some_and(|x| doc.ref_shown(x) != f.hidden_env && !doc.camada_trava(id));
    let size = plane_size(r);
    let mut best: Option<(f32, PlaneRef)> = None;
    for pl in &r.planes {
        let vis = match pl.id {
            Some(id) => ref_ok(id) && f.planos_ref,
            None => doc.origin_visible && !f.hidden_env && f.planos_origem,
        };
        if !vis {
            continue;
        }
        let fr = &pl.frame;
        let n = Vec3::from(fr.normal.map(|x| x as f32));
        let po = Vec3::from(fr.origin.map(|x| x as f32));
        let den = d.dot(n);
        if den.abs() < 1e-6 {
            continue;
        }
        let t = (po - o).dot(n) / den;
        if t <= 0. {
            continue;
        }
        let hit = o + d * t - po;
        let (x, y) = (Vec3::from(fr.x.map(|v| v as f32)), Vec3::from(fr.y().map(|v| v as f32)));
        let h = crate::origem3d::meia_atual(size * if pl.id.is_some() { 0.45 } else { 0.5 });
        if hit.dot(x).abs() <= h && hit.dot(y).abs() <= h && best.is_none_or(|(bt, _)| t < bt) {
            let pr = match pl.id {
                Some(id) => PlaneRef::Datum(id),
                None => PlaneRef::Origin(match pl.name.as_str() {
                    "XY" => OriginPlane::XY,
                    "XZ" => OriginPlane::XZ,
                    _ => OriginPlane::YZ,
                }),
            };
            best = Some((t, pr));
        }
    }
    best.map(|(_, p)| Pick::Plane(p))
}

#[cfg(test)]
mod testes_plano_primeiro {
    use super::*;

    #[test]
    fn plano_vence_a_face_da_frente_so_quando_pedido() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        // caixa de 10 em cima do plano XY, vista de cima: o raio pega o topo da caixa antes do plano
        let mut d = Document::new("t");
        d.add_feature(fenkra_core::FeatureKind::Primitive(fenkra_core::Primitive { kind: fenkra_core::PrimKind::Caixa, plane: PlaneRef::Origin(OriginPlane::XY), a: "10".into(), b: "10".into(), c: "10".into(), d: "0".into(), op: fenkra_core::BoolOp::Add }));
        let r = fenkra_solidos::recompute(&d);
        let mut cam = Camera { dist: 200., ..Default::default() };
        cam.set_view(0., std::f32::consts::FRAC_PI_2 - 0.01);
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let f = Filter { faces: true, edges: false, vertices: false, planes: true, hidden_env: false, exclude_sketch: None, fantasma: None, planos_origem: true, planos_ref: true };
        let c = cam.project(rect, Vec3::new(2., 2., 10.)).expect("o topo aparece na tela");
        assert!(matches!(pick(&r, &d, &cam, rect, c, &f), Some(Pick::Face { .. })), "a seleção normal pega a face");
        assert!(matches!(plano_primeiro(&r, &d, &cam, rect, c, &f), Some(Pick::Plane(PlaneRef::Origin(OriginPlane::XY)))), "ao criar sketch o plano vem antes");
        // fora do quadrado dos planos não há plano a oferecer
        assert!(plano_primeiro(&r, &d, &cam, rect, Pos2::new(1., 1.), &f).is_none());
    }

    /// B467: plano desligado em Exibir não é selecionável: nem na seleção normal nem ao criar sketch.
    #[test]
    fn plano_desligado_no_filtro_nao_entra_na_selecao() {
        let d = Document::new("t");
        let r = fenkra_solidos::recompute(&d);
        let mut cam = Camera { dist: 200., ..Default::default() };
        cam.set_view(0., std::f32::consts::FRAC_PI_2 - 0.01);
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let filtro = |origem, refs| Filter { faces: true, edges: false, vertices: false, planes: true, hidden_env: false, exclude_sketch: None, fantasma: None, planos_origem: origem, planos_ref: refs };
        let c = cam.project(rect, Vec3::new(2., 2., 0.)).expect("o plano XY aparece");
        assert!(matches!(pick(&r, &d, &cam, rect, c, &filtro(true, true)), Some(Pick::Plane(PlaneRef::Origin(OriginPlane::XY)))), "ligado: seleciona");
        assert!(plano_primeiro(&r, &d, &cam, rect, c, &filtro(true, true)).is_some());
        assert!(pick(&r, &d, &cam, rect, c, &filtro(false, true)).is_none(), "planos da Origem desligados: o clique atravessa");
        assert!(plano_primeiro(&r, &d, &cam, rect, c, &filtro(false, true)).is_none());
        // desligar os planos de referência não mexe nos da Origem
        assert!(pick(&r, &d, &cam, rect, c, &filtro(true, false)).is_some());
    }
}

/// O raio passa a menos de `folga` da caixa?
pub fn raio_na_caixa(o: Vec3, d: Vec3, caixa: &fenkra_montagem::lod::Caixa, folga: f32) -> bool {
    let (mut t0, mut t1) = (f32::MIN, f32::MAX);
    for k in 0..3 {
        let (lo, hi) = (caixa.0[k] - folga, caixa.1[k] + folga);
        if d[k].abs() < 1e-9 {
            if o[k] < lo || o[k] > hi {
                return false;
            }
            continue;
        }
        let (a, b) = ((lo - o[k]) / d[k], (hi - o[k]) / d[k]);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
    }
    t0 <= t1 && t1 >= 0.
}

/// Seleção com a caixa de cada corpo: quem o raio nem chega perto fica fora antes de olhar triângulo.
/// Na montagem isso é o que mantém o passar do mouse leve, com milhões de triângulos na cena (B125).
pub fn pick_com_caixas(r: &RecomputeResult, doc: &Document, cam: &Camera, rect: Rect, pos: Pos2, f: &Filter, caixas: Option<&[fenkra_montagem::lod::Caixa]>) -> Option<Pick> {
    let (o, d) = cam.ray(rect, pos);
    let mut meshes = pickable(r, doc, f);
    if let Some(cx) = caixas {
        meshes.retain(|(code, ..)| {
            cx.get(*code).is_none_or(|c| {
                // a margem cobre a distância em pixels com que vértices e arestas são pegos
                let centro = (Vec3::from(c.0) + Vec3::from(c.1)) / 2.;
                let meia = (Vec3::from(c.1) - Vec3::from(c.0)).length() / 2.;
                let folga = 12. / cam.px_por_mm((centro - cam.eye()).length() - meia, rect.height());
                raio_na_caixa(o, d, c, folga)
            })
        });
    }
    let masc = mascaras(r, f);
    // referência visível agora? (o resultado traz também as ocultas)
    let ref_ok = |id: Id| doc.reference(id).is_some_and(|x| doc.ref_shown(x) != f.hidden_env && !doc.camada_trava(id));

    // faces (também dão a profundidade para esconder o que está atrás)
    let mut best_face: Option<(f32, usize, usize)> = None;
    for (k, (code, m, _)) in meshes.iter().enumerate() {
        let mk = masc.get(code);
        for (ti, t) in m.indices.chunks_exact(3).enumerate() {
            let p = |i: u32| v3(&m.positions[i as usize * 3..i as usize * 3 + 3]);
            if let Some(dist) = ray_tri(o, d, p(t[0]), p(t[1]), p(t[2])) {
                if mk.is_some_and(|x| x.tri(m, ti)) || crate::corte3d::escondido(*code, o + d * dist) || dist > crate::corte3d::barreira(o, d) {
                    continue;
                }
                if best_face.is_none_or(|(bd, _, _)| dist < bd) {
                    best_face = Some((dist, k, ti));
                }
            }
        }
    }
    let depth_limit = best_face.map(|(t, ..)| t * 1.002 + 0.05).unwrap_or(f32::MAX).min(crate::corte3d::barreira(o, d));
    let depth = |p: Vec3| (p - o).dot(d);

    if f.vertices {
        let mut best: Option<(f32, Pick)> = None;
        for (code, m, _) in &meshes {
            let mk = masc.get(code);
            for (vi, p) in m.vertices.chunks_exact(3).enumerate() {
                let w = v3(p);
                let Some(s) = cam.project(rect, w) else { continue };
                let dd = (s - pos).length();
                if dd < 8. && depth(w) <= depth_limit && best.is_none_or(|(bd, _)| dd < bd) && !mk.is_some_and(|x| x.vertices[vi]) && !crate::corte3d::escondido(*code, w) {
                    best = Some((dd, Pick::Vertex { body: *code, pos: [p[0], p[1], p[2]] }));
                }
            }
        }
        if let Some((_, p)) = best {
            return Some(p);
        }
    }
    // sketches visíveis (exceto o em edição) — seus pontos e curvas são subelementos
    let sk_ok = |id: Id| Some(id) != f.exclude_sketch && doc.feature(id).is_some_and(|x| doc.sketch_hidden(x) == f.hidden_env && !doc.camada_trava(id));
    if f.planes {
        let mut best: Option<(f32, Pick)> = None;
        for c in r.curves.iter().filter(|c| ref_ok(c.id)) {
            for (i, q) in c.verts.iter().enumerate() {
                let w = Vec3::from(q.map(|v| v as f32));
                let Some(s) = cam.project(rect, w) else { continue };
                let dd = (s - pos).length();
                if dd < 7. && depth(w) <= depth_limit && best.is_none_or(|(bd, _)| dd < bd) {
                    best = Some((dd, Pick::CurveVtx { curve: c.id, index: i, pos: w.into() }));
                }
            }
        }
        for sk in r.sketches.iter().filter(|s| sk_ok(s.feature)) {
            for (pid, q) in &sk.pt_ids {
                let w = Vec3::from(*q);
                let Some(s) = cam.project(rect, w) else { continue };
                let dd = (s - pos).length();
                if dd < 7. && depth(w) <= depth_limit && best.is_none_or(|(bd, _)| dd < bd) {
                    best = Some((dd, Pick::SkPoint { sketch: sk.feature, point: *pid, pos: *q }));
                }
            }
        }
        if let Some((_, p)) = best {
            return Some(p);
        }
    }
    // pontos e curvas de referência (só os visíveis)
    if f.planes {
        let mut best: Option<(f32, Pick)> = None;
        for p in r.points.iter().filter(|p| ref_ok(p.id)) {
            let w = Vec3::from(p.p.map(|v| v as f32));
            let Some(s) = cam.project(rect, w) else { continue };
            let dd = (s - pos).length();
            if dd < 8. && depth(w) <= depth_limit && best.is_none_or(|(bd, _)| dd < bd) {
                best = Some((dd, Pick::Geo(p.id)));
            }
        }
        if best.is_none() {
            for c in r.curves.iter().filter(|c| ref_ok(c.id)) {
                for w in c.pts.windows(2) {
                    let (a, b) = (Vec3::from(w[0].map(|v| v as f32)), Vec3::from(w[1].map(|v| v as f32)));
                    let (Some(sa), Some(sb)) = (cam.project(rect, a), cam.project(rect, b)) else { continue };
                    let (dd, t) = seg_dist(pos, sa, sb);
                    if dd < 6. && depth(a.lerp(b, t)) <= depth_limit && best.is_none_or(|(bd, _)| dd < bd) {
                        best = Some((dd, Pick::Geo(c.id)));
                    }
                }
            }
        }
        if best.is_none() {
            for sk in r.sketches.iter().filter(|s| sk_ok(s.feature)) {
                // B578: curva que só está em domínio oculto não aparece nem se escolhe
                for (cid, _, pts) in sk.ents.iter().filter(|e| !doc.curva_em_dominio_oculto(sk.feature, e.0)) {
                    for w in pts.windows(2) {
                        let (a, b) = (Vec3::from(w[0]), Vec3::from(w[1]));
                        let (Some(sa), Some(sb)) = (cam.project(rect, a), cam.project(rect, b)) else { continue };
                        let (dd, t) = seg_dist(pos, sa, sb);
                        if dd < 6. && depth(a.lerp(b, t)) <= depth_limit && best.is_none_or(|(bd, _)| dd < bd) {
                            best = Some((dd, Pick::SkCurve { sketch: sk.feature, curve: *cid, at: a.lerp(b, t).into() }));
                        }
                    }
                }
            }
        }
        if let Some((_, p)) = best {
            return Some(p);
        }
    }
    if f.edges {
        let mut best: Option<(f32, Pick)> = None;
        for (code, m, _) in &meshes {
            for (si, sgm) in m.edges.chunks_exact(6).enumerate() {
                let (a, c) = (v3(&sgm[0..3]), v3(&sgm[3..6]));
                let (Some(sa), Some(sc)) = (cam.project(rect, a), cam.project(rect, c)) else { continue };
                let (dd, t) = seg_dist(pos, sa, sc);
                if dd < 6. && depth(a.lerp(c, t)) <= depth_limit && best.is_none_or(|(bd, _)| dd < bd) && !crate::corte3d::escondido(*code, a.lerp(c, t)) {
                    let e = m.edge_ranges.partition_point(|&x| x as usize <= si).saturating_sub(1);
                    if masc.get(code).is_some_and(|x| x.arestas.get(e).copied().unwrap_or(false)) {
                        continue;
                    }
                    let mid = m.edge_mids.get(e * 3..e * 3 + 3).map(|x| [x[0], x[1], x[2]]).unwrap_or([0.; 3]);
                    best = Some((dd, Pick::Edge { body: *code, edge: e, mid }));
                }
            }
        }
        if let Some((_, p)) = best {
            return Some(p);
        }
    }
    if let Some((t, k, ti)) = best_face {
        let (code, m, surf) = meshes[k];
        // face de corpo (filtro de faces) ou de superfície (selecionável junto com as referências)
        if (surf.is_none() && f.faces) || surf.is_some() {
            let face = m.face_ranges.partition_point(|&x| x as usize <= ti * 3).saturating_sub(1);
            let owner = match surf {
                Some(id) => id,
                None => r.bodies[code].face_owner.get(face).copied().unwrap_or(Id(0)),
            };
            let idx = &m.indices[ti * 3..ti * 3 + 3];
            let p = |i: u32| v3(&m.positions[i as usize * 3..i as usize * 3 + 3]);
            let n = (p(idx[1]) - p(idx[0])).cross(p(idx[2]) - p(idx[0])).normalize_or_zero();
            let n = if n.dot(d) > 0. { -n } else { n };
            let hit = o + d * t;
            return Some(Pick::Face { body: code, face, owner, point: hit.into(), normal: n.into() });
        }
    }
    if f.planes {
        // planos visíveis: clique dentro do quadrado desenhado
        let size = plane_size(r);
        let mut best: Option<(f32, Pick)> = None;
        for pl in &r.planes {
            let vis = match pl.id {
                Some(id) => ref_ok(id) && f.planos_ref,
                None => doc.origin_visible && !f.hidden_env && f.planos_origem,
            };
            if !vis {
                continue;
            }
            let fr = &pl.frame;
            let n = Vec3::from(fr.normal.map(|x| x as f32));
            let po = Vec3::from(fr.origin.map(|x| x as f32));
            let den = d.dot(n);
            if den.abs() < 1e-6 {
                continue;
            }
            let t = (po - o).dot(n) / den;
            if t <= 0. || t > depth_limit {
                continue;
            }
            let hit = o + d * t - po;
            let (x, y) = (Vec3::from(fr.x.map(|v| v as f32)), Vec3::from(fr.y().map(|v| v as f32)));
            let h = crate::origem3d::meia_atual(size * if pl.id.is_some() { 0.45 } else { 0.5 });
            if hit.dot(x).abs() <= h && hit.dot(y).abs() <= h && best.is_none_or(|(bt, _)| t < bt) {
                let pr = match pl.id {
                    Some(id) => PlaneRef::Datum(id),
                    None => PlaneRef::Origin(match pl.name.as_str() {
                        "XY" => OriginPlane::XY,
                        "XZ" => OriginPlane::XZ,
                        _ => OriginPlane::YZ,
                    }),
                };
                best = Some((t, Pick::Plane(pr)));
            }
        }
        return best.map(|b| b.1);
    }
    None
}

/// Todas as faces sob o ponteiro, da mais próxima à mais distante, uma por face (B95, "Selecionar
/// outro"). Respeita o mesmo filtro, visibilidade e prévia do `pick`.
pub fn pilha_de_faces(r: &RecomputeResult, doc: &Document, cam: &Camera, rect: Rect, pos: Pos2, f: &Filter) -> Vec<Pick> {
    let (o, d) = cam.ray(rect, pos);
    let meshes = pickable(r, doc, f);
    let masc = mascaras(r, f);
    let mut achados: Vec<(f32, Pick)> = vec![];
    for (code, m, surf) in &meshes {
        if surf.is_none() && !f.faces {
            continue;
        }
        let mk = masc.get(code);
        for (ti, t) in m.indices.chunks_exact(3).enumerate() {
            let p = |i: u32| v3(&m.positions[i as usize * 3..i as usize * 3 + 3]);
            let Some(dist) = ray_tri(o, d, p(t[0]), p(t[1]), p(t[2])) else { continue };
            if mk.is_some_and(|x| x.tri(m, ti)) {
                continue;
            }
            let face = m.face_ranges.partition_point(|&x| x as usize <= ti * 3).saturating_sub(1);
            let mesma = |a: &Pick| matches!(a, Pick::Face { body, face: g, .. } if body == code && *g == face);
            if achados.iter().any(|(bd, a)| mesma(a) && *bd <= dist) {
                continue;
            }
            let owner = match surf {
                Some(id) => *id,
                None => r.bodies[*code].face_owner.get(face).copied().unwrap_or(Id(0)),
            };
            let n = (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0])).normalize_or_zero();
            let n = if n.dot(d) > 0. { -n } else { n };
            let novo = Pick::Face { body: *code, face, owner, point: (o + d * dist).into(), normal: n.into() };
            achados.retain(|(_, a)| !mesma(a));
            achados.push((dist, novo));
        }
    }
    achados.sort_by(|a, b| a.0.total_cmp(&b.0));
    achados.into_iter().map(|(_, p)| p).collect()
}

/// Seleção em caixa: janela (`crossing = false`, só o que está inteiro dentro) ou cruzada
/// (o que toca a caixa). Respeita o filtro de seleção e a visibilidade.
pub fn box_select(r: &RecomputeResult, doc: &Document, cam: &Camera, rect: Rect, b: Rect, crossing: bool, f: &Filter) -> Vec<Pick> {
    selecionar_regiao(r, doc, cam, rect, &|s| b.contains(s), crossing, f)
}

/// Seleção por laço (B95): como a caixa, mas a região é o polígono desenhado à mão livre.
pub fn laco_select(r: &RecomputeResult, doc: &Document, cam: &Camera, rect: Rect, laco: &[Pos2], crossing: bool, f: &Filter) -> Vec<Pick> {
    if laco.len() < 3 {
        return vec![];
    }
    selecionar_regiao(r, doc, cam, rect, &|s| crate::selecao::ponto_no_poligono(s, laco), crossing, f)
}

/// Núcleo comum da caixa e do laço: `dentro` diz se um ponto da tela está na região.
fn selecionar_regiao(r: &RecomputeResult, doc: &Document, cam: &Camera, rect: Rect, dentro: &dyn Fn(Pos2) -> bool, crossing: bool, f: &Filter) -> Vec<Pick> {
    let meshes = pickable(r, doc, f);
    let ref_ok = |id: Id| doc.reference(id).is_some_and(|x| doc.ref_shown(x) != f.hidden_env && !doc.camada_trava(id));
    let inside = |w: Vec3| cam.project(rect, w).is_some_and(dentro);
    // todos dentro (janela) ou algum dentro (cruzada)
    let take = |pts: &mut dyn Iterator<Item = Vec3>| {
        let mut any = false;
        let mut all = true;
        let mut n = 0;
        for w in pts {
            n += 1;
            if inside(w) {
                any = true;
            } else {
                all = false;
            }
        }
        n > 0 && if crossing { any } else { all }
    };
    let mut out = vec![];
    for (code, m, surf) in &meshes {
        if f.vertices {
            for p in m.vertices.chunks_exact(3) {
                if inside(v3(p)) {
                    out.push(Pick::Vertex { body: *code, pos: [p[0], p[1], p[2]] });
                }
            }
        }
        if f.edges {
            let ne = m.edge_ranges.len();
            for e in 0..ne {
                let s0 = m.edge_ranges[e] as usize;
                let s1 = m.edge_ranges.get(e + 1).map(|x| *x as usize).unwrap_or(m.edges.len() / 6);
                let mut it = m.edges.chunks_exact(6).take(s1).skip(s0).flat_map(|sg| [v3(&sg[0..3]), v3(&sg[3..6])]);
                if take(&mut it) {
                    let mid = m.edge_mids.get(e * 3..e * 3 + 3).map(|x| [x[0], x[1], x[2]]).unwrap_or([0.; 3]);
                    out.push(Pick::Edge { body: *code, edge: e, mid });
                }
            }
        }
        if f.faces || surf.is_some() {
            let nf = m.face_ranges.len();
            for fi in 0..nf {
                let i0 = m.face_ranges[fi] as usize;
                let i1 = m.face_ranges.get(fi + 1).map(|x| *x as usize).unwrap_or(m.indices.len());
                if i1 <= i0 + 2 {
                    continue;
                }
                let tris = &m.indices[i0..i1];
                let mut it = tris.iter().map(|i| v3(&m.positions[*i as usize * 3..*i as usize * 3 + 3]));
                if take(&mut it) {
                    let pa = |i: u32| v3(&m.positions[i as usize * 3..i as usize * 3 + 3]);
                    let (a, b2, c) = (pa(tris[0]), pa(tris[1]), pa(tris[2]));
                    let n = (b2 - a).cross(c - a).normalize_or_zero();
                    let owner = match surf {
                        Some(id) => *id,
                        None => r.bodies[*code].face_owner.get(fi).copied().unwrap_or(Id(0)),
                    };
                    out.push(Pick::Face { body: *code, face: fi, owner, point: ((a + b2 + c) / 3.).into(), normal: n.into() });
                }
            }
        }
    }
    if f.planes {
        for pt in r.points.iter().filter(|p| ref_ok(p.id)) {
            if inside(Vec3::from(pt.p.map(|v| v as f32))) {
                out.push(Pick::Geo(pt.id));
            }
        }
        for c in r.curves.iter().filter(|c| ref_ok(c.id)) {
            let mut it = c.pts.iter().map(|q| Vec3::from(q.map(|v| v as f32)));
            if take(&mut it) {
                out.push(Pick::Geo(c.id));
            }
        }
    }
    out
}

/// Ponto mais próximo de `p` no triângulo abc (Ericson).
pub(crate) fn closest_on_tri(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0. && d2 <= 0. {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0. && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0. && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && (d4 - d3) >= 0. && (d5 - d6) >= 0. {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let den = 1. / (va + vb + vc);
    a + ab * (vb * den) + ac * (vc * den)
}

/// Face (índice na malha do corpo) que contém o ponto.
pub fn face_at(r: &RecomputeResult, body: usize, p: [f64; 3]) -> Option<usize> {
    face_da_malha(mesh_of(r, body)?, p)
}

/// Face da malha mais perto do ponto.
pub fn face_da_malha(m: &fenkra_kernel::Mesh, p: [f64; 3]) -> Option<usize> {
    face_e_distancia(m, p).map(|x| x.0)
}

/// Face da malha mais perto do ponto e a distância até ela.
pub fn face_e_distancia(m: &fenkra_kernel::Mesh, p: [f64; 3]) -> Option<(usize, f32)> {
    let q = Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32);
    let mut best: Option<(f32, usize)> = None;
    for (ti, t) in m.indices.chunks_exact(3).enumerate() {
        let v = |i: u32| v3(&m.positions[i as usize * 3..i as usize * 3 + 3]);
        let d = (closest_on_tri(q, v(t[0]), v(t[1]), v(t[2])) - q).length();
        if best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, ti));
        }
    }
    let (d, ti) = best?;
    Some((m.face_ranges.partition_point(|&x| x as usize <= ti * 3).saturating_sub(1), d))
}

/// Os dois pontos estão na mesma face do corpo?
pub fn same_face(r: &RecomputeResult, body: usize, a: [f64; 3], b: [f64; 3]) -> bool {
    matches!((face_at(r, body, a), face_at(r, body, b)), (Some(x), Some(y)) if x == y)
}

/// Cadeia de arestas tangentes a partir de `edge` (continua enquanto a ponta seguinte sai na
/// mesma direção): reta e curva concordantes viram uma polilinha só.
pub fn tangent_chain(r: &RecomputeResult, body: usize, edge: usize) -> Vec<[f64; 3]> {
    let Some(m) = mesh_of(r, body) else { return vec![] };
    tangent_chain_mesh(m, edge)
}

/// Cadeia tangente (e as arestas que a formam, na ordem em que foram achadas, a escolhida primeiro)
/// numa malha qualquer: a prévia usa a malha de antes do comando, onde as arestas ainda existem.
pub fn tangent_chain_mesh(m: &fenkra_kernel::Mesh, edge: usize) -> Vec<[f64; 3]> {
    tangent_edges_mesh(m, edge).0
}

pub fn tangent_edges_mesh(m: &fenkra_kernel::Mesh, edge: usize) -> (Vec<[f64; 3]>, Vec<usize>) {
    let ne = m.edge_ranges.len();
    let poly = |e: usize| edge_polyline_mesh(m, e);
    let d = |a: [f64; 3], b: [f64; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    let unit = |a: [f64; 3], b: [f64; 3]| {
        let l = d(a, b).max(1e-12);
        [(b[0] - a[0]) / l, (b[1] - a[1]) / l, (b[2] - a[2]) / l]
    };
    let mut chain = poly(edge);
    if chain.len() < 2 {
        return (chain, vec![edge]);
    }
    let mut used = vec![edge];
    for _ in 0..2 {
        loop {
            let n = chain.len();
            let (end, prev) = (chain[n - 1], chain[n - 2]);
            let dir = unit(prev, end);
            let mut next = None;
            for e in 0..ne {
                if used.contains(&e) {
                    continue;
                }
                let mut p = poly(e);
                if p.len() < 2 {
                    continue;
                }
                if d(p[p.len() - 1], end) < 1e-3 {
                    p.reverse();
                }
                if d(p[0], end) > 1e-3 {
                    continue;
                }
                let t = unit(p[0], p[1]);
                if dir[0] * t[0] + dir[1] * t[1] + dir[2] * t[2] > 0.97 {
                    next = Some((e, p));
                    break;
                }
            }
            let Some((e, p)) = next else { break };
            used.push(e);
            chain.extend(p.into_iter().skip(1));
        }
        // depois para o outro lado
        chain.reverse();
    }
    (chain, used)
}

/// Polilinha de uma aresta do corpo (na ordem dos segmentos da malha).
pub fn edge_polyline(r: &RecomputeResult, body: usize, edge: usize) -> Vec<[f64; 3]> {
    let Some(m) = mesh_of(r, body) else { return vec![] };
    edge_polyline_mesh(m, edge)
}

pub fn edge_polyline_mesh(m: &fenkra_kernel::Mesh, edge: usize) -> Vec<[f64; 3]> {
    let Some(&s0) = m.edge_ranges.get(edge) else { return vec![] };
    let s1 = m.edge_ranges.get(edge + 1).map(|x| *x as usize).unwrap_or(m.edges.len() / 6);
    let mut out: Vec<[f64; 3]> = vec![];
    for sgm in m.edges.chunks_exact(6).take(s1).skip(s0 as usize) {
        let a = [sgm[0] as f64, sgm[1] as f64, sgm[2] as f64];
        let c = [sgm[3] as f64, sgm[4] as f64, sgm[5] as f64];
        if out.is_empty() {
            out.push(a);
        }
        out.push(c);
    }
    out
}

/// Realce das seleções (cheio) e da pré-seleção (mais claro) por cima da viewport.
pub fn draw(painter: &egui::Painter, r: &RecomputeResult, cam: &Camera, rect: Rect, p: &Pick, strong: bool) {
    use crate::estilo::{Entidade, Estado};
    let e = if strong { Estado::Selecionado } else { Estado::Mouse };
    let col = crate::estilo::atual().cor(e);
    let traco = |pts: Vec<Pos2>, o| crate::realce::linha(painter, pts, e, o);
    match *p {
        Pick::Face { body, face, .. } => {
            // B361 e B608: contorno externo e um véu leve; o material e as arestas continuam à vista
            let Some(m) = mesh_of(r, body) else { return };
            crate::realce::veu_da_face(painter, m, face, cam, rect, e);
            let mut laco = crate::realce_face::contorno_externo(m, face);
            if laco.is_empty() {
                laco = crate::realce_face::contorno_da_malha(m, face);
            }
            for pol in &laco {
                traco(pol.iter().filter_map(|p| cam.project(rect, Vec3::from(*p))).collect(), Entidade::Face);
            }
        }
        Pick::Edge { body, edge, .. } => {
            let Some(m) = mesh_of(r, body) else { return };
            let Some(&s0) = m.edge_ranges.get(edge) else { return };
            let s1 = m.edge_ranges.get(edge + 1).map(|x| *x as usize).unwrap_or(m.edges.len() / 6);
            let mut pts: Vec<Pos2> = vec![];
            for sgm in m.edges.chunks_exact(6).take(s1).skip(s0 as usize) {
                if let (Some(a), Some(c)) = (cam.project(rect, v3(&sgm[0..3])), cam.project(rect, v3(&sgm[3..6]))) {
                    if pts.is_empty() {
                        pts.push(a);
                    }
                    pts.push(c);
                }
            }
            traco(pts, Entidade::Aresta);
        }
        Pick::Vertex { pos, .. } => {
            if let Some(s) = cam.project(rect, v3(&pos)) {
                painter.circle_filled(s, if strong { 5. } else { 3.5 }, col);
            }
        }
        Pick::Geo(id) => {
            if let Some(pt) = r.points.iter().find(|p| p.id == id) {
                if let Some(s) = cam.project(rect, Vec3::from(pt.p.map(|v| v as f32))) {
                    painter.circle_stroke(s, if strong { 7. } else { 6. }, Stroke::new(if strong { 2.5 } else { 1.5 }, col));
                }
            }
            if let Some(c) = r.curves.iter().find(|c| c.id == id) {
                traco(c.pts.iter().filter_map(|p| cam.project(rect, Vec3::from(p.map(|v| v as f32)))).collect(), Entidade::Aresta);
            }
        }
        Pick::SkCurve { sketch, curve, .. } => {
            if let Some(sk) = r.sketches.iter().find(|s| s.feature == sketch) {
                if let Some((_, _, pts)) = sk.ents.iter().find(|(i, ..)| *i == curve) {
                    traco(pts.iter().filter_map(|p| cam.project(rect, Vec3::from(*p))).collect(), Entidade::Aresta);
                }
            }
        }
        Pick::SkPoint { pos, .. } | Pick::CurveVtx { pos, .. } => {
            if let Some(s) = cam.project(rect, v3(&pos)) {
                painter.circle_stroke(s, if strong { 6. } else { 5. }, Stroke::new(if strong { 2.5 } else { 1.5 }, col));
                painter.circle_filled(s, 2.5, col);
            }
        }
        Pick::Plane(pr) => {
            let size = plane_size(r);
            let pl = r.planes.iter().find(|pl| match pr {
                PlaneRef::Datum(id) => pl.id == Some(id),
                PlaneRef::Origin(o) => pl.id.is_none() && pl.name == crate::scene::plane_name(o),
            });
            if let Some(pl) = pl {
                let fr = &pl.frame;
                let o = Vec3::from(fr.origin.map(|v| v as f32));
                let (x, y) = (Vec3::from(fr.x.map(|v| v as f32)), Vec3::from(fr.y().map(|v| v as f32)));
                let h = crate::origem3d::meia_atual(size * if pl.id.is_some() { 0.45 } else { 0.5 });
                let c: Vec<Pos2> = [x + y, x - y, -x - y, -x + y].iter().filter_map(|k| cam.project(rect, o + *k * h)).collect();
                if c.len() == 4 {
                    painter.add(egui::Shape::convex_polygon(c.clone(), crate::realce::cor_do_veu(e, Entidade::Plano), Stroke::NONE));
                    let mut borda = c;
                    borda.push(borda[0]);
                    let largura = crate::estilo::atual().largura(e, Entidade::Plano);
                    painter.extend(egui::Shape::dashed_line(&borda, Stroke::new(largura, col), 8., 4.));
                }
            }
        }
    }
}

/// Posição atual dos eixos que seguem o modelo (face, aresta, planos), para alças e gizmo. A conta
/// de verdade é do recálculo; aqui basta o que a malha mostra.
pub fn live_axis(r: &RecomputeResult, a: &fenkra_core::AxisRef) -> Option<([f64; 3], [f64; 3])> {
    use fenkra_core::AxisRef as A;
    let dist2 = |p: [f64; 3], q: [f64; 3]| (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>();
    match *a {
        A::Edge { mid, .. } => {
            let (mut best, mut at) = (f64::MAX, None);
            for (b, x) in r.bodies.iter().enumerate() {
                for e in 0..x.mesh.edge_mids.len() / 3 {
                    let m = &x.mesh.edge_mids[3 * e..3 * e + 3];
                    let d = dist2(mid, [m[0] as f64, m[1] as f64, m[2] as f64]);
                    if d < best {
                        (best, at) = (d, Some((b, e)));
                    }
                }
            }
            let (b, e) = at?;
            let l = edge_polyline(r, b, e);
            let (p, q) = (*l.first()?, *l.last()?);
            Some((p, [q[0] - p[0], q[1] - p[1], q[2] - p[2]]))
        }
        A::Face { point, .. } => {
            // a face cilíndrica mais perto do ponto; o centro da malha dela fica sobre o eixo
            let f = r.bodies.iter().flat_map(|x| x.mesh.face_info.iter().enumerate().map(move |(j, i)| (x, j, i))).filter(|(_, _, i)| i.kind == 1 || i.kind == 2);
            let (x, j, i) = f.min_by(|a, b| dist2(a.2.point, point).total_cmp(&dist2(b.2.point, point)))?;
            let m = &x.mesh;
            let s1 = m.face_ranges.get(j + 1).map(|v| *v as usize).unwrap_or(m.indices.len()).min(m.indices.len());
            let s0 = (m.face_ranges.get(j).copied().unwrap_or(0) as usize).min(s1);
            let n = (s1 - s0).max(1) as f64;
            let mut c = [0.; 3];
            for v in &m.indices[s0..s1] {
                (0..3).for_each(|k| c[k] += m.positions[*v as usize * 3 + k] as f64 / n);
            }
            Some((c, i.dir))
        }
        A::Planes { a, b } => {
            let f = |p: fenkra_core::PlaneRef| match p {
                fenkra_core::PlaneRef::Origin(o) => Some(fenkra_solidos::origin_frame(o)),
                fenkra_core::PlaneRef::Datum(id) => r.planes.iter().find(|x| x.id == Some(id)).map(|x| x.frame),
            };
            use fenkra_solidos::geo3d::{add, cross, dot, mul};
            let (fa, fb) = (f(a)?, f(b)?);
            let u = cross(fa.normal, fb.normal);
            let uu = dot(u, u);
            (uu > 1e-12).then(|| (mul(add(mul(cross(fb.normal, u), dot(fa.normal, fa.origin)), mul(cross(u, fa.normal), dot(fb.normal, fb.origin))), 1. / uu), u))
        }
        _ => None,
    }
}
