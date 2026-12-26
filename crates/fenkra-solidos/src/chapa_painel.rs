// SPDX-License-Identifier: LGPL-2.1-or-later
//! B625: passagem de reforçador na borda da alma de um painel (nervura, caverna): em cada ponto, um
//! rebaixo que atravessa a dobra e a aba, com alívio redondo nos dois cantos de dentro.
//!
//! As medidas saem do esboço da parede de base, que é igual na peça dobrada e na planificada. Os furos
//! flangeados em série moram em `chapa_alivio`.

use super::*;
use fenkra_core::PassagemReforcador;

type P2 = [f64; 2];
type Trecho = (P2, P2);

/// O ponto está dentro do contorno (paridade de cruzamentos)?
fn dentro(contorno: &[Trecho], p: P2) -> bool {
    contorno.iter().filter(|(a, b)| (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]).count() % 2 == 1
}

/// Pé de `p` no contorno e a direção do trecho.
fn pe_no_contorno(contorno: &[Trecho], p: P2) -> Option<(P2, P2)> {
    let mut melhor: Option<(f64, P2, P2)> = None;
    for (a, b) in contorno {
        let e = [b[0] - a[0], b[1] - a[1]];
        let l = e[0].hypot(e[1]);
        if l < 1e-9 {
            continue;
        }
        let k = (((p[0] - a[0]) * e[0] + (p[1] - a[1]) * e[1]) / (l * l)).clamp(0., 1.);
        let q = [a[0] + k * e[0], a[1] + k * e[1]];
        let d = (q[0] - p[0]).hypot(q[1] - p[1]);
        if melhor.is_none_or(|m| d < m.0) {
            melhor = Some((d, q, [e[0] / l, e[1] / l]));
        }
    }
    melhor.map(|(_, q, e)| (q, e))
}

/// A parede de base da chapa: plano do esboço, contorno e o trecho que a espessura ocupa na normal.
struct Alma {
    frame: Frame,
    contorno: Vec<Trecho>,
    de: f64,
    ate: f64,
}

impl Alma {
    fn no_plano(&self, p: V3) -> P2 {
        let d = geo3d::sub(p, self.frame.origin);
        [geo3d::dot(d, self.frame.x), geo3d::dot(d, self.frame.y())]
    }
    /// Ponto do plano da parede a `z` na normal.
    fn no_espaco(&self, p: P2, z: f64) -> V3 {
        geo3d::add(self.frame.point(p[0], p[1]), geo3d::mul(self.frame.normal, z))
    }
}

impl Ctx<'_> {
    fn alma(&self, f: &Feature, t: f64) -> Result<Alma, String> {
        let w = self
            .doc
            .active_features()
            .map(|(_, g)| g)
            .take_while(|g| g.id != f.id)
            .filter(|g| g.target == f.target)
            .find_map(|g| match &g.kind {
                FeatureKind::SmWall(w) if w.surface.is_none() => Some(w),
                _ => None,
            })
            .ok_or("a passagem de reforçador segue o perfil da parede de base: faça a chapa com Parede a partir de um esboço")?;
        let (frame, sk) = &self.sketch(w.sketch)?;
        let contorno: Vec<Trecho> = sk.curves.iter().filter(|(id, _)| !sk.cons.contains(id)).flat_map(|(_, c)| c.windows(2).map(|p| (p[0], p[1])).collect::<Vec<_>>()).collect();
        if contorno.is_empty() {
            return Err("o esboço da parede de base não tem contorno".into());
        }
        let sinal = if w.reverse { -1. } else { 1. };
        let off = if w.offset.trim().is_empty() { 0. } else { ev(&w.offset, &self.vars, "afastamento")? };
        let (a, b) = if w.mid { (off - t / 2., off + t / 2.) } else { (off, off + t) };
        let (de, ate) = ((a * sinal).min(b * sinal), (a * sinal).max(b * sinal));
        Ok(Alma { frame: *frame, contorno, de, ate })
    }

    /// Rebaixos na borda da alma, um por ponto do esboço, atravessando a dobra e a aba.
    pub(super) fn passagens(&mut self, f: &Feature, c: &SmCut, p: &PassagemReforcador) -> Result<Option<String>, String> {
        let k = |e: KernelError| e.0;
        let sp = self.sheet()?;
        let alma = self.alma(f, sp.t)?;
        let (fr, sk) = &self.sketch(c.sketch)?;
        if sk.points.is_empty() {
            return Err("o esboço precisa de um ponto onde cada reforçador cruza a borda da alma".into());
        }
        let folga = if c.offset.trim().is_empty() { 0. } else { ev(&c.offset, &self.vars, "folga")? };
        let largura = ev(&p.largura, &self.vars, "largura da passagem")? + 2. * folga;
        let altura = ev(&p.altura, &self.vars, "altura da passagem")? + folga;
        if largura <= 0. || altura <= 0. {
            return Err("a largura e a altura da passagem precisam ser maiores que zero".into());
        }
        let alivio = if p.alivio.trim().is_empty() { 0. } else { ev(&p.alivio, &self.vars, "alívio da passagem")? };
        if alivio < 0. || alivio >= largura {
            return Err(format!("o alívio da passagem fica entre 0 e a largura ({largura:.1} mm)"));
        }
        // 1 mm de sobra de cada lado da chapa
        let (z0, z1) = (alma.de - 1., alma.ate + 1.);
        let fundo = geo3d::mul(alma.frame.normal, z1 - z0);
        let mut partes = vec![];
        for (i, q) in sk.points.iter().enumerate() {
            let ponto = alma.no_plano(fr.point(q[0], q[1]));
            let (pe, e) = pe_no_contorno(&alma.contorno, ponto).ok_or("o esboço da parede de base não tem contorno")?;
            // para fora da alma
            let w = [-e[1], e[0]];
            let w = if dentro(&alma.contorno, [pe[0] + w[0] * 1e-3, pe[1] + w[1] * 1e-3]) { [-w[0], -w[1]] } else { w };
            let em = |x: f64, y: f64| [pe[0] + e[0] * x + w[0] * y, pe[1] + e[1] * x + w[1] * y];
            let m = largura / 2.;
            for x in [-m, m] {
                if !dentro(&alma.contorno, em(x, -altura)) || !dentro(&alma.contorno, em(x, -1e-3)) {
                    return Err(format!("a passagem {} não cabe na alma: afaste o ponto do canto ou diminua a largura e a altura", i + 1));
                }
            }
            let fora = self.alcance_das_abas(alma.no_espaco(pe, 0.), alma.frame.normal) + 1.;
            let cantos: Vec<V3> = [em(-m, -altura), em(m, -altura), em(m, fora), em(-m, fora)].iter().map(|q| alma.no_espaco(*q, z0)).collect();
            partes.push(Shape::poly_prism(&cantos, fundo).map_err(k)?);
            if alivio > 0. {
                for x in [-m, m] {
                    partes.push(Shape::hole_tool(alma.no_espaco(em(x, -altura), z0), alma.frame.normal, alivio, z1 - z0, HoleShape::Simple).map_err(k)?);
                }
            }
        }
        // a ferramenta nasce na chapa plana; na peça dobrada ela segue as dobras
        let plana = Shape::unir(&partes).map_err(k)?;
        let ferramenta = if sp.flat { plana } else { self.map_tool(plana, true, false)? };
        self.apply(f.target, ferramenta, BoolOp::Cut, f.id)?;
        Ok(None)
    }

    /// Até onde vai a chapa plana para fora da borda em `p`: a dobra e a aba que saem dali, com as abas
    /// que saem dela.
    fn alcance_das_abas(&self, p: V3, normal: V3) -> f64 {
        let maps = &self.sheet_maps;
        let daqui = |m: &SheetMap| {
            let d = geo3d::sub(p, m.c0);
            let d = geo3d::sub(d, geo3d::mul(normal, geo3d::dot(d, normal)));
            let e = geo3d::dot(d, m.ev);
            geo3d::dot(d, m.u).abs() < 0.05 && e > -0.05 && e < m.l + 0.05
        };
        (0..maps.len())
            .filter_map(|i| {
                let c = chapa_arvore::cadeia(maps, i);
                daqui(&maps[*c.last()?]).then(|| c.iter().map(|j| maps[*j].ba + maps[*j].length).sum::<f64>())
            })
            .fold(0., f64::max)
    }
}

#[cfg(test)]
#[path = "chapa_painel_tests.rs"]
mod chapa_painel_tests;
