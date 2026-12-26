// SPDX-License-Identifier: LGPL-2.1-or-later
//! Cordão nos dois lados e em todo o contorno: a partir da face clicada do conjunto 1, acha as outras
//! faces da mesma peça (as vizinhas por aresta, do mesmo comando) sem a pessoa clicar uma a uma.

use super::*;

/// O que a peça do conjunto 1 oferece: a face do outro lado, ou todas as faces em volta.
pub(super) struct Peca<'a> {
    pub corpo: &'a Shape,
    pub owners: &'a [Id],
    /// ponto clicado no conjunto 1 e no conjunto 2
    pub p1: V3,
    pub p2: V3,
    /// faces escolhidas do conjunto 2
    pub q2: &'a [V3],
}

const PERTO: f64 = 0.1;

impl Peca<'_> {
    /// Índices das faces da peça (sem as do conjunto 2 nem as que estão no plano dele).
    fn faces(&self) -> Result<Vec<usize>, String> {
        let k = |e: KernelError| e.0;
        let topo = self.corpo.topology().map_err(k)?;
        let inicio = self.corpo.face_index(self.p1, PERTO).map_err(k)?.ok_or("não achei a peça da face escolhida: clique de novo na face do conjunto 1")?;
        let mut fora = vec![];
        for p in self.q2 {
            fora.extend(self.corpo.face_index(*p, PERTO).map_err(k)?);
        }
        let n2 = self.corpo.surface_near(self.p2).map_err(k)?.1;
        let mut vistas = vec![inicio];
        let mut k_ = 0;
        while k_ < vistas.len() {
            let atual = vistas[k_] as u32;
            k_ += 1;
            for par in &topo.edge_faces {
                let outra = if par[0] == atual { par[1] } else if par[1] == atual { par[0] } else { continue };
                let j = outra as usize;
                if j < topo.faces.len() && !vistas.contains(&j) && !fora.contains(&j) && self.owners.get(j) == self.owners.get(inicio) {
                    vistas.push(j);
                }
            }
        }
        vistas.retain(|j| {
            let f = &topo.faces[*j];
            !(geo3d::dot(f.dir, n2).abs() > 0.999 && geo3d::dot(geo3d::sub(f.point, self.p2), n2).abs() < 1e-3)
        });
        Ok(vistas)
    }

    /// Todas as faces em volta da peça, numa forma só.
    pub fn contorno(&self) -> Result<Shape, String> {
        let mut todas = Shape::empty();
        for j in self.faces()? {
            let s = self.corpo.nth_face(j as u32).map_err(|e| e.0)?;
            todas = if todas.is_null() { s } else { todas.compound(&s) };
        }
        Ok(todas)
    }

    /// A face plana virada para o lado contrário da escolhida, a mais afastada que encosta no
    /// conjunto 2 (numa chapa ou alma, a de trás; num tubo, a parede externa oposta).
    pub fn outro_lado(&self, s2: &Shape) -> Result<Shape, String> {
        let k = |e: KernelError| e.0;
        let topo = self.corpo.topology().map_err(k)?;
        let n1 = self.corpo.surface_near(self.p1).map_err(k)?.1;
        let mut melhor: Option<(f64, Shape)> = None;
        for j in self.faces()? {
            let ponto = topo.faces[j].point;
            let atras = geo3d::dot(geo3d::sub(ponto, self.p1), n1);
            if atras > -1e-3 || melhor.as_ref().is_some_and(|m| atras >= m.0) {
                continue;
            }
            let face = self.corpo.nth_face(j as u32).map_err(k)?;
            if geo3d::dot(face.surface_near(ponto).map_err(k)?.1, n1) < -0.999 && face.section(s2).is_ok_and(|c| !c.is_empty()) {
                melhor = Some((atras, face));
            }
        }
        melhor.map(|m| m.1).ok_or_else(|| "não há face do outro lado encostada no conjunto 2: clique numa face plana da peça que tenha o verso, ou desligue o outro lado".into())
    }
}

/// Dos pedaços da seção, fica só o laço de maior comprimento: num tubo, o contorno de fora (o de
/// dentro não se solda).
pub(super) fn maior_laco(caminhos: Vec<Vec<V3>>) -> Vec<Vec<V3>> {
    let toca = |a: &[V3], b: &[V3]| {
        let pontas = |c: &[V3]| [c.first().copied(), c.last().copied()];
        pontas(a).iter().flatten().any(|p| pontas(b).iter().flatten().any(|q| geo3d::dist(*p, *q) < 1e-3))
    };
    let comprimento = |c: &Vec<V3>| c.windows(2).map(|w| geo3d::dist(w[0], w[1])).sum::<f64>();
    let mut lacos: Vec<Vec<Vec<V3>>> = vec![];
    for c in caminhos.into_iter().filter(|c| c.len() > 1) {
        let mut novo = vec![c];
        let mut resto = vec![];
        for l in lacos {
            if l.iter().any(|a| novo.iter().any(|b| toca(a, b))) {
                novo.extend(l);
            } else {
                resto.push(l);
            }
        }
        resto.push(novo);
        lacos = resto;
    }
    lacos.into_iter().max_by(|a, b| a.iter().map(comprimento).sum::<f64>().total_cmp(&b.iter().map(comprimento).sum::<f64>())).unwrap_or_default()
}
