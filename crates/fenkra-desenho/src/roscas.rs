// SPDX-License-Identifier: LGPL-2.1-or-later
//! Representação convencional da rosca de furo nas vistas: de frente, três quartos de círculo no
//! diâmetro maior; de lado, duas linhas finas e o limite da rosca. A rosca cosmética não muda o
//! sólido, então a projeção do kernel não a vê. Rosca modelada já sai nas arestas. Só rosca métrica
//! (`M…`): o diâmetro maior é o número da designação.

use crate::source::{Model, Models};
use crate::{layout, Source, View, ViewKind, V2, V3};
use fenkra_core::FeatureKind;
use std::sync::Arc;

/// Um furo roscado da peça.
#[derive(Clone, Copy, Debug)]
pub struct Rosca {
    /// centro da boca e direção para dentro do material
    pub pos: V3,
    pub dir: V3,
    pub maior: f64,
    pub comprimento: f64,
    pub passante: bool,
}

/// Diâmetro maior de uma designação métrica ("M8x1,25" → 8).
pub fn diametro_maior(designacao: &str) -> Option<f64> {
    let resto = designacao.trim().strip_prefix(['M', 'm'])?;
    let numero: String = resto.chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',').collect();
    numero.replace(',', ".").parse().ok().filter(|d: &f64| *d > 0.)
}

fn da_peca(m: &mut Models, fonte: &Source) -> Arc<Vec<Rosca>> {
    let l = m.load(fonte);
    l.roscas
        .get_or_init(|| {
            let Model::Part(doc) = &l.model else { return Default::default() };
            let modelada = |id| matches!(doc.features.iter().find(|f| f.id == id).map(|f| &f.kind), Some(FeatureKind::Hole(h)) if h.thread_modeled);
            Arc::new(
                fenkra_solidos::hole_table(doc)
                    .into_iter()
                    .filter(|h| !h.thread.is_empty() && !modelada(h.feature))
                    .filter_map(|h| {
                        let comprimento = if h.prof_rosca > 0. { h.prof_rosca } else { h.depth };
                        Some(Rosca { pos: h.pos, dir: h.dir, maior: diametro_maior(&h.thread)?, comprimento, passante: h.through })
                    })
                    .collect(),
            )
        })
        .clone()
}

/// Linhas das roscas na folha; `true` = tracejada.
pub(crate) fn linhas(m: &mut Models, v: &View, p: &crate::source::Proj) -> Vec<(Vec<V2>, bool)> {
    if !v.roscas || !matches!(v.kind, ViewKind::Standard(_) | ViewKind::Projected { .. } | ViewKind::Section { .. }) {
        return vec![];
    }
    let Some(ax) = p.axes else { return vec![] };
    let corte = matches!(v.kind, ViewKind::Section { .. });
    let mut out = vec![];
    for r in da_peca(m, &v.source).iter() {
        let n = r.dir.iter().map(|x| x * x).sum::<f64>().sqrt();
        if n < 1e-9 {
            continue;
        }
        let dir = r.dir.map(|x| x / n);
        let de_frente: f64 = (0..3).map(|i| dir[i] * ax.toward[i]).sum();
        let a = layout::to_sheet(v, p, ax.project(r.pos));
        let raio = r.maior / 2. * v.scale;
        if de_frente.abs() > 0.999 {
            // boca virada para o outro lado e furo cego: está escondida
            let escondida = de_frente > 0. && !r.passante;
            if escondida && !v.hidden_lines {
                continue;
            }
            // três quartos de volta, abrindo no quadrante de cima à direita
            let arco = (0..=54).map(|i| {
                let t = (95. + 5. * i as f64).to_radians();
                [a[0] + raio * t.cos(), a[1] + raio * t.sin()]
            });
            out.push((arco.collect(), escondida));
        } else if de_frente.abs() < 1e-3 && (corte || v.hidden_lines) {
            let fim = [0, 1, 2].map(|i| r.pos[i] + dir[i] * r.comprimento);
            let b = layout::to_sheet(v, p, ax.project(fim));
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            if l < 1e-6 {
                continue;
            }
            let lado = [-(b[1] - a[1]) / l * raio, (b[0] - a[0]) / l * raio];
            let soma = |q: V2, s: f64| [q[0] + s * lado[0], q[1] + s * lado[1]];
            for s in [1., -1.] {
                out.push((vec![soma(a, s), soma(b, s)], !corte));
            }
            out.push((vec![soma(b, 1.), soma(b, -1.)], !corte));
        }
    }
    out
}
