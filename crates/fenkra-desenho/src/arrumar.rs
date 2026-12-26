// SPDX-License-Identifier: LGPL-2.1-or-later
//! Arrumar cotas a pedido: empilhar (linhas paralelas a passo fixo, a menor mais perto da peça) e
//! alinhar (todas na linha de uma cota base). Só mexe no afastamento e devolve o texto ao lugar
//! automático.

use crate::source::Models;
use crate::{layout, DimKind, Drawing, V2};
use fenkra_core::Id;

/// Uma cota reta medida na folha, no eixo da normal dela.
struct Reta {
    id: Id,
    tipo: DimKind,
    /// lado da peça: 1 = no sentido da normal (acima, à esquerda), -1 = contrário
    lado: f64,
    /// faixa que a cota ocupa ao longo dela
    faixa: (f64, f64),
    /// ponto medido mais afastado no sentido do lado (coordenada na normal, já com o sinal do lado)
    ponta: f64,
    /// posição atual da linha (mesma convenção)
    linha: f64,
}

fn normal(tipo: DimKind) -> Option<(V2, V2)> {
    match tipo {
        DimKind::Horizontal => Some(([1., 0.], [0., 1.])),
        DimKind::Vertical => Some(([0., 1.], [-1., 0.])),
        _ => None,
    }
}

fn dot(a: V2, b: V2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

/// Cotas horizontais e verticais da vista (ordenadas ficam de fora: não têm linha própria).
fn retas(d: &Drawing, m: &mut Models, vista: Id) -> Vec<Reta> {
    let Some(v) = d.view(vista).cloned() else { return vec![] };
    let p = m.proj(d, vista);
    let mut out = vec![];
    for dm in d.dims.iter().filter(|x| x.view == vista && !x.opcoes.ordenada) {
        let Some((u, n)) = normal(dm.kind) else { continue };
        let atual = crate::pontos::viva(dm, &v.source, m).0;
        let Some((_, pts)) = layout::dim_value(&atual, &v, &p) else { continue };
        if pts.len() < 2 {
            continue;
        }
        let lado = if dm.offset >= 0. { 1. } else { -1. };
        let (a, b) = (dot(pts[0], u), dot(pts[1], u));
        let ponta = (lado * dot(pts[0], n)).max(lado * dot(pts[1], n));
        out.push(Reta { id: dm.id, tipo: dm.kind, lado, faixa: (a.min(b), a.max(b)), ponta, linha: ponta + dm.offset.abs() });
    }
    out
}

fn por_linha(d: &mut Drawing, r: &Reta, linha: f64) {
    if let Some(dm) = d.dims.iter_mut().find(|x| x.id == r.id) {
        dm.offset = r.lado * (linha - r.ponta).max(1.);
        dm.text_pos = None;
    }
}

/// Empilha as cotas da vista: a primeira linha a `passo` da peça e as seguintes de `passo` em
/// `passo`. Cotas que não se sobrepõem dividem a mesma linha. Devolve quantas foram arrumadas.
pub fn empilhar(d: &mut Drawing, m: &mut Models, vista: Id, passo: f64) -> usize {
    let Some(v) = d.view(vista).cloned() else { return 0 };
    let p = m.proj(d, vista);
    let (lo, hi) = layout::view_rect(&v, &p);
    let cantos = [[lo[0], lo[1]], [hi[0], lo[1]], [hi[0], hi[1]], [lo[0], hi[1]]];
    let mut todas = retas(d, m, vista);
    // a menor primeiro: fica mais perto da peça
    todas.sort_by(|a, b| (a.faixa.1 - a.faixa.0).total_cmp(&(b.faixa.1 - b.faixa.0)).then(a.faixa.0.total_cmp(&b.faixa.0)));
    // linhas já ocupadas por (tipo, lado)
    let mut niveis: Vec<(DimKind, f64, Vec<Vec<(f64, f64)>>)> = vec![];
    let n_cotas = todas.len();
    for r in &todas {
        let Some((_, n)) = normal(r.tipo) else { continue };
        let borda = cantos.iter().map(|c| r.lado * dot(*c, n)).fold(f64::MIN, f64::max);
        let i = niveis.iter().position(|x| x.0 == r.tipo && x.1 == r.lado).unwrap_or_else(|| {
            niveis.push((r.tipo, r.lado, vec![]));
            niveis.len() - 1
        });
        let linhas = &mut niveis[i].2;
        let k = linhas.iter().position(|l| l.iter().all(|f| r.faixa.1 <= f.0 + 0.01 || r.faixa.0 >= f.1 - 0.01)).unwrap_or_else(|| {
            linhas.push(vec![]);
            linhas.len() - 1
        });
        linhas[k].push(r.faixa);
        por_linha(d, r, borda + passo * (k + 1) as f64);
    }
    n_cotas
}

/// Põe as cotas do mesmo tipo e lado da vista na linha da cota `base`. Devolve quantas mudaram.
pub fn alinhar(d: &mut Drawing, m: &mut Models, base: Id) -> usize {
    let Some(vista) = d.dims.iter().find(|x| x.id == base).map(|x| x.view) else { return 0 };
    let todas = retas(d, m, vista);
    let Some((tipo, lado, linha)) = todas.iter().find(|r| r.id == base).map(|r| (r.tipo, r.lado, r.linha)) else { return 0 };
    let mut n = 0;
    for r in todas.iter().filter(|r| r.id != base && r.tipo == tipo && r.lado == lado) {
        por_linha(d, r, linha);
        n += 1;
    }
    n
}
