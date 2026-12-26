// SPDX-License-Identifier: LGPL-2.1-or-later
//! Conferência de todos os pares de membros que se aproximam (num nó de quatro tubos são seis pares,
//! não só os que têm regra de canto entre si): mede o volume que um invade do outro.

use crate::{MemberSolid, StructItem};
use fenkra_core::Id;
use fenkra_kernel::{Bool, Shape, Xform};

type V3 = [f64; 3];

/// Volume (mm³) abaixo do qual o encontro é só o toque das faces.
pub const VOLUME_MINIMO: f64 = 0.5;

#[derive(Clone, Debug, PartialEq)]
pub struct Par {
    /// (comando, trecho) de cada membro
    pub a: (Id, usize),
    pub b: (Id, usize),
    pub nomes: (String, String),
    pub volume: f64,
}

/// O sólido de volta ao referencial da peça.
fn no_mundo(m: &MemberSolid) -> Result<Shape, String> {
    let k = |e: fenkra_kernel::KernelError| e.0;
    let f = &m.frame;
    // colunas da matriz local→mundo = eixos do referencial
    let (x, y, z) = (f.x, f.y(), f.normal);
    let r = [[x[0], y[0], z[0]], [x[1], y[1], z[1]], [x[2], y[2], z[2]]];
    let ang = ((r[0][0] + r[1][1] + r[2][2] - 1.) / 2.).clamp(-1., 1.).acos();
    let girado = if ang.abs() < 1e-12 {
        m.shape.clone()
    } else {
        let eixo = if (std::f64::consts::PI - ang).abs() < 1e-6 {
            let c = (0..3).max_by(|i, j| r[*i][*i].total_cmp(&r[*j][*j])).unwrap_or(0);
            [0, 1, 2].map(|i| r[i][c] + if c == i { 1. } else { 0. })
        } else {
            [r[2][1] - r[1][2], r[0][2] - r[2][0], r[1][0] - r[0][1]]
        };
        let n = eixo.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-12);
        m.shape.transformed(Xform::Rotate([0.; 3], eixo.map(|v| v / n), ang.to_degrees())).map_err(k)?
    };
    girado.transformed(Xform::Translate(f.origin)).map_err(k)
}

fn caixas_se_tocam(a: (V3, V3), b: (V3, V3)) -> bool {
    (0..3).all(|k| a.0[k] <= b.1[k] + 1e-6 && b.0[k] <= a.1[k] + 1e-6)
}

/// Todos os pares que se invadem, do maior volume para o menor.
pub fn conferir(membros: &[MemberSolid]) -> Result<Vec<Par>, String> {
    let mut solidos = vec![];
    for m in membros.iter().filter(|m| m.kind == StructItem::Member) {
        let s = no_mundo(m)?;
        let Some(caixa) = s.bbox() else { continue };
        solidos.push((m, s, caixa));
    }
    let mut pares = vec![];
    for (i, (a, sa, ca)) in solidos.iter().enumerate() {
        for (b, sb, cb) in &solidos[i + 1..] {
            if !caixas_se_tocam(*ca, *cb) {
                continue;
            }
            let comum = sa.boolean(sb, Bool::Common).map_err(|e| format!("{} × {}: {}", a.name, b.name, e.0))?;
            let volume = comum.mass().volume;
            if volume > VOLUME_MINIMO {
                pares.push(Par { a: (a.feature, a.index), b: (b.feature, b.index), nomes: (a.name.clone(), b.name.clone()), volume });
            }
        }
    }
    pares.sort_by(|a, b| b.volume.total_cmp(&a.volume));
    Ok(pares)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StructSignature;
    use fenkra_kernel::Frame;

    /// Quatro barras de 10x10: A e B se invadem em 5 mm (500 mm³), C só encosta em A, D fica longe.
    /// O referencial girado de C prova que a volta ao mundo está certa.
    #[test]
    fn so_o_par_que_invade_aparece() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let membro = |id: u64, origin: V3, x: V3, normal: V3| {
            let shape = Shape::box_tool([0.; 3], [1., 0., 0.], [0., 0., 1.], [10., 10., 100.]).unwrap();
            let signature = StructSignature { kind: StructItem::Member, profile: String::new(), length: 1000, volume: 10_000, bbox: [0; 6], material: String::new() };
            MemberSolid { feature: Id(id), collector: Id(0), index: 0, kind: StructItem::Member, name: format!("{id}"), frame: Frame { origin, x, normal }, shape, signature }
        };
        let z = [0., 0., 1.];
        let x = [1., 0., 0.];
        let membros = [
            membro(1, [0.; 3], x, z),
            membro(2, [0., 0., 95.], x, z),
            // C: deitado ao longo de +X a partir da face x = 10 de A
            membro(3, [10., 0., 60.], [0., 1., 0.], x),
            membro(4, [500., 0., 0.], x, z),
        ];
        let pares = conferir(&membros).unwrap();
        assert_eq!(pares.len(), 1, "{pares:?}");
        assert_eq!((pares[0].a.0, pares[0].b.0), (Id(1), Id(2)));
        assert!((pares[0].volume - 500.).abs() < 1., "{}", pares[0].volume);
    }
}
