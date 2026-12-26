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

    /// Furos que os tubos das outras linhas pedem na linha `eu` (de geometria `g`). O sólido e o molde da
    /// oficina (`st_molde`) leem esta mesma lista, para o papel e a peça não divergirem.
    pub(crate) fn furos_de_passagem(&self, eu: (Id, usize, usize), g: &MemberGeom, lines: &[(Id, usize, usize, MemberGeom)], avisos: &RefCell<Vec<String>>) -> Result<Vec<FuroPassagem>, String> {
        let mut out = vec![];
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
            // o suficiente para sair da parede no ângulo do encontro
            let seno = geo3d::norm(geo3d::cross(dir, g.z)).max(0.25);
            let alcance = (g.w.hypot(g.h) + og.w.hypot(og.h)) / seno;
            let centro = geo3d::add(p, geo3d::add(geo3d::mul(og.x, -og.shift[0]), geo3d::mul(og.y, -og.shift[1])));
            out.push(FuroPassagem { origem: (*oid, *oi), centro, x: og.x, dir, atravessa, alcance, slot, folga, secao });
        }
        Ok(out)
    }

    /// Fura `sh` (a linha `eu`, de geometria `g`) pelos tubos das outras linhas que pedem rasgo.
    pub(crate) fn rasgos_de_passagem(&self, sh: Shape, eu: (Id, usize, usize), g: &MemberGeom, lines: &[(Id, usize, usize, MemberGeom)], avisos: &RefCell<Vec<String>>) -> Result<Shape, String> {
        let mut sh = sh;
        for furo in self.furos_de_passagem(eu, g, lines, avisos)? {
            let forma = furo.forma(furo.secao)?;
            let maior = forma.maior();
            if maior > g.w.max(g.h) + 1e-6 {
                avisos.borrow_mut().push(format!("o rasgo de {maior:.1} mm é mais largo que o tubo que recebe"));
            }
            let laco: Loop2 = match forma {
                FormaRasgo::Redondo { r } => vec![Seg2::Circle([0., 0.], r)],
                FormaRasgo::Retangular { x, y } => {
                    let c = [[-x, -y], [x, -y], [x, y], [-x, y]];
                    (0..4).map(|k| Seg2::Line(c[k], c[(k + 1) % 4])).collect()
                }
            };
            let atras = if furo.atravessa { furo.alcance } else { 0. };
            let quadro = Frame { origin: geo3d::sub(furo.centro, geo3d::mul(furo.dir, atras)), x: furo.x, normal: furo.dir };
            let face = Shape::face(&quadro, &[laco]).map_err(|e| e.0)?;
            let ferramenta = face.extrude(furo.dir, furo.alcance + atras, 0.).map_err(|e| e.0)?;
            sh = sh.boolean(&ferramenta, fenkra_kernel::Bool::Cut).map_err(|e| e.0)?;
        }
        Ok(sh)
    }
}

/// Um furo de passagem: o prisma da seção do tubo que chega, na direção do eixo dele.
pub(crate) struct FuroPassagem {
    /// (comando, linha) do tubo que chega
    pub origem: (Id, usize),
    /// ponto do eixo da seção que chega, no nó
    pub centro: V3,
    pub x: V3,
    pub dir: V3,
    /// fura as duas paredes; senão, só a do lado de `dir`
    pub atravessa: bool,
    pub alcance: f64,
    pub slot: FitSlot,
    pub folga: f64,
    /// seção nominal do tubo que chega
    pub secao: Secao,
}

/// Contorno do furo no plano da seção: raio, ou meias medidas em x e y.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FormaRasgo {
    Redondo { r: f64 },
    Retangular { x: f64, y: f64 },
}

impl FormaRasgo {
    pub fn maior(self) -> f64 {
        match self {
            FormaRasgo::Redondo { r } => 2. * r,
            FormaRasgo::Retangular { x, y } => 2. * x.max(y),
        }
    }
}

impl FuroPassagem {
    /// Contorno do furo para uma seção que chega (a nominal no sólido, a real do lote no molde).
    pub fn forma(&self, secao: Secao) -> Result<FormaRasgo, String> {
        let medida = |externa: f64, t: f64| {
            self.folga * 2.
                + match self.slot {
                    FitSlot::Interno => externa - 2. * t,
                    FitSlot::ExternoMenosParede => externa - t,
                    _ => externa,
                }
        };
        let forma = match secao {
            Secao::Redonda { d, t } => FormaRasgo::Redondo { r: medida(d, t) / 2. },
            Secao::Retangular { b, h, t } => FormaRasgo::Retangular { x: medida(b, t) / 2., y: medida(h, t) / 2. },
        };
        if forma.maior() <= 0. {
            return Err("o rasgo ficou sem tamanho: a parede do tubo que chega é maior que a seção".into());
        }
        Ok(forma)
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
