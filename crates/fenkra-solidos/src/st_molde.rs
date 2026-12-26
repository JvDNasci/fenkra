// SPDX-License-Identifier: LGPL-2.1-or-later
//! B574: moldes de papel para marcar o tubo na oficina. Dois tipos, os dois em tamanho real:
//!
//! * **rasgo**: o contorno que o tubo que chega abre no que recebe, na pele externa desenrolada;
//! * **boca de lobo**: a curva da ponta cortada, com uma borda reta do lado do tubo bom.
//!
//! Como funciona: o papel enrolado no tubo é a pele externa aberta. X corre ao longo do tubo e Y é o
//! arco (no redondo, `R·θ`; no retangular, a soma dos lados). Para o rasgo, cada ponto da borda da seção
//! que chega anda na direção do eixo dela até a face de fora do tubo que recebe (`st_encaixe::saida`) e o
//! ponto achado é desenrolado. No encontro de dois redondos a 90° isso dá `x = r·cos φ` e
//! `y = R·asin(r·sen φ / R)`.
//!
//! O molde do rasgo abre do lado oposto ao rasgo, para o contorno nunca cair na emenda do papel. As
//! medidas são as reais do lote quando a pessoa as anotou (B176). Espessura do papel e raio de canto do
//! tubo retangular não entram na conta.

use crate::st_dobra_corte::{Camada, Desenho};
use crate::st_encaixe::{saida, CorteEncaixe, Membro, Secao};
use crate::st_encaixe_doc::MembroComEncaixe;
use crate::st_rasgo::FormaRasgo;
use crate::{geo3d, Ctx};
use fenkra_core::{Document, FeatureKind, Id};
use std::cell::RefCell;

type V3 = [f64; 3];

/// Largura da aba de colagem e sobra de papel em volta do contorno, em mm.
const ABA: f64 = 10.;
const SOBRA: f64 = 25.;

/// Um rasgo na pele externa do tubo que recebe.
#[derive(Clone, Debug)]
pub struct ContornoRasgo {
    /// (comando, linha) do tubo que chega
    pub origem: (Id, usize),
    /// (x do nó inicial ao longo do tubo, arco a partir do meio da face +x), contínuo e aberto (o
    /// último liga no primeiro); o arco pode sair de 0..perímetro quando o rasgo passa pela costura
    pub pontos: Vec<[f64; 2]>,
    /// os mesmos pontos no espaço
    pub p3: Vec<V3>,
    /// eixo do tubo que chega
    pub centro: V3,
    pub dir: V3,
    pub redondo: bool,
}

impl ContornoRasgo {
    pub fn limites(&self) -> ([f64; 2], [f64; 2]) {
        self.pontos.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]))
    }
}

/// Os rasgos de um tubo.
#[derive(Clone, Debug)]
pub struct RasgosDoTubo {
    pub feature: Id,
    pub linha: usize,
    pub designacao: String,
    pub secao: Secao,
    /// distância entre os nós das duas pontas
    pub comprimento: f64,
    pub contornos: Vec<ContornoRasgo>,
    /// rasgos que não deram contorno, com o motivo
    pub avisos: Vec<String>,
}

/// Arco da pele externa até o ponto (x, y) da seção centrada: 0 no meio da face +x, anti-horário.
fn arco(sec: Secao, p: [f64; 2]) -> f64 {
    match sec {
        Secao::Redonda { d, .. } => d / 2. * p[1].atan2(p[0]).rem_euclid(std::f64::consts::TAU),
        Secao::Retangular { b, h, .. } => {
            let (u, v) = (p[0] / (b / 2.), p[1] / (h / 2.));
            if u.abs() >= v.abs() {
                if u > 0. {
                    p[1].rem_euclid(2. * (b + h))
                } else {
                    h + b - p[1]
                }
            } else if v > 0. {
                h / 2. + b / 2. - p[0]
            } else {
                1.5 * h + 1.5 * b + p[0]
            }
        }
    }
}

fn borda(f: FormaRasgo) -> Vec<[f64; 2]> {
    match f {
        FormaRasgo::Redondo { r } => (0..180).map(|k| (k as f64 * 2.).to_radians()).map(|a| [r * a.cos(), r * a.sin()]).collect(),
        FormaRasgo::Retangular { x, y } => {
            let c = [[-x, -y], [x, -y], [x, y], [-x, y]];
            (0..4)
                .flat_map(|k| {
                    let (a, b) = (c[k], c[(k + 1) % 4]);
                    let n = ((b[0] - a[0]).hypot(b[1] - a[1]).ceil() as usize).clamp(8, 80);
                    (0..n).map(move |i| i as f64 / n as f64).map(move |t| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t])
                })
                .collect()
        }
    }
}

/// Rasgos de todos os tubos retos da estrutura, como o sólido os corta.
pub fn rasgos_da_estrutura(doc: &Document) -> Vec<RasgosDoTubo> {
    let Ok(vars) = doc.eval_params() else { return vec![] };
    let cx = Ctx::vazio(doc, vars);
    let lines = cx.all_member_lines();
    let mut out = vec![];
    for (id, i, k, g) in &lines {
        let avisos = RefCell::new(vec![]);
        let Ok(furos) = cx.furos_de_passagem((*id, *i, *k), g, &lines, &avisos) else { continue };
        if furos.is_empty() {
            continue;
        }
        let Some(FeatureKind::StructMember(m)) = doc.feature(*id).map(|f| &f.kind) else { continue };
        let Some(eu) = crate::st_encaixe_doc::membro(doc, *id, g, g.start, g.z) else { continue };
        let mut tubo = RasgosDoTubo {
            feature: *id,
            linha: *i,
            designacao: format!("{} {}", m.family, m.designation).trim().to_string(),
            secao: eu.secao,
            comprimento: eu.comprimento,
            contornos: vec![],
            avisos: avisos.into_inner(),
        };
        // para achar a pele, o tubo que recebe vale sem fim: quem limita é o próprio contorno
        let sem_fim = Membro { comprimento: 1e6, ..eu };
        for furo in &furos {
            // medida real do tubo que chega, se anotada
            let secao = match doc.feature(furo.origem.0).map(|f| &f.kind) {
                Some(FeatureKind::StructMember(om)) => crate::st_tubo_real::ler(doc, &om.designation).aplicar(furo.secao),
                _ => furo.secao,
            };
            let lados = if furo.atravessa { vec![furo.dir, geo3d::mul(furo.dir, -1.)] } else { vec![furo.dir] };
            for dir in lados {
                match furo.forma(secao).and_then(|f| contorno(&sem_fim, tubo.comprimento, furo.centro, furo.x, dir, f)) {
                    Ok((pontos, p3)) => tubo.contornos.push(ContornoRasgo { origem: furo.origem, pontos, p3, centro: furo.centro, dir, redondo: matches!(secao, Secao::Redonda { .. }) }),
                    Err(e) => tubo.avisos.push(e),
                }
            }
        }
        out.push(tubo);
    }
    out
}

fn contorno(eu: &Membro, comprimento: f64, centro: V3, x: V3, dir: V3, forma: FormaRasgo) -> Result<(Vec<[f64; 2]>, Vec<V3>), String> {
    let y = geo3d::cross(dir, x);
    let per = eu.secao.perimetro();
    let (mut pts, mut p3): (Vec<[f64; 2]>, Vec<V3>) = (vec![], vec![]);
    for [u, v] in borda(forma) {
        let q = geo3d::add(centro, geo3d::add(geo3d::mul(x, u), geo3d::mul(y, v)));
        let (l, _) = saida(eu, 1e6, 0., q, dir).ok_or("o rasgo é mais largo que o tubo que recebe: não há contorno fechado")?;
        let p = geo3d::add(q, geo3d::mul(dir, l));
        let r = geo3d::sub(p, eu.ponto);
        let xt = geo3d::dot(r, eu.para_dentro);
        if xt < 0. || xt > comprimento {
            return Err("o rasgo passa da ponta do tubo que recebe: marque pela ponta cortada".into());
        }
        let mut s = arco(eu.secao, [geo3d::dot(r, eu.x) - eu.centro[0], geo3d::dot(r, eu.y) - eu.centro[1]]);
        if let Some(a) = pts.last() {
            s -= ((s - a[1]) / per).round() * per;
        }
        pts.push([xt, s]);
        p3.push(p);
    }
    let volta = pts.first().zip(pts.last()).map_or(0., |(a, b)| (a[1] - b[1]).abs());
    if volta > per / 4. {
        return Err("o rasgo dá a volta no tubo que recebe: não há contorno fechado".into());
    }
    Ok((pts, p3))
}

/// Linhas de referência ao longo do papel: as quatro geratrizes (redondo) ou as quinas (retangular), de
/// `y0` a `y0 + perímetro`, com o rótulo na direita, fora do papel.
fn referencias(d: &mut Desenho, sec: Secao, x0: f64, x1: f64, y0: f64) {
    let per = sec.perimetro();
    let marcas: Vec<(f64, String)> = match sec {
        Secao::Redonda { .. } => (0..4).map(|k| (per * k as f64 / 4., format!("{}°", 90 * k))).collect(),
        Secao::Retangular { b, h, .. } => [h / 2., h / 2. + b, 1.5 * h + b, 1.5 * h + 2. * b].into_iter().enumerate().map(|(k, s)| (s, format!("quina {}", k + 1))).collect(),
    };
    for (s, nome) in marcas {
        let y = y0 + (s - y0).rem_euclid(per);
        d.linha(Camada::Marcacao, [x0, y], [x1, y], true);
        d.texto(Camada::Cota, [x1 + 3., y - 1.2], 2.5, nome);
    }
}

/// Folha de papel com a aba de colagem e o título acima dela.
fn papel(d: &mut Desenho, x0: f64, x1: f64, y0: f64, per: f64, notas: &[String]) {
    d.retangulo(Camada::Contorno, x0, y0, x1, y0 + per);
    d.poli(Camada::Contorno, vec![[x0, y0 + per], [x0 + 4., y0 + per + ABA], [x1 - 4., y0 + per + ABA], [x1, y0 + per]], false);
    d.texto(Camada::Cota, [x0 + 6., y0 + per + ABA / 2. - 1.25], 2.5, "aba de colagem");
    for (k, n) in notas.iter().rev().enumerate() {
        d.texto(Camada::Cota, [x0, y0 + per + ABA + 3. + 5. * k as f64], 3., n.clone());
    }
}

impl RasgosDoTubo {
    /// Molde de um rasgo, para enrolar no tubo que recebe.
    pub fn molde(&self, k: usize) -> Option<Desenho> {
        let c = self.contornos.get(k)?;
        let per = self.secao.perimetro();
        let (lo, hi) = c.limites();
        // a emenda do papel fica do lado oposto ao rasgo
        let y0 = (lo[1] + hi[1]) / 2. - per / 2.;
        let (x0, x1) = ((lo[0] - SOBRA).max(0.), (hi[0] + SOBRA).min(self.comprimento));
        let mut d = Desenho { titulo: format!("Molde do rasgo {} · {} · linha {}", k + 1, self.designacao, self.linha + 1), ..Default::default() };
        papel(&mut d, x0, x1, y0, per, &[format!("{} · rasgo {}", self.designacao, k + 1), format!("borda esquerda a {x0:.1} mm do nó inicial"), format!("perímetro {per:.1} mm · escala 1:1")]);
        referencias(&mut d, self.secao, x0, x1, y0);
        d.poli(Camada::Corte, c.pontos.clone(), true);
        Some(d)
    }
}

/// Molde da ponta em boca de lobo: a curva de corte de um lado e uma borda reta do lado do tubo bom, que
/// serve de conferência (enrolado certo, ela fecha sobre si mesma).
pub fn molde_da_ponta(titulo: &str, c: &CorteEncaixe) -> Option<Desenho> {
    let p0 = c.pontos.first()?;
    let (x0, x1) = (c.lambda_min(), c.lambda_max() + SOBRA);
    let mut d = Desenho { titulo: titulo.into(), ..Default::default() };
    papel(&mut d, x0, x1, 0., c.perimetro, &[titulo.to_string(), format!("borda reta a {x1:.1} mm do nó"), format!("perímetro {:.1} mm · escala 1:1", c.perimetro)]);
    referencias(&mut d, c.secao, x0, x1, 0.);
    let mut pts: Vec<[f64; 2]> = c.pontos.iter().map(|p| [p.lambda, p.s]).collect();
    pts.push([p0.lambda, c.perimetro]);
    d.poli(Camada::Corte, pts, false);
    Some(d)
}

/// Todos os moldes da estrutura, com um nome de arquivo sem extensão para cada um.
pub fn moldes(doc: &Document) -> Vec<(String, Desenho)> {
    let limpo = |t: String| t.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect::<String>();
    let mut out = vec![];
    for t in rasgos_da_estrutura(doc) {
        for k in 0..t.contornos.len() {
            if let Some(d) = t.molde(k) {
                out.push((limpo(format!("molde-rasgo-{}-{}-linha{}-{}", t.feature.0, t.designacao, t.linha + 1, k + 1)), d));
            }
        }
    }
    let bocas: Vec<MembroComEncaixe> = crate::st_encaixe_doc::encaixes_da_estrutura(doc, &Default::default());
    for m in &bocas {
        for (n, p) in [(1, &m.ponta1), (2, &m.ponta2)] {
            let Some(p) = p else { continue };
            if let Some(d) = molde_da_ponta(&format!("Boca de lobo · {} · linha {} · ponta {n}", m.designacao, m.linha + 1), &p.corte) {
                out.push((limpo(format!("molde-ponta-{}-{}-linha{}-{n}", m.feature.0, m.designacao, m.linha + 1)), d));
            }
        }
    }
    out
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn arco_do_retangular_segue_as_faces() {
        // 40 (x) por 20 (y): meio da face +x em 0; quina em 10; topo até 50; −x até 70; baixo até 110
        let s = Secao::Retangular { b: 40., h: 20., t: 2. };
        for (p, e) in [([20., 0.], 0.), ([20., 5.], 5.), ([0., 10.], 30.), ([-20., 0.], 60.), ([0., -10.], 90.), ([20., -5.], 115.)] {
            assert!((arco(s, p) - e).abs() < 1e-9, "{p:?}: {}", arco(s, p));
        }
    }
}
