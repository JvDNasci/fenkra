// SPDX-License-Identifier: LGPL-2.1-or-later
//! B276: o que um comando de superfície aberto mostra no 3D além do resultado, que já é a prévia
//! fantasma comum (`previa.rs`). As entradas aparecem na cor do papel delas, as curvas ganham a seta
//! de sentido, as superfícies a normal, a escolha de lado vira seta clicável e a de solução, bolinha.
//!
//! A seta de lado segue a regra do cálculo (`split_side`): fica o que está do lado da normal da
//! ferramenta, ou o oposto com `flip`. Por isso ela sai da ferramenta, no ponto mais perto da
//! superfície cortada, e aponta para o pedaço que fica.

use crate::app::App;
use crate::i18n::tr;
use crate::render::{Camera, Scene};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke, Vec2};
use fenkra_core::*;
use fenkra_kernel::Mesh;
use fenkra_solidos::RecomputeResult;
use glam::Vec3;

/// O que a entrada é para o comando.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Papel {
    /// superfície onde o comando trabalha
    Base,
    /// elemento que corta
    Ferramenta,
    /// curva que dá a forma
    Curva,
    /// caminho, spine ou guia
    Guia,
    Ponto,
    Plano,
}

impl Papel {
    pub fn rotulo(self) -> &'static str {
        match self {
            Papel::Base => "Superfície",
            Papel::Ferramenta => "Ferramenta",
            Papel::Curva => "Curva",
            Papel::Guia => "Guia",
            Papel::Ponto => "Ponto",
            Papel::Plano => "Plano",
        }
    }

    /// Cor própria do papel no tema; a guia usa o destaque.
    fn propria(self) -> Option<Color32> {
        match self {
            Papel::Base => Some(crate::theme::st_warn()),
            Papel::Ferramenta => Some(crate::theme::papel_ferramenta()),
            Papel::Curva | Papel::Ponto => Some(crate::theme::st_ok()),
            Papel::Guia => None,
            Papel::Plano => Some(crate::theme::papel_neutro()),
        }
    }

    /// Cor do papel, a mesma no painel e no 3D.
    pub fn cor(self, destaque: Color32) -> Color32 {
        self.propria().unwrap_or(destaque)
    }

    pub fn rgb(self, destaque: [u8; 3]) -> [u8; 3] {
        self.propria().map_or(destaque, |c| [c.r(), c.g(), c.b()])
    }
}

/// Elemento de entrada.
#[derive(Clone, PartialEq, Debug)]
pub enum Alvo {
    Sup(SurfRef),
    Curva(CurveRef),
    Ponto(PointRef),
    Plano(PlaneRef),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Suporte {
    pub papel: Papel,
    pub alvo: Alvo,
}

fn sup(papel: Papel, s: &SurfRef) -> Suporte {
    Suporte { papel, alvo: Alvo::Sup(*s) }
}

fn cur(papel: Papel, c: &CurveRef) -> Suporte {
    Suporte { papel, alvo: Alvo::Curva(c.clone()) }
}

/// Entradas do comando, cada uma com o seu papel.
pub fn suportes(doc: &Document, id: Id) -> Vec<Suporte> {
    if let Some(r) = doc.reference(id) {
        return de_referencia(&r.kind);
    }
    match doc.feature(id).map(|f| &f.kind) {
        Some(FeatureKind::SplitBody(x)) => vec![sup(Papel::Ferramenta, &x.surface)],
        Some(FeatureKind::SewSurface(x)) => vec![sup(Papel::Ferramenta, &x.surface)],
        Some(FeatureKind::ThickSurface(x)) => vec![sup(Papel::Base, &x.surface)],
        Some(FeatureKind::CloseSurface(x)) => vec![sup(Papel::Base, &x.surface)],
        _ => vec![],
    }
}

pub fn de_referencia(k: &RefKind) -> Vec<Suporte> {
    use RefKind as R;
    // o plano em edição tem desenho próprio (B228) e o que ele usa não é escolha de superfície
    if k.class() == RefClass::Plane {
        return vec![];
    }
    match k {
        R::SurfSplit { surface, tool, more, curve, .. } => {
            let mut v = vec![sup(Papel::Base, surface), sup(Papel::Ferramenta, tool)];
            v.extend(more.iter().map(|t| sup(Papel::Ferramenta, t)));
            v.extend(curve.iter().map(|c| cur(Papel::Ferramenta, c)));
            v
        }
        R::SurfRegions { surface, tools, curve, mutual, .. } => {
            let papel = if *mutual { Papel::Base } else { Papel::Ferramenta };
            let mut v = vec![sup(Papel::Base, surface)];
            v.extend(tools.iter().map(|t| sup(papel, t)));
            v.extend(curve.iter().map(|c| cur(Papel::Ferramenta, c)));
            v
        }
        R::SurfTrim { a, b, .. } | R::SurfFillet { a, b, .. } | R::SurfConnect { a, b, .. } | R::CurveIntersect { a, b, .. } => vec![sup(Papel::Base, a), sup(Papel::Base, b)],
        R::SurfJoin { items, curves, .. } => items.iter().map(|s| sup(Papel::Base, s)).chain(curves.iter().map(|c| cur(Papel::Curva, c))).collect(),
        R::SurfEdgeFillet { surface, .. } => vec![sup(Papel::Base, surface)],
        R::SurfSweep { profile, spine, mais, .. } => {
            let mut v = vec![cur(Papel::Guia, spine)];
            if let SweepProfile::Curve(c) = profile {
                v.push(cur(Papel::Curva, c));
            }
            v.extend(mais.iter().map(|c| cur(Papel::Curva, c)));
            v
        }
        R::SurfSweepX { kind, spine, .. } => kind.guides().into_iter().map(|c| cur(Papel::Curva, c)).chain(spine.iter().map(|c| cur(Papel::Guia, c))).collect(),
        R::SurfLoft { sections, guide, opts, .. } => sections.iter().map(|c| cur(Papel::Curva, c)).chain(guide.iter().chain(&opts.guides).map(|c| cur(Papel::Guia, c))).collect(),
        R::SurfRuled { curves, support, .. } => curves.iter().map(|c| cur(Papel::Curva, c)).chain(support.iter().map(|s| sup(Papel::Base, s))).collect(),
        R::SurfCheck { mode: CheckMode::Pente, curve, .. } => vec![cur(Papel::Curva, curve)],
        R::SurfCheck { a, b, .. } => vec![sup(Papel::Base, a), sup(Papel::Ferramenta, b)],
        _ => {
            let s = crate::geo_ui::inputs_of(k);
            let mut v: Vec<Suporte> = s.surface.iter().map(|x| sup(Papel::Base, x)).collect();
            v.extend(s.curves.iter().map(|c| cur(Papel::Curva, c)));
            v.extend(s.points.iter().map(|p| Suporte { papel: Papel::Ponto, alvo: Alvo::Ponto(*p) }));
            v.extend(s.planes.iter().map(|p| Suporte { papel: Papel::Plano, alvo: Alvo::Plano(*p) }));
            v
        }
    }
}

/// Legenda dos papéis no topo do painel: cada cor uma vez.
pub fn legenda(ui: &mut egui::Ui, itens: &[Suporte]) {
    let destaque = crate::theme::accent(ui.visuals());
    let mut papeis: Vec<Papel> = vec![];
    for s in itens {
        if !papeis.contains(&s.papel) {
            papeis.push(s.papel);
        }
    }
    if papeis.is_empty() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for p in papeis {
            ui.label(RichText::new("■").color(p.cor(destaque)));
            ui.label(RichText::new(tr(p.rotulo())).small());
        }
    });
}

// ---------------------------------------------------------------- pontos sobre as entradas

fn v3(p: [f64; 3]) -> Vec3 {
    Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32)
}

/// Ponto da malha mais perto de `p` e a normal ali, com a orientação das normais da malha.
pub fn perto_na_malha(m: &Mesh, p: Vec3) -> Option<(Vec3, Vec3)> {
    let vtx = |a: &[f32], i: u32| Vec3::new(a[i as usize * 3], a[i as usize * 3 + 1], a[i as usize * 3 + 2]);
    let mut melhor: Option<(f32, Vec3, Vec3)> = None;
    for t in m.indices.chunks_exact(3) {
        let (a, b, c) = (vtx(&m.positions, t[0]), vtx(&m.positions, t[1]), vtx(&m.positions, t[2]));
        let q = crate::picking::closest_on_tri(p, a, b, c);
        let d = (q - p).length_squared();
        if melhor.is_none_or(|x| d < x.0) {
            let Some(mut n) = (b - a).cross(c - a).try_normalize() else { continue };
            if n.dot(vtx(&m.normals, t[0]) + vtx(&m.normals, t[1]) + vtx(&m.normals, t[2])) < 0. {
                n = -n;
            }
            melhor = Some((d, q, n));
        }
    }
    melhor.map(|x| (x.1, x.2))
}

/// Superfície dona da aresta clicada: a de referência ou a face do corpo que tem essa aresta.
pub fn apoio_da_aresta(r: &RecomputeResult, body: usize, edge: usize) -> Option<SurfRef> {
    if let Some(id) = crate::picking::surface_of(r, body) {
        return Some(SurfRef::Ref(id));
    }
    let b = r.bodies.get(body)?;
    let m = &b.mesh;
    let face = m.edge_faces.get(edge)?.iter().copied().find(|f| *f != fenkra_kernel::NO_FACE)? as usize;
    let i0 = *m.face_ranges.get(face)? as usize;
    let vtx = |k: usize| Vec3::new(m.positions[m.indices[k] as usize * 3], m.positions[m.indices[k] as usize * 3 + 1], m.positions[m.indices[k] as usize * 3 + 2]);
    let (p0, p1, p2) = (vtx(i0), vtx(i0 + 1), vtx(i0 + 2));
    let (c, n) = ((p0 + p1 + p2) / 3., (p1 - p0).cross(p2 - p0).try_normalize()?);
    let d = |v: Vec3| [v.x as f64, v.y as f64, v.z as f64];
    Some(SurfRef::Face { point: d(c), normal: d(n), owner: b.face_owner.get(face).copied(), key: b.face_key(face) })
}

/// Ponto e normal da superfície de entrada, o mais perto possível de `perto`.
fn ancora(r: &RecomputeResult, s: &SurfRef, perto: Vec3) -> Option<(Vec3, Vec3)> {
    match s {
        SurfRef::Plane(p) => {
            let (o, n) = crate::handles::plane_of(r, p)?;
            Some((perto - n * (perto - o).dot(n), n))
        }
        SurfRef::Face { point, normal, .. } => Some((v3(*point), v3(*normal).try_normalize()?)),
        SurfRef::Ref(id) => perto_na_malha(&r.surfaces.iter().find(|x| x.id == *id)?.mesh, perto),
    }
}

fn centro(r: &RecomputeResult, s: &SurfRef) -> Option<Vec3> {
    match s {
        SurfRef::Plane(p) => crate::handles::plane_of(r, p).map(|x| x.0),
        SurfRef::Face { point, .. } => Some(v3(*point)),
        SurfRef::Ref(id) => r.surfaces.iter().find(|x| x.id == *id).map(|x| crate::handles::mesh_center(&x.mesh)),
    }
}

/// Onde a normal aparece: a meio caminho entre o centro e a borda, para não cair em cima da seta de
/// lado, que costuma sair do centro.
fn lugar_da_normal(r: &RecomputeResult, s: &SurfRef) -> Option<(Vec3, Vec3)> {
    let c = centro(r, s)?;
    let perto = match s {
        SurfRef::Ref(id) => {
            let m = &r.surfaces.iter().find(|x| x.id == *id)?.mesh;
            let longe = m.positions.chunks_exact(3).map(|q| Vec3::new(q[0], q[1], q[2])).max_by(|a, b| (*a - c).length_squared().total_cmp(&(*b - c).length_squared()))?;
            c + (longe - c) * 0.5
        }
        _ => c,
    };
    ancora(r, s, perto)
}

fn centro_do_corpo(r: &RecomputeResult, doc: &Document, id: Id) -> Option<Vec3> {
    let alvo = doc.feature(id)?.target;
    r.bodies.iter().find(|b| b.collector == alvo).map(|b| crate::handles::mesh_center(&b.mesh))
}

// ---------------------------------------------------------------- setas de lado

/// Seta clicável: `dir` aponta para o lado que fica.
#[derive(Clone, PartialEq, Debug)]
pub struct SetaDeLado {
    /// campo que o clique inverte (ver `inverter_lado`)
    pub campo: u8,
    pub base: Vec3,
    pub dir: Vec3,
    pub rotulo: &'static str,
}

/// Seta que só mostra o lado (o clique não inverte nada).
pub const SO_MOSTRA: u8 = u8::MAX;

/// B536: direção do engrossar no mundo (eixo do início ao fim, ou normal do plano).
pub(crate) fn direcao_espessura(r: &RecomputeResult, doc: &Document, d: &DirecaoEspessura) -> Option<Vec3> {
    match d {
        DirecaoEspessura::Eixo(a) => crate::handles::axis_pos(r, doc, a).map(|x| x.1),
        DirecaoEspessura::Plano(p) => crate::handles::plane_of(r, p).map(|x| x.1),
    }
}

/// O texto da expressão diz que o valor é zero?
pub(crate) fn zerado(e: &str) -> bool {
    e.trim().replace(',', ".").parse::<f64>().is_ok_and(|v| v == 0.)
}

/// Seta de um corte: sai da ferramenta, perto de `cortada`, e aponta para o lado que fica.
fn seta_de_corte(r: &RecomputeResult, campo: u8, tool: &SurfRef, flip: bool, perto: Option<Vec3>, rotulo: &'static str) -> Option<SetaDeLado> {
    let (base, n) = ancora(r, tool, perto.or_else(|| centro(r, tool))?)?;
    Some(SetaDeLado { campo, base, dir: if flip { -n } else { n }, rotulo })
}

/// Toda escolha de lado do comando aberto.
pub fn setas_de_lado(doc: &Document, r: &RecomputeResult, id: Id) -> Vec<SetaDeLado> {
    let mut out = vec![];
    if let Some(rf) = doc.reference(id) {
        match &rf.kind {
            RefKind::SurfSplit { surface, tool, flip, more, more_flip, .. } => {
                let c = centro(r, surface);
                out.extend(seta_de_corte(r, 0, tool, *flip, c, "Fica deste lado"));
                for (i, t) in more.iter().enumerate() {
                    let f = more_flip.get(i).copied().unwrap_or(*flip);
                    out.extend(seta_de_corte(r, 2 + i as u8, t, f, c, "Fica deste lado"));
                }
            }
            RefKind::SurfTrim { a, b, flip_a, flip_b } | RefKind::SurfFillet { a, b, flip_a, flip_b, .. } => {
                out.extend(seta_de_corte(r, 0, b, *flip_a, centro(r, a), "Fica da superfície 1"));
                out.extend(seta_de_corte(r, 1, a, *flip_b, centro(r, b), "Fica da superfície 2"));
            }
            RefKind::CurveParallel { curve, support, flip, .. } => out.extend(seta_da_paralela(r, curve, support, *flip)),
            RefKind::SurfRuled { curves, .. } => {
                // da curva para o meio da faixa: o clique troca o lado
                let base = curves.first().and_then(|c| crate::picking::curve_pts(r, c)).and_then(|p| meio_da_curva(&p)).map(|x| x.0);
                let faixa = r.surfaces.iter().find(|x| x.id == id).map(|x| crate::handles::mesh_center(&x.mesh));
                if let (Some(b), Some(m)) = (base, faixa) {
                    if let Some(dir) = (m - b).try_normalize() {
                        out.push(SetaDeLado { campo: 0, base: b, dir, rotulo: "Sentido da faixa" });
                    }
                }
            }
            RefKind::SurfRevolve { curve, axis, angle, .. } => {
                let base = crate::picking::curve_pts(r, curve).and_then(|p| meio_da_curva(&p)).map(|x| x.0);
                if let (Some(c), Some((o, d))) = (base, crate::handles::axis_pos(r, doc, axis)) {
                    let sinal = if fenkra_core::expr::sinal_negativo(angle) { -1. } else { 1. };
                    if let Some(t) = d.try_normalize().and_then(|d| d.cross(c - o).try_normalize()) {
                        out.push(SetaDeLado { campo: 0, base: c, dir: t * sinal, rotulo: "Sentido da revolução" });
                    }
                }
            }
            RefKind::SurfOffset { dist, both: false, .. } => {
                if let Some((p, n)) = r.notes.get(&id).and_then(|n| n.arrow) {
                    let sinal = if fenkra_core::expr::sinal_negativo(dist) { -1. } else { 1. };
                    if let Some(n) = v3(n).try_normalize() {
                        out.push(SetaDeLado { campo: 0, base: v3(p), dir: n * sinal, rotulo: "Lado do deslocamento" });
                    }
                }
            }
            RefKind::SurfExtrude { curve, dir, length, .. } => {
                // B562 (onda 2): do meio da curva no sentido da extrusão; invertida (sinal de menos no
                // limite 1), aponta para o outro lado. O clique é o mesmo "⇄ Inverter direção" do painel
                let base = crate::picking::curve_pts(r, curve).and_then(|p| meio_da_curva(&p)).map(|x| x.0);
                let eixo = crate::handles::axis_pos(r, doc, dir).and_then(|x| x.1.try_normalize());
                if let (Some(b), Some(n)) = (base, eixo) {
                    let n = if crate::inverter::extrusao_invertida(length) { -n } else { n };
                    out.push(SetaDeLado { campo: 0, base: b, dir: n, rotulo: "Sentido da extrusão" });
                }
            }
            k => out.extend(crate::inverter_resto::setas_ref(doc, r, id, k)),
        }
        return out;
    }
    let corpo = centro_do_corpo(r, doc, id);
    match doc.feature(id).map(|f| &f.kind) {
        Some(FeatureKind::SplitBody(x)) => out.extend(seta_de_corte(r, 0, &x.surface, x.flip, corpo, "Fica deste lado")),
        Some(FeatureKind::SewSurface(x)) if x.remove => out.extend(seta_de_corte(r, 0, &x.surface, x.flip, corpo, "Fica deste lado")),
        Some(FeatureKind::ThickSurface(t)) => {
            if let Some((base, n)) = centro(r, &t.surface).and_then(|c| ancora(r, &t.surface, c)) {
                // B536: com direção, as setas seguem a direção (lado 1 no sentido dela); sem, a normal
                let n = t.dir.as_ref().and_then(|d| direcao_espessura(r, doc, d)).unwrap_or(n);
                if t.simetrico {
                    // metade para cada lado: inverter não muda nada, as setas só mostram os dois lados
                    out.push(SetaDeLado { campo: SO_MOSTRA, base, dir: n, rotulo: "Metade" });
                    out.push(SetaDeLado { campo: SO_MOSTRA, base, dir: -n, rotulo: "Metade" });
                    return out;
                }
                if !zerado(&t.t1) {
                    out.push(SetaDeLado { campo: 0, base, dir: n, rotulo: "Espessura 1" });
                }
                if !zerado(&t.t2) {
                    out.push(SetaDeLado { campo: 0, base, dir: -n, rotulo: "Espessura 2" });
                }
            }
        }
        _ => out.extend(setas_de_feature(doc, r, id)),
    }
    out
}

/// Pendências das ondas 1 e 2 (ADR 0107): a seta clicável de inverter dos comandos de `features` com um
/// `bool` de inverter (`inverter::bool_de_feature`: extrusão, furo, espessura, parede, abas, bainha,
/// dobra, joggle, veneziana). Ela sai de onde o comando parte (centro do sketch, aresta, linha de dobra,
/// faces) e aponta para onde o material vai; o clique chama `inverter::alternar_feature`, a mesma função
/// do botão do painel. Onde a regra do lado é explícita (extrusão, parede, linha de dobra) a direção sai
/// dela; nos demais, do resultado: do ponto de partida para o centro das faces que o comando criou.
pub(crate) fn setas_de_feature(doc: &Document, r: &RecomputeResult, id: Id) -> Vec<SetaDeLado> {
    let Some(f) = doc.feature(id) else { return vec![] };
    let cs = crate::inverter::controles(crate::contrato::Alvo::Feature(&f.kind));
    if cs.is_empty() {
        return vec![];
    }
    let rotulo = |campo: u8| cs.iter().find(|c| c.campo == campo).map_or("Inverter direção", |c| c.rotulo);
    let seta = |campo: u8, base: Vec3, dir: Option<Vec3>| dir.map(|dir| SetaDeLado { campo, base, dir, rotulo: rotulo(campo) });
    // do ponto de partida para o centro das faces criadas; com `eixo`, o sentido dele que leva até lá
    let pelo_resultado = |base: Vec3, eixo: Option<Vec3>| -> Option<Vec3> {
        let d = crate::handles::owned_center(r, f.target, id)? - base;
        match eixo {
            Some(n) => {
                let s = d.dot(n);
                (s.abs() > 1e-6).then_some(if s > 0. { n } else { -n })
            }
            None => d.try_normalize(),
        }
    };
    let media = |ps: &[Vec3]| (!ps.is_empty()).then(|| ps.iter().fold(Vec3::ZERO, |a, p| a + *p) / ps.len() as f32);
    let linha = |a: [f64; 3], b: [f64; 3], flip: bool| -> Option<(Vec3, Vec3)> {
        // a linha de dobra: o lado que se move (`chapa_linha::lado_movel`), no plano da face da linha
        let mid = fenkra_solidos::geo3d::lerp(a, b, 0.5);
        let corpo = r.bodies.iter().find(|x| x.collector == f.target)?;
        let n = crate::chapa_manip_ui::normal_do_plano_da_linha(&corpo.mesh, a, b).or_else(|| crate::chapa_manip::normal_perto(r, f.target, mid))?;
        let lado = fenkra_solidos::chapa_linha::lado_movel(a, b, n, flip)?;
        Some((v3(mid), v3(lado)))
    };
    // abas e bainha: o eixo da dobra do comando (`bend_lines`); a normal dele aponta da chapa para o
    // centro de curvatura, o lado para onde a aba dobra, e inverter leva a dobra para o outro lado
    let dobra = |base: Option<Vec3>| -> Option<(Vec3, Vec3)> {
        let e = r.bend_lines.iter().filter(|b| b.feature == id).find_map(|b| b.eixo.as_ref())?;
        let n = v3(e.normal).try_normalize()?;
        Some((base.unwrap_or_else(|| (v3(e.a) + v3(e.b)) * 0.5), n))
    };
    let pela_dobra = |campo: u8, base: Option<Vec3>| -> Vec<SetaDeLado> {
        match dobra(base) {
            Some((b, n)) => seta(campo, b, Some(n)).into_iter().collect(),
            None => base.and_then(|b| seta(campo, b, pelo_resultado(b, None))).into_iter().collect(),
        }
    };
    match &f.kind {
        FeatureKind::Revolve(rv) => {
            // tangente do giro no centro do perfil: para onde o material sai do plano do sketch
            let (Some((c, _)), Some((o, d))) = (crate::handles::sketch_center(r, rv.sketch), crate::handles::axis_pos(r, doc, &rv.axis)) else { return vec![] };
            let Some(d) = d.try_normalize() else { return vec![] };
            let sinal = if fenkra_core::expr::sinal_negativo(&rv.angle) { -1. } else { 1. };
            return seta(0, c, d.cross(c - o).try_normalize().map(|t| t * sinal)).into_iter().collect();
        }
        FeatureKind::Pattern(p) => {
            let Some(corpo) = r.bodies.iter().find(|x| x.collector == f.target) else { return vec![] };
            let base = crate::handles::mesh_center(&corpo.mesh);
            let ao_longo = |campo: u8, a: &AxisRef, valor: &str| {
                let sinal = if fenkra_core::expr::sinal_negativo(valor) { -1. } else { 1. };
                seta(campo, base, crate::handles::axis_pos(r, doc, a).and_then(|x| x.1.try_normalize()).map(|d| d * sinal))
            };
            return match &p.kind {
                PatternKind::Linear { dir, spacing, dir2, spacing2, .. } => {
                    ao_longo(0, dir, spacing).into_iter().chain(dir2.as_ref().and_then(|a| ao_longo(1, a, spacing2))).collect()
                }
                PatternKind::Circular { axis, angle, .. } => {
                    let Some((o, d)) = crate::handles::axis_pos(r, doc, axis) else { return vec![] };
                    let sinal = if fenkra_core::expr::sinal_negativo(angle) { -1. } else { 1. };
                    seta(0, base, d.cross(base - o).try_normalize().map(|t| t * sinal)).into_iter().collect()
                }
                PatternKind::Curve { curve, reverse, .. } => {
                    let Some(pts) = crate::handles::padrao::pontos_da_curva(r, curve).filter(|p| p.len() > 1) else { return vec![] };
                    let n = pts.len();
                    let (a, b) = if *reverse { (pts[n - 1], pts[n - 2]) } else { (pts[0], pts[1]) };
                    let v = |p: [f64; 3]| Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32);
                    seta(0, base, (v(b) - v(a)).try_normalize()).into_iter().collect()
                }
                _ => vec![],
            };
        }
        FeatureKind::Extrude(e) => {
            if let Some((c, n)) = crate::handles::sketch_center(r, e.sketch) {
                // a regra da seta de distância (`handles`): o corte entra no material, inverter troca
                let n = e.dir.as_ref().and_then(|a| crate::handles::axis_pos(r, doc, a)).and_then(|x| x.1.try_normalize()).unwrap_or(n);
                let into = (e.op == BoolOp::Cut) != e.reverse;
                return seta(0, c, Some(if into { -n } else { n })).into_iter().collect();
            }
        }
        FeatureKind::SmWall(w) if !w.mid => {
            if let Some((c, n)) = crate::handles::sketch_center(r, w.sketch) {
                // a espessura vai para o lado da normal do sketch, ou para o outro com `reverse`
                return seta(0, c, Some(if w.reverse { -n } else { n })).into_iter().collect();
            }
        }
        FeatureKind::Hole(h) => {
            // a regra do cálculo: o furo entra no material pela direção escolhida ou contra a normal do
            // sketch; nos pontos 3D, contra a normal da superfície; `reverse` troca
            let eixo = h.dir.as_ref().and_then(|a| crate::handles::axis_pos(r, doc, a)).and_then(|x| x.1.try_normalize());
            let sinal = if h.reverse { -1. } else { 1. };
            if h.points.is_empty() {
                let Some((c, n)) = crate::handles::sketch_center(r, h.sketch) else { return vec![] };
                return seta(0, c, Some(eixo.unwrap_or(-n) * sinal)).into_iter().collect();
            }
            let ps: Vec<Vec3> = h.points.iter().filter_map(|p| crate::picking::point_pos(r, p)).map(v3).collect();
            let Some(b) = media(&ps) else { return vec![] };
            let dir = eixo.map(|e| e * sinal).or_else(|| pelo_resultado(b, None));
            return seta(0, b, dir).into_iter().collect();
        }
        FeatureKind::Thickness(t) => {
            // a camada sai da face escolhida: o ponto da peça mais perto dele está na face nova, para
            // fora (acrescenta) ou para dentro (remove)
            let ps: Vec<Vec3> = t.faces.iter().map(|p| v3(*p)).collect();
            let (Some(b), Some(corpo)) = (media(&ps), r.bodies.iter().find(|x| x.collector == f.target)) else { return vec![] };
            let p0 = ps[0];
            let dir = perto_na_malha(&corpo.mesh, p0).and_then(|(q, n)| (q - p0).try_normalize().or(Some(if t.remove { -n } else { n })));
            return seta(0, b, dir).into_iter().collect();
        }
        FeatureKind::SmFlange(x) => return pela_dobra(0, Some(v3(x.edge))),
        FeatureKind::SmHem(x) => return pela_dobra(0, Some(v3(x.edge))),
        FeatureKind::SmCurveFlange(x) => return pela_dobra(0, x.edge.get(x.edge.len() / 2).map(|p| v3(*p))),
        FeatureKind::SmFlangeLoop(x) => return pela_dobra(0, x.edges.first().map(|p| v3(*p))),
        FeatureKind::SmProfileFlange(x) => {
            if let Some((c, _)) = crate::handles::sketch_center(r, x.sketch) {
                return seta(0, c, pelo_resultado(c, None)).into_iter().collect();
            }
        }
        FeatureKind::SmSurfFlange(x) => {
            let b = v3(x.face);
            let mut v = pela_dobra(0, Some(b));
            // o lado da superfície em que a chapa fica: a normal do suporte ali, ou o oposto
            if let Some((q, n)) = ancora(r, &x.support, b) {
                v.extend(seta(1, q, Some(if x.inv_lado { -n } else { n })));
            }
            return v;
        }
        FeatureKind::SmBend(x) => {
            let Some((m, d)) = linha(x.a, x.b, x.flip) else { return vec![] };
            // o lado para onde a dobra sobe: a normal do eixo dela
            return seta(0, m, Some(d)).into_iter().chain(dobra(Some(m)).and_then(|(b, n)| seta(1, b, Some(n)))).collect();
        }
        FeatureKind::SmJoggle(x) => return linha(x.a, x.b, x.flip).and_then(|(m, d)| seta(0, m, Some(d))).into_iter().collect(),
        FeatureKind::SmLouver(x) => {
            let Some((m, d)) = linha(x.a, x.b, x.flip) else { return vec![] };
            // a rampa sobe na perpendicular da chapa: o sentido sai das faces criadas
            let n = d.cross(v3(x.b) - v3(x.a)).try_normalize();
            return seta(0, m, Some(d)).into_iter().chain(n.and_then(|n| seta(1, m, pelo_resultado(m, Some(n))))).collect();
        }
        _ => return crate::inverter_resto::seta_feature(doc, r, f).and_then(|(b, d)| seta(0, b, Some(d))).into_iter().collect(),
    }
    vec![]
}

/// Ponto na metade do comprimento e a tangente ali. Uma reta tem só dois pontos: o do meio da lista
/// seria a ponta.
fn meio_da_curva(p: &[[f64; 3]]) -> Option<(Vec3, Vec3)> {
    let total: f32 = p.windows(2).map(|w| (v3(w[1]) - v3(w[0])).length()).sum();
    let mut falta = total / 2.;
    for w in p.windows(2) {
        let (a, b) = (v3(w[0]), v3(w[1]));
        let l = (b - a).length();
        if l >= falta && l > 1e-9 {
            return Some((a + (b - a) * (falta / l), (b - a) / l));
        }
        falta -= l;
    }
    None
}

/// A paralela anda para `normal × tangente` a partir da curva, ou o oposto com `flip`.
fn seta_da_paralela(r: &RecomputeResult, curve: &CurveRef, support: &SurfRef, flip: bool) -> Option<SetaDeLado> {
    let (m, t) = meio_da_curva(&crate::picking::curve_pts(r, curve)?)?;
    let (_, n) = ancora(r, support, m)?;
    let lado = n.cross(t).try_normalize()?;
    Some(SetaDeLado { campo: 0, base: m, dir: if flip { -lado } else { lado }, rotulo: "Lado da paralela" })
}

/// Clique na seta: troca o lado. É a mesma função do botão "⇄ Inverter direção" do painel
/// (`inverter::alternar_ref` e `inverter::alternar_feature`): os dois ligam ao mesmo campo. No engrossar,
/// as duas espessuras trocam de lado.
pub fn inverter_lado(doc: &mut Document, id: Id, campo: u8) {
    if let Some(rf) = doc.references.iter_mut().find(|r| r.id == id) {
        crate::inverter::alternar_ref(&mut rf.kind, campo);
        return;
    }
    if let Some(f) = doc.feature_mut(id) {
        crate::inverter::alternar_feature(&mut f.kind, campo);
    }
}

/// Clique na bolinha: fica a solução `k`. Onde há âncora espacial, o ponto da bolinha é a âncora: o
/// número sozinho muda quando o kernel reordena as soluções.
pub fn escolher_solucao(doc: &mut Document, id: Id, k: usize, p: [f64; 3]) {
    let Some(rf) = doc.references.iter_mut().find(|r| r.id == id) else { return };
    match &mut rf.kind {
        RefKind::PointTangent { which, .. } | RefKind::PointCurvePlane { which, .. } => *which = k,
        RefKind::SurfSweepX { solution, .. } => *solution = k,
        RefKind::CurveIntersect { which, near, .. } | RefKind::CurveCombine { which, near, .. } => {
            *which = k;
            *near = Some(p);
        }
        RefKind::CurveBoundary { which, near, prop, .. } => {
            *which = k;
            *near = Some(p);
            *prop = Propagation::Ponto;
        }
        _ => {}
    }
}

// ---------------------------------------------------------------- pedaços (B277)

/// Pedaços do corte por região do comando aberto.
pub fn regioes(r: &RecomputeResult, id: Id) -> &[fenkra_solidos::regioes::RegiaoNota] {
    r.notes.get(&id).map_or(&[], |n| n.regioes.as_slice())
}

/// `sf` é cortada pelo comando `id`? Enquanto ele está aberto, quem aparece são os pedaços.
pub fn entrada_das_regioes(doc: &Document, id: Id, sf: Id) -> bool {
    let Some(RefKind::SurfRegions { surface, tools, mutual, .. }) = doc.reference(id).map(|r| &r.kind) else { return false };
    *surface == SurfRef::Ref(sf) || (*mutual && tools.contains(&SurfRef::Ref(sf)))
}

/// Pedaço sob o ponteiro: o mais perto da câmera, inclusive os que saem, para poderem voltar.
pub fn regiao_sob(r: &RecomputeResult, id: Id, cam: &Camera, rect: Rect, pos: Pos2) -> Option<usize> {
    let (o, d) = cam.ray(rect, pos);
    let mut melhor: Option<(f32, usize)> = None;
    for (i, g) in regioes(r, id).iter().enumerate() {
        let m = &*g.malha;
        let p = |k: u32| Vec3::new(m.positions[k as usize * 3], m.positions[k as usize * 3 + 1], m.positions[k as usize * 3 + 2]);
        for t in m.indices.chunks_exact(3) {
            if let Some(dist) = crate::picking::ray_tri(o, d, p(t[0]), p(t[1]), p(t[2])) {
                if melhor.is_none_or(|x| dist < x.0) {
                    melhor = Some((dist, i));
                }
            }
        }
    }
    melhor.map(|x| x.1)
}

/// Clique no pedaço `i`: sem marca, ganha uma; com marca, perde todas as que caíram nele.
pub fn alternar_regiao(doc: &mut Document, r: &RecomputeResult, id: Id, i: usize) {
    let Some(g) = regioes(r, id).get(i) else { return };
    let Some(rf) = doc.references.iter_mut().find(|x| x.id == id) else { return };
    let RefKind::SurfRegions { marks, .. } = &mut rf.kind else { return };
    if g.marcas.is_empty() {
        marks.push(g.marca());
    } else {
        let mut k = 0;
        marks.retain(|_| {
            k += 1;
            !g.marcas.contains(&(k - 1))
        });
    }
}

/// Opacidade do pedaço que fica: quase cheio, mas ainda deixa ver que é prévia.
const ALFA_FICA: f32 = 0.82;
/// Opacidade do pedaço que sai.
const ALFA_SAI: f32 = 0.16;

fn pintar_regioes(r: &RecomputeResult, f: &crate::previa::Fantasma, s: &mut Scene) {
    for g in regioes(r, f.id) {
        let (cor, alfa) = if g.fica { (f.cor, ALFA_FICA) } else { (f.retirada, ALFA_SAI) };
        crate::previa::malha_fantasma(&mut s.ghost, &g.malha, cor, alfa);
        contorno(&g.malha, crate::previa::cor_linha(cor), s);
    }
}

/// B517: superfícies de referência que o comando consome por inteiro e que ficam ocultas quando o
/// resultado sai: as duas do filete entre superfícies, as da junção e as do aparar. Face de corpo e
/// plano não entram (não são elementos que se escondem).
pub fn entradas_consumidas(doc: &Document, id: Id) -> Vec<Id> {
    use RefKind as R;
    let Some(rf) = doc.reference(id) else { return vec![] };
    let refs: Vec<&SurfRef> = match &rf.kind {
        R::SurfFillet { a, b, .. } | R::SurfTrim { a, b, .. } => vec![a, b],
        R::SurfJoin { items, .. } => items.iter().collect(),
        _ => vec![],
    };
    let mut out: Vec<Id> = refs.into_iter().filter_map(|s| if let SurfRef::Ref(x) = s { Some(*x) } else { None }).filter(|x| *x != id).collect();
    out.dedup();
    out
}

// ---------------------------------------------------------------- camada 3D

/// O resultado do comando fica em cima da entrada? Então a entrada só tem contorno: duas camadas
/// translúcidas no mesmo lugar brigam pelo pixel.
fn cobre_a_entrada(doc: &Document, id: Id) -> bool {
    use RefKind as R;
    doc.reference(id).is_some_and(|r| {
        matches!(
            r.kind,
            R::SurfSplit { .. } | R::SurfTrim { .. } | R::SurfRegions { .. } | R::SurfFillet { .. } | R::SurfEdgeFillet { .. } | R::SurfHeal { .. } | R::SurfJoin { .. } | R::SurfUntrim { .. } | R::SurfExtrapolate { .. } | R::SurfPart { .. }
        )
    })
}

/// Contorno da malha na camada de traço grosso, que fica por cima de tudo.
fn contorno(m: &Mesh, col: [f32; 4], s: &mut Scene) {
    let nseg = m.edges.len() / 6;
    for e in 0..m.edge_ranges.len() {
        let s0 = m.edge_ranges[e] as usize;
        let s1 = m.edge_ranges.get(e + 1).map(|x| *x as usize).unwrap_or(nseg);
        if s1 <= s0 {
            continue;
        }
        let mut pts: Vec<[f32; 3]> = m.edges[s0 * 6..s1 * 6].chunks_exact(6).map(|q| [q[0], q[1], q[2]]).collect();
        let f = &m.edges[s1 * 6 - 3..s1 * 6];
        pts.push([f[0], f[1], f[2]]);
        crate::render::push_wide(&mut s.wide, &pts, col, 2.5, 0);
    }
}

/// Realce das entradas na cena, cada uma na cor do seu papel.
pub fn decorar(doc: &Document, r: &RecomputeResult, f: &crate::previa::Fantasma, s: &mut Scene) {
    let f4 = |c: [u8; 3]| c.map(|x| x as f32 / 255.);
    crate::sup_analise::decorar(r, f.id, &[f4(f.cor), f4(f.neutro), f4(f.entrada), f4(f.erro)], s);
    let cobre = cobre_a_entrada(doc, f.id);
    pintar_regioes(r, f, s);
    crate::sup_loft::decorar(doc, r, f, s);
    let tem_regioes = !regioes(r, f.id).is_empty();
    for x in suportes(doc, f.id) {
        // os pedaços já mostram a superfície inteira, com contorno
        if tem_regioes && matches!(x.alvo, Alvo::Sup(SurfRef::Ref(_))) {
            continue;
        }
        let rgb = x.papel.rgb(f.cor);
        let col = crate::previa::cor_linha(rgb);
        match &x.alvo {
            Alvo::Sup(SurfRef::Ref(id)) => {
                let Some(m) = r.surfaces.iter().find(|q| q.id == *id).map(|q| &q.mesh) else { continue };
                // a que segue visível já está opaca: a camada translúcida ficaria em cima dela
                if !cobre && doc.reference(*id).is_some_and(|q| !doc.ref_shown(q)) {
                    (0..m.face_ranges.len()).for_each(|fi| crate::previa::face_fantasma(&mut s.ghost, m, fi, rgb));
                }
                contorno(m, col, s);
            }
            Alvo::Sup(SurfRef::Face { point, .. }) => {
                for b in &r.bodies {
                    if let Some((fi, _)) = crate::picking::face_e_distancia(&b.mesh, *point).filter(|q| q.1 < 0.05) {
                        crate::previa::face_fantasma(&mut s.ghost, &b.mesh, fi, rgb);
                    }
                }
            }
            Alvo::Sup(SurfRef::Plane(p)) | Alvo::Plano(p) => crate::previa::retangulo_do_plano(r, p, rgb, s),
            Alvo::Curva(c) => {
                if let Some(p) = crate::picking::curve_pts(r, c) {
                    let pts: Vec<[f32; 3]> = p.iter().map(|q| v3(*q).to_array()).collect();
                    crate::render::push_wide(&mut s.wide, &pts, col, 3.5, 0);
                }
            }
            Alvo::Ponto(_) => {}
        }
    }
}

/// Comprimento da seta na tela: o tamanho real da peça não importa.
const SETA: f32 = 34.;

/// Base na tela e direção de `dir` projetada. Olhando de frente para a seta, ela aponta para cima.
fn na_tela(rect: Rect, cam: &Camera, base: Vec3, dir: Vec3) -> Option<(Pos2, Vec2)> {
    let s = cam.project(rect, base)?;
    let d = cam.project(rect, base + dir).map(|q| q - s).filter(|v| v.length() > 1e-3).map(|v| v.normalized());
    Some((s, d.unwrap_or(egui::vec2(0., -1.))))
}

fn pintar_seta(p: &egui::Painter, s: Pos2, d: Vec2, comprimento: f32, cor: Color32) {
    crate::seta3d::seta(p, s, s + d * comprimento, cor, false);
}

/// Etiqueta depois da ponta da seta, sempre para o lado de fora: nunca em cima da própria seta.
fn etiqueta(p: &egui::Painter, ui: &egui::Ui, ponta: Pos2, d: Vec2, texto: &str, cor: Color32) {
    let g = p.layout_no_wrap(texto.to_string(), egui::FontId::proportional(crate::acessibilidade::fonte_3d(12.)), cor);
    let tam = g.size() + egui::vec2(8., 4.);
    let centro = ponta + d * 14. + egui::vec2(d.x.signum() * tam.x / 2., d.y * tam.y / 2.);
    let caixa = crate::chapa_manip_ui::reserva_rotulo_em(p.ctx(), Rect::from_center_size(centro, tam), p.clip_rect());
    p.rect_filled(caixa, 3., ui.visuals().extreme_bg_color.gamma_multiply(0.9));
    p.galley(caixa.min + egui::vec2(4., 2.), g, cor);
}

/// Seta de sentido no meio da curva e argola no início dela.
fn sentido_da_curva(ui: &egui::Ui, rect: Rect, cam: &Camera, r: &RecomputeResult, c: &CurveRef, cor: Color32) {
    let Some(p) = crate::picking::curve_pts(r, c) else { return };
    let Some((m, t)) = meio_da_curva(&p) else { return };
    let pintor = ui.painter_at(rect);
    if let Some((s, d)) = na_tela(rect, cam, m, t) {
        pintar_seta(&pintor, s, d, 20., cor);
    }
    if let Some(s) = cam.project(rect, v3(p[0])) {
        pintor.circle_stroke(s, 5., Stroke::new(2., cor));
    }
}

/// Setas, normais e bolinhas do comando aberto. Chamado pela viewport antes das alças de valor.
pub fn overlay(app: &mut App, ui: &mut egui::Ui, rect: Rect, cam: &Camera, id: Id) {
    if app.in_asm() {
        return;
    }
    crate::sup_analise::overlay(app, ui, rect, cam, id);
    crate::sup_loft::overlay(app, ui, rect, cam, id);
    crate::sup_spline::overlay(app, ui, rect, cam, id);
    let Some(r) = app.result.as_ref() else { return };
    let doc = &app.open.doc;
    let destaque = crate::theme::accent(ui.visuals());
    let setas = setas_de_lado(doc, r, id);
    let so_setas = matches!(doc.feature(id).map(|f| &f.kind), Some(FeatureKind::ThickSurface(_)));
    let pintor = ui.painter_at(rect);
    for x in suportes(doc, id) {
        let cor = x.papel.cor(destaque);
        match &x.alvo {
            Alvo::Sup(s) => {
                let (tem_seta, ferramenta) = (!setas.is_empty(), x.papel == Papel::Ferramenta);
                if so_setas || (tem_seta && ferramenta) {
                    continue;
                }
                let Some((base, n)) = lugar_da_normal(r, s) else { continue };
                if let Some((q, d)) = na_tela(rect, cam, base, n) {
                    pintor.circle_filled(q, 3., cor);
                    pintar_seta(&pintor, q, d, 26., cor);
                    etiqueta(&pintor, ui, q + d * 26., d, tr("Normal"), cor);
                }
            }
            Alvo::Curva(c) => sentido_da_curva(ui, rect, cam, r, c, cor),
            Alvo::Ponto(p) => {
                if let Some(q) = crate::picking::point_pos(r, p).and_then(|q| cam.project(rect, v3(q))) {
                    pintor.circle_filled(q, 4.5, cor);
                }
            }
            Alvo::Plano(_) => {}
        }
    }
    let mut inverter = None;
    for (i, a) in setas.iter().enumerate() {
        let Some((s, d)) = na_tela(rect, cam, a.base, a.dir) else { continue };
        if a.campo == SO_MOSTRA {
            pintor.circle_filled(s, 3.5, destaque);
            pintar_seta(&pintor, s, d, SETA, destaque);
            etiqueta(&pintor, ui, s + d * SETA, d, tr(a.rotulo), destaque);
            continue;
        }
        let centro_da_pega = s + d * (SETA * 0.7);
        let hr = ui.interact(Rect::from_center_size(centro_da_pega, egui::vec2(crate::handles::PEGA, crate::handles::PEGA)), egui::Id::unique(("lado_3d", id.0, i)), egui::Sense::click());
        let cor = if hr.hovered() { ui.visuals().strong_text_color() } else { destaque };
        pintor.circle_filled(s, 3.5, cor);
        pintar_seta(&pintor, s, d, SETA, cor);
        etiqueta(&pintor, ui, s + d * SETA, d, tr(a.rotulo), cor);
        if hr.on_hover_text(tr("Clique para inverter o lado.")).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            inverter = Some(a.campo);
        }
    }
    let nota = r.notes.get(&id);
    let solucoes = nota.map(|n| n.solucoes.clone()).unwrap_or_default();
    let atual = nota.and_then(|n| n.solucao);
    let mut escolha = None;
    for (k, p) in &solucoes {
        let Some(q) = cam.project(rect, v3(*p)) else { continue };
        let hr = ui.interact(Rect::from_center_size(q, egui::vec2(crate::handles::PEGA, crate::handles::PEGA)), egui::Id::unique(("solucao_3d", id.0, *k)), egui::Sense::click());
        let esta = atual == Some(*k);
        let cor = if hr.hovered() { ui.visuals().strong_text_color() } else { destaque };
        if esta {
            pintor.circle_filled(q, 10., cor);
        } else {
            pintor.circle_filled(q, 10., ui.visuals().extreme_bg_color);
        }
        pintor.circle_stroke(q, 10., Stroke::new(2., cor));
        let texto = if esta { ui.visuals().extreme_bg_color } else { cor };
        pintor.text(q, egui::Align2::CENTER_CENTER, format!("{}", k + 1), egui::FontId::proportional(crate::acessibilidade::fonte_3d(12.)), texto);
        if hr.on_hover_text(tr("Clique para ficar com esta solução.")).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            escolha = Some((*k, *p));
        }
    }
    let mut alternar = None;
    for (i, g) in regioes(r, id).iter().enumerate() {
        let Some(q) = cam.project(rect, v3(g.ponto)) else { continue };
        let (nome, cor) = if g.fica { ("Fica", destaque) } else { ("Sai", crate::theme::papel_retirada()) };
        let t = pintor.layout_no_wrap(tr(nome).to_string(), egui::FontId::proportional(crate::acessibilidade::fonte_3d(12.)), cor);
        let caixa = Rect::from_center_size(q, t.size() + egui::vec2(12., 6.));
        let hr = ui.interact(caixa, egui::Id::unique(("regiao_3d", id.0, i)), egui::Sense::click());
        pintor.rect_filled(caixa, 4., ui.visuals().extreme_bg_color);
        pintor.rect_stroke(caixa, 4., Stroke::new(if hr.hovered() { 2. } else { 1. }, cor), egui::StrokeKind::Inside);
        pintor.galley(caixa.min + egui::vec2(6., 3.), t, cor);
        if hr.on_hover_text(tr("Clique para trocar entre ficar e sair.")).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            alternar = Some(i);
        }
    }
    if let Some(i) = alternar {
        let r = app.result.take();
        if let Some(r) = &r {
            alternar_regiao(&mut app.open.doc, r, id, i);
        }
        app.result = r;
    }
    if let Some(c) = inverter {
        inverter_lado(&mut app.open.doc, id, c);
    }
    if let Some((k, p)) = escolha {
        escolher_solucao(&mut app.open.doc, id, k, p);
    }
}

/// Linha do painel no lugar do número da solução.
pub fn dica_de_solucao(ui: &mut egui::Ui, note: Option<&fenkra_solidos::RefNote>) {
    let Some(n) = note.filter(|n| n.solucoes.len() > 1) else { return };
    let atual = n.solucao.map_or(String::from("?"), |k| (k + 1).to_string());
    ui.label(RichText::new(format!("{} {atual} {} {}. {}", tr("Solução"), tr("de"), n.solucoes.len(), tr("Clique na bolinha do 3D para trocar."))).weak().small());
}

/// Linha do painel no lugar da caixa de lado.
pub fn dica_de_lado(ui: &mut egui::Ui) {
    ui.label(RichText::new(tr("A seta do 3D aponta o lado que fica. Clique nela para inverter.")).weak().small());
}

/// Casos do B290: círculo e quadrado com conector, concordância e conectar.
fn demo_b290(nome: &str, doc: &mut Document) -> crate::previa::DemoPrevia {
    use crate::previa::DemoPrevia::Ref;
    let t = |x: &str| x.to_string();
    let fx = PointRef::Fixed;
    let folha = |d: &mut Document, a: [f64; 3], b: [f64; 3]| {
        let c = CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: fx(a), b: fx(b), start: t("0"), end: t("0") }));
        d.add_geometry(RefKind::SurfExtrude { curve: c, dir: AxisRef::Origin(OriginAxis::Y), length: t("50"), length2: t("0"), until: None, until2: None, mais: vec![] })
    };
    if nome == "sup_conectores" {
        let z = doc.add_offset_plane(PlaneRef::Origin(OriginPlane::XY), "60");
        let _ = z;
        let c = doc.add_geometry(RefKind::Circle { center: fx([0.; 3]), plane: PlaneRef::Origin(OriginPlane::XY), radius: t("25"), start: t("0"), end: t("360") });
        let q = doc.add_geometry(RefKind::Polyline { points: [[20., 20., 60.], [-20., 20., 60.], [-20., -20., 60.], [20., -20., 60.]].map(fx).to_vec(), closed: true });
        return Ref(RefKind::SurfLoft { sections: vec![CurveRef::Ref(c), CurveRef::Ref(q)], guide: None, ruled: false, closed: false, opts: LoftOpts { connectors: vec![vec![0.125, 0.]], iso: 6, tangents: [t("40"), t("0")], ..Default::default() } });
    }
    let a = folha(doc, [-60., 0., 0.], [-20., 0., 0.]);
    let b = folha(doc, [20., 0., 25.], [60., 0., 25.]);
    if nome == "sup_conectar" {
        return Ref(RefKind::SurfConnect { a: SurfRef::Ref(a), b: SurfRef::Ref(b), cont: Continuity::G1, tension: t("1"), tension2: Some(t("0.6")), near: [None; 2] });
    }
    let borda = |x: f64, z: f64| CurveRef::Edge(vec![[x, 0., z], [x, 50., z]]);
    Ref(RefKind::SurfBlend { a: borda(-20., 0.), sa: Some(SurfRef::Ref(a)), b: borda(20., 25.), sb: Some(SurfRef::Ref(b)), cont: Continuity::G2, tension: t("1"), tension2: None, mais: Default::default() })
}

/// Casos do B34: multi-seções com guias, regrada e as análises.
fn demo_b34(nome: &str, doc: &mut Document) -> crate::previa::DemoPrevia {
    use crate::previa::DemoPrevia::Ref;
    let t = |x: &str| x.to_string();
    let fx = PointRef::Fixed;
    let curva = |d: &mut Document, p: &[[f64; 3]]| CurveRef::Ref(d.add_geometry(RefKind::Spline { points: p.iter().map(|q| fx(*q)).collect(), closed: false, tangents: vec![] }));
    let onda = |d: &mut Document, z: f64| {
        let c = curva(d, &[[-40., 0., 0. + z], [0., 12., z], [40., 0., z]]);
        SurfRef::Ref(d.add_geometry(RefKind::SurfExtrude { curve: c, dir: AxisRef::Origin(OriginAxis::Y), length: t("50"), length2: t("0"), until: None, until2: None, mais: vec![] }))
    };
    match nome {
        "sup_guias" => {
            let s1 = curva(doc, &[[-40., 0., 0.], [0., 10., 0.], [40., 0., 0.]]);
            let s2 = curva(doc, &[[-30., 0., 70.], [0., 16., 70.], [30., 0., 70.]]);
            let g1 = curva(doc, &[[-40., 0., 0.], [-55., 0., 35.], [-30., 0., 70.]]);
            let g2 = curva(doc, &[[40., 0., 0.], [52., 0., 35.], [30., 0., 70.]]);
            Ref(RefKind::SurfLoft { sections: vec![s1, s2], guide: None, ruled: false, closed: false, opts: LoftOpts { guides: vec![g1, g2], ..Default::default() } })
        }
        "sup_regrada" => {
            let s = onda(doc, 0.);
            let borda = curva(doc, &[[-40., 0., 0.], [0., 12., 0.], [40., 0., 0.]]);
            Ref(RefKind::SurfRuled { curves: vec![borda], support: Some(s), mode: RuledMode::Normal, dir: AxisRef::Origin(OriginAxis::Z), length: t("25"), flip: false })
        }
        "sup_conexao" => {
            let a = onda(doc, 0.);
            let c = curva(doc, &[[-40., 0., 0.], [0., 12., 0.], [40., 0., 0.]]);
            let b = SurfRef::Ref(doc.add_geometry(RefKind::SurfExtrude { curve: c, dir: AxisRef::Origin(OriginAxis::Z), length: t("40"), length2: t("0"), until: None, until2: None, mais: vec![] }));
            Ref(RefKind::SurfCheck { mode: CheckMode::Conexao, a, b, curve: CurveRef::default(), samples: t("24"), scale: t("1") })
        }
        "sup_desvio" => {
            let a = onda(doc, 0.);
            let c = curva(doc, &[[-40., 0., 6.], [0., 12., 0.], [40., 0., 2.]]);
            let b = SurfRef::Ref(doc.add_geometry(RefKind::SurfExtrude { curve: c, dir: AxisRef::Origin(OriginAxis::Y), length: t("50"), length2: t("0"), until: None, until2: None, mais: vec![] }));
            Ref(RefKind::SurfCheck { mode: CheckMode::Desvio, a, b, curve: CurveRef::default(), samples: t("2"), scale: t("1") })
        }
        _ => {
            let c = curva(doc, &[[-40., 0., 0.], [-15., 20., 0.], [10., -10., 0.], [40., 10., 0.]]);
            Ref(RefKind::SurfCheck { mode: CheckMode::Pente, a: SurfRef::default(), b: SurfRef::default(), curve: c, samples: t("64"), scale: t("400") })
        }
    }
}

/// Desenvolvimento: casos de `FENKRA_DEMO_PREVIA=sup_*`, um por comando, para as capturas.
pub fn demo(nome: &str, doc: &mut Document) -> Option<crate::previa::DemoPrevia> {
    use crate::previa::DemoPrevia::{Comando, Ref};
    if !nome.starts_with("sup_") {
        return None;
    }
    *doc = Document::new("Prévia");
    let t = |x: &str| x.to_string();
    let reta = |d: &mut Document, a: [f64; 3], b: [f64; 3]| CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(a), b: PointRef::Fixed(b), start: t("0"), end: t("0") }));
    let folha = |d: &mut Document, a: [f64; 3], b: [f64; 3]| {
        let c = reta(d, a, b);
        SurfRef::Ref(d.add_geometry(RefKind::SurfExtrude { curve: c, dir: AxisRef::Origin(OriginAxis::Z), length: t("30"), length2: t("30"), until: None, until2: None, mais: vec![] }))
    };
    let yz = SurfRef::Plane(PlaneRef::Origin(OriginPlane::YZ));
    Some(match nome {
        "sup_dividir" => {
            let f = folha(doc, [-40., 0., 0.], [40., 0., 0.]);
            Ref(RefKind::SurfSplit { surface: f, tool: yz, flip: false, more: vec![], curve: None, more_flip: vec![] })
        }
        "sup_aparar" | "sup_filete" => {
            let a = folha(doc, [-40., 0., 0.], [40., 0., 0.]);
            let b = folha(doc, [0., -40., 0.], [0., 40., 0.]);
            Ref(if nome == "sup_aparar" { RefKind::SurfTrim { a, b, flip_a: false, flip_b: false } } else { RefKind::SurfFillet { a, b, flip_a: false, flip_b: false, radius: t("6"), radius2: None } })
        }
        "sup_regioes" | "sup_regioes_manter" => {
            let a = folha(doc, [-40., 0., 0.], [40., 0., 0.]);
            let b = folha(doc, [0., -40., 0.], [0., 40., 0.]);
            let marca = |source, point| RegionMark { source, point, sides: vec![] };
            let remove = nome == "sup_regioes";
            Ref(RefKind::SurfRegions { surface: a, tools: vec![b], curve: None, mutual: true, remove, extend: false, marks: vec![marca(0, [-20., 0., 0.]), marca(1, [0., 20., 0.])] })
        }
        "sup_paralela" => {
            let c = reta(doc, [-40., 0., 0.], [40., 0., 0.]);
            Ref(RefKind::CurveParallel { curve: c, support: SurfRef::Plane(PlaneRef::Origin(OriginPlane::XY)), d1: t("12"), d2: t("12"), flip: false, more: vec![], both: false, d_other: String::new() })
        }
        "sup_tangente" => {
            let c = doc.add_geometry(RefKind::Circle { center: PointRef::Fixed([0.; 3]), plane: PlaneRef::Origin(OriginPlane::XY), radius: t("30"), start: t("0"), end: t("360") });
            Ref(RefKind::PointTangent { curve: CurveRef::Ref(c), dir: AxisRef::Origin(OriginAxis::X), which: 0 })
        }
        "sup_intersecao" => {
            let cil = doc.add_geometry(RefKind::SurfCylinder { point: PointRef::Fixed([0., 0., -30.]), dir: AxisRef::Origin(OriginAxis::Z), radius: t("30"), end: t("60"), start: t("0") });
            let p = doc.add_offset_plane(PlaneRef::Origin(OriginPlane::YZ), "10");
            Ref(RefKind::CurveIntersect { a: SurfRef::Ref(cil), b: SurfRef::Plane(PlaneRef::Datum(p)), which: 0, near: None })
        }
        // vista de cima: círculo; vista de lado: reta inclinada
        "sup_curva_combinada" => {
            let a = doc.add_geometry(RefKind::Circle { center: PointRef::Fixed([0.; 3]), plane: PlaneRef::Origin(OriginPlane::XY), radius: t("30"), start: t("0"), end: t("360") });
            let b = doc.add_geometry(RefKind::Circle3 { a: PointRef::Fixed([-40., 0., 20.]), b: PointRef::Fixed([0., 0., 40.]), c: PointRef::Fixed([40., 0., 20.]), full: false });
            Ref(RefKind::CurveCombine { a: CurveRef::Ref(a), b: CurveRef::Ref(b), which: 0, near: None })
        }
        "sup_varredura" => {
            let g1 = reta(doc, [0., 0., 0.], [0., 0., 80.]);
            let g2 = reta(doc, [40., 0., 0.], [40., 0., 80.]);
            Ref(RefKind::SurfSweepX { kind: SweepKind::CircleRadius { guide1: g1, guide2: g2, radius: t("25") }, spine: None, solution: 0, smooth: false, sections: t("12") })
        }
        "sup_spline" => {
            let p = [[-50., 0., 0.], [-15., 25., 10.], [20., -15., 20.], [55., 10., 5.]].map(PointRef::Fixed).to_vec();
            let vinculo = doc.add_geometry(RefKind::PointCoords { x: t("20"), y: t("-15"), z: t("20"), frame: None });
            let mut pts = p;
            pts[2] = PointRef::Ref(vinculo);
            return Some(Ref(RefKind::Spline { points: pts, closed: false, tangents: vec![None, Some(SplineTan { dir: [0., 0.6, 0.8], tension: 1.5 })] }));
        }
        "sup_conectores" | "sup_concordancia" | "sup_conectar" => return Some(demo_b290(nome, doc)),
        "sup_guias" | "sup_regrada" | "sup_conexao" | "sup_desvio" | "sup_pente" => return Some(demo_b34(nome, doc)),
        // B535: folha em tiras planas, para o Curar refazer como uma face lisa
        "op_curar" => {
            let c = doc.add_geometry(RefKind::Polyline { points: [[-40., 0., 0.], [-20., 0., 3.], [0., 0., 4.], [20., 0., 3.], [40., 0., 0.]].map(PointRef::Fixed).to_vec(), closed: false });
            let f = doc.add_geometry(RefKind::SurfExtrude { curve: CurveRef::Ref(c), dir: AxisRef::Origin(OriginAxis::Y), length: t("50"), length2: t("0"), until: None, until2: None, mais: vec![] });
            Ref(RefKind::SurfHeal { surface: SurfRef::Ref(f), tol: t("1"), suavizar: true })
        }
        "sup_engrossar" => {
            let f = folha(doc, [-40., 0., 0.], [40., 0., 0.]);
            Comando(FeatureKind::ThickSurface(ThickSurface { surface: f, t1: t("6"), t2: t("0"), op: BoolOp::Add, simetrico: false, dir: None }))
        }
        "sup_corpo" => {
            doc.add_feature(FeatureKind::Primitive(Primitive { kind: PrimKind::Caixa, plane: PlaneRef::Origin(OriginPlane::XY), a: t("60"), b: t("40"), c: t("30"), d: t("0"), op: BoolOp::Add }));
            Comando(FeatureKind::SplitBody(SplitBody { surface: yz, flip: false }))
        }
        _ => return crate::sup_demo::demo(nome, doc),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::previa::CorpoBase;
    use crate::scene::{build, SceneOpts};
    use crate::settings::Filter;
    use fenkra_solidos::{recompute, Status};

    fn t(x: &str) -> String {
        x.to_string()
    }

    fn reta(d: &mut Document, a: [f64; 3], b: [f64; 3]) -> CurveRef {
        CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(a), b: PointRef::Fixed(b), start: t("0"), end: t("0") }))
    }

    #[test]
    fn filete_e_juncao_consomem_as_superficies_de_entrada() {
        let mut d = Document::new("entradas");
        let a = d.add_geometry(RefKind::SurfSphere { center: PointRef::Origin, radius: t("5") });
        let b = d.add_geometry(RefKind::SurfSphere { center: PointRef::Origin, radius: t("8") });
        let c = d.add_geometry(RefKind::SurfSphere { center: PointRef::Origin, radius: t("9") });
        let fil = d.add_geometry(RefKind::SurfFillet { a: SurfRef::Ref(a), b: SurfRef::Ref(b), flip_a: false, flip_b: false, radius: t("1"), radius2: None });
        let jun = d.add_geometry(RefKind::SurfJoin { items: vec![SurfRef::Ref(a), SurfRef::Ref(b), SurfRef::Ref(c)], tol: t("0.01"), curves: vec![] });
        let off = d.add_geometry(RefKind::SurfOffset { surface: SurfRef::Ref(a), dist: t("1"), both: false, join: OffsetJoin::Automatico });
        assert_eq!(entradas_consumidas(&d, fil), vec![a, b]);
        assert_eq!(entradas_consumidas(&d, jun), vec![a, b, c]);
        assert!(entradas_consumidas(&d, off).is_empty(), "o deslocamento não consome a entrada");
    }

    /// Folha vertical pela reta `a`→`b`, 30 mm para cima e para baixo.
    fn folha(d: &mut Document, a: [f64; 3], b: [f64; 3]) -> Id {
        let c = reta(d, a, b);
        d.add_geometry(RefKind::SurfExtrude { curve: c, dir: AxisRef::Origin(OriginAxis::Z), length: t("30"), length2: t("30"), until: None, until2: None, mais: vec![] })
    }

    fn fantasma(id: Id, antes: &[CorpoBase]) -> crate::previa::Fantasma<'_> {
        crate::previa::Fantasma { id, cor: [10, 20, 200], entrada: [200, 150, 10], erro: [200, 0, 0], retirada: [150, 0, 150], ferramenta: [0, 200, 200], neutro: [0, 200, 90], antes }
    }

    fn cena(d: &Document, r: &RecomputeResult, id: Id) -> Scene {
        let (sel, filtro) = (crate::app::Sel::None, Filter::default());
        let o = SceneOpts { instancias: &[], forma_oculta: None, sombra_perfil: true, editing: None, sel: &sel, filter: &filtro, hidden_env: false, dark_edges: true, tangent_edges: false, hilite: None, hilite_extra: &[], line_w: 1., line_dash: 0, point_style: 0, curvatura: None, deformacao: None, fantasma: Some(fantasma(id, &[])) };
        build(d, r, &o)
    }

    fn caixa(r: &RecomputeResult, id: Id) -> ([f32; 3], [f32; 3]) {
        let m = &r.surfaces.iter().find(|s| s.id == id).expect("superfície calculada").mesh;
        let (mut a, mut b) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in m.positions.chunks_exact(3) {
            for k in 0..3 {
                a[k] = a[k].min(p[k]);
                b[k] = b[k].max(p[k]);
            }
        }
        (a, b)
    }

    /// A seta de lado aponta para onde o resultado ficou, e o clique leva o resultado para o outro lado.
    #[test]
    fn seta_do_dividir_aponta_o_lado_que_fica_e_o_clique_inverte() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let mut d = Document::new("t");
        let f = folha(&mut d, [-40., 0., 0.], [40., 0., 0.]);
        let id = d.add_geometry(RefKind::SurfSplit { surface: SurfRef::Ref(f), tool: SurfRef::Plane(PlaneRef::Origin(OriginPlane::YZ)), flip: false, more: vec![], curve: None, more_flip: vec![] });
        for _ in 0..2 {
            let r = recompute(&d);
            assert!(matches!(r.status.get(&id), Some(Status::Ok)), "{:?}", r.status.get(&id));
            let setas = setas_de_lado(&d, &r, id);
            assert_eq!(setas.len(), 1);
            let (a, b) = caixa(&r, id);
            assert!((b[0] - a[0] - 40.).abs() < 0.01 && (b[2] - a[2] - 60.).abs() < 0.01, "meia folha: {a:?} {b:?}");
            let meio_x = (a[0] + b[0]) / 2.;
            assert!(setas[0].dir.x * meio_x > 0., "a seta {:?} aponta para o pedaço em x={meio_x}", setas[0].dir);
            assert!(setas[0].base.x.abs() < 1e-3, "sai do plano de corte: {:?}", setas[0].base);
            inverter_lado(&mut d, id, setas[0].campo);
        }
    }

    /// Mais de um corte: cada corte tem a sua seta e o clique muda só ele.
    #[test]
    fn cada_corte_tem_a_sua_seta() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let mut d = Document::new("t");
        let f = folha(&mut d, [-40., 0., 0.], [40., 0., 0.]);
        let p = d.add_offset_plane(PlaneRef::Origin(OriginPlane::YZ), "20");
        let id = d.add_geometry(RefKind::SurfSplit {
            surface: SurfRef::Ref(f),
            tool: SurfRef::Plane(PlaneRef::Origin(OriginPlane::YZ)),
            flip: false,
            more: vec![SurfRef::Plane(PlaneRef::Datum(p))],
            curve: None,
            more_flip: vec![true],
        });
        let r = recompute(&d);
        let (a, b) = caixa(&r, id);
        assert!((a[0] - 0.).abs() < 0.01 && (b[0] - 20.).abs() < 0.01, "entre os dois planos: {a:?} {b:?}");
        let s = setas_de_lado(&d, &r, id);
        assert_eq!(s.iter().map(|x| x.campo).collect::<Vec<_>>(), [0, 2]);
        inverter_lado(&mut d, id, 2);
        let r = recompute(&d);
        let (a, b) = caixa(&r, id);
        assert!((a[0] - 20.).abs() < 0.01 && (b[0] - 40.).abs() < 0.01, "depois do segundo corte: {a:?} {b:?}");
    }

    /// Filete e aparar: uma seta por superfície, e cada uma aponta para o pedaço que fica dela.
    #[test]
    fn aparar_e_filete_tem_uma_seta_por_superficie() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let mut d = Document::new("t");
        let a = folha(&mut d, [-40., 0., 0.], [40., 0., 0.]);
        let b = folha(&mut d, [0., -40., 0.], [0., 40., 0.]);
        let id = d.add_geometry(RefKind::SurfTrim { a: SurfRef::Ref(a), b: SurfRef::Ref(b), flip_a: false, flip_b: false });
        let r = recompute(&d);
        assert!(matches!(r.status.get(&id), Some(Status::Ok)), "{:?}", r.status.get(&id));
        let s = setas_de_lado(&d, &r, id);
        assert_eq!(s.len(), 2);
        let (lo, hi) = caixa(&r, id);
        // ficam meia folha em X e meia em Y: as setas dizem de que lado
        assert!(s[0].dir.x.abs() > 0.99 && s[1].dir.y.abs() > 0.99, "{s:?}");
        assert!(if s[0].dir.x > 0. { hi[0] > 39. && lo[0] > -1. } else { lo[0] < -39. && hi[0] < 1. }, "{s:?} {lo:?} {hi:?}");
        assert!(if s[1].dir.y > 0. { hi[1] > 39. && lo[1] > -1. } else { lo[1] < -39. && hi[1] < 1. }, "{s:?} {lo:?} {hi:?}");
    }

    /// Paralela: a seta lateral cai sobre a curva resultado.
    #[test]
    fn seta_da_paralela_aponta_a_curva_nova() {
        let mut d = Document::new("t");
        let c = reta(&mut d, [-40., 0., 0.], [40., 0., 0.]);
        let id = d.add_geometry(RefKind::CurveParallel { curve: c, support: SurfRef::Plane(PlaneRef::Origin(OriginPlane::XY)), d1: t("12"), d2: t("12"), flip: false, more: vec![], both: false, d_other: String::new() });
        for _ in 0..2 {
            let r = recompute(&d);
            let s = setas_de_lado(&d, &r, id);
            let y = r.curves.iter().find(|x| x.id == id).expect("curva").pts[0][1] as f32;
            assert!((s[0].dir.y * 12. - y).abs() < 1e-3, "{:?} y={y}", s[0].dir);
            inverter_lado(&mut d, id, 0);
        }
    }

    /// A seta fica na metade do comprimento, também numa reta de dois pontos.
    #[test]
    fn meio_da_curva_e_pelo_comprimento() {
        let (m, t) = meio_da_curva(&[[0., 0., 0.], [10., 0., 0.]]).unwrap();
        assert_eq!((m, t), (Vec3::new(5., 0., 0.), Vec3::X));
        let (m, t) = meio_da_curva(&[[0., 0., 0.], [1., 0., 0.], [1., 9., 0.]]).unwrap();
        assert_eq!((m, t), (Vec3::new(1., 4., 0.), Vec3::Y));
    }

    /// Engrossar: a seta mostra de que lado a espessura cresce e o clique a leva para o outro.
    #[test]
    fn engrossar_inverte_pela_seta() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let mut d = Document::new("t");
        let f = folha(&mut d, [-40., 0., 0.], [40., 0., 0.]);
        let id = d.add_feature(FeatureKind::ThickSurface(ThickSurface { surface: SurfRef::Ref(f), t1: t("6"), t2: t("0"), op: BoolOp::Add, simetrico: false, dir: None }));
        let y = |d: &Document| {
            let r = recompute(d);
            assert!(matches!(r.status.get(&id), Some(Status::Ok)), "{:?}", r.status.get(&id));
            let m = &r.bodies[0].mesh;
            let (lo, hi) = m.positions.chunks_exact(3).fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p[1]), a.1.max(p[1])));
            let s = setas_de_lado(d, &r, id);
            assert_eq!(s.len(), 1);
            (lo, hi, s[0].dir.y)
        };
        let (lo, hi, dir) = y(&d);
        assert!((hi - lo - 6.).abs() < 0.01, "espessura {lo} {hi}");
        assert!(if dir > 0. { lo.abs() < 0.01 } else { hi.abs() < 0.01 }, "a seta {dir} aponta para o material {lo}..{hi}");
        inverter_lado(&mut d, id, 0);
        let (lo2, hi2, dir2) = y(&d);
        assert!(dir2 * dir < 0. && (lo2 + hi).abs() < 0.01 && (hi2 + lo).abs() < 0.01, "{lo2} {hi2} {dir2}");
    }

    /// B536: com direção, a seta segue a direção e o clique troca o lado; no simétrico as duas setas
    /// só mostram os lados e o clique não muda nada.
    #[test]
    fn engrossar_com_direcao_e_simetrico_pelas_setas() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let mut d = Document::new("t");
        let f = folha(&mut d, [-40., 0., 0.], [40., 0., 0.]);
        let mut tk = ThickSurface::normal(SurfRef::Ref(f), "6", "0");
        tk.dir = Some(DirecaoEspessura::Eixo(AxisRef::Origin(OriginAxis::Y)));
        let id = d.add_feature(FeatureKind::ThickSurface(tk));
        let faixa = |d: &Document| {
            let r = recompute(d);
            assert!(matches!(r.status.get(&id), Some(Status::Ok)), "{:?}", r.status.get(&id));
            let m = &r.bodies[0].mesh;
            let (lo, hi) = m.positions.chunks_exact(3).fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p[1]), a.1.max(p[1])));
            (lo, hi, setas_de_lado(d, &r, id))
        };
        let (lo, hi, s) = faixa(&d);
        assert!(lo.abs() < 0.01 && (hi - 6.).abs() < 0.01, "lado 1 no sentido +Y: {lo} {hi}");
        assert!(s.len() == 1 && s[0].dir.y > 0.99, "a seta segue a direção");
        inverter_lado(&mut d, id, s[0].campo);
        let (lo, hi, s) = faixa(&d);
        assert!((lo + 6.).abs() < 0.01 && hi.abs() < 0.01, "invertido para -Y: {lo} {hi}");
        assert!(s.len() == 1 && s[0].dir.y < -0.99);
        if let Some(FeatureKind::ThickSurface(t)) = d.feature_mut(id).map(|f| &mut f.kind) {
            t.simetrico = true;
            t.t1 = "6".into();
        }
        let (lo, hi, s) = faixa(&d);
        assert!((lo + 3.).abs() < 0.01 && (hi - 3.).abs() < 0.01, "metade para cada lado: {lo} {hi}");
        assert!(s.len() == 2 && s.iter().all(|x| x.campo == SO_MOSTRA));
        inverter_lado(&mut d, id, 0);
        assert!(matches!(d.feature(id).map(|f| &f.kind), Some(FeatureKind::ThickSurface(t)) if t.t1 == "6" && t.simetrico), "o simétrico não inverte");
    }

    /// Dividir corpo: a seta aponta para a metade que fica.
    #[test]
    fn dividir_corpo_pela_seta() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let mut d = Document::new("t");
        d.add_feature(FeatureKind::Primitive(Primitive { kind: PrimKind::Caixa, plane: PlaneRef::Origin(OriginPlane::XY), a: t("60"), b: t("40"), c: t("30"), d: t("0"), op: BoolOp::Add }));
        let id = d.add_feature(FeatureKind::SplitBody(SplitBody { surface: SurfRef::Plane(PlaneRef::Origin(OriginPlane::YZ)), flip: false }));
        for _ in 0..2 {
            let r = recompute(&d);
            assert!(matches!(r.status.get(&id), Some(Status::Ok)), "{:?}", r.status.get(&id));
            let m = &r.bodies[0].mesh;
            let x = m.positions.chunks_exact(3).map(|p| p[0]).sum::<f32>() / (m.positions.len() / 3) as f32;
            let s = setas_de_lado(&d, &r, id);
            assert!(s[0].dir.x * x > 0., "{:?} x={x}", s[0].dir);
            inverter_lado(&mut d, id, 0);
        }
    }

    /// Duas soluções na tangente; o clique na bolinha troca o ponto.
    #[test]
    fn bolinha_troca_a_solucao_do_ponto_tangente() {
        let mut d = Document::new("t");
        let c = d.add_geometry(RefKind::Circle { center: PointRef::Fixed([0.; 3]), plane: PlaneRef::Origin(OriginPlane::XY), radius: t("30"), start: t("0"), end: t("360") });
        let id = d.add_geometry(RefKind::PointTangent { curve: CurveRef::Ref(c), dir: AxisRef::Origin(OriginAxis::X), which: 0 });
        let r = recompute(&d);
        let n = r.notes.get(&id).expect("nota");
        assert_eq!((n.solucoes.len(), n.solucao), (2, Some(0)));
        let (k, alvo) = n.solucoes[1];
        escolher_solucao(&mut d, id, k, alvo);
        let r = recompute(&d);
        let p = r.points.iter().find(|x| x.id == id).expect("ponto").p;
        assert!((0..3).all(|i| (p[i] - alvo[i]).abs() < 1e-6), "{p:?} {alvo:?}");
        assert_eq!(r.notes.get(&id).and_then(|n| n.solucao), Some(1));
    }

    /// Interseção com duas curvas: a escolha vira âncora e segue a curva, não o número.
    #[test]
    fn bolinha_grava_a_ancora_da_intersecao() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let mut d = Document::new("t");
        let cil = d.add_geometry(RefKind::SurfCylinder { point: PointRef::Fixed([0., 0., -30.]), dir: AxisRef::Origin(OriginAxis::Z), radius: t("30"), end: t("60"), start: t("0") });
        let p = d.add_offset_plane(PlaneRef::Origin(OriginPlane::YZ), "10");
        let id = d.add_geometry(RefKind::CurveIntersect { a: SurfRef::Ref(cil), b: SurfRef::Plane(PlaneRef::Datum(p)), which: 0, near: None });
        let r = recompute(&d);
        let n = r.notes.get(&id).expect("nota");
        assert_eq!(n.solucoes.len(), 2, "o plano corta o cilindro em duas retas");
        let outra = n.solucoes.iter().find(|x| Some(x.0) != n.solucao).copied().expect("a outra");
        escolher_solucao(&mut d, id, outra.0, outra.1);
        let r = recompute(&d);
        let c = r.curves.iter().find(|x| x.id == id).expect("curva");
        assert!((c.pts[0][1] - outra.1[1]).abs() < 1e-6, "{:?} {:?}", c.pts[0], outra.1);
        assert_eq!(r.notes.get(&id).and_then(|n| n.solucao), Some(outra.0));
    }

    /// Varredura com quatro centros: uma bolinha por solução, em lugares diferentes.
    #[test]
    fn varredura_tem_uma_bolinha_por_solucao() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let mut d = Document::new("t");
        let g1 = reta(&mut d, [0., 0., 0.], [0., 0., 80.]);
        let g2 = reta(&mut d, [40., 0., 0.], [40., 0., 80.]);
        let id = d.add_geometry(RefKind::SurfSweepX { kind: SweepKind::CircleRadius { guide1: g1, guide2: g2, radius: t("25") }, spine: None, solution: 0, smooth: false, sections: t("12") });
        let r = recompute(&d);
        let n = r.notes.get(&id).expect("nota");
        assert_eq!(n.solucoes.len(), 4, "{n:?}");
        for (i, a) in n.solucoes.iter().enumerate() {
            for b in &n.solucoes[i + 1..] {
                assert!((0..3).any(|k| (a.1[k] - b.1[k]).abs() > 1.), "{a:?} {b:?}");
            }
        }
    }

    /// Duas folhas cruzadas: os pedaços vão para a cena em duas cores e o clique alterna.
    #[test]
    fn pedacos_em_duas_cores_e_clique_alterna() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let mut d = Document::new("t");
        let a = folha(&mut d, [-40., 0., 0.], [40., 0., 0.]);
        let b = folha(&mut d, [0., -40., 0.], [0., 40., 0.]);
        let id = d.add_geometry(RefKind::SurfRegions { surface: SurfRef::Ref(a), tools: vec![SurfRef::Ref(b)], curve: None, mutual: true, remove: true, extend: false, marks: vec![] });
        let r = recompute(&d);
        assert_eq!(regioes(&r, id).len(), 4);
        assert!(regioes(&r, id).iter().all(|g| g.fica), "sem clique, tudo fica");
        let area = |r: &RecomputeResult| r.surfaces.iter().find(|s| s.id == id).map(|s| fenkra_solidos::regioes::area_da_malha(&s.mesh));
        assert!((area(&r).unwrap() - 4. * 40. * 60.).abs() < 0.5, "{:?}", area(&r));

        alternar_regiao(&mut d, &r, id, 2);
        let r = recompute(&d);
        assert_eq!(regioes(&r, id).iter().filter(|g| !g.fica).count(), 1);
        assert!((area(&r).unwrap() - 3. * 40. * 60.).abs() < 0.5, "{:?}", area(&r));
        let s = cena(&d, &r, id);
        let tem = |c: [u8; 3], alfa: f32| {
            let c = c.map(|x| x as f32 / 255.);
            s.ghost.iter().filter(|v| (v.col[0] - c[0]).abs() < 1e-3 && (v.col[2] - c[2]).abs() < 1e-3 && (v.col[3] - alfa).abs() < 1e-3).count()
        };
        assert!(tem([10, 20, 200], ALFA_FICA) > 0, "o que fica");
        assert!(tem([150, 0, 150], ALFA_SAI) > 0, "o que sai");
        assert_eq!(s.ghost.len(), regioes(&r, id).iter().map(|g| g.malha.indices.len()).sum::<usize>(), "a superfície inteira não vai por cima dos pedaços");

        // o segundo clique no mesmo pedaço devolve
        let i = regioes(&r, id).iter().position(|g| !g.fica).unwrap();
        alternar_regiao(&mut d, &r, id, i);
        let r = recompute(&d);
        assert!(regioes(&r, id).iter().all(|g| g.fica));
        assert!(matches!(d.reference(id).map(|x| &x.kind), Some(RefKind::SurfRegions { marks, .. }) if marks.is_empty()));
    }

    /// Entradas na cena: a ferramenta e a superfície na cor do papel, a curva com traço grosso.
    #[test]
    fn entradas_aparecem_na_cor_do_papel() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let mut d = Document::new("t");
        let a = folha(&mut d, [-40., 0., 0.], [40., 0., 0.]);
        let b = folha(&mut d, [0., -40., 0.], [0., 40., 0.]);
        let id = d.add_geometry(RefKind::SurfSplit { surface: SurfRef::Ref(a), tool: SurfRef::Ref(b), flip: false, more: vec![], curve: None, more_flip: vec![] });
        let r = recompute(&d);
        let s = cena(&d, &r, id);
        let cor = |p: Papel| crate::previa::cor_linha(p.rgb([1, 2, 3]));
        let (base, ferr) = (cor(Papel::Base), cor(Papel::Ferramenta));
        assert!(s.wide.iter().any(|v| v.col == base), "contorno da superfície");
        assert!(s.wide.iter().any(|v| v.col == ferr), "contorno da ferramenta");

        let mut d = Document::new("t");
        let c = reta(&mut d, [-40., 0., 0.], [40., 0., 0.]);
        let id = d.add_geometry(RefKind::SurfExtrude { curve: c, dir: AxisRef::Origin(OriginAxis::Z), length: t("30"), length2: t("0"), until: None, until2: None, mais: vec![] });
        let r = recompute(&d);
        let s = cena(&d, &r, id);
        assert!(s.wide.iter().any(|v| v.col == cor(Papel::Curva)), "curva de entrada");
    }

    /// Aceite: nenhum painel de superfície tem caixa de lado nem campo numérico de solução.
    #[test]
    fn paineis_sem_caixa_de_lado_nem_numero_de_solucao() {
        for (nome, fonte) in [("geo_ui.rs", include_str!("geo_ui.rs")), ("feat_ui.rs", include_str!("feat_ui.rs"))] {
            for proibido in ["checkbox(flip", "checkbox(&mut more_flip", "&mut sp.flip", "&mut sw.flip", "manter o outro lado", "outro lado da 1", "outro lado da 2", "row(ui, \"Solução\"", "Label::new(tr(\"Solução\"))"] {
                assert!(!fonte.contains(proibido), "{nome} ainda tem {proibido}");
            }
        }
    }

    /// B562 (ADR 0107): o botão "⇄ Inverter direção" do painel e a seta clicável do 3D ligam ao mesmo
    /// campo do comando: as duas chamadas dão o mesmo documento.
    #[test]
    fn botao_e_seta_invertem_o_mesmo_campo_do_comando() {
        use crate::contrato::Alvo;
        let mut d = Document::new("t");
        let a = folha(&mut d, [-40., 0., 0.], [40., 0., 0.]);
        let b = folha(&mut d, [0., -40., 0.], [0., 40., 0.]);
        let ids = [
            d.add_geometry(RefKind::SurfSplit { surface: SurfRef::Ref(a), tool: SurfRef::Plane(PlaneRef::Origin(OriginPlane::YZ)), flip: false, more: vec![], curve: None, more_flip: vec![] }),
            d.add_geometry(RefKind::SurfTrim { a: SurfRef::Ref(a), b: SurfRef::Ref(b), flip_a: false, flip_b: false }),
            d.add_geometry(RefKind::SurfFillet { a: SurfRef::Ref(a), b: SurfRef::Ref(b), flip_a: false, flip_b: false, radius: t("5"), radius2: None }),
            // B562 (onda 2): a extrusão de superfície e a regrada também
            folha(&mut d, [0., 0., 0.], [40., 0., 0.]),
            {
                let c = reta(&mut d, [0., 0., 0.], [40., 0., 0.]);
                d.add_geometry(RefKind::SurfRuled { curves: vec![c], support: None, mode: RuledMode::Vetor, dir: AxisRef::Origin(OriginAxis::Z), length: t("20"), flip: false })
            },
        ];
        for id in ids {
            let campos: Vec<u8> = crate::inverter::controles(Alvo::Ref(&d.reference(id).unwrap().kind)).iter().map(|c| c.campo).collect();
            assert!(!campos.is_empty());
            for campo in campos {
                let (mut pelo_botao, mut pela_seta) = (d.clone(), d.clone());
                crate::inverter::alternar_ref(&mut pelo_botao.references.iter_mut().find(|r| r.id == id).unwrap().kind, campo);
                inverter_lado(&mut pela_seta, id, campo);
                assert_eq!(pelo_botao.references, pela_seta.references, "botão e seta divergem no campo {campo} de {id:?}");
                assert_ne!(pelo_botao.references, d.references, "o campo {campo} de {id:?} não mudou");
            }
        }
    }

    /// Paridade: toda seta de lado do 3D tem o botão correspondente no painel (e nenhum botão fica sem seta).
    #[test]
    fn toda_seta_de_lado_tem_o_botao_no_painel() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        use crate::contrato::Alvo;
        let mut d = Document::new("t");
        let a = folha(&mut d, [-40., 0., 0.], [40., 0., 0.]);
        let b = folha(&mut d, [0., -40., 0.], [0., 40., 0.]);
        let c = reta(&mut d, [-40., 0., 0.], [40., 0., 0.]);
        let p = d.add_offset_plane(PlaneRef::Origin(OriginPlane::YZ), "20");
        let ids = [
            d.add_geometry(RefKind::SurfSplit { surface: SurfRef::Ref(a), tool: SurfRef::Plane(PlaneRef::Origin(OriginPlane::YZ)), flip: false, more: vec![SurfRef::Plane(PlaneRef::Datum(p))], curve: None, more_flip: vec![true] }),
            d.add_geometry(RefKind::SurfTrim { a: SurfRef::Ref(a), b: SurfRef::Ref(b), flip_a: false, flip_b: false }),
            d.add_geometry(RefKind::SurfFillet { a: SurfRef::Ref(a), b: SurfRef::Ref(b), flip_a: false, flip_b: false, radius: t("5"), radius2: None }),
            d.add_geometry(RefKind::CurveParallel { curve: c.clone(), support: SurfRef::Plane(PlaneRef::Origin(OriginPlane::XY)), d1: t("12"), d2: t("12"), flip: false, more: vec![], both: false, d_other: String::new() }),
            // B562 (onda 2): extrusão de superfície (sentido pelo sinal) e regrada
            d.add_geometry(RefKind::SurfExtrude { curve: c.clone(), dir: AxisRef::Origin(OriginAxis::Z), length: t("30"), length2: t("0"), until: None, until2: None, mais: vec![] }),
            d.add_geometry(RefKind::SurfRuled { curves: vec![c], support: None, mode: RuledMode::Vetor, dir: AxisRef::Origin(OriginAxis::Z), length: t("20"), flip: false }),
        ];
        let r = recompute(&d);
        for id in ids {
            let botoes: Vec<u8> = crate::inverter::controles(Alvo::Ref(&d.reference(id).unwrap().kind)).iter().map(|c| c.campo).collect();
            let setas: Vec<u8> = setas_de_lado(&d, &r, id).iter().map(|s| s.campo).filter(|c| *c != SO_MOSTRA).collect();
            assert!(!setas.is_empty(), "{id:?} sem seta: o teste não confere nada");
            assert_eq!(botoes, setas, "painel e 3D têm de oferecer os mesmos inversores em {id:?}");
        }
    }

    /// B562 (onda 2): a seta da extrusão de superfície aponta no sentido da extrusão e vira junto com o
    /// botão; o estado "invertido" (botão destacado) é o mesmo que a seta mostra, e a caixa da superfície
    /// vai para o outro lado da curva.
    #[test]
    fn seta_da_extrusao_segue_o_inverter_e_a_caixa_vira() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        use crate::contrato::Alvo;
        let mut d = Document::new("t");
        let c = reta(&mut d, [0., 0., 0.], [40., 0., 0.]);
        let id = d.add_geometry(RefKind::SurfExtrude { curve: c, dir: AxisRef::Origin(OriginAxis::Z), length: t("30"), length2: t("5"), until: None, until2: None, mais: vec![] });
        let r = recompute(&d);
        let seta = setas_de_lado(&d, &r, id).pop().expect("seta da extrusão");
        assert!(seta.dir.z > 0.99, "no sentido da direção: {:?}", seta.dir);
        assert!(!crate::inverter::estado(Alvo::Ref(&d.reference(id).unwrap().kind), 0));
        let caixa = |d: &Document, r: &fenkra_solidos::RecomputeResult| {
            let s = r.surfaces.iter().find(|s| s.id == id).expect("superfície mostrada");
            let zs: Vec<f32> = s.mesh.positions.chunks_exact(3).map(|p| p[2]).collect();
            let _ = d;
            (zs.iter().copied().fold(f32::MAX, f32::min), zs.iter().copied().fold(f32::MIN, f32::max))
        };
        let (z0, z1) = caixa(&d, &r);
        assert!((z0 + 5.).abs() < 1e-3 && (z1 - 30.).abs() < 1e-3, "{z0} {z1}");
        inverter_lado(&mut d, id, seta.campo);
        let r = recompute(&d);
        let seta = setas_de_lado(&d, &r, id).pop().unwrap();
        assert!(seta.dir.z < -0.99, "a seta virou: {:?}", seta.dir);
        assert!(crate::inverter::estado(Alvo::Ref(&d.reference(id).unwrap().kind), 0), "o botão aparece destacado");
        let (z0, z1) = caixa(&d, &r);
        assert!((z0 + 30.).abs() < 1e-3 && (z1 - 5.).abs() < 1e-3, "a superfície foi para o outro lado: {z0} {z1}");
    }

    /// B562: o botão do engrossar mostra o estado (antes era sempre apagado): invertido quando toda a
    /// espessura passou para o lado 2.
    #[test]
    fn botao_do_engrossar_mostra_o_estado() {
        use crate::contrato::Alvo;
        let mut k = FeatureKind::ThickSurface(ThickSurface::normal(SurfRef::Ref(Id(1)), "6", "0"));
        assert!(!crate::inverter::estado(Alvo::Feature(&k), 0));
        crate::inverter::alternar_feature(&mut k, 0);
        assert!(crate::inverter::estado(Alvo::Feature(&k), 0), "espessura do outro lado: destacado");
        crate::inverter::alternar_feature(&mut k, 0);
        assert!(!crate::inverter::estado(Alvo::Feature(&k), 0));
    }
}

#[cfg(test)]
#[path = "setas_feature_tests.rs"]
mod setas_feature_tests;
