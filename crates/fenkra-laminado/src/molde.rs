// SPDX-License-Identifier: LGPL-2.1-or-later
//! A superfície do molde como malha: solda, refino pela curvatura, borda e recorte pelos contornos.

use crate::{add, cross, dot, mistura, mul, norma, sub, unit, P2, V3};
use std::collections::HashMap;

/// Superfície do molde, com a normal para o lado em que as camadas crescem.
#[derive(Clone, Debug, Default)]
pub struct Molde {
    pub pos: Vec<V3>,
    pub tris: Vec<[u32; 3]>,
    /// normal de cada canto de triângulo (a aresta viva tem uma por lado)
    pub nrm: Vec<[V3; 3]>,
    /// lados com um triângulo só, no sentido dele
    pub borda: Vec<[u32; 2]>,
    pub diagonal: f64,
}

/// Contorno desenhado num plano e levado ao molde pela normal do plano. Dentro é onde a contagem de
/// laços é ímpar: um laço dentro do outro é furo.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Contorno {
    pub origem: V3,
    pub x: V3,
    pub y: V3,
    pub lacos: Vec<Vec<P2>>,
}

/// Pedaço convexo de um triângulo do molde. O bit `k` da máscara diz se ele está no contorno `k`.
#[derive(Clone, Debug)]
pub struct Peca {
    pub tri: u32,
    pub pts: Vec<V3>,
    pub mascara: u64,
    pub area: f64,
}

/// Quantos contornos diferentes cabem na máscara.
pub const MAX_CONTORNOS: usize = 64;
/// Ângulo entre normais vizinhas acima do qual o triângulo se divide, em graus.
const ANGULO_REFINO: f64 = 3.;
const MAX_TRIANGULOS: usize = 80_000;

fn area_de(p: &[V3]) -> f64 {
    (1..p.len().saturating_sub(1)).map(|i| norma(cross(sub(p[i], p[0]), sub(p[i + 1], p[0]))) / 2.).sum()
}

/// Junta pontos a menos de `tol`: devolve o índice de cada um e os pontos que ficaram.
pub(crate) fn soldar(pts: &[V3], tol: f64) -> (Vec<u32>, Vec<V3>) {
    let mut grade: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    let (mut ids, mut fica) = (Vec::with_capacity(pts.len()), Vec::<V3>::new());
    for p in pts {
        let c = p.map(|v| (v / tol).floor() as i64);
        let mut achado = None;
        'busca: for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    for &i in grade.get(&[c[0] + dx, c[1] + dy, c[2] + dz]).into_iter().flatten() {
                        if norma(sub(fica[i as usize], *p)) <= tol {
                            achado = Some(i);
                            break 'busca;
                        }
                    }
                }
            }
        }
        ids.push(achado.unwrap_or_else(|| {
            let i = fica.len() as u32;
            fica.push(*p);
            grade.entry(c).or_default().push(i);
            i
        }));
    }
    (ids, fica)
}

impl Molde {
    /// Monta o molde a partir da malha de tela. `nrm` é a normal exata em cada vértice; com ela o refino
    /// põe os pontos novos na curva, e não na corda. `None` sem nenhum triângulo com área.
    pub fn novo(pos: &[V3], nrm: &[V3], tris: &[[u32; 3]], inverter: bool) -> Option<Molde> {
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for t in tris.iter().flatten() {
            for k in 0..3 {
                lo[k] = lo[k].min(pos[*t as usize][k]);
                hi[k] = hi[k].max(pos[*t as usize][k]);
            }
        }
        let diagonal = norma(sub(hi, lo));
        if tris.is_empty() || !diagonal.is_finite() || diagonal <= 0. {
            return None;
        }
        let (id, pontos) = soldar(pos, 1e-5 * diagonal);
        let mut m = Molde { pos: pontos, diagonal, ..Default::default() };
        for t in tris {
            let v = t.map(|i| id[i as usize]);
            if v[0] == v[1] || v[1] == v[2] || v[0] == v[2] {
                continue;
            }
            let p = v.map(|i| m.pos[i as usize]);
            let Some(plana) = unit(cross(sub(p[1], p[0]), sub(p[2], p[0]))) else { continue };
            // a normal do vértice serve pela direção; o sentido é o do triângulo
            let n = t.map(|i| nrm.get(i as usize).and_then(|n| unit(*n)).map_or(plana, |n| if dot(n, plana) < 0. { mul(n, -1.) } else { n }));
            m.tris.push(v);
            m.nrm.push(n);
        }
        m.orientar();
        if inverter {
            (0..m.tris.len()).for_each(|i| m.virar(i));
        }
        m.refinar();
        m.borda = m.lados().into_iter().filter(|(_, v)| v.len() == 1).map(|(_, v)| v[0].1).collect();
        m.borda.sort_unstable();
        (!m.tris.is_empty()).then_some(m)
    }

    fn virar(&mut self, i: usize) {
        self.tris[i].swap(1, 2);
        self.nrm[i].swap(1, 2);
        self.nrm[i] = self.nrm[i].map(|v| mul(v, -1.));
    }

    /// Lado sem sentido → (triângulo, lado no sentido dele).
    #[allow(clippy::type_complexity)]
    fn lados(&self) -> HashMap<[u32; 2], Vec<(u32, [u32; 2])>> {
        let mut h: HashMap<[u32; 2], Vec<(u32, [u32; 2])>> = HashMap::new();
        for (i, t) in self.tris.iter().enumerate() {
            for k in 0..3 {
                let l = [t[k], t[(k + 1) % 3]];
                h.entry([l[0].min(l[1]), l[0].max(l[1])]).or_default().push((i as u32, l));
            }
        }
        h
    }

    /// Põe todos os triângulos ligados no mesmo sentido: faces juntadas podem vir trocadas. Em cada parte
    /// vale o sentido da maioria (por área).
    fn orientar(&mut self) {
        let lados = self.lados();
        let mut vira: Vec<Option<bool>> = vec![None; self.tris.len()];
        for ini in 0..self.tris.len() {
            if vira[ini].is_some() {
                continue;
            }
            vira[ini] = Some(false);
            let (mut fila, mut parte, mut saldo) = (vec![ini], vec![], 0.);
            while let Some(i) = fila.pop() {
                parte.push(i);
                let eu = vira[i] == Some(true);
                let a = area_de(&self.cantos(i));
                saldo += if eu { -a } else { a };
                let t = self.tris[i];
                for k in 0..3 {
                    let l = [t[k], t[(k + 1) % 3]];
                    let v = &lados[&[l[0].min(l[1]), l[0].max(l[1])]];
                    if v.len() != 2 {
                        continue;
                    }
                    for (j, lj) in v {
                        let j = *j as usize;
                        if j != i && vira[j].is_none() {
                            // vizinhos certos percorrem o lado em sentidos opostos
                            vira[j] = Some(eu ^ (*lj == l));
                            fila.push(j);
                        }
                    }
                }
            }
            if saldo < 0. {
                for i in parte {
                    vira[i] = vira[i].map(|v| !v);
                }
            }
        }
        for (i, v) in vira.into_iter().enumerate() {
            if v == Some(true) {
                self.virar(i);
            }
        }
    }

    /// Divide os lados em que a normal vira mais que `ANGULO_REFINO`. O ponto novo sai da curva que passa
    /// pelas duas pontas com as normais delas; no lado de dois triângulos vale a média, e a malha não abre.
    fn refinar(&mut self) {
        let limite = ANGULO_REFINO.to_radians().cos();
        for _ in 0..6 {
            if self.tris.len() * 2 > MAX_TRIANGULOS {
                return;
            }
            let mut meio: HashMap<[u32; 2], (V3, f64)> = HashMap::new();
            for (t, n) in self.tris.iter().zip(&self.nrm) {
                for k in 0..3 {
                    let j = (k + 1) % 3;
                    if dot(n[k], n[j]) < limite {
                        let (a, b) = (self.pos[t[k] as usize], self.pos[t[j] as usize]);
                        let d = sub(b, a);
                        let c = mul(sub(mul(n[j], dot(d, n[j])), mul(n[k], dot(d, n[k]))), 0.125);
                        let e = meio.entry([t[k].min(t[j]), t[k].max(t[j])]).or_insert(([0.; 3], 0.));
                        e.0 = add(e.0, add(mistura(a, b, 0.5), c));
                        e.1 += 1.;
                    }
                }
            }
            if meio.is_empty() {
                return;
            }
            let mut chaves: Vec<([u32; 2], V3)> = meio.into_iter().map(|(k, v)| (k, mul(v.0, 1. / v.1))).collect();
            chaves.sort_by_key(|(k, _)| *k);
            let mut novo: HashMap<[u32; 2], u32> = HashMap::with_capacity(chaves.len());
            for (k, p) in chaves {
                novo.insert(k, self.pos.len() as u32);
                self.pos.push(p);
            }
            let (mut tris, mut nrm) = (vec![], vec![]);
            for (t, n) in self.tris.iter().zip(&self.nrm) {
                let m: [Option<u32>; 3] = std::array::from_fn(|k| {
                    let j = (k + 1) % 3;
                    novo.get(&[t[k].min(t[j]), t[k].max(t[j])]).copied()
                });
                let nm: [V3; 3] = std::array::from_fn(|k| unit(add(n[k], n[(k + 1) % 3])).unwrap_or(n[k]));
                let mut por = |a: (u32, V3), b: (u32, V3), c: (u32, V3)| {
                    tris.push([a.0, b.0, c.0]);
                    nrm.push([a.1, b.1, c.1]);
                };
                let v = |k: usize| (t[k % 3], n[k % 3]);
                let mm = |k: usize| (m[k % 3].unwrap_or(0), nm[k % 3]);
                match m.iter().flatten().count() {
                    0 => por(v(0), v(1), v(2)),
                    1 => {
                        let k = m.iter().position(Option::is_some).unwrap_or(0);
                        por(v(k), mm(k), v(k + 2));
                        por(mm(k), v(k + 1), v(k + 2));
                    }
                    2 => {
                        // `k` é o lado inteiro; o canto oposto a ele vira um triângulo e sobra um quadrilátero
                        let k = m.iter().position(Option::is_none).unwrap_or(0);
                        por(mm(k + 1), v(k + 2), mm(k + 2));
                        por(v(k), v(k + 1), mm(k + 1));
                        por(v(k), mm(k + 1), mm(k + 2));
                    }
                    _ => {
                        (0..3).for_each(|k| por(v(k), mm(k), mm(k + 2)));
                        por(mm(0), mm(1), mm(2));
                    }
                }
            }
            (self.tris, self.nrm) = (tris, nrm);
        }
    }

    pub fn cantos(&self, t: usize) -> [V3; 3] {
        self.tris[t].map(|i| self.pos[i as usize])
    }

    pub fn area(&self) -> f64 {
        (0..self.tris.len()).map(|i| area_de(&self.cantos(i))).sum()
    }

    /// Centro da superfície (média pela área).
    pub fn centro(&self) -> V3 {
        let (mut s, mut a) = ([0.; 3], 0.);
        for i in 0..self.tris.len() {
            let p = self.cantos(i);
            let w = area_de(&p);
            s = add(s, mul(add(add(p[0], p[1]), p[2]), w / 3.));
            a += w;
        }
        mul(s, 1. / a.max(1e-300))
    }

    /// Normal lisa no ponto `p` do triângulo `t`.
    pub fn normal(&self, t: usize, p: V3) -> V3 {
        let w = baricentro(self.cantos(t), p);
        let n = self.nrm[t];
        unit(add(add(mul(n[0], w[0]), mul(n[1], w[1])), mul(n[2], w[2]))).unwrap_or(n[0])
    }

    /// O ponto `q` do triângulo `t` levado à curva. O triângulo é uma corda; a média entre ele e os planos
    /// tangentes nos três cantos acerta a curva até a segunda ordem, e coincide nos lados vizinhos.
    pub fn na_curva(&self, t: usize, q: V3) -> V3 {
        let c = self.cantos(t);
        let w = baricentro(c, q);
        (0..3).fold(q, |s, k| add(s, mul(self.nrm[t][k], 0.5 * w[k] * dot(sub(c[k], q), self.nrm[t][k]))))
    }

    /// Corta a superfície pelos contornos: cada pedaço fica inteiro dentro ou inteiro fora de cada um.
    pub fn recortar(&self, contornos: &[Contorno]) -> Vec<Peca> {
        let caixas: Vec<Option<(P2, P2)>> = contornos.iter().map(Contorno::caixa).collect();
        let eps = 1e-9 * self.diagonal;
        let mut saida = Vec::with_capacity(self.tris.len());
        for t in 0..self.tris.len() {
            let mut v: Vec<(Vec<V3>, u64)> = vec![(self.cantos(t).to_vec(), 0)];
            for (k, c) in contornos.iter().enumerate().take(MAX_CONTORNOS) {
                let Some((lo, hi)) = caixas[k] else { continue };
                let mut novas = vec![];
                for (p, mascara) in v {
                    let uv: Vec<P2> = p.iter().map(|q| c.no_plano(*q)).collect();
                    let fora = (0..2).any(|i| uv.iter().all(|q| q[i] <= lo[i]) || uv.iter().all(|q| q[i] >= hi[i]));
                    if fora {
                        novas.push((p, mascara));
                        continue;
                    }
                    for (q, dentro) in c.dividir(p, eps) {
                        novas.push((q, mascara | u64::from(dentro) << k));
                    }
                }
                v = novas;
            }
            saida.extend(v.into_iter().filter_map(|(pts, mascara)| {
                let area = area_de(&pts);
                (area > 1e-14 * self.diagonal * self.diagonal).then_some(Peca { tri: t as u32, pts, mascara, area })
            }));
        }
        saida
    }

    /// Linhas fechadas em volta da região de um contorno (`None` = a superfície inteira), no espaço.
    pub fn linhas_do_contorno(&self, c: Option<&Contorno>) -> Vec<Vec<V3>> {
        let mut seg: Vec<[V3; 2]> = vec![];
        for b in &self.borda {
            let [p, q] = b.map(|i| self.pos[i as usize]);
            let Some(c) = c else {
                seg.push([p, q]);
                continue;
            };
            let (a2, b2) = (c.no_plano(p), c.no_plano(q));
            let mut cortes = vec![0., 1.];
            for (r, s) in c.trechos() {
                cortes.extend(cruzamento(a2, b2, r, s));
            }
            cortes.sort_by(f64::total_cmp);
            for w in cortes.windows(2) {
                let m = (w[0] + w[1]) / 2.;
                if w[1] - w[0] > 1e-12 && c.contem([a2[0] + (b2[0] - a2[0]) * m, a2[1] + (b2[1] - a2[1]) * m]) {
                    seg.push([mistura(p, q, w[0]), mistura(p, q, w[1])]);
                }
            }
        }
        if let Some(c) = c {
            let trechos: Vec<(P2, P2)> = c.trechos().collect();
            for t in 0..self.tris.len() {
                let p = self.cantos(t);
                let uv = p.map(|q| c.no_plano(q));
                let (lo, hi) = caixa_de(&uv);
                for (a, b) in &trechos {
                    if (0..2).any(|i| a[i].max(b[i]) < lo[i] || a[i].min(b[i]) > hi[i]) {
                        continue;
                    }
                    if let Some((t0, t1)) = trecho_no_triangulo(*a, *b, uv) {
                        let em = |t: f64| {
                            let w = baricentro2(uv, [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
                            add(add(mul(p[0], w[0]), mul(p[1], w[1])), mul(p[2], w[2]))
                        };
                        seg.push([em(t0), em(t1)]);
                    }
                }
            }
        }
        encadear(&seg, 1e-5 * self.diagonal)
    }
}

/// Pesos do ponto nos três cantos.
pub(crate) fn baricentro([a, b, c]: [V3; 3], p: V3) -> [f64; 3] {
    let (u, v, w) = (sub(b, a), sub(c, a), sub(p, a));
    let (uu, uv, vv, wu, wv) = (dot(u, u), dot(u, v), dot(v, v), dot(w, u), dot(w, v));
    let det = uu * vv - uv * uv;
    if det.abs() < 1e-300 {
        return [1., 0., 0.];
    }
    let (s, t) = ((vv * wu - uv * wv) / det, (uu * wv - uv * wu) / det);
    [1. - s - t, s, t]
}

fn baricentro2([a, b, c]: [P2; 3], p: P2) -> [f64; 3] {
    let det = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
    let s = ((p[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (p[1] - a[1])) / det;
    let t = ((b[0] - a[0]) * (p[1] - a[1]) - (p[0] - a[0]) * (b[1] - a[1])) / det;
    [1. - s - t, s, t]
}

fn caixa_de(p: &[P2]) -> (P2, P2) {
    p.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(l, h), q| ([l[0].min(q[0]), l[1].min(q[1])], [h[0].max(q[0]), h[1].max(q[1])]))
}

/// Parâmetro de `ab` onde ele cruza `cd`.
fn cruzamento(a: P2, b: P2, c: P2, d: P2) -> Option<f64> {
    let (u, v, w) = ([b[0] - a[0], b[1] - a[1]], [d[0] - c[0], d[1] - c[1]], [c[0] - a[0], c[1] - a[1]]);
    let det = u[0] * v[1] - u[1] * v[0];
    if det.abs() <= 1e-14 * (u[0].hypot(u[1]) * v[0].hypot(v[1])) {
        return None;
    }
    let t = (w[0] * v[1] - w[1] * v[0]) / det;
    let s = (w[0] * u[1] - w[1] * u[0]) / det;
    ((0. ..=1.).contains(&t) && (-1e-12..=1. + 1e-12).contains(&s)).then_some(t)
}

/// Parte de `ab` dentro do triângulo, em parâmetros. Triângulo visto de lado não tem parte.
fn trecho_no_triangulo(a: P2, b: P2, t: [P2; 3]) -> Option<(f64, f64)> {
    let det = (t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[2][0] - t[0][0]) * (t[1][1] - t[0][1]);
    let lado = (0..3).map(|k| (t[(k + 1) % 3][0] - t[k][0]).hypot(t[(k + 1) % 3][1] - t[k][1])).fold(0., f64::max);
    if det.abs() < 1e-10 * lado * lado {
        return None;
    }
    let (wa, wb) = (baricentro2(t, a), baricentro2(t, b));
    let (mut t0, mut t1) = (0f64, 1f64);
    for k in 0..3 {
        let (x, y) = (wa[k], wb[k]);
        if x < 0. && y < 0. {
            return None;
        }
        if x < 0. {
            t0 = t0.max(x / (x - y));
        } else if y < 0. {
            t1 = t1.min(x / (x - y));
        }
    }
    (t1 - t0 > 1e-12).then_some((t0, t1))
}

/// Junta trechos soltos em linhas pelas pontas. Trecho repetido entra uma vez; linha que não fecha sai aberta.
pub fn encadear(seg: &[[V3; 2]], tol: f64) -> Vec<Vec<V3>> {
    let pts: Vec<V3> = seg.iter().flatten().copied().collect();
    let (id, pos) = soldar(&pts, tol);
    let mut vistos = std::collections::HashSet::new();
    let mut lados: Vec<[u32; 2]> = vec![];
    for s in id.chunks_exact(2) {
        if s[0] != s[1] && vistos.insert([s[0].min(s[1]), s[0].max(s[1])]) {
            lados.push([s[0], s[1]]);
        }
    }
    let mut viz: Vec<Vec<usize>> = vec![vec![]; pos.len()];
    for (i, l) in lados.iter().enumerate() {
        l.iter().for_each(|v| viz[*v as usize].push(i));
    }
    let mut usado = vec![false; lados.len()];
    let mut saida = vec![];
    // as linhas abertas começam pelas pontas
    let solta = |v: u32| viz[v as usize].len() == 1;
    let mut ordem: Vec<usize> = (0..lados.len()).collect();
    ordem.sort_by_key(|i| !lados[*i].iter().any(|v| solta(*v)));
    for i in ordem {
        if usado[i] {
            continue;
        }
        let [a, b] = lados[i];
        let (ini, mut agora) = if solta(b) { (b, a) } else { (a, b) };
        usado[i] = true;
        let mut l = vec![pos[ini as usize], pos[agora as usize]];
        while agora != ini {
            let Some(&j) = viz[agora as usize].iter().find(|j| !usado[**j]) else { break };
            usado[j] = true;
            agora = if lados[j][0] == agora { lados[j][1] } else { lados[j][0] };
            l.push(pos[agora as usize]);
        }
        saida.push(l);
    }
    saida
}

/// A linha volta ao começo.
pub fn fechada(l: &[V3]) -> bool {
    l.len() > 3 && l.first() == l.last()
}

impl Contorno {
    pub fn no_plano(&self, p: V3) -> P2 {
        let d = sub(p, self.origem);
        [dot(d, self.x), dot(d, self.y)]
    }

    fn trechos(&self) -> impl Iterator<Item = (P2, P2)> + '_ {
        self.lacos.iter().flat_map(|l| (0..l.len()).map(move |i| (l[i], l[(i + 1) % l.len()]))).filter(|(a, b)| a != b)
    }

    fn caixa(&self) -> Option<(P2, P2)> {
        let v: Vec<P2> = self.lacos.iter().flatten().copied().collect();
        (!v.is_empty()).then(|| caixa_de(&v))
    }

    /// Dentro pela contagem de cruzamentos.
    pub fn contem(&self, p: P2) -> bool {
        self.trechos().filter(|(a, b)| (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]).count() % 2 == 1
    }

    /// Divide um polígono convexo pelas linhas do contorno que passam por ele e diz o que ficou dentro.
    fn dividir(&self, p: Vec<V3>, eps: f64) -> Vec<(Vec<V3>, bool)> {
        let mut partes = vec![p];
        for (a, b) in self.trechos() {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l = dx.hypot(dy);
            if l < eps {
                continue;
            }
            let mut novas = Vec::with_capacity(partes.len() + 1);
            for q in partes {
                let uv: Vec<P2> = q.iter().map(|x| self.no_plano(*x)).collect();
                // distância com sinal à reta, e a posição ao longo do trecho
                let d: Vec<f64> = uv.iter().map(|x| ((x[1] - a[1]) * dx - (x[0] - a[0]) * dy) / l).collect();
                let ao_longo = |x: P2| ((x[0] - a[0]) * dx + (x[1] - a[1]) * dy) / l;
                let (mn, mx) = d.iter().fold((f64::MAX, f64::MIN), |(m, n), v| (m.min(*v), n.max(*v)));
                if mn >= -eps || mx <= eps {
                    novas.push(q);
                    continue;
                }
                let (mut esq, mut dir, mut corte) = (vec![], vec![], vec![]);
                for i in 0..q.len() {
                    let j = (i + 1) % q.len();
                    if d[i] >= 0. {
                        esq.push(q[i]);
                    }
                    if d[i] <= 0. {
                        dir.push(q[i]);
                    }
                    if d[i] == 0. {
                        corte.push(ao_longo(uv[i]));
                    }
                    if d[i] * d[j] < 0. {
                        let t = d[i] / (d[i] - d[j]);
                        let x = mistura(q[i], q[j], t);
                        esq.push(x);
                        dir.push(x);
                        corte.push(ao_longo([uv[i][0] + (uv[j][0] - uv[i][0]) * t, uv[i][1] + (uv[j][1] - uv[i][1]) * t]));
                    }
                }
                // a reta corta, mas o trecho passa longe: não precisa dividir
                let (c0, c1) = corte.iter().fold((f64::MAX, f64::MIN), |(m, n), v| (m.min(*v), n.max(*v)));
                if c1 <= eps || c0 >= l - eps || esq.len() < 3 || dir.len() < 3 {
                    novas.push(q);
                } else {
                    novas.push(esq);
                    novas.push(dir);
                }
            }
            partes = novas;
        }
        partes
            .into_iter()
            .map(|q| {
                let c = self.no_plano(mul(q.iter().fold([0.; 3], |s, x| add(s, *x)), 1. / q.len() as f64));
                let dentro = self.contem(c);
                (q, dentro)
            })
            .collect()
    }
}

#[cfg(test)]
pub(crate) mod testes {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI};

    /// Malha de `n` por `m` quadrados de uma superfície dada por ponto e normal em (0..1, 0..1).
    pub fn malha(n: usize, m: usize, f: impl Fn(f64, f64) -> (V3, V3)) -> (Vec<V3>, Vec<V3>, Vec<[u32; 3]>) {
        let (mut p, mut q, mut t) = (vec![], vec![], vec![]);
        for j in 0..=m {
            for i in 0..=n {
                let (a, b) = f(i as f64 / n as f64, j as f64 / m as f64);
                p.push(a);
                q.push(b);
            }
        }
        let id = |i: usize, j: usize| (j * (n + 1) + i) as u32;
        for j in 0..m {
            for i in 0..n {
                t.push([id(i, j), id(i + 1, j), id(i + 1, j + 1)]);
                t.push([id(i, j), id(i + 1, j + 1), id(i, j + 1)]);
            }
        }
        (p, q, t)
    }
    pub fn plano(a: f64, b: f64) -> Molde {
        let (p, n, t) = malha(4, 3, |u, v| ([u * a, v * b, 0.], [0., 0., 1.]));
        Molde::novo(&p, &n, &t, false).unwrap()
    }
    /// Setor de cilindro de eixo X: raio, comprimento e abertura, com a normal para fora.
    pub fn cilindro(r: f64, l: f64, abre: f64, n: usize) -> Molde {
        // o parâmetro anda ao contrário para o triângulo sair virado para fora
        let (p, q, t) = malha(1, n, |u, v| {
            let a = (0.5 - v) * abre;
            ([u * l, r * a.sin(), r * a.cos()], [0., a.sin(), a.cos()])
        });
        let t: Vec<_> = t.into_iter().map(|[a, b, c]| [a, c, b]).collect();
        Molde::novo(&p, &q, &t, false).unwrap()
    }
    pub fn retangulo(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P2> {
        vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
    }
    pub fn no_xy(lacos: Vec<Vec<P2>>) -> Contorno {
        Contorno { origem: [0., 0., 50.], x: [1., 0., 0.], y: [0., 1., 0.], lacos }
    }

    /// Malha grossa, de 18 em 18 graus: o refino pela normal leva a área à do cilindro exato,
    /// 100·(π/2)·200 = 31415,93 mm², com menos de 0,02 % de erro (a malha de entrada erra 0,41 %). O meio de um
    /// trecho de 18° fica a 100·(1 − cos 9° − ½·sen² 9°·cos 9°) = 0,0228 mm do raio; na corda seriam 1,23 mm.
    #[test]
    fn refino_pela_normal_devolve_a_curva() {
        let m = cilindro(100., 200., FRAC_PI_2, 5);
        assert!((m.area() / 31_415.927 - 1.).abs() < 2e-4, "{}", m.area());
        assert!(m.pos.iter().all(|p| (p[1].hypot(p[2]) - 100.).abs() < 0.0235));
        assert_eq!(m.linhas_do_contorno(None).len(), 1);
        for i in 0..m.tris.len() {
            let c = m.cantos(i);
            assert!(m.normal(i, c[0])[2] > 0. && cross(sub(c[1], c[0]), sub(c[2], c[0]))[2] > 0.);
        }
    }

    #[test]
    fn triangulos_trocados_ficam_no_mesmo_sentido_e_inverter_vira_tudo() {
        let (p, n, mut t) = malha(6, 6, |u, v| ([u * 10., v * 10., 0.], [0., 0., 1.]));
        for i in (0..t.len()).step_by(5) {
            t[i].swap(0, 1);
        }
        for inverter in [false, true] {
            let m = Molde::novo(&p, &n, &t, inverter).unwrap();
            let s = if inverter { -1. } else { 1. };
            for i in 0..m.tris.len() {
                let c = m.cantos(i);
                assert!(cross(sub(c[1], c[0]), sub(c[2], c[0]))[2] * s > 0. && m.nrm[i][0][2] * s > 0.);
            }
            assert_eq!(m.borda.len(), 24);
        }
        assert!(Molde::novo(&p, &n, &[], false).is_none());
    }

    /// Placa 100×60 com contorno em L (não convexo) e um furo quadrado, desenhado fora da malha.
    /// L = 60·40 − 30·20 = 1800; furo 10·10 = 100; sobra 1700 mm².
    #[test]
    fn recorte_nao_convexo_com_furo_tem_a_area_da_conta() {
        let m = plano(100., 60.);
        let l = vec![[10., 10.], [70., 10.], [70., 30.], [40., 30.], [40., 50.], [10., 50.]];
        let c = no_xy(vec![l, retangulo(15., 15., 25., 25.)]);
        let p = m.recortar(std::slice::from_ref(&c));
        let dentro: f64 = p.iter().filter(|x| x.mascara == 1).map(|x| x.area).sum();
        let total: f64 = p.iter().map(|x| x.area).sum();
        assert!((dentro - 1700.).abs() < 1e-6, "{dentro}");
        assert!((total - 6000.).abs() < 1e-6, "{total}");
        let linhas = m.linhas_do_contorno(Some(&c));
        assert_eq!(linhas.len(), 2);
        assert!(linhas.iter().all(|l| fechada(l)));
        let per: f64 = linhas.iter().flat_map(|l| l.windows(2)).map(|w| norma(sub(w[1], w[0]))).sum();
        // L: 60 + 20 + 30 + 20 + 30 + 40 = 200; furo: 40
        assert!((per - 240.).abs() < 1e-6, "{per}");
    }

    /// O contorno que passa da borda para na borda da peça: 100×60 com um retângulo de x 80 a 150.
    #[test]
    fn contorno_que_sai_do_molde_para_na_borda() {
        let m = plano(100., 60.);
        let c = no_xy(vec![retangulo(80., -10., 150., 30.)]);
        let dentro: f64 = m.recortar(std::slice::from_ref(&c)).iter().filter(|x| x.mascara == 1).map(|x| x.area).sum();
        assert!((dentro - 600.).abs() < 1e-6, "{dentro}");
        let l = m.linhas_do_contorno(Some(&c));
        assert_eq!(l.len(), 1);
        assert!(fechada(&l[0]));
        let per: f64 = l[0].windows(2).map(|w| norma(sub(w[1], w[0]))).sum();
        assert!((per - 100.).abs() < 1e-6, "{per}");
    }

    /// Retângulo de 80 em X por 2·100·sen(30°) = 100 em Y projetado no cilindro de raio 100: em cima dele
    /// vira 80 × (100·π/3) = 8377,58 mm².
    #[test]
    fn contorno_projetado_no_cilindro() {
        let m = cilindro(100., 200., PI * 0.8, 24);
        let c = no_xy(vec![retangulo(60., -50., 140., 50.)]);
        let dentro: f64 = m.recortar(std::slice::from_ref(&c)).iter().filter(|x| x.mascara == 1).map(|x| x.area).sum();
        assert!((dentro / 8377.58 - 1.).abs() < 5e-4, "{dentro}");
        let l = m.linhas_do_contorno(Some(&c));
        assert_eq!(l.len(), 1);
        assert!(fechada(&l[0]));
    }

    /// Dois contornos que se cruzam: quatro combinações, e a soma volta à placa inteira.
    #[test]
    fn mascara_separa_as_combinacoes() {
        let m = plano(100., 60.);
        let p = m.recortar(&[no_xy(vec![retangulo(10., 10., 50., 40.)]), no_xy(vec![retangulo(30., 20., 80., 50.)])]);
        let a = |k: u64| p.iter().filter(|x| x.mascara == k).map(|x| x.area).sum::<f64>();
        // cruzamento 20×20 = 400; só o primeiro 1200 − 400; só o segundo 1500 − 400
        for (k, v) in [(3, 400.), (1, 800.), (2, 1100.), (0, 3700.)] {
            assert!((a(k) - v).abs() < 1e-6, "{k}: {}", a(k));
        }
    }
}
