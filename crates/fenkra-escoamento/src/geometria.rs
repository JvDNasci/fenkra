// SPDX-License-Identifier: LGPL-2.1-or-later
//! Da superfície da peça à grade: dentro ou fora, bocas de um duto, área de frente e medidas da seção.

use crate::nucleo::no_plano;

pub type V3 = [f64; 3];

/// Superfície fechada da peça, em mm.
#[derive(Clone, Debug, Default)]
pub struct Superficie {
    pub pos: Vec<V3>,
    pub tri: Vec<[u32; 3]>,
}

impl Superficie {
    pub fn caixa(&self) -> Option<(V3, V3)> {
        let mut v = self.tri.iter().flatten().map(|i| self.pos[*i as usize]);
        let p = v.next()?;
        Some(v.fold((p, p), |(a, b), q| (std::array::from_fn(|k| a[k].min(q[k])), std::array::from_fn(|k| b[k].max(q[k])))))
    }

    /// As áreas orientadas de uma superfície fechada se anulam.
    pub fn fechada(&self) -> bool {
        let (mut s, mut t) = ([0.; 3], 0.);
        for q in &self.tri {
            let [a, b, c] = q.map(|i| self.pos[i as usize]);
            let (u, v): (V3, V3) = (std::array::from_fn(|k| b[k] - a[k]), std::array::from_fn(|k| c[k] - a[k]));
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            (0..3).for_each(|k| s[k] += n[k]);
            t += norma(n);
        }
        t > 0. && norma(s) < 1e-4 * t
    }

    /// Cruzamentos das retas paralelas a `eixo` com a superfície, uma reta por ponto do plano:
    /// posição no eixo e sentido (entrando ou saindo).
    ///
    /// As retas saem deslocadas de uma fração minúscula do passo, para não passarem em cima de aresta.
    fn cruzamentos(&self, eixo: usize, origem: [f64; 2], passo: f64, n: [usize; 2]) -> Vec<Vec<(f64, i8)>> {
        let (a, b) = ((eixo + 1) % 3, (eixo + 2) % 3);
        let o = [origem[0] + passo * 1.234_567e-5, origem[1] + passo * 2.718_281e-5];
        let mut r = vec![vec![]; n[0] * n[1]];
        for t in &self.tri {
            let p = t.map(|i| self.pos[i as usize]);
            let q = p.map(|v| [v[a], v[b]]);
            let area = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[2][0] - q[0][0]) * (q[1][1] - q[0][1]);
            if area.abs() < 1e-14 * passo * passo {
                continue;
            }
            let faixa = |k: usize| {
                let v = [q[0][k], q[1][k], q[2][k]];
                let (lo, hi) = (v[0].min(v[1]).min(v[2]), v[0].max(v[1]).max(v[2]));
                (((lo - o[k]) / passo).ceil().max(0.) as usize, (((hi - o[k]) / passo).floor() + 1.).clamp(0., n[k] as f64) as usize)
            };
            let (fi, fj) = (faixa(0), faixa(1));
            for j in fj.0..fj.1 {
                for i in fi.0..fi.1 {
                    let x = [o[0] + i as f64 * passo, o[1] + j as f64 * passo];
                    let lado = |m: usize, k: usize| (q[k][0] - q[m][0]) * (x[1] - q[m][1]) - (q[k][1] - q[m][1]) * (x[0] - q[m][0]);
                    let w = [lado(1, 2) / area, lado(2, 0) / area, lado(0, 1) / area];
                    if w.iter().all(|v| *v >= 0.) {
                        r[i + j * n[0]].push(((0..3).map(|k| w[k] * p[k][eixo]).sum(), if area > 0. { 1 } else { -1 }));
                    }
                }
            }
        }
        r
    }

    /// Diz, para cada centro de célula, se está no material. `None` quando a superfície tem buraco.
    pub fn material(&self, origem: V3, passo: f64, dims: [usize; 3]) -> Option<Vec<bool>> {
        // as retas seguem o eixo X: os cruzamentos ficam em Y (primeiro) e Z
        let centro = |k: usize| origem[k] + 0.5 * passo;
        let mut r = vec![false; dims[0] * dims[1] * dims[2]];
        for (i, mut v) in self.cruzamentos(0, [centro(1), centro(2)], passo, [dims[1], dims[2]]).into_iter().enumerate() {
            v.sort_by(|x, y| x.0.total_cmp(&y.0));
            if v.iter().map(|x| x.1 as i32).sum::<i32>() != 0 {
                return None;
            }
            let (mut volta, mut k) = (0i32, 0);
            for x in 0..dims[0] {
                let c = centro(0) + x as f64 * passo;
                while k < v.len() && v[k].0 < c {
                    volta += v[k].1 as i32;
                    k += 1;
                }
                r[i * dims[0] + x] = volta != 0;
            }
        }
        Some(r)
    }

    /// Corte da superfície pelo plano `eixo` = `w`: meio e comprimento de cada pedaço.
    fn contorno(&self, eixo: usize, w: f64) -> Vec<(V3, f64)> {
        self.tri
            .iter()
            .filter_map(|t| {
                let p = t.map(|i| self.pos[i as usize]);
                let mut q = (0..3).map(|k| (p[k], p[(k + 1) % 3])).filter(|(a, b)| (a[eixo] < w) != (b[eixo] < w)).map(|(a, b)| {
                    let f = (w - a[eixo]) / (b[eixo] - a[eixo]);
                    std::array::from_fn::<f64, 3, _>(|k| a[k] + f * (b[k] - a[k]))
                });
                let (a, b) = (q.next()?, q.next()?);
                Some((std::array::from_fn(|k| (a[k] + b[k]) / 2.), norma(std::array::from_fn(|k| a[k] - b[k]))))
            })
            .collect()
    }

    /// Área da sombra da peça num plano perpendicular a `eixo`, em mm².
    pub fn frente(&self, eixo: usize) -> f64 {
        let Some((lo, hi)) = self.caixa() else { return 0. };
        let (a, b) = ((eixo + 1) % 3, (eixo + 2) % 3);
        let passo = (hi[a] - lo[a]).max(hi[b] - lo[b]) / 600.;
        if passo <= 0. {
            return 0.;
        }
        let n = [a, b].map(|k| ((hi[k] - lo[k]) / passo).ceil().max(1.) as usize);
        let o = [a, b].map(|k| lo[k] + 0.5 * passo);
        self.cruzamentos(eixo, o, passo, n).iter().filter(|v| !v.is_empty()).count() as f64 * passo * passo
    }
}

pub fn norma(v: V3) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

/// Abertura de um duto num dos lados da caixa da peça.
#[derive(Clone, Debug)]
pub struct Abertura {
    /// 0 a 5: −X, +X, −Y, +Y, −Z, +Z
    pub lado: usize,
    /// centro, em mm
    pub centro: V3,
    /// mm², medida mais fina que a grade
    pub area: f64,
    /// quatro vezes a área pelo perímetro, em mm: num tubo, é o diâmetro
    pub diametro: f64,
    /// posições no plano (ver [`no_plano`])
    pub celulas: Vec<u32>,
}

/// Grupos de casas vizinhas verdadeiras num plano `na` × `nb`.
fn grupos(livre: &[bool], na: usize, nb: usize) -> Vec<Vec<u32>> {
    let mut visto = vec![false; livre.len()];
    let mut r = vec![];
    for i in 0..livre.len() {
        if visto[i] || !livre[i] {
            continue;
        }
        let (mut g, mut k) = (vec![i as u32], 0);
        visto[i] = true;
        while k < g.len() {
            let (a, b) = (g[k] as usize % na, g[k] as usize / na);
            k += 1;
            for (x, y) in [(a.wrapping_sub(1), b), (a + 1, b), (a, b.wrapping_sub(1)), (a, b + 1)] {
                if x < na && y < nb && livre[x + y * na] && !visto[x + y * na] {
                    visto[x + y * na] = true;
                    g.push((x + y * na) as u32);
                }
            }
        }
        r.push(g);
    }
    r
}

/// Acha as aberturas nos seis lados: áreas vazias cercadas de material, sem tocar a borda do lado.
pub fn aberturas(s: &Superficie, material: &[bool], origem: V3, passo: f64, dims: [usize; 3]) -> Vec<Abertura> {
    let mut r = vec![];
    for lado in 0..6 {
        let e = lado / 2;
        let (a, b) = ((e + 1) % 3, (e + 2) % 3);
        let (na, nb) = (dims[a], dims[b]);
        let mut livre = vec![false; na * nb];
        for j in 0..nb {
            for i in 0..na {
                let mut p = [0; 3];
                p[e] = if lado % 2 == 0 { 0 } else { dims[e] - 1 };
                (p[a], p[b]) = (i, j);
                livre[no_plano(dims, e, p)] = !material[p[0] + dims[0] * (p[1] + dims[1] * p[2])];
            }
        }
        let boas: Vec<Vec<u32>> = grupos(&livre, na, nb)
            .into_iter()
            .filter(|g| g.len() >= 9 && g.iter().all(|i| { let (x, y) = (*i as usize % na, *i as usize / na); x > 0 && y > 0 && x + 1 < na && y + 1 < nb }))
            .collect();
        if boas.is_empty() {
            continue;
        }
        // área de verdade: quatro por quatro pontos em cada casa, no plano que passa pelo meio da célula
        const F: usize = 4;
        let fino = passo / F as f64;
        let w = origem[e] + passo * if lado % 2 == 0 { 0.5 } else { dims[e] as f64 - 0.5 };
        let retas = s.cruzamentos(e, [origem[a] + 0.5 * fino, origem[b] + 0.5 * fino], fino, [na * F, nb * F]);
        let vazio = |i: usize, j: usize| retas[i + j * na * F].iter().filter(|x| x.0 < w).map(|x| x.1 as i32).sum::<i32>() == 0;
        let cortes = s.contorno(e, w);
        for g in boas {
            let t: std::collections::HashSet<u32> = g.iter().copied().collect();
            let mut perto: std::collections::HashSet<u32> = t.clone();
            for i in &g {
                for d in [-1i64, 1] {
                    for k in -1i64..=1 {
                        perto.insert((*i as i64 + d + k * na as i64) as u32);
                    }
                }
                perto.extend([i - na as u32, i + na as u32]);
            }
            let finos: usize = perto.iter().map(|i| { let (x, y) = (*i as usize % na, *i as usize / na); (0..F * F).filter(|k| vazio(x * F + k % F, y * F + k / F)).count() }).sum();
            let mut c = [0.; 3];
            for i in &g {
                c[a] += (*i as usize % na) as f64 + 0.5;
                c[b] += (*i as usize / na) as f64 + 0.5;
            }
            let mut centro: V3 = std::array::from_fn(|k| origem[k] + c[k] / g.len() as f64 * passo);
            centro[e] = if lado % 2 == 0 { origem[e] } else { origem[e] + dims[e] as f64 * passo };
            let area = finos as f64 * fino * fino;
            // o contorno passa pelas casas do vão ou por uma vizinha
            let per: f64 = cortes
                .iter()
                .filter(|(m, _)| {
                    let (x, y) = ((m[a] - origem[a]) / passo, (m[b] - origem[b]) / passo);
                    x >= 0. && y >= 0. && (x as usize) < na && (y as usize) < nb && perto.contains(&((x as usize + y as usize * na) as u32))
                })
                .map(|(_, l)| l)
                .sum();
            r.push(Abertura { lado, centro, area, diametro: 4. * area / per, celulas: g });
        }
    }
    r
}

/// Perfil do fluido já desenvolvido numa seção qualquer (o de um duto comprido antes da peça): resolve
/// ∇²u = −1 com u = 0 na parede e devolve com média 1.
pub fn perfil(celulas: &[u32], na: usize) -> Vec<f64> {
    let pos: std::collections::HashMap<u32, usize> = celulas.iter().enumerate().map(|(k, i)| (*i, k)).collect();
    let viz: Vec<[Option<usize>; 4]> = celulas.iter().map(|i| [i.wrapping_sub(1), i + 1, i.wrapping_sub(na as u32), i + na as u32].map(|j| pos.get(&j).copied())).collect();
    // parede no meio do caminho: o vizinho de lá vale menos o daqui
    let aplica = |x: &[f64]| -> Vec<f64> { viz.iter().zip(x).map(|(v, x0)| v.iter().map(|j| j.map_or(2. * x0, |j| x0 - x[j])).sum()).collect() };
    let ponto = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
    let n = celulas.len();
    let (mut x, mut r) = (vec![0.; n], vec![1.; n]);
    let (mut p, mut rr) = (r.clone(), n as f64);
    for _ in 0..4 * n {
        if rr < 1e-16 * n as f64 {
            break;
        }
        let ap = aplica(&p);
        let k = rr / ponto(&p, &ap);
        for i in 0..n {
            x[i] += k * p[i];
            r[i] -= k * ap[i];
        }
        let novo = ponto(&r, &r);
        (0..n).for_each(|i| p[i] = r[i] + novo / rr * p[i]);
        rr = novo;
    }
    let media = x.iter().sum::<f64>() / n as f64;
    x.iter().map(|v| v / media).collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Entre placas u/média = 1,5·(1 − y²); no tubo o pico é o dobro da média.
    #[test]
    fn perfil_desenvolvido_tem_o_pico_da_teoria() {
        let na = 44;
        let roda: Vec<u32> = (0..na * na).filter(|i| ((i % na) as f64 - 21.5).hypot((i / na) as f64 - 21.5) < 20.).map(|i| i as u32).collect();
        let pico = perfil(&roda, na).into_iter().fold(0., f64::max);
        assert!((pico - 2.).abs() < 0.03, "{pico}");
    }
}
