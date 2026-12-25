// SPDX-License-Identifier: LGPL-2.1-or-later
//! B574: rasgo no tubo de passagem. O tubo que chega com a opção de rasgo ligada abre, no que recebe,
//! um furo com o contorno da própria seção (externa, interna ou externa menos a parede) na direção do
//! seu eixo. Quem termina no eixo do que recebe (T ou Y) fura só a parede do lado de onde vem; quem
//! cruza os dois lados fura as duas. A folga de solda do canto alarga o furo.

use super::*;
use crate::st_encaixe::Secao;
use fenkra_kernel::{Loop2, Seg2};

impl Ctx<'_> {
    /// Ordem de montagem (B574): `true` quando o comando anterior é montado depois do posterior, isto é,
    /// é ele que para no outro. Sem número dos dois lados (ou com números iguais) vale o histórico.
    pub(crate) fn anterior_vem_depois(&self, anterior: Id, posterior: Id) -> bool {
        let ordem = |id| match self.doc.feature(id).map(|f| &f.kind) {
            Some(FeatureKind::StructMember(m)) if m.fit.ordem > 0 => u16::from(m.fit.ordem),
            _ => u16::MAX,
        };
        ordem(anterior) > ordem(posterior)
    }

    /// Fura `sh` (a linha `eu`, de geometria `g`) pelos tubos das outras linhas que pedem rasgo.
    pub(crate) fn rasgos_de_passagem(&self, sh: Shape, eu: (Id, usize, usize), g: &MemberGeom, lines: &[(Id, usize, usize, MemberGeom)], avisos: &RefCell<Vec<String>>) -> Result<Shape, String> {
        let mut sh = sh;
        for (oid, oi, ok, og) in lines {
            if (*oid, *oi) == (eu.0, eu.1) || !g.straight || !og.straight {
                continue;
            }
            let Some(FeatureKind::StructMember(om)) = self.doc.feature(*oid).map(|f| &f.kind) else { continue };
            // (ponto no eixo desta linha, direção do furo, atravessa, opções, folga)
            let furo = if let Some((p, di, _)) = t_junction(og, g) {
                let (mode, _, folga) = self.joint_rule((*oid, *oi, *ok), eu)?;
                let fit = self.joint_fit((*oid, *oi, *ok), eu);
                (mode == CornerMode::Encaixe && fit.slot != FitSlot::Nenhum).then_some((p, di, false, fit.slot, folga))
            } else {
                let meu = match self.doc.feature(eu.0).map(|f| &f.kind) {
                    Some(FeatureKind::StructMember(m)) => m.fit.slot,
                    _ => FitSlot::Nenhum,
                };
                if om.fit.slot == FitSlot::Nenhum || meu != FitSlot::Nenhum {
                    None
                } else {
                    let folga = ev(&om.gap, &self.vars, "folga de solda")?;
                    cruzamento(g, og).map(|p| (p, og.z, true, om.fit.slot, folga))
                }
            };
            let Some((p, dir, atravessa, slot, folga)) = furo else { continue };
            let Some(secao) = st_encaixe_doc::secao_do_membro(om.kind, og) else {
                avisos.borrow_mut().push("o rasgo vale para tubo que chega redondo, quadrado ou retangular; este perfil não abriu rasgo".into());
                continue;
            };
            let medida = |externa: f64, t: f64| {
                folga * 2.
                    + match slot {
                        FitSlot::Interno => externa - 2. * t,
                        FitSlot::ExternoMenosParede => externa - t,
                        _ => externa,
                    }
            };
            let (laco, maior): (Loop2, f64) = match secao {
                Secao::Redonda { d, t } => {
                    let d = medida(d, t);
                    (vec![Seg2::Circle([0., 0.], d / 2.)], d)
                }
                Secao::Retangular { b, h, t } => {
                    let (x, y) = (medida(b, t) / 2., medida(h, t) / 2.);
                    let c = [[-x, -y], [x, -y], [x, y], [-x, y]];
                    ((0..4).map(|k| Seg2::Line(c[k], c[(k + 1) % 4])).collect(), 2. * x.max(y))
                }
            };
            if maior <= 0. {
                return Err("o rasgo ficou sem tamanho: a parede do tubo que chega é maior que a seção".into());
            }
            if maior > g.w.max(g.h) + 1e-6 {
                avisos.borrow_mut().push(format!("o rasgo de {maior:.1} mm é mais largo que o tubo que recebe"));
            }
            // o suficiente para sair da parede no ângulo do encontro
            let seno = geo3d::norm(geo3d::cross(dir, g.z)).max(0.25);
            let alcance = (g.w.hypot(g.h) + og.w.hypot(og.h)) / seno;
            let centro = geo3d::add(p, geo3d::add(geo3d::mul(og.x, -og.shift[0]), geo3d::mul(og.y, -og.shift[1])));
            let atras = if atravessa { alcance } else { 0. };
            let quadro = Frame { origin: geo3d::sub(centro, geo3d::mul(dir, atras)), x: og.x, normal: dir };
            let face = Shape::face(&quadro, &[laco]).map_err(|e| e.0)?;
            let ferramenta = face.extrude(dir, alcance + atras, 0.).map_err(|e| e.0)?;
            sh = sh.boolean(&ferramenta, fenkra_kernel::Bool::Cut).map_err(|e| e.0)?;
        }
        Ok(sh)
    }
}

/// Ponto do eixo de `a` onde o eixo de `b` o cruza, com os dois no meio do próprio comprimento.
fn cruzamento(a: &MemberGeom, b: &MemberGeom) -> Option<V3> {
    let (u, v, w) = (a.z, b.z, geo3d::sub(a.start, b.start));
    let uv = geo3d::dot(u, v);
    let den = 1. - uv * uv;
    if den < 1e-6 {
        return None;
    }
    let (d, e) = (geo3d::dot(u, w), geo3d::dot(v, w));
    let (s, t) = ((uv * e - d) / den, (e - uv * d) / den);
    let (pa, pb) = (geo3d::add(a.start, geo3d::mul(u, s)), geo3d::add(b.start, geo3d::mul(v, t)));
    let no_meio = |x: f64, g: &MemberGeom| x > 0.05 && x < geo3d::dist(g.start, g.end) - 0.05;
    (geo3d::dist(pa, pb) < 0.05 && no_meio(s, a) && no_meio(t, b)).then_some(pa)
}
