// SPDX-License-Identifier: LGPL-2.1-or-later
//! B614: vista interrompida, corte local por contorno e vista auxiliar.
//!
//! **Interrompida** é só de apresentação: a projeção continua inteira, e [`mapa`] encolhe a faixa
//! tirada quando a vista vai para a folha. Por isso a cota mede o comprimento verdadeiro (ela sai das
//! âncoras no modelo) com a peça desenhada curta.
//!
//! **Corte local** muda a forma antes das linhas ocultas: um prisma com o contorno, da face da frente
//! até a profundidade, sai da peça; o que era comum aos dois dá a face cortada no fundo.
//!
//! **Auxiliar** é uma vista de direção livre com os eixos tirados da aresta inclinada: olhando na
//! normal da face que a aresta mostra de perfil, ela aparece em verdadeira grandeza e alinhada com a
//! vista mãe.

use crate::source::{add, cross, dot, scale3, sub, unit, Axes, Models, Proj};
use crate::{Drawing, View, ViewKind, V2, V3};
use fenkra_core::Id;
use fenkra_kernel::{Bool, Shape};
use serde::{Deserialize, Serialize};

/// Vão que fica na folha no lugar da faixa tirada (mm de papel).
pub const VAO_MM: f64 = 5.;

/// Faixa tirada de uma vista, em mm do modelo no plano da vista.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Quebra {
    /// `false`: a faixa é de x (peça deitada); `true`: de y (peça em pé)
    pub vertical: bool,
    pub de: f64,
    pub ate: f64,
}

impl Quebra {
    fn eixo(&self) -> usize {
        usize::from(self.vertical)
    }
}

/// Corte local (rasgado) numa vista.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct CorteLocal {
    /// pontos do contorno (plano da vista); a curva passa por eles
    pub contorno: Vec<V2>,
    /// profundidade a partir da face mais próxima de quem olha (mm); 0 = metade da peça
    #[serde(default)]
    pub profundidade: f64,
}

/// Ligação da vista auxiliar com a aresta que a gerou.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Auxiliar {
    pub mae: Id,
    /// a aresta inclinada, no plano da vista mãe
    pub a: V2,
    pub b: V2,
    pub letra: String,
}

// ---------- vista interrompida

/// Faixas de um eixo que encolhem de fato, em ordem, com o vão em mm do modelo.
fn faixas(v: &View, eixo: usize) -> (Vec<(f64, f64)>, f64) {
    let vao = VAO_MM / v.scale.max(1e-9);
    let mut f: Vec<(f64, f64)> = v.quebras.iter().filter(|q| q.eixo() == eixo && q.ate - q.de > vao).map(|q| (q.de, q.ate)).collect();
    f.sort_by(|a, b| a.0.total_cmp(&b.0));
    (f, vao)
}

/// Ponto da vista já encolhido (a faixa tirada vira um vão).
pub fn mapa(v: &View, q: V2) -> V2 {
    if v.quebras.is_empty() {
        return q;
    }
    [0, 1].map(|k| {
        let (f, vao) = faixas(v, k);
        q[k] - f.iter().map(|(de, ate)| ((q[k] - de) / (ate - de)).clamp(0., 1.) * (ate - de - vao)).sum::<f64>()
    })
}

/// Inverso de [`mapa`].
pub fn desmapa(v: &View, m: V2) -> V2 {
    if v.quebras.is_empty() {
        return m;
    }
    [0, 1].map(|k| {
        let (f, vao) = faixas(v, k);
        let mut tirado = 0.;
        for (de, ate) in f {
            let ini = de - tirado;
            if m[k] < ini {
                break;
            }
            if m[k] <= ini + vao {
                return de + (m[k] - ini) / vao * (ate - de);
            }
            tirado += ate - de - vao;
        }
        m[k] + tirado
    })
}

/// Comprimento que as faixas tiram de cada eixo (mm do modelo) na escala `s`.
pub fn encolhimento(quebras: &[Quebra], s: f64) -> V2 {
    let vao = VAO_MM / s.max(1e-9);
    let mut r = [0., 0.];
    for q in quebras {
        r[q.eixo()] += (q.ate - q.de - vao).max(0.);
    }
    r
}

/// A parte de uma polilinha num semiplano (`menor`: coordenada `k` até `lim`).
fn meio(pl: &[V2], k: usize, lim: f64, menor: bool) -> Vec<Vec<V2>> {
    let dentro = |p: V2| if menor { p[k] <= lim + 1e-9 } else { p[k] >= lim - 1e-9 };
    let corte = |a: V2, b: V2| {
        let t = (lim - a[k]) / (b[k] - a[k]);
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    };
    let mut out: Vec<Vec<V2>> = vec![];
    let mut atual: Vec<V2> = vec![];
    for (i, p) in pl.iter().enumerate() {
        if i > 0 && dentro(pl[i - 1]) != dentro(*p) {
            atual.push(corte(pl[i - 1], *p));
            if !dentro(*p) && atual.len() > 1 {
                out.push(std::mem::take(&mut atual));
            }
        }
        if dentro(*p) {
            atual.push(*p);
        } else {
            atual.clear();
        }
    }
    if atual.len() > 1 {
        out.push(atual);
    }
    out
}

/// A polilinha sem os trechos que caem nas faixas tiradas.
pub fn recortar_linha(v: &View, pl: &[V2]) -> Vec<Vec<V2>> {
    let mut pedacos = vec![pl.to_vec()];
    for q in &v.quebras {
        let k = q.eixo();
        if q.ate - q.de <= VAO_MM / v.scale.max(1e-9) {
            continue;
        }
        pedacos = pedacos.iter().flat_map(|p| meio(p, k, q.de, true).into_iter().chain(meio(p, k, q.ate, false))).collect();
    }
    pedacos
}

/// Um polígono (face sombreada ou cortada) sem as faixas tiradas.
pub fn recortar_area(v: &View, laco: &[V2]) -> Vec<Vec<V2>> {
    let mut pedacos = vec![laco.to_vec()];
    for q in &v.quebras {
        let k = q.eixo();
        if q.ate - q.de <= VAO_MM / v.scale.max(1e-9) {
            continue;
        }
        let lado = |p: &[V2], lim: f64, menor: bool| -> Vec<V2> {
            let dentro = |p: V2| if menor { p[k] <= lim + 1e-9 } else { p[k] >= lim - 1e-9 };
            let mut r = vec![];
            for i in 0..p.len() {
                let (a, b) = (p[i], p[(i + 1) % p.len()]);
                if dentro(a) {
                    r.push(a);
                }
                if dentro(a) != dentro(b) {
                    let t = (lim - a[k]) / (b[k] - a[k]);
                    r.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
                }
            }
            r
        };
        pedacos = pedacos.iter().flat_map(|p| [lado(p, q.de, true), lado(p, q.ate, false)]).filter(|p| p.len() > 2).collect();
    }
    pedacos
}

/// Traços de ruptura (um de cada lado do vão), já em coordenadas da vista: onde a peça cruza o
/// corte, com uma sobra de 2 mm de papel e um dente no meio. Linha fina.
pub fn linhas_de_ruptura(v: &View, p: &Proj) -> Vec<Vec<V2>> {
    let mut out = vec![];
    let s = v.scale.max(1e-9);
    for q in &v.quebras {
        let k = q.eixo();
        let o = 1 - k;
        if q.ate - q.de <= VAO_MM / s {
            continue;
        }
        for x in [q.de, q.ate] {
            let (mut lo, mut hi) = (f64::MAX, f64::MIN);
            for (pl, _) in &p.lines {
                for w in pl.windows(2) {
                    let (a, b) = (w[0], w[1]);
                    if (a[k] - x) * (b[k] - x) <= 0. && (b[k] - a[k]).abs() > 1e-9 {
                        let y = a[o] + (b[o] - a[o]) * (x - a[k]) / (b[k] - a[k]);
                        lo = lo.min(y);
                        hi = hi.max(y);
                    }
                }
            }
            if lo > hi {
                (lo, hi) = (p.lo[o], p.hi[o]);
            }
            let (sobra, dente, m) = (2. / s, 1.2 / s, (lo + hi) / 2.);
            let pt = |dx: f64, y: f64| {
                let mut r = [0., 0.];
                r[k] = x + dx;
                r[o] = y;
                r
            };
            // o dente nunca passa da ponta numa peça fina
            let h = dente.min((hi - lo) / 4.);
            out.push(vec![pt(0., lo - sobra), pt(0., m - h), pt(-dente, m - h / 3.), pt(dente, m + h / 3.), pt(0., m + h), pt(0., hi + sobra)]);
        }
    }
    out
}

/// Maior trecho sem detalhe (sem vértice nem curva) do lado comprido: eixo, começo e fim; `None` se
/// ele não passa de 30% do lado.
pub fn maior_vao(p: &Proj) -> Option<(usize, f64, f64)> {
    let tam = [p.hi[0] - p.lo[0], p.hi[1] - p.lo[1]];
    let k = usize::from(tam[1] > tam[0]);
    let mut xs: Vec<f64> = p.lines.iter().flat_map(|(pl, _)| pl.iter().map(|q| q[k])).chain(p.hatch.iter().flatten().map(|q| q[k])).collect();
    xs.sort_by(f64::total_cmp);
    let (a, b) = xs.windows(2).map(|w| (w[0], w[1])).max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))?;
    (b - a > tam[k] * 0.3).then_some((k, a, b))
}

/// A faixa que sai desse trecho na escala dada, deixando até 60 mm de papel de cada lado.
pub fn quebra_no_vao((k, a, b): (usize, f64, f64), escala: f64) -> Option<Quebra> {
    let fica = (60. / escala.max(1e-9)).min((b - a) / 4.);
    ((b - a - 2. * fica) * escala > 2. * VAO_MM).then(|| Quebra { vertical: k == 1, de: a + fica, ate: b - fica })
}

/// Faixa a tirar para encurtar a vista, ou `None` se não há trecho que valha a pena.
pub fn sugerir(p: &Proj, escala: f64) -> Option<Quebra> {
    quebra_no_vao(maior_vao(p)?, escala)
}

// ---------- corte local

/// Curva fechada que passa pelos pontos (Catmull-Rom), amostrada: o contorno à mão livre.
pub fn suavizar(pts: &[V2]) -> Vec<V2> {
    let n = pts.len();
    if n < 3 {
        return pts.to_vec();
    }
    let mut out = vec![];
    for i in 0..n {
        let [p0, p1, p2, p3] = [pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n], pts[(i + 2) % n]];
        for s in 0..8 {
            let t = s as f64 / 8.;
            out.push([0, 1].map(|k| {
                0.5 * (2. * p1[k] + (p2[k] - p0[k]) * t + (2. * p0[k] - 5. * p1[k] + 4. * p2[k] - p3[k]) * t * t + (3. * p1[k] - p0[k] - 3. * p2[k] + p3[k]) * t * t * t)
            }));
        }
    }
    out
}

/// O que o corte local faz na forma.
pub struct Rasgado {
    pub alvo: Shape,
    /// contornos da face cortada (plano da vista)
    pub hachura: Vec<Vec<V2>>,
    /// os contornos usados, já suavizados
    pub contornos: Vec<Vec<V2>>,
}

/// Aplica os cortes locais na forma vista com os eixos `axes`.
pub fn rasgar(forma: &Shape, axes: &Axes, locais: &[CorteLocal]) -> Result<Rasgado, String> {
    let (lo, hi) = forma.bbox().ok_or("peça sem sólido para o corte local")?;
    let cantos = (0..8).map(|i| dot([0, 1, 2].map(|k| if i >> k & 1 == 1 { hi[k] } else { lo[k] }), axes.toward));
    let (fundo, frente) = cantos.fold((f64::MAX, f64::MIN), |a, z| (a.0.min(z), a.1.max(z)));
    let big = (0..3).map(|k| hi[k] - lo[k]).fold(0., f64::max) * 2. + 10.;
    let mut r = Rasgado { alvo: forma.clone(), hachura: vec![], contornos: vec![] };
    for l in locais.iter().filter(|l| l.contorno.len() >= 3) {
        let poly = suavizar(&l.contorno);
        let prof = if l.profundidade > 1e-6 { l.profundidade } else { (frente - fundo) / 2. };
        let z = (frente - prof).max(fundo - 1.);
        let pts: Vec<V3> = poly.iter().map(|q| add(axes.unproject(*q), scale3(axes.toward, z))).collect();
        let prisma = Shape::poly_prism(&pts, scale3(axes.toward, frente - z + 1.)).map_err(|e| e.0)?;
        let comum = r.alvo.boolean(&prisma, Bool::Common).map_err(|e| e.0)?;
        // um fio para dentro do trecho tirado: só o material que o fundo do rasgo atravessa
        let o = scale3(axes.toward, z + 0.001);
        for lp in comum.section_loops(o, axes.toward, big).map_err(|e| e.0)? {
            r.hachura.push(lp.iter().map(|p| axes.project(*p)).collect());
        }
        r.alvo = r.alvo.boolean(&prisma, Bool::Cut).map_err(|e| e.0)?;
        r.contornos.push(poly);
    }
    Ok(r)
}

fn dist_seg(q: V2, a: V2, b: V2) -> f64 {
    let (d, w) = ([b[0] - a[0], b[1] - a[1]], [q[0] - a[0], q[1] - a[1]]);
    let t = ((w[0] * d[0] + w[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-18)).clamp(0., 1.);
    (w[0] - d[0] * t).hypot(w[1] - d[1] * t)
}

fn no_contorno(q: V2, contornos: &[Vec<V2>], tol: f64) -> bool {
    contornos.iter().any(|c| (0..c.len()).any(|i| dist_seg(q, c[i], c[(i + 1) % c.len()]) < tol))
}

fn segmento_no_contorno(a: V2, b: V2, contornos: &[Vec<V2>], tol: f64) -> bool {
    [0., 0.25, 0.5, 0.75, 1.].iter().all(|t| no_contorno([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t], contornos, tol))
}

/// Acaba a vista rasgada: a parede do rasgo projeta em cima do contorno, onde as linhas ocultas
/// desenhariam aresta grossa; elas saem e fica só o traço fino de ruptura onde há material cortado.
pub(crate) fn acabar(p: &mut Proj, contornos: &[Vec<V2>], tamanho: f64) {
    let tol = 0.02 + tamanho * 2e-5;
    p.lines.retain(|(pl, _)| !pl.windows(2).all(|w| segmento_no_contorno(w[0], w[1], contornos, tol)));
    let mut borda: Vec<(Vec<V2>, u8)> = vec![];
    for lp in &p.hatch {
        let mut atual: Vec<V2> = vec![];
        for i in 0..lp.len() {
            let (a, b) = (lp[i], lp[(i + 1) % lp.len()]);
            if segmento_no_contorno(a, b, contornos, tol) {
                if atual.is_empty() {
                    atual.push(a);
                }
                atual.push(b);
            } else {
                // borda da peça (ou de um furo) dentro do rasgo: aresta de verdade
                if atual.len() > 1 {
                    borda.push((std::mem::take(&mut atual), 6));
                }
                atual.clear();
            }
        }
        if atual.len() > 1 {
            borda.push((atual, 6));
        }
    }
    p.lines.extend(borda);
}

/// Põe um corte local na vista. `false` se o contorno tem menos de três pontos.
pub fn cortar_local(d: &mut Drawing, id: Id, contorno: Vec<V2>, profundidade: f64) -> bool {
    let Some(v) = d.views.iter_mut().find(|v| v.id == id) else { return false };
    if contorno.len() < 3 || !matches!(v.kind, ViewKind::Standard(_) | ViewKind::Projected { .. } | ViewKind::Camera { .. }) {
        return false;
    }
    v.locais.push(CorteLocal { contorno, profundidade });
    true
}

// ---------- vista auxiliar

/// Próxima letra livre entre cortes, detalhes e auxiliares.
pub fn proxima_letra(d: &Drawing) -> String {
    let usadas: Vec<&str> = d
        .views
        .iter()
        .filter_map(|v| match &v.kind {
            ViewKind::Section { label, .. } | ViewKind::Detail { label, .. } => Some(label.as_str()),
            _ => v.aux.as_ref().map(|a| a.letra.as_str()),
        })
        .collect();
    ('A'..='Z').map(String::from).find(|l| !usadas.contains(&l.as_str())).unwrap_or_else(|| "Z".into())
}

/// Eixos e posição da vista auxiliar pela aresta `a`–`b` (plano da mãe) com o cursor em `m` (folha):
/// o lado do cursor diz onde a vista fica, e o diedro do desenho diz de que lado se olha.
pub fn plano_auxiliar(d: &Drawing, models: &mut Models, mae: Id, a: V2, b: V2, m: V2) -> Option<(V3, V3, V2)> {
    let v = d.view(mae)?.clone();
    let p = models.proj(d, mae);
    let ax = p.axes?;
    let (ea, eb) = (ax.unproject(a), ax.unproject(b));
    let e = unit(sub(eb, ea))?;
    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
    let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    let meio = crate::layout::to_sheet(&v, &p, [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.]);
    // normal da aresta na folha, para o lado do cursor
    let mut n2 = [-u[1], u[0]];
    let mut t = (m[0] - meio[0]) * n2[0] + (m[1] - meio[1]) * n2[1];
    if t < 0. {
        n2 = [-n2[0], -n2[1]];
        t = -t;
    }
    let n3 = sub(ax.unproject(n2), ax.unproject([0., 0.]));
    let n = unit(if d.projection == crate::novo::Projecao::Primeiro { scale3(n3, -1.) } else { n3 })?;
    // a aresta aparece na folha no mesmo ângulo que tem na mãe
    let f = cross(n, e);
    let x = sub(scale3(e, u[0]), scale3(f, u[1]));
    Some((n, x, [v.pos[0] + n2[0] * t, v.pos[1] + n2[1] * t]))
}

/// Cria a vista auxiliar. `None` se a mãe não tem projeção ou a aresta não tem comprimento.
pub fn criar_auxiliar(d: &mut Drawing, models: &mut Models, mae: Id, a: V2, b: V2, m: V2) -> Option<Id> {
    let (toward, x, pos) = plano_auxiliar(d, models, mae, a, b, m)?;
    let v = d.view(mae)?.clone();
    let letra = proxima_letra(d);
    let id = d.add_view(v.sheet, v.source.clone(), ViewKind::Camera { toward, x }, pos, v.scale);
    let nova = d.views.iter_mut().find(|v| v.id == id)?;
    nova.name = format!("Vista {letra}");
    nova.aux = Some(Auxiliar { mae, a, b, letra });
    Some(id)
}

/// Aresta reta inclinada mais comprida da vista (nem em pé nem deitada).
pub fn aresta_inclinada(p: &Proj) -> Option<(V2, V2)> {
    p.lines
        .iter()
        .filter(|(pl, k)| *k != 3 && pl.len() == 2)
        .map(|(pl, _)| (pl[0], pl[1]))
        .filter(|(a, b)| {
            let (dx, dy) = ((b[0] - a[0]).abs(), (b[1] - a[1]).abs());
            dx > 0.05 * dy && dy > 0.05 * dx
        })
        .max_by(|x, y| (x.1[0] - x.0[0]).hypot(x.1[1] - x.0[1]).total_cmp(&(y.1[0] - y.0[0]).hypot(y.1[1] - y.0[1])))
}
