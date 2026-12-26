// SPDX-License-Identifier: LGPL-2.1-or-later
//! Medidas de chapa que dependem da dobra: parede entre o furo e o início da dobra, e largura da aba
//! que sobra depois da dobra (é o que apoia na matriz).
//!
//! As duas saem das faces de dobra (filetes reconhecidos): a distância é medida até os triângulos
//! delas, que encostam na face plana na linha onde a dobra começa.

use super::geo::{self, Malha};
use crate::reconhece::{Encontrada, Tipo};
use fenkra_kernel::{Shape, Topology};

type V3 = [f64; 3];

fn dist(a: V3, b: V3) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

fn dot(a: V3, b: V3) -> f64 {
    (0..3).map(|k| a[k] * b[k]).sum()
}

/// Faces de todas as dobras.
pub fn faces_de_dobra(achadas: &[Encontrada]) -> Vec<usize> {
    achadas.iter().filter(|e| e.tipo == Tipo::Filete).flat_map(|e| e.faces.iter().copied()).collect()
}

fn ate_as_faces(m: &Malha, faces: &[usize], p: V3) -> Option<(f64, V3)> {
    m.tris.iter().filter(|t| faces.contains(&t.face)).map(|t| geo::ponto_no_tri(t, p)).map(|q| (dist(p, q), q)).min_by(|a, b| a.0.total_cmp(&b.0))
}

/// Parede entre a borda do furo e o começo da dobra mais próxima, olhando as duas bocas do furo.
pub fn furo_ate_a_dobra(m: &Malha, dobras: &[usize], furo: &Encontrada) -> Option<(f64, V3)> {
    let fundo = [0, 1, 2].map(|k| furo.boca[k] + furo.direcao[k] * furo.medida2);
    [furo.boca, fundo].iter().filter_map(|p| ate_as_faces(m, dobras, *p)).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(d, q)| ((d - furo.medida / 2.).max(0.), q))
}

/// Para cada face plana vizinha de uma dobra: (largura a partir da dobra, ponto, face). As faces de
/// topo da espessura, viradas ao longo do eixo da dobra, ficam de fora.
pub fn abas(s: &Shape, m: &Malha, achadas: &[Encontrada]) -> Vec<(f64, V3, usize)> {
    let Ok(topo) = s.topology() else { return vec![] };
    let dobras = faces_de_dobra(achadas);
    let mut out: Vec<(f64, V3, usize)> = vec![];
    for e in achadas.iter().filter(|e| e.tipo == Tipo::Filete && e.convexo) {
        for j in vizinhas(&topo, &e.faces) {
            let f = &topo.faces[j];
            if f.kind != 0 || dobras.contains(&j) || dot(f.dir, e.direcao).abs() > 0.1 || out.iter().any(|o| o.2 == j) {
                continue;
            }
            // o ponto da face mais longe de qualquer dobra
            let longe = m.tris.iter().filter(|t| t.face == j).flat_map(|t| t.p).filter_map(|p| ate_as_faces(m, &dobras, p).map(|(d, _)| (d, p))).max_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((d, p)) = longe {
                out.push((d, p, j));
            }
        }
    }
    out
}

fn vizinhas(topo: &Topology, faces: &[usize]) -> Vec<usize> {
    let mut out: Vec<usize> = vec![];
    for par in &topo.edge_faces {
        for (a, b) in [(par[0], par[1]), (par[1], par[0])] {
            let (a, b) = (a as usize, b as usize);
            if faces.contains(&a) && !faces.contains(&b) && b < topo.faces.len() && !out.contains(&b) {
                out.push(b);
            }
        }
    }
    out
}
