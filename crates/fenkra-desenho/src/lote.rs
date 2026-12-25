// SPDX-License-Identifier: LGPL-2.1-or-later
//! B614: cotas em lote (em cadeia, de uma linha de base ou ordenadas) sobre vários pontos de uma
//! vista, todas de uma vez.
//!
//! Cada ponto é guardado também pela **ordem** dele entre os vértices da vista ("o 3º x de 5"). Se a
//! peça muda de tamanho e continua com os mesmos vértices, a cota acompanha; se a quantidade muda,
//! vale o ponto antigo e a cota fica marcada como solta.

use crate::cotas::DimOpcoes;
use crate::layout::{anchor_candidates, dim_value, text_width, to_sheet};
use crate::source::{Models, Proj};
use crate::{Dim, DimKind, Drawing, View, V2, V3};
use fenkra_core::Id;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Modo {
    #[default]
    Cadeia,
    Base,
    Ordenada,
}

/// Valores distintos de um eixo, em ordem.
fn distintos(mut v: Vec<f64>) -> Vec<f64> {
    v.sort_by(f64::total_cmp);
    v.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    v
}

fn grade(p: &Proj) -> (Vec<V2>, Vec<f64>, Vec<f64>) {
    let c = anchor_candidates(p);
    let xs = distintos(c.iter().map(|q| q[0]).collect());
    let ys = distintos(c.iter().map(|q| q[1]).collect());
    (c, xs, ys)
}

fn ordem_de(q: V2, xs: &[f64], ys: &[f64]) -> Option<[u32; 4]> {
    let i = xs.iter().position(|x| (x - q[0]).abs() < 2e-3)?;
    let j = ys.iter().position(|y| (y - q[1]).abs() < 2e-3)?;
    Some([i as u32, xs.len() as u32, j as u32, ys.len() as u32])
}

/// Âncoras da cota na vista de agora: as que têm ordem seguem os vértices.
pub fn ancoras(dm: &Dim, p: &Proj) -> Vec<V3> {
    let o = &dm.opcoes.ordem;
    if o.len() != dm.anchors.len() || p.lines.is_empty() {
        return dm.anchors.clone();
    }
    let Some(ax) = p.axes else { return dm.anchors.clone() };
    let (c, xs, ys) = grade(p);
    let novo: Vec<V3> = dm
        .anchors
        .iter()
        .zip(o)
        .filter_map(|(a, [i, nx, j, ny])| {
            if xs.len() != *nx as usize || ys.len() != *ny as usize {
                return None;
            }
            let q = [*xs.get(*i as usize)?, *ys.get(*j as usize)?];
            c.iter().any(|v| (v[0] - q[0]).abs() < 2e-3 && (v[1] - q[1]).abs() < 2e-3).then(|| crate::layout::with_depth(&ax, q, *a))
        })
        .collect();
    // tudo ou nada: meia cota andando mediria errado sem avisar
    if novo.len() == dm.anchors.len() {
        novo
    } else {
        dm.anchors.clone()
    }
}

/// Pontos que o comando usa quando ninguém é escolhido: as pontas do contorno e os centros de furo.
pub fn pontos_da_vista(p: &Proj, vertical: bool) -> Vec<V2> {
    let k = usize::from(vertical);
    let c = anchor_candidates(p);
    let mut out: Vec<V2> = vec![];
    // do lado em que a linha de cota vai (em cima ou à esquerda): chamadas curtas
    let fora = |a: &V2, b: &V2| if vertical { b[0].total_cmp(&a[0]) } else { a[1].total_cmp(&b[1]) };
    for alvo in [p.lo[k], p.hi[k]] {
        if let Some(q) = c.iter().filter(|q| (q[k] - alvo).abs() < 1e-3).max_by(|a, b| fora(a, b)) {
            out.push(*q);
        }
    }
    out.extend(crate::automatico::circulos(p).into_iter().map(|(c, _)| c));
    out
}

/// Cria as cotas. `pontos` no plano da vista (vazio: [`pontos_da_vista`]); `lado` > 0 põe a linha
/// acima (horizontais) ou à esquerda (verticais), < 0 do outro lado.
pub fn gerar(d: &mut Drawing, m: &mut Models, vista: Id, pontos: &[V2], modo: Modo, vertical: bool, lado: f64) -> Vec<Id> {
    let Some(v) = d.view(vista).cloned() else { return vec![] };
    let p = m.proj(d, vista);
    let Some(ax) = p.axes.filter(|_| p.error.is_none() && !p.calculando) else { return vec![] };
    let k = usize::from(vertical);
    let lado = if lado < 0. { -1. } else { 1. };
    let mut pts = if pontos.is_empty() { pontos_da_vista(&p, vertical) } else { pontos.to_vec() };
    pts.sort_by(|a, b| a[k].total_cmp(&b[k]));
    pts.dedup_by(|a, b| (a[k] - b[k]).abs() < 1e-3);
    if pts.len() < 2 {
        return vec![];
    }
    let (_, xs, ys) = grade(&p);
    let th = d.text_height;
    // nível da primeira linha: 8 mm para fora da vista, ao longo da normal
    let n = if vertical { [-1., 0.] } else { [0., 1.] };
    let ao_longo = |q: V2| {
        let s = to_sheet(&v, &p, q);
        s[0] * n[0] + s[1] * n[1]
    };
    let caixa = [p.lo, [p.lo[0], p.hi[1]], [p.hi[0], p.lo[1]], p.hi];
    let nivel = caixa.iter().map(|q| lado * ao_longo(*q)).fold(f64::MIN, f64::max) + 8.;
    let kind = if vertical { DimKind::Vertical } else { DimKind::Horizontal };
    let pares: Vec<(V2, V2)> = match modo {
        Modo::Cadeia => pts.windows(2).map(|w| (w[0], w[1])).collect(),
        Modo::Base => pts[1..].iter().map(|q| (pts[0], *q)).collect(),
        Modo::Ordenada => pts.iter().map(|q| (pts[0], *q)).collect(),
    };
    let mut out = vec![];
    let mut ocupado = f64::MIN;
    for (i, (a, b)) in pares.into_iter().enumerate() {
        let extremo = match modo {
            Modo::Ordenada => lado * ao_longo(b),
            _ => (lado * ao_longo(a)).max(lado * ao_longo(b)),
        };
        let degrau = if modo == Modo::Base { i as f64 * (th + 4.) } else { 0. };
        let mut dm = Dim {
            view: vista,
            kind,
            anchors: vec![ax.unproject(a), ax.unproject(b)],
            offset: lado * (nivel + degrau - extremo),
            opcoes: DimOpcoes { ordenada: modo == Modo::Ordenada, ..Default::default() },
            ..Default::default()
        };
        if let (Some(oa), Some(ob)) = (ordem_de(a, &xs, &ys), ordem_de(b, &xs, &ys)) {
            dm.opcoes.ordem = vec![oa, ob];
        }
        let (sa, sb) = (to_sheet(&v, &p, a), to_sheet(&v, &p, b));
        if modo == Modo::Ordenada {
            // textos vizinhos se afastam, nunca se sobrepõem
            let pos = sb[k].max(ocupado + th + 1.);
            ocupado = pos;
            if pos - sb[k] > 1e-6 {
                let mut t = [0., 0.];
                t[k] = pos - sb[k];
                dm.text_pos = Some(t);
            }
        } else if modo == Modo::Cadeia {
            let trecho = (sb[k] - sa[k]).abs();
            let largura = dim_value(&dm, &v, &p).map_or(0., |(val, _)| text_width(&d.num(val), th));
            if largura + 2. > trecho {
                // não cabe entre as setas: o texto sobe um degrau, alternando
                let sobe = lado * (th + 1.5) * if i % 2 == 0 { 1. } else { 2. };
                dm.text_pos = Some([n[0] * sobe, n[1] * sobe]);
                if trecho < 2.3 * th {
                    dm.arrows = 5;
                }
            }
        }
        dm.id = d.alloc();
        out.push(dm.id);
        d.dims.push(dm);
    }
    out
}

/// Aviso de vista sem projeção ou sem dois pontos distintos.
pub const SEM_PONTOS: &str = "A vista precisa de dois pontos distintos nessa direção";

/// Lado (+1 acima/à esquerda, -1) e direção das cotas pelo cursor `m` (folha) fora dos pontos.
pub fn direcao_pelo_cursor(v: &View, p: &Proj, pts: &[V2], m: V2) -> (bool, f64) {
    let s: Vec<V2> = pts.iter().map(|q| to_sheet(v, p, *q)).collect();
    let (s, _) = if s.is_empty() { (vec![to_sheet(v, p, p.lo), to_sheet(v, p, p.hi)], ()) } else { (s, ()) };
    let lo = s.iter().fold([f64::MAX; 2], |a, q| [a[0].min(q[0]), a[1].min(q[1])]);
    let hi = s.iter().fold([f64::MIN; 2], |a, q| [a[0].max(q[0]), a[1].max(q[1])]);
    let meio = [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.];
    let fora = [(m[0] - meio[0]).abs() - (hi[0] - lo[0]) / 2., (m[1] - meio[1]).abs() - (hi[1] - lo[1]) / 2.];
    // acima ou abaixo: cotas horizontais; de lado: verticais
    if fora[0] > fora[1] {
        (true, if m[0] < meio[0] { 1. } else { -1. })
    } else {
        (false, if m[1] >= meio[1] { 1. } else { -1. })
    }
}
