// SPDX-License-Identifier: LGPL-2.1-or-later
//! Árvore de caixas para raios, partida pela heurística da área (SAH) em 12 faixas. A árvore da
//! `fenkra-malha` parte pela mediana em precisão dupla, boa para distâncias; para milhões de raios
//! esta, em `f32` e com o filho mais próximo primeiro, é várias vezes mais rápida.

use glam::Vec3;

const FAIXAS: usize = 12;

#[derive(Clone, Copy, Debug)]
struct No {
    lo: Vec3,
    hi: Vec3,
    /// folha: primeiro triângulo; ramo: filho direito (o esquerdo é o seguinte)
    a: u32,
    /// folha: quantos; ramo: 0
    n: u32,
}

#[derive(Debug, Default)]
pub struct Bvh {
    nos: Vec<No>,
    /// triângulos na ordem das folhas: vértice, arestas e índice original
    tris: Vec<(Vec3, Vec3, Vec3, u32)>,
}

#[derive(Clone, Copy)]
struct Caixa(Vec3, Vec3);
impl Caixa {
    const VAZIA: Caixa = Caixa(Vec3::INFINITY, Vec3::NEG_INFINITY);
    fn com(self, p: Vec3) -> Caixa {
        Caixa(self.0.min(p), self.1.max(p))
    }
    fn uniao(self, o: Caixa) -> Caixa {
        Caixa(self.0.min(o.0), self.1.max(o.1))
    }
    fn area(self) -> f32 {
        let d = (self.1 - self.0).max(Vec3::ZERO);
        d.x * d.y + d.y * d.z + d.z * d.x
    }
}

/// Acerto de um raio num triângulo: distância, índice e coordenadas baricêntricas.
#[derive(Clone, Copy, Debug)]
pub struct Acerto {
    pub t: f32,
    pub tri: u32,
    pub u: f32,
    pub v: f32,
}

impl Bvh {
    pub fn nova(pos: &[Vec3], tris: &[[u32; 3]]) -> Bvh {
        let caixas: Vec<Caixa> = tris.iter().map(|t| t.iter().fold(Caixa::VAZIA, |c, i| c.com(pos[*i as usize]))).collect();
        let centros: Vec<Vec3> = caixas.iter().map(|c| (c.0 + c.1) * 0.5).collect();
        let mut ordem: Vec<u32> = (0..tris.len() as u32).collect();
        let mut nos = vec![];
        if !tris.is_empty() {
            construir(&mut nos, &mut ordem, 0, &caixas, &centros);
        }
        let tris = ordem
            .iter()
            .map(|&i| {
                let [a, b, c] = tris[i as usize].map(|k| pos[k as usize]);
                (a, b - a, c - a, i)
            })
            .collect();
        Bvh { nos, tris }
    }

    pub fn caixa(&self) -> (Vec3, Vec3) {
        self.nos.first().map_or((Vec3::ZERO, Vec3::ZERO), |n| (n.lo, n.hi))
    }

    /// Primeiro acerto em `(tmin, tmax)`. `qualquer` devolve assim que achar um (sombra).
    pub fn raio(&self, o: Vec3, d: Vec3, tmin: f32, mut tmax: f32, qualquer: bool) -> Option<Acerto> {
        if self.nos.is_empty() {
            return None;
        }
        let inv = d.recip();
        let entra = |n: &No, tmax: f32| {
            let a = (n.lo - o) * inv;
            let b = (n.hi - o) * inv;
            // direção nula dá NaN na face da caixa: min e max do glam descartam o NaN
            let t0 = a.min(b).max_element().max(tmin);
            let t1 = a.max(b).min_element().min(tmax);
            (t0 <= t1 * 1.0000004).then_some(t0)
        };
        entra(&self.nos[0], tmax)?;
        let mut pilha = [0u32; 64];
        let mut topo = 0;
        let mut atual = 0u32;
        let mut melhor = None;
        loop {
            let n = &self.nos[atual as usize];
            if n.n > 0 {
                for t in &self.tris[n.a as usize..(n.a + n.n) as usize] {
                    // Möller e Trumbore
                    let p = d.cross(t.2);
                    let det = t.1.dot(p);
                    if det.abs() < 1e-12 {
                        continue;
                    }
                    let k = det.recip();
                    let s = o - t.0;
                    let u = s.dot(p) * k;
                    if !(-1e-6..=1.000001).contains(&u) {
                        continue;
                    }
                    let q = s.cross(t.1);
                    let v = d.dot(q) * k;
                    if v < -1e-6 || u + v > 1.000001 {
                        continue;
                    }
                    let dist = t.2.dot(q) * k;
                    if dist > tmin && dist < tmax {
                        tmax = dist;
                        melhor = Some(Acerto { t: dist, tri: t.3, u, v });
                        if qualquer {
                            return melhor;
                        }
                    }
                }
            } else {
                let (e, dr) = (atual + 1, n.a);
                let te = entra(&self.nos[e as usize], tmax);
                let td = entra(&self.nos[dr as usize], tmax);
                match (te, td) {
                    (Some(x), Some(y)) => {
                        let (perto, longe) = if x <= y { (e, dr) } else { (dr, e) };
                        pilha[topo] = longe;
                        topo += 1;
                        atual = perto;
                        continue;
                    }
                    (Some(_), None) => {
                        atual = e;
                        continue;
                    }
                    (None, Some(_)) => {
                        atual = dr;
                        continue;
                    }
                    (None, None) => {}
                }
            }
            if topo == 0 {
                return melhor;
            }
            topo -= 1;
            atual = pilha[topo];
        }
    }
}

fn construir(nos: &mut Vec<No>, ordem: &mut [u32], inicio: u32, caixas: &[Caixa], centros: &[Vec3]) {
    construir_fundo(nos, ordem, inicio, caixas, centros, 0)
}

fn construir_fundo(nos: &mut Vec<No>, ordem: &mut [u32], inicio: u32, caixas: &[Caixa], centros: &[Vec3], nivel: u32) {
    let caixa = ordem.iter().fold(Caixa::VAZIA, |c, &i| c.uniao(caixas[i as usize]));
    let eu = nos.len();
    nos.push(No { lo: caixa.0, hi: caixa.1, a: inicio, n: ordem.len() as u32 });
    // a pilha do percurso tem 64 casas
    if ordem.len() <= 4 || nivel >= 60 {
        return;
    }
    let cc = ordem.iter().fold(Caixa::VAZIA, |c, &i| c.com(centros[i as usize]));
    let d = cc.1 - cc.0;
    let eixo = if d.x >= d.y && d.x >= d.z { 0 } else if d.y >= d.z { 1 } else { 2 };
    if d[eixo] <= 0. {
        return;
    }
    let faixa = |i: u32| (((centros[i as usize][eixo] - cc.0[eixo]) / d[eixo] * FAIXAS as f32) as usize).min(FAIXAS - 1);
    let mut caixa_f = [Caixa::VAZIA; FAIXAS];
    let mut num = [0u32; FAIXAS];
    for &i in ordem.iter() {
        let f = faixa(i);
        caixa_f[f] = caixa_f[f].uniao(caixas[i as usize]);
        num[f] += 1;
    }
    let mut melhor = (f32::INFINITY, 0);
    for corte in 1..FAIXAS {
        let lado = |r: std::ops::Range<usize>| r.fold((Caixa::VAZIA, 0u32), |(c, n), f| (c.uniao(caixa_f[f]), n + num[f]));
        let (e, ne) = lado(0..corte);
        let (dr, nd) = lado(corte..FAIXAS);
        if ne == 0 || nd == 0 {
            continue;
        }
        let custo = e.area() * ne as f32 + dr.area() * nd as f32;
        if custo < melhor.0 {
            melhor = (custo, corte);
        }
    }
    if melhor.1 == 0 {
        return;
    }
    let mut m = 0;
    for k in 0..ordem.len() {
        if faixa(ordem[k]) < melhor.1 {
            ordem.swap(k, m);
            m += 1;
        }
    }
    nos[eu].n = 0;
    let (e, d) = ordem.split_at_mut(m);
    construir_fundo(nos, e, inicio, caixas, centros, nivel + 1);
    nos[eu].a = nos.len() as u32;
    construir_fundo(nos, d, inicio + m as u32, caixas, centros, nivel + 1);
}
