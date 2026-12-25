// SPDX-License-Identifier: LGPL-2.1-or-later
//! Folhas das instruções de montagem (B124): uma página A4 deitada por passo, com a figura vetorial
//! (linhas ocultas removidas pela mesma HLR das vistas), as linhas de explosão, os balões, o texto e
//! a lista de peças do passo. A montagem já chega no estado do passo (quem aparece e onde); aqui ela
//! só vira desenho. A vista é paralela, na direção da câmera do 3D.
//!
//! As páginas são primitivas comuns ([`Item`]), então saem pela mesma função de PDF das folhas.

use crate::layout::{text_width, Align, Item, Prim, Style};
use crate::source::{circle, cross, unit, Axes};
use crate::V2;
use fenkra_kernel::Shape;
use fenkra_montagem::load::PartCache;
use fenkra_montagem::view::{placed_shape, shown};
use fenkra_montagem::{Assembly, NodeKind};
use std::path::Path;

/// A4 deitada (mm).
pub const PAGINA: V2 = [297., 210.];

/// Eixos da vista de uma câmera do 3D (guinada em torno de Z e elevação): o eixo x da folha é a
/// direita de quem olha.
pub fn eixos(guinada: f64, elevacao: f64) -> Axes {
    let (cp, sp) = (elevacao.cos(), elevacao.sin());
    let t = [cp * guinada.cos(), cp * guinada.sin(), sp];
    // olhando de cima ou de baixo, a direita sai da guinada
    let x = if cp.abs() < 1e-6 { [-guinada.sin(), guinada.cos(), 0.] } else { unit(cross([-t[0], -t[1], -t[2]], [0., 0., 1.])).unwrap_or([1., 0., 0.]) };
    Axes::new(t, x)
}

/// Uma página: o que se escreve e o que se desenha, em mm do modelo no plano da vista.
#[derive(Clone, Debug, Default)]
pub struct Folha {
    pub cabecalho: String,
    pub titulo: String,
    pub texto: String,
    /// (polilinha, tipo): 1 tangente, 7 linha de explosão, o resto é aresta visível
    pub linhas: Vec<(Vec<V2>, u8)>,
    /// (ponta sobre a peça, número do item)
    pub baloes: Vec<(V2, String)>,
    /// cabeçalho da lista (item, quantidade, peça) e as linhas
    pub colunas: [String; 3],
    pub lista: Vec<[String; 3]>,
    /// aviso no lugar da figura
    pub aviso: Option<String>,
}

/// HLR do que aparece na montagem, na direção da vista.
pub fn figura(a: &Assembly, dir: Option<&Path>, cache: &mut PartCache, ax: &Axes) -> Result<Vec<(Vec<V2>, u8)>, String> {
    let mut todas = Shape::empty();
    for n in a.nodes.iter().filter(|n| !matches!(n.kind, NodeKind::Group) && a.esqueleto != Some(n.id) && shown(a, n.id)) {
        if let Some(s) = placed_shape(a, n.id, dir, cache) {
            todas = if todas.is_null() { s } else { todas.compound(&s) };
        }
    }
    if todas.is_null() {
        return Ok(vec![]);
    }
    todas.hlr(ax.toward, ax.x, false).map_err(|e| e.to_string())
}

fn linha(pts: Vec<V2>, style: Style) -> Item {
    Item { owner: None, prim: Prim::Line { pts, style }, color: None, width: None, bold: false, alert: false, camada: None }
}

fn texto(pos: V2, t: &str, size: f64, align: Align, bold: bool) -> Item {
    Item { owner: None, prim: Prim::Text { pos, text: t.to_string(), size, angle: 0., align }, color: None, width: None, bold, alert: false, camada: None }
}

/// Quebra o texto em linhas que caibam em `largura` mm.
fn quebrar(t: &str, size: f64, largura: f64) -> Vec<String> {
    let mut out = vec![];
    for par in t.lines() {
        let mut l = String::new();
        for w in par.split_whitespace() {
            let cand = if l.is_empty() { w.to_string() } else { format!("{l} {w}") };
            if text_width(&cand, size) > largura && !l.is_empty() {
                out.push(std::mem::take(&mut l));
                l = w.to_string();
            } else {
                l = cand;
            }
        }
        out.push(l);
    }
    out
}

const RAIO_DO_BALAO: f64 = 4.;

/// Contorno convexo dos pontos, no sentido anti-horário.
fn casco_convexo(mut p: Vec<V2>) -> Vec<V2> {
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let giro = |o: V2, a: V2, b: V2| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let metade = |it: &mut dyn Iterator<Item = V2>| {
        let mut h: Vec<V2> = vec![];
        for q in it {
            while h.len() > 1 && giro(h[h.len() - 2], h[h.len() - 1], q) <= 0. {
                h.pop();
            }
            h.push(q);
        }
        h.pop();
        h
    };
    let mut h = metade(&mut p.iter().copied());
    h.extend(metade(&mut p.iter().rev().copied()));
    h
}

/// Distância de `c` ao contorno, negativa por dentro.
fn fora_do_casco(c: V2, casco: &[V2]) -> f64 {
    let (mut perto, mut dentro) = (f64::MAX, casco.len() > 2);
    for i in 0..casco.len() {
        let (a, b) = (casco[i], casco[(i + 1) % casco.len()]);
        let (d, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
        let t = ((v[0] * d[0] + v[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-12)).clamp(0., 1.);
        perto = perto.min((v[0] - t * d[0]).hypot(v[1] - t * d[1]));
        dentro &= d[0] * v[1] - d[1] * v[0] > 0.;
    }
    if dentro {
        -perto
    } else {
        perto
    }
}

/// Lugar do balão: a menor chamada, a partir de 12 mm, em que o círculo fica dentro da área, fora do
/// contorno e sem bater em outro balão. A direção "para fora do centro" tem preferência.
fn centro_do_balao(pt: V2, casco: &[V2], [x0, x1, y0, y1]: [f64; 4], cf: V2, postos: &[V2]) -> V2 {
    let r = RAIO_DO_BALAO;
    let d = [pt[0] - cf[0], pt[1] - cf[1]];
    let n = d[0].hypot(d[1]);
    let radial = if n < 1e-6 { [0.7071, 0.7071] } else { [d[0] / n, d[1] / n] };
    let k = std::f64::consts::FRAC_1_SQRT_2;
    let outras = [[0., 1.], [1., 0.], [-1., 0.], [0., -1.], [k, k], [-k, k], [k, -k], [-k, -k]];
    let mut melhor: Option<(f64, V2)> = None;
    for (i, u) in std::iter::once(radial).chain(outras).enumerate() {
        for passo in 0..300 {
            let l = 12. + r + passo as f64;
            let c = [pt[0] + u[0] * l, pt[1] + u[1] * l];
            if c[0] < x0 + r || c[0] > x1 - r || c[1] < y0 + r || c[1] > y1 - r {
                continue;
            }
            if fora_do_casco(c, casco) >= r + 1.5 && postos.iter().all(|q| (q[0] - c[0]).hypot(q[1] - c[1]) >= 2. * r + 1.) {
                let custo = l + if i == 0 { 0. } else { 6. };
                if melhor.is_none_or(|m| custo < m.0) {
                    melhor = Some((custo, c));
                }
                break;
            }
        }
    }
    melhor.map_or([(pt[0] + radial[0] * 16.).clamp(x0 + r, x1 - r), (pt[1] + radial[1] * 16.).clamp(y0 + r, y1 - r)], |m| m.1)
}

/// Primitivas da página: cabeçalho, figura que cabe na área, balões, texto e lista.
pub fn pagina(f: &Folha) -> Vec<Item> {
    let [w, h] = PAGINA;
    let mut it = vec![linha(vec![[8., 8.], [w - 8., 8.], [w - 8., h - 8.], [8., h - 8.], [8., 8.]], Style::Thick)];
    it.push(texto([14., h - 20.], &f.cabecalho, 6., Align::Left, true));
    it.push(texto([w - 14., h - 20.], &f.titulo, 3.5, Align::Right, false));
    it.push(linha(vec![[8., h - 25.], [w - 8., h - 25.]], Style::Thin));
    // área da figura: à esquerda da lista, acima do texto
    let (fx0, fx1, fy0, fy1) = (14., 205., 44., h - 31.);
    let cf = [(fx0 + fx1) / 2., (fy0 + fy1) / 2.];
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for q in f.linhas.iter().flat_map(|l| l.0.iter()).chain(f.baloes.iter().map(|b| &b.0)) {
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    if lo[0] <= hi[0] {
        // sobra em volta para os balões
        let k = (((fx1 - fx0) - 36.) / (hi[0] - lo[0]).max(1e-6)).min(((fy1 - fy0) - 36.) / (hi[1] - lo[1]).max(1e-6));
        let c = [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.];
        let na_folha = |q: V2| [cf[0] + (q[0] - c[0]) * k, cf[1] + (q[1] - c[1]) * k];
        for (pl, t) in &f.linhas {
            let estilo = match t {
                1 => Style::Thin,
                7 => Style::Center,
                _ => Style::Visible,
            };
            it.push(linha(pl.iter().map(|q| na_folha(*q)).collect(), estilo));
        }
        // balões: saem do centro da figura para fora, a 12 mm da ponta, sem sair da área
        // o balão fica fora do contorno da figura (as linhas de explosão não contam)
        let casco = casco_convexo(f.linhas.iter().filter(|l| l.1 != 7).flat_map(|l| l.0.iter().map(|q| na_folha(*q))).collect());
        let mut postos: Vec<V2> = vec![];
        for (q, txt) in &f.baloes {
            let pt = na_folha(*q);
            let raio = RAIO_DO_BALAO;
            let centro = centro_do_balao(pt, &casco, [fx0, fx1, fy0, fy1], cf, &postos);
            postos.push(centro);
            let v = [centro[0] - pt[0], centro[1] - pt[1]];
            let m = v[0].hypot(v[1]).max(1e-6);
            it.push(linha(vec![pt, [centro[0] - v[0] / m * raio, centro[1] - v[1] / m * raio]], Style::Thin));
            it.push(Item { owner: None, prim: Prim::Fill { pts: circle(pt, 0.7) }, color: None, width: None, bold: false, alert: false, camada: None });
            it.push(linha(circle(centro, raio), Style::Thin));
            it.push(texto([centro[0], centro[1] - 1.25], txt, 3.5, Align::Center, true));
        }
    }
    if let Some(e) = &f.aviso {
        it.push(texto(cf, e, 3.5, Align::Center, false));
    }
    // texto do passo embaixo da figura
    it.push(linha(vec![[8., 40.], [209., 40.]], Style::Thin));
    for (i, l) in quebrar(&f.texto, 3.5, 190.).iter().take(5).enumerate() {
        it.push(texto([14., 33. - 6. * i as f64], l, 3.5, Align::Left, false));
    }
    // lista do passo à direita
    it.push(linha(vec![[209., 8.], [209., h - 25.]], Style::Thin));
    let x = [213., 227., 241.];
    let mut y = h - 33.;
    for (k, t) in f.colunas.iter().enumerate() {
        it.push(texto([x[k], y], t, 3.5, Align::Left, true));
    }
    it.push(linha(vec![[209., y - 2.5], [w - 8., y - 2.5]], Style::Thin));
    for l in &f.lista {
        y -= 7.;
        if y < 14. {
            break;
        }
        it.push(texto([x[0], y], &l[0], 3.5, Align::Left, false));
        it.push(texto([x[1], y], &l[1], 3.5, Align::Left, false));
        let nome = quebrar(&l[2], 3.5, w - 10. - x[2]).into_iter().next().unwrap_or_default();
        it.push(texto([x[2], y], &nome, 3.5, Align::Left, false));
    }
    it
}

/// PDF vetorial, uma página por folha.
pub fn pdf(folhas: &[Folha]) -> Vec<u8> {
    let p: Vec<_> = folhas.iter().map(|f| (PAGINA, pagina(f))).collect();
    crate::export::pdf(&p)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn balao_nao_encosta_na_peca() {
        // peça quadrada de 100 mm no meio da área; ponta no meio da face de cima, como a tampa
        let casco = casco_convexo(vec![[50., 50.], [150., 50.], [150., 150.], [50., 150.], [100., 100.]]);
        assert_eq!(casco.len(), 4);
        assert!((fora_do_casco([100., 100.], &casco) + 50.).abs() < 1e-9);
        let area = [14., 205., 44., 179.];
        for pt in [[100., 130.], [100., 100.], [60., 60.]] {
            let c = centro_do_balao(pt, &casco, area, [109.5, 111.5], &[]);
            assert!(fora_do_casco(c, &casco) >= RAIO_DO_BALAO + 1.5, "{pt:?} -> {c:?}");
        }
        let a = centro_do_balao([100., 130.], &casco, area, [109.5, 111.5], &[]);
        let b = centro_do_balao([100., 130.], &casco, area, [109.5, 111.5], &[a]);
        assert!((a[0] - b[0]).hypot(a[1] - b[1]) >= 2. * RAIO_DO_BALAO + 1., "{a:?} {b:?}");
    }
}
