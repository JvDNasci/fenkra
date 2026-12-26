// SPDX-License-Identifier: LGPL-2.1-or-later
//! B625: recursos de painel reforçado (nervura, caverna) que acompanham o contorno da alma.
//!
//! - **Furos flangeados em série**: `n` furos repartidos por igual ao longo de uma linha. Em cada um, a
//!   altura da alma é medida na perpendicular à linha, até o contorno da parede; o furo fica no meio
//!   dela e o diâmetro é a altura menos duas margens. Muda o perfil, mudam os furos.
//! - **Passagem de reforçador**: em cada ponto, um rebaixo na borda da alma que atravessa a dobra e a
//!   aba, com alívio redondo nos dois cantos de dentro.
//!
//! As medidas saem do esboço da parede de base, que é igual na peça dobrada e na planificada.
//!
//! Na planificada o furo flangeado vira o pré-furo: o material do colar vem do anel em volta dele, com a
//! espessura mantida. Com furo `d`, chapa `t` e colar `h`, `π·t·(d + t)·h = π/4·(d² − d0²)·t`, logo
//! `d0² = d² − 4·(d + t)·h`. É uma estimativa por volume, sem o afinamento da borda.

use super::*;
use fenkra_core::{PassagemReforcador, SerieFlangeada};

type P2 = [f64; 2];
type Trecho = (P2, P2);

/// Distância de `p` até o contorno nos dois sentidos de `dir` (unitário): `(a favor, contra)`.
fn alturas(contorno: &[Trecho], p: P2, dir: P2) -> Option<(f64, f64)> {
    let (mut mais, mut menos) = (f64::INFINITY, f64::INFINITY);
    for (a, b) in contorno {
        let e = [b[0] - a[0], b[1] - a[1]];
        let den = dir[0] * e[1] - dir[1] * e[0];
        if den.abs() < 1e-12 {
            continue;
        }
        let w = [a[0] - p[0], a[1] - p[1]];
        let s = (w[0] * e[1] - w[1] * e[0]) / den;
        let k = (w[0] * dir[1] - w[1] * dir[0]) / den;
        if !(-1e-9..=1. + 1e-9).contains(&k) {
            continue;
        }
        if s >= 0. {
            mais = mais.min(s);
        } else {
            menos = menos.min(-s);
        }
    }
    (mais.is_finite() && menos.is_finite()).then_some((mais, menos))
}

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

/// Um furo da série, no plano da parede: centro e diâmetro.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FuroDaSerie {
    pub centro: P2,
    pub diametro: f64,
}

/// Reparte `n` furos ao longo da linha `a`–`b`. `parede` é a espessura do colar.
fn repartir(contorno: &[Trecho], a: P2, b: P2, n: usize, margem: f64, maximo: Option<f64>, parede: f64) -> Result<Vec<FuroDaSerie>, String> {
    let v = [b[0] - a[0], b[1] - a[1]];
    let l = v[0].hypot(v[1]);
    if l < 1e-6 {
        return Err("a linha da série tem comprimento zero".into());
    }
    let e = [v[0] / l, v[1] / l];
    let w = [-e[1], e[0]];
    let mut out: Vec<FuroDaSerie> = vec![];
    for i in 0..n {
        let s = l * (i as f64 + 0.5) / n as f64;
        let p = [a[0] + e[0] * s, a[1] + e[1] * s];
        if !dentro(contorno, p) {
            return Err(format!("o furo {} cai fora da alma: a linha da série precisa ficar dentro do contorno da parede", i + 1));
        }
        let (mais, menos) = alturas(contorno, p, w).ok_or_else(|| format!("não achei a borda da alma no furo {}", i + 1))?;
        let d = mais + menos - 2. * margem;
        let d = maximo.map_or(d, |m| d.min(m));
        if d <= 1e-6 {
            return Err(format!("no furo {} a alma tem {:.1} mm e não sobra diâmetro com margem de {margem} mm: diminua a margem ou encurte a linha", i + 1, mais + menos));
        }
        let c = (mais - menos) / 2.;
        out.push(FuroDaSerie { centro: [p[0] + w[0] * c, p[1] + w[1] * c], diametro: d });
    }
    for (i, par) in out.windows(2).enumerate() {
        let entre = (par[1].centro[0] - par[0].centro[0]).hypot(par[1].centro[1] - par[0].centro[1]);
        if entre < (par[0].diametro + par[1].diametro) / 2. + 2. * parede {
            return Err(format!("os furos {} e {} se encostam: diminua a quantidade ou aumente a margem", i + 1, i + 2));
        }
    }
    Ok(out)
}

/// Diâmetro do pré-furo na chapa plana (ver o topo do arquivo).
fn pre_furo(d: f64, t: f64, h: f64) -> Option<f64> {
    let q = d * d - 4. * (d + t) * h;
    (q > 1e-9).then(|| q.sqrt())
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
            .ok_or("este recurso mede a altura da alma no perfil da parede de base: faça a chapa com Parede a partir de um esboço")?;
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

    /// Furos flangeados ao longo da linha do esboço, com o diâmetro seguindo a altura da alma.
    pub(super) fn furos_em_serie(&mut self, f: &Feature, h: &SmFlangedHole, s: &SerieFlangeada) -> Result<Option<String>, String> {
        let k = |e: KernelError| e.0;
        let sp = self.sheet()?;
        let alma = self.alma(f, sp.t)?;
        let (fr, sk) = &self.sketch(h.sketch)?;
        if geo3d::dot(fr.normal, alma.frame.normal).abs() < 0.9999 {
            return Err("a linha da série precisa estar num plano paralelo à parede de base".into());
        }
        let linha = match sk.open.as_slice() {
            [c] if c.len() >= 2 => c,
            [] => return Err("o esboço da série precisa de uma linha ao longo da alma".into()),
            _ => return Err("o esboço da série precisa de uma linha só".into()),
        };
        let no_plano = |q: &P2| alma.no_plano(fr.point(q[0], q[1]));
        let (a, b) = (no_plano(&linha[0]), no_plano(&linha[linha.len() - 1]));
        let n = ev(&s.quantidade, &self.vars, "quantidade de furos")?.round();
        if !(1. ..=200.).contains(&n) {
            return Err("a quantidade de furos fica entre 1 e 200".into());
        }
        let margem = ev(&s.margem, &self.vars, "margem até a borda da alma")?;
        if margem < 0. {
            return Err("a margem até a borda da alma não pode ser negativa".into());
        }
        let maximo = if s.maximo.trim().is_empty() { None } else { Some(ev(&s.maximo, &self.vars, "diâmetro máximo")?) };
        let ht = ev(&h.height, &self.vars, "altura do colar")?;
        if ht <= 0. {
            return Err("a altura do colar precisa ser maior que zero".into());
        }
        let furos = repartir(&alma.contorno, a, b, n as usize, margem, maximo, sp.t)?;
        // o colar sai contra a normal do esboço, ou a favor quando invertido, como no furo flangeado
        let p = if h.flip { fr.normal } else { fr.normal.map(|x| -x) };
        let entrada = if geo3d::dot(p, alma.frame.normal) > 0. { alma.de } else { alma.ate };
        let (mut anel, mut corte) = (Shape::empty(), Shape::empty());
        for (i, x) in furos.iter().enumerate() {
            let d0 = pre_furo(x.diametro, sp.t, ht).ok_or_else(|| format!("o colar de {ht} mm não cabe no furo {} (Ø{:.1}): diminua a altura do colar ou a margem", i + 1, x.diametro))?;
            let o = alma.no_espaco(x.centro, entrada);
            let antes = geo3d::sub(o, geo3d::mul(p, 0.5));
            let c = if sp.flat {
                Shape::hole_tool(antes, p, d0, sp.t + 1., HoleShape::Simple).map_err(k)?
            } else {
                let o2 = geo3d::add(o, geo3d::mul(p, sp.t));
                let fora = Shape::hole_tool(o2, p, x.diametro + 2. * sp.t, ht, HoleShape::Simple).map_err(k)?;
                let miolo = Shape::hole_tool(o2, p, x.diametro, ht + 1., HoleShape::Simple).map_err(k)?;
                let a = fora.boolean(&miolo, Bool::Cut).map_err(k)?;
                anel = if anel.is_null() { a } else { anel.compound(&a) };
                Shape::hole_tool(antes, p, x.diametro, sp.t + ht + 1.5, HoleShape::Simple).map_err(k)?
            };
            corte = if corte.is_null() { c } else { corte.compound(&c) };
        }
        if !anel.is_null() {
            self.apply(f.target, anel, BoolOp::Add, f.id)?;
        }
        self.apply(f.target, corte, BoolOp::Cut, f.id)?;
        Ok(None)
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
