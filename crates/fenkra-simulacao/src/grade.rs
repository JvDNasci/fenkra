// SPDX-License-Identifier: LGPL-2.1-or-later
//! Grade de cálculo sobre a peça: escolhe a orientação e as linhas pelas faces planas, corta a
//! superfície pelas linhas e mede quanto material há em cada célula.
//!
//! A malha não precisa seguir a superfície: célula cheia vira elemento comum, e célula cortada integra
//! só a parte com material (método das células finitas). Por isso qualquer malha fechada serve, sem
//! gerador de tetraedros que possa falhar. As linhas da grade coincidem com as faces planas grandes, e
//! uma barra ou placa sai com elementos inteiros mesmo girada no espaço.

use crate::elemento::{G2, G3};
use crate::{ErroSim, MalhaFechada};
use std::collections::HashMap;

pub type V3 = [f64; 3];

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cruz(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn norma(a: V3) -> f64 {
    dot(a, a).sqrt()
}
fn unit(a: V3) -> V3 {
    let n = norma(a).max(1e-300);
    a.map(|v| v / n)
}
/// Normal com comprimento igual à área do triângulo.
pub fn area_vet(p: &[V3; 3]) -> V3 {
    cruz(sub(p[1], p[0]), sub(p[2], p[0])).map(|v| v * 0.5)
}

/// Rotação: linhas são os eixos da grade no espaço da peça.
#[derive(Clone, Copy, Debug)]
pub struct Rot(pub [V3; 3]);

impl Rot {
    pub fn ida(&self, p: V3) -> V3 {
        [dot(self.0[0], p), dot(self.0[1], p), dot(self.0[2], p)]
    }
    pub fn volta(&self, p: V3) -> V3 {
        let r = &self.0;
        [0, 1, 2].map(|k| r[0][k] * p[0] + r[1][k] * p[1] + r[2][k] * p[2])
    }
}

/// Eixos da grade: a direção com mais área plana, e a perpendicular com mais área.
pub fn orientacao(m: &MalhaFechada) -> Rot {
    let mut grupos: HashMap<[i32; 3], (V3, f64)> = HashMap::new();
    let mut total = 0.;
    for t in 0..m.tri.len() {
        let mut a = area_vet(&m.pontos(t));
        let ar = norma(a);
        total += ar;
        if ar < 1e-12 {
            continue;
        }
        // n e -n são a mesma direção
        let k = (0..3).max_by(|i, j| a[*i].abs().total_cmp(&(a[*j].abs() * (1. + 1e-9)))).unwrap_or(0);
        if a[k] < 0. {
            a = a.map(|v| -v);
        }
        let chave = a.map(|v| (v / ar * 1e3).round() as i32);
        let g = grupos.entry(chave).or_insert(([0.; 3], 0.));
        g.0 = [g.0[0] + a[0], g.0[1] + a[1], g.0[2] + a[2]];
        g.1 += ar;
    }
    let mut v: Vec<(V3, f64, [i32; 3])> = grupos.into_iter().map(|(k, (n, a))| (unit(n), a, k)).collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.2.cmp(&b.2)));
    let eixo = |k: usize| {
        let mut e = [0.; 3];
        e[k] = 1.;
        e
    };
    // direção quase igual a um eixo global fica no eixo, para não girar por ruído da malha
    let limpa = |n: V3| (0..3).map(eixo).find(|e| dot(*e, n).abs() > 1. - 1e-9).unwrap_or(n);
    let Some(a) = v.first().filter(|x| x.1 > 0.05 * total).map(|x| limpa(x.0)) else {
        return Rot([eixo(0), eixo(1), eixo(2)]);
    };
    let b = v.iter().filter(|x| dot(x.0, a).abs() < 1e-3 && x.1 > 0.02 * total).map(|x| limpa(x.0)).next();
    let b = b.unwrap_or_else(|| (0..3).map(eixo).min_by(|p, q| dot(*p, a).abs().total_cmp(&dot(*q, a).abs())).unwrap_or(eixo(0)));
    let b = unit(sub(b, a.map(|v| v * dot(a, b))));
    let c = cruz(a, b);
    // ordem que deixa cada eixo perto do global, só por estabilidade
    let mut livres = vec![a, b, c];
    let mut r = [[0.; 3]; 3];
    for (k, ri) in r.iter_mut().enumerate() {
        let i = (0..livres.len()).max_by(|i, j| livres[*i][k].abs().total_cmp(&livres[*j][k].abs())).unwrap_or(0);
        let e = livres.remove(i);
        *ri = if e[k] < 0. { e.map(|v| -v) } else { e };
    }
    if dot(cruz(r[0], r[1]), r[2]) < 0. {
        r[2] = r[2].map(|v| -v);
    }
    Rot(r)
}

/// Pedaço de triângulo dentro de uma célula (no espaço da grade).
#[derive(Clone, Debug)]
pub struct Peca {
    pub tri: u32,
    pub celula: usize,
    pub pts: Vec<V3>,
    /// todo o pedaço está sobre uma parede da célula: não corta o material
    pub na_parede: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Celula {
    Fora,
    Cheia,
    /// índice em `Grade::cortadas`
    Cortada(u32),
}

pub struct Cortada {
    pub pontos: Vec<(V3, f64)>,
    pub fracao: f64,
}

pub struct Grade {
    pub rot: Rot,
    pub linhas: [Vec<f64>; 3],
    /// vértices da peça no espaço da grade, já encostados nas linhas
    pub pos: Vec<V3>,
    pub pecas: Vec<Peca>,
    pub celulas: Vec<Celula>,
    pub cortadas: Vec<Cortada>,
    pub volume_malha: f64,
    pub volume_grade: f64,
}

/// Maior grade aceita (células, contando as vazias).
const MAX_CELULAS: usize = 6_000_000;

/// Trecho de um eixo onde a grade fica mais fina: começo, fim e lado.
type Trecho = (f64, f64, f64);

/// Face curva côncava: raio menor, caixa e quanto as normais chegam a cada eixo.
#[derive(Clone, Copy)]
struct Curva {
    raio: f64,
    lo: V3,
    hi: V3,
    nmax: V3,
}

/// Dobra a partir da qual a aresta côncava entre duas faces é canto vivo, e não emenda de arredondamento.
const CANTO_VIVO: f64 = 0.5;

/// Faces curvas côncavas (furos e cantos arredondados por dentro) e se há canto vivo por dentro.
fn concavas(pos: &[V3], m: &MalhaFechada) -> (HashMap<u32, Curva>, bool) {
    // cada face traz os próprios vértices: junta os que estão no mesmo lugar
    let (lo, hi) = caixa(pos);
    let q = norma(sub(hi, lo)).max(1e-300) * 1e-6;
    let mut nomes: HashMap<[i64; 3], u32> = HashMap::new();
    let id: Vec<u32> = pos
        .iter()
        .map(|p| {
            let n = nomes.len() as u32;
            *nomes.entry(p.map(|v| (v / q).round() as i64)).or_insert(n)
        })
        .collect();
    let mut lados: HashMap<(u32, u32), usize> = HashMap::new();
    let mut faces: HashMap<u32, Curva> = HashMap::new();
    let mut vivo = false;
    for (i, t) in m.tri.iter().enumerate() {
        for e in 0..3 {
            let (a, b) = (id[t[e] as usize], id[t[(e + 1) % 3] as usize]);
            let Some(j) = lados.insert((a.min(b), a.max(b)), i) else { continue };
            let p = [t, &m.tri[j]].map(|t| t.map(|v| pos[v as usize]));
            let ar = p.map(|p| area_vet(&p));
            if a == b || i == j || ar.iter().any(|a| norma(*a) < q * q) {
                continue;
            }
            let n = ar.map(unit);
            let giro = norma(cruz(n[0], n[1])).atan2(dot(n[0], n[1]));
            let c = p.map(|p| [0, 1, 2].map(|k| (p[0][k] + p[1][k] + p[2][k]) / 3.));
            let v = sub(c[0], c[1]);
            // côncava: as normais se fecham uma para a outra
            if giro < 0.005 || dot(sub(n[0], n[1]), v) >= 0. {
                continue;
            }
            if m.face[i] != m.face[j] {
                vivo |= giro > CANTO_VIVO;
                continue;
            }
            if giro > 1. {
                continue;
            }
            // distância entre os centros medida atravessando a aresta comum. Eles ficam a um terço da corda
            // de cada faceta; 1,5 leva à corda inteira
            let dir = unit(sub(pos[t[(e + 1) % 3] as usize], pos[t[e] as usize]));
            let ao_longo = dot(v, dir);
            let raio = 1.5 * norma([0, 1, 2].map(|k| v[k] - ao_longo * dir[k])) / giro;
            let f = faces.entry(m.face[i]).or_insert(Curva { raio, lo: p[0][0], hi: p[0][0], nmax: [0.; 3] });
            f.raio = f.raio.min(raio);
            for k in 0..3 {
                for q in p.iter().flatten() {
                    f.lo[k] = f.lo[k].min(q[k]);
                    f.hi[k] = f.hi[k].max(q[k]);
                }
                f.nmax[k] = f.nmax[k].max(n[0][k].abs()).max(n[1][k].abs());
            }
        }
    }
    (faces, vivo)
}

/// Menor raio côncavo da peça e se há canto vivo por dentro (raio zero).
pub fn raio_concavo(m: &MalhaFechada) -> (Option<f64>, bool) {
    let (faces, vivo) = concavas(&m.pos, m);
    (faces.values().map(|c| c.raio).min_by(f64::total_cmp), vivo)
}

/// Furo e canto arredondado por dentro concentram tensão num trecho da ordem do raio, e elemento do
/// tamanho do raio não enxerga isso. Para cada face curva côncava, o lado cai até um terço de `h` (parando
/// em um oitavo do raio) nos eixos em que ela se curva. O lado local acompanha `h`, então refinar a peça
/// refina o furo junto e a comparação entre tamanhos continua valendo.
fn trechos_finos(pos: &[V3], m: &MalhaFechada, h: f64) -> [Vec<Trecho>; 3] {
    let (faces, _) = concavas(pos, m);
    [0, 1, 2].map(|k| {
        faces
            .values()
            .filter(|c| c.nmax[k] > 0.3)
            .map(|c| (c.lo[k] - c.raio / 2., c.hi[k] + c.raio / 2., h.min((h / 3.).max(c.raio / 8.))))
            .filter(|t| t.2 < 0.95 * h)
            .collect()
    })
}

fn linhas_do_eixo(pos: &[V3], m: &MalhaFechada, k: usize, h: f64, diag: f64, finos: &[Trecho]) -> Vec<f64> {
    let tol = diag * 1e-5;
    let mut planas: Vec<(f64, f64)> = vec![];
    let mut total = 0.;
    for t in &m.tri {
        let p = t.map(|i| pos[i as usize]);
        let a = area_vet(&p);
        let ar = norma(a);
        total += ar;
        if ar > 0. && a[k].abs() > ar * (1. - 1e-6) {
            planas.push(((p[0][k] + p[1][k] + p[2][k]) / 3., ar));
        }
    }
    planas.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut grupos: Vec<(f64, f64)> = vec![];
    for (x, a) in planas {
        match grupos.last_mut().filter(|g| x - g.0 < tol) {
            Some(g) => {
                g.0 = (g.0 * g.1 + x * a) / (g.1 + a);
                g.1 += a;
            }
            None => grupos.push((x, a)),
        }
    }
    let (lo, hi) = pos.iter().fold((f64::MAX, f64::MIN), |(l, h), p| (l.min(p[k]), h.max(p[k])));
    // as grandes primeiro; a pequena perto de outra linha fica cortada, para não criar fatia fina
    grupos.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut c = vec![lo, hi];
    for (x, a) in grupos {
        if a > 0.004 * total && c.iter().all(|y| (x - y).abs() > (0.2 * h).max(tol)) {
            c.push(x);
        }
    }
    c.sort_by(f64::total_cmp);
    // lado pedido em cada ponto: o do trecho fino, crescendo 0,4 por unidade de distância até `h`
    let lado = |x: f64| finos.iter().fold(h, |s, t| s.min(t.2 + 0.4 * (t.0 - x).max(x - t.1).max(0.)));
    let mut l = vec![c[0]];
    for w in c.windows(2) {
        // quantos lados cabem até cada ponto; as linhas ficam em frações iguais dessa contagem
        let m = if finos.is_empty() { 1 } else { 2000 };
        let mut soma = vec![0.];
        for i in 0..m {
            let x = w[0] + (w[1] - w[0]) * (i as f64 + 0.5) / m as f64;
            soma.push(soma[i] + (w[1] - w[0]) / m as f64 / lado(x));
        }
        let n = ((soma[m] - 1e-6).ceil() as usize).clamp(1, 1_000_000);
        for i in 1..=n {
            if i == n {
                l.push(w[1]);
                break;
            }
            let alvo = soma[m] * i as f64 / n as f64;
            let j = soma.partition_point(|s| *s <= alvo).clamp(1, m);
            let f = (alvo - soma[j - 1]) / (soma[j] - soma[j - 1]);
            l.push(w[0] + (w[1] - w[0]) * (j as f64 - 1. + f) / m as f64);
        }
    }
    l
}

/// Divide o polígono pelas linhas do eixo `k`.
fn fatiar(p: Vec<V3>, k: usize, linhas: &[f64], tol: f64, out: &mut Vec<Vec<V3>>) {
    let (lo, hi) = p.iter().fold((f64::MAX, f64::MIN), |(l, h), q| (l.min(q[k]), h.max(q[k])));
    let ini = linhas.partition_point(|x| *x <= lo + tol);
    let mut resto = p;
    for &x in linhas[ini..].iter().take_while(|x| **x < hi - tol) {
        let (mut a, mut b) = (vec![], vec![]);
        for i in 0..resto.len() {
            let (p, q) = (resto[i], resto[(i + 1) % resto.len()]);
            let (dp, dq) = (p[k] - x, q[k] - x);
            if dp <= tol {
                a.push(p);
            }
            if dp >= -tol {
                b.push(p);
            }
            if (dp > tol && dq < -tol) || (dp < -tol && dq > tol) {
                let t = dp / (dp - dq);
                let mut c = [0, 1, 2].map(|i| p[i] + (q[i] - p[i]) * t);
                c[k] = x;
                a.push(c);
                b.push(c);
            }
        }
        if a.len() >= 3 {
            out.push(a);
        }
        resto = b;
        if resto.len() < 3 {
            return;
        }
    }
    out.push(resto);
}

impl Grade {
    pub fn n(&self) -> [usize; 3] {
        [0, 1, 2].map(|k| self.linhas[k].len() - 1)
    }
    pub fn indice(&self, c: [usize; 3]) -> usize {
        let n = self.n();
        (c[2] * n[1] + c[1]) * n[0] + c[0]
    }
    pub fn ijk(&self, i: usize) -> [usize; 3] {
        let n = self.n();
        [i % n[0], i / n[0] % n[1], i / n[0] / n[1]]
    }
    pub fn dim(&self, i: usize) -> V3 {
        let c = self.ijk(i);
        [0, 1, 2].map(|k| self.linhas[k][c[k] + 1] - self.linhas[k][c[k]])
    }
    /// Posição de referência de `p` na célula `i` (fora de [-1, 1] se o ponto está fora dela).
    pub fn ref_de(&self, i: usize, p: V3) -> V3 {
        let c = self.ijk(i);
        [0, 1, 2].map(|k| {
            let (a, b) = (self.linhas[k][c[k]], self.linhas[k][c[k] + 1]);
            (2. * p[k] - a - b) / (b - a)
        })
    }
    /// Maior e menor lado de célula na grade.
    pub fn lados(&self) -> (f64, f64) {
        self.linhas.iter().flat_map(|l| l.windows(2).map(|w| w[1] - w[0])).fold((f64::MIN, f64::MAX), |(a, b), d| (a.max(d), b.min(d)))
    }

    pub fn nova(m: &MalhaFechada, h: f64) -> Result<Grade, ErroSim> {
        let rot = orientacao(m);
        let mut pos: Vec<V3> = m.pos.iter().map(|p| rot.ida(*p)).collect();
        let (lo, hi) = caixa(&pos);
        let diag = norma(sub(hi, lo));
        let finos = trechos_finos(&pos, m, h);
        let linhas = [0, 1, 2].map(|k| linhas_do_eixo(&pos, m, k, h, diag, &finos[k]));
        let total = linhas.iter().map(|l| l.len() - 1).fold(1usize, |a, b| a.saturating_mul(b));
        if total > MAX_CELULAS {
            return Err(ErroSim::MalhaGrande { nos: total, maximo: MAX_CELULAS });
        }
        let tol = diag * 1e-5;
        for p in &mut pos {
            for k in 0..3 {
                let l = &linhas[k];
                let i = l.partition_point(|x| *x < p[k]);
                for j in [i.saturating_sub(1), i.min(l.len() - 1)] {
                    if (l[j] - p[k]).abs() < tol {
                        p[k] = l[j];
                    }
                }
            }
        }
        let mut g = Grade { rot, linhas, pos, pecas: vec![], celulas: vec![Celula::Fora; total], cortadas: vec![], volume_malha: 0., volume_grade: 0. };
        g.cortar_superficie(m);
        g.classificar(m)?;
        Ok(g)
    }

    /// Fatia todos os triângulos pelas linhas da grade.
    fn cortar_superficie(&mut self, m: &MalhaFechada) {
        for (t, tri) in m.tri.iter().enumerate() {
            let p = tri.map(|i| self.pos[i as usize]);
            let a = area_vet(&p);
            self.volume_malha += dot(p[0], a) / 3.;
            if norma(a) < 1e-14 {
                continue;
            }
            for (celula, pts, na_parede) in self.fatias(&p) {
                self.pecas.push(Peca { tri: t as u32, celula, pts, na_parede });
            }
        }
    }

    fn fatias(&self, p: &[V3; 3]) -> Vec<(usize, Vec<V3>, bool)> {
        let a = unit(area_vet(p));
        let mut ps = vec![p.to_vec()];
        for k in 0..3 {
            let mut o = vec![];
            for q in ps {
                let tol = 1e-9 * (self.linhas[k][self.linhas[k].len() - 1] - self.linhas[k][0]);
                fatiar(q, k, &self.linhas[k], tol, &mut o);
            }
            ps = o;
        }
        ps.into_iter()
            .map(|q| {
                let mut c = [0.; 3];
                for v in &q {
                    c = [0, 1, 2].map(|k| c[k] + v[k] / q.len() as f64);
                }
                let mut ijk = [0; 3];
                let mut parede = false;
                for k in 0..3 {
                    let l = &self.linhas[k];
                    // empurrado para dentro do material: a face sobre uma linha pertence à célula de dentro
                    let folga = 1e-7 * (l[l.len() - 1] - l[0]);
                    let x = c[k] - a[k].signum() * if a[k].abs() > 0.5 { folga } else { 0. };
                    ijk[k] = l.partition_point(|v| *v <= x).saturating_sub(1).min(l.len() - 2);
                    let plano = |v: f64| q.iter().all(|p| (p[k] - v).abs() < folga);
                    parede |= plano(l[ijk[k]]) || plano(l[ijk[k] + 1]);
                }
                (self.indice(ijk), q, parede)
            })
            .collect()
    }

    fn classificar(&mut self, m: &MalhaFechada) -> Result<(), ErroSim> {
        let n = self.n();
        // eixo dominante da superfície em cada célula cortada
        let mut corte: HashMap<usize, V3> = HashMap::new();
        for p in self.pecas.iter().filter(|p| !p.na_parede) {
            let e = corte.entry(p.celula).or_insert([0.; 3]);
            for i in 1..p.pts.len() - 1 {
                let a = area_vet(&[p.pts[0], p.pts[i], p.pts[i + 1]]);
                *e = [0, 1, 2].map(|k| e[k] + a[k].abs());
            }
        }
        let raios = [0, 1, 2].map(|k| Raios::novo(self, m, k));
        // células sem superfície dentro: cheias ou vazias, por um raio em x na linha de centros
        for k in 0..n[2] {
            for j in 0..n[1] {
                let c = [0., centro(&self.linhas[1], j), centro(&self.linhas[2], k)];
                let cr = raios[0].cruzamentos(self, m, [j, k], [c[1], c[2]])?;
                for i in 0..n[0] {
                    let x = centro(&self.linhas[0], i);
                    if cr.iter().filter(|v| **v < x).count() % 2 == 1 {
                        let id = self.indice([i, j, k]);
                        if !corte.contains_key(&id) {
                            self.celulas[id] = Celula::Cheia;
                            let d = self.dim(id);
                            self.volume_grade += d[0] * d[1] * d[2];
                        }
                    }
                }
            }
        }
        let mut lista: Vec<(usize, V3)> = corte.into_iter().collect();
        lista.sort_by_key(|x| x.0);
        let este: &Grade = self;
        let feitas = crate::sistema::em_paralelo(&lista, |(id, dom)| {
            let ax = (0..3).max_by(|a, b| dom[*a].total_cmp(&dom[*b])).unwrap_or(0);
            este.pontos_da_cortada(m, &raios[ax], *id, ax)
        });
        for ((id, _), f) in lista.iter().zip(feitas) {
            let f = f?;
            let d = self.dim(*id);
            self.volume_grade += f.fracao * d[0] * d[1] * d[2];
            if f.fracao > 1e-6 {
                self.celulas[*id] = Celula::Cortada(self.cortadas.len() as u32);
                self.cortadas.push(f);
            }
        }
        Ok(())
    }

    /// Pontos de integração da parte com material: linhas no sentido em que a superfície é mais frontal,
    /// cada uma recortada exatamente na superfície.
    fn pontos_da_cortada(&self, m: &MalhaFechada, raios: &Raios, id: usize, ax: usize) -> Result<Cortada, ErroSim> {
        const SUB: usize = 5;
        let c = self.ijk(id);
        let (u, v) = ((ax + 1) % 3, (ax + 2) % 3);
        let faixa = |k: usize| (self.linhas[k][c[k]], self.linhas[k][c[k] + 1]);
        let (a, u0, v0) = (faixa(ax), faixa(u), faixa(v));
        let mut pontos = vec![];
        let cel = (a.1 - a.0) * (u0.1 - u0.0) * (v0.1 - v0.0);
        let mut vol = 0.;
        let sub = |f: (f64, f64), i: usize, g: f64| f.0 + (f.1 - f.0) * (i as f64 + 0.5 + g * 0.5) / SUB as f64;
        for i in 0..SUB * SUB {
            for (gu, wu) in G2 {
                for (gv, wv) in G2 {
                    let (pu, pv) = (sub(u0, i % SUB, gu), sub(v0, i / SUB, gv));
                    let cr = raios.cruzamentos(self, m, [c[u], c[v]], [pu, pv])?;
                    let wl = wu * wv / 4. * (u0.1 - u0.0) * (v0.1 - v0.0) / (SUB * SUB) as f64;
                    for par in cr.chunks_exact(2) {
                        let (x0, x1) = (par[0].max(a.0), par[1].min(a.1));
                        if x1 <= x0 {
                            continue;
                        }
                        for (g, w) in G3 {
                            let mut p = [0.; 3];
                            p[ax] = (x0 + x1 + g * (x1 - x0)) / 2.;
                            p[u] = pu;
                            p[v] = pv;
                            let peso = w / 2. * (x1 - x0) * wl;
                            vol += peso;
                            pontos.push((self.ref_de(id, p), peso));
                        }
                    }
                }
            }
        }
        Ok(Cortada { pontos, fracao: vol / cel })
    }
}

fn centro(l: &[f64], i: usize) -> f64 {
    (l[i] + l[i + 1]) / 2.
}

pub fn caixa(pos: &[V3]) -> (V3, V3) {
    pos.iter().fold(([f64::MAX; 3], [f64::MIN; 3]), |(l, h), p| ([0, 1, 2].map(|k| l[k].min(p[k])), [0, 1, 2].map(|k| h[k].max(p[k]))))
}

/// Triângulos por coluna da grade, para achar onde uma reta paralela ao eixo cruza a superfície.
struct Raios {
    ax: usize,
    nu: usize,
    ini: Vec<u32>,
    tri: Vec<u32>,
}

impl Raios {
    fn novo(g: &Grade, m: &MalhaFechada, ax: usize) -> Raios {
        let (u, v) = ((ax + 1) % 3, (ax + 2) % 3);
        let n = g.n();
        let faixa = |k: usize, a: f64, b: f64| {
            let l = &g.linhas[k];
            let i = l.partition_point(|x| *x < a).saturating_sub(1).min(n[k] - 1);
            let j = l.partition_point(|x| *x <= b).saturating_sub(1).min(n[k] - 1);
            (i, j)
        };
        let mut col: Vec<Vec<u32>> = vec![vec![]; n[u] * n[v]];
        for (t, tri) in m.tri.iter().enumerate() {
            let p = tri.map(|i| g.pos[i as usize]);
            let (lo, hi) = caixa(&p);
            let (a, b) = (faixa(u, lo[u], hi[u]), faixa(v, lo[v], hi[v]));
            for j in b.0..=b.1 {
                for i in a.0..=a.1 {
                    col[j * n[u] + i].push(t as u32);
                }
            }
        }
        let mut ini = vec![0u32];
        let mut tri = vec![];
        for c in &col {
            tri.extend_from_slice(c);
            ini.push(tri.len() as u32);
        }
        Raios { ax, nu: n[u], ini, tri }
    }

    /// Posições em que a reta por `q` cruza a superfície, em ordem. A reta que passa numa aresta da
    /// malha pode contar um lado a mais: aí tenta de novo um pouco ao lado.
    fn cruzamentos(&self, g: &Grade, m: &MalhaFechada, col: [usize; 2], q: [f64; 2]) -> Result<Vec<f64>, ErroSim> {
        let (u, v) = ((self.ax + 1) % 3, (self.ax + 2) % 3);
        let c = col[1] * self.nu + col[0];
        let lista = &self.tri[self.ini[c] as usize..self.ini[c + 1] as usize];
        let d = [u, v].map(|k| {
            let i = if k == u { col[0] } else { col[1] };
            g.linhas[k][i + 1] - g.linhas[k][i]
        });
        let mut xs: Vec<f64> = vec![];
        for tent in 0..8 {
            let f = tent as f64 * 1e-4 + 1.3e-7;
            let (pu, pv) = (q[0] + d[0] * f * 0.618, q[1] - d[1] * f * 0.414);
            xs.clear();
            let mut sinais = 0i32;
            for &t in lista {
                let p = m.tri[t as usize].map(|i| g.pos[i as usize]);
                let e = |a: V3, b: V3| (b[u] - a[u]) * (pv - a[v]) - (b[v] - a[v]) * (pu - a[u]);
                let w = [e(p[1], p[2]), e(p[2], p[0]), e(p[0], p[1])];
                let s = w[0] + w[1] + w[2];
                if s == 0. || !(w.iter().all(|x| *x > 0.) || w.iter().all(|x| *x < 0.)) {
                    continue;
                }
                sinais += if s > 0. { 1 } else { -1 };
                xs.push((w[0] * p[0][self.ax] + w[1] * p[1][self.ax] + w[2] * p[2][self.ax]) / s);
            }
            if xs.len() % 2 == 0 && sinais == 0 {
                xs.sort_by(f64::total_cmp);
                return Ok(xs);
            }
        }
        Err(ErroSim::MalhaAberta)
    }
}
