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
        for (q, txt) in &f.baloes {
            let pt = na_folha(*q);
            let d = [pt[0] - cf[0], pt[1] - cf[1]];
            let n = d[0].hypot(d[1]);
            let u = if n < 1e-6 { [0.7071, 0.7071] } else { [d[0] / n, d[1] / n] };
            let raio = 4.;
            let centro = [(pt[0] + u[0] * (12. + raio)).clamp(fx0 + raio, fx1 - raio), (pt[1] + u[1] * (12. + raio)).clamp(fy0 + raio, fy1 - raio)];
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
