// SPDX-License-Identifier: LGPL-2.1-or-later
//! Domínio de fluido (B196, ADR 0133): a superfície fechada do espaço onde o fluido anda, em regiões com
//! nome (entrada, saídas, tampas, parede ou peça, lados do túnel).
//!
//! Por dentro, a parede é a da própria peça, virada, e cada abertura ganha uma tampa plana feita com a
//! borda dela. Por fora, é a caixa do túnel menos a peça. O volume sai dos triângulos, não da grade.

use crate::calculo::{Dominio, Grade};
use crate::geometria::{norma, Abertura, Superficie, V3};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Papel {
    Entrada,
    Saida,
    /// abertura fechada: o fluido encosta nela como numa parede
    Tampa,
    Parede,
    /// lado do túnel: o fluido desliza sem atrito
    Lado,
}

#[derive(Clone, Debug)]
pub struct Regiao {
    /// nome no arquivo: minúsculas, sem espaço
    pub nome: String,
    pub papel: Papel,
    /// mm, com a normal para fora do fluido
    pub tri: Vec<[V3; 3]>,
}

impl Regiao {
    /// Área orientada: aponta para fora do fluido.
    pub fn area_vet(&self) -> V3 {
        self.tri.iter().fold([0.; 3], |s, t| {
            let a = area(t);
            [s[0] + a[0], s[1] + a[1], s[2] + a[2]]
        })
    }
}

#[derive(Clone, Debug)]
pub struct DominioFluido {
    pub regioes: Vec<Regiao>,
    /// mm³
    pub volume: f64,
    /// ponto dentro do fluido
    pub dentro: V3,
    pub caixa: (V3, V3),
    /// por fora: eixo e sentido da corrente
    pub corrente: Option<(usize, f64)>,
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum ErroDominio {
    #[error("a superfície da peça tem {} aresta(s) livre(s)", .0.len())]
    Aberta(Vec<[V3; 2]>),
    /// número da abertura na lista da grade
    #[error("a borda da abertura {} não é um contorno plano e fechado", .0 + 1)]
    Borda(usize),
    #[error("a abertura {} tem uma peça no meio", .0 + 1)]
    Ilha(usize),
    #[error("a entrada não chega à saída")]
    SemPassagem,
    #[error("o fluido escapa: há uma abertura que a grade não encontrou")]
    Vaza,
    #[error("não achei um ponto dentro do fluido")]
    SemPonto,
    #[error("escolha a entrada e a saída")]
    Incompleto,
}

fn sub(a: V3, b: V3) -> V3 {
    std::array::from_fn(|k| a[k] - b[k])
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn area(t: &[V3; 3]) -> V3 {
    let (u, v) = (sub(t[1], t[0]), sub(t[2], t[0]));
    [(u[1] * v[2] - u[2] * v[1]) / 2., (u[2] * v[0] - u[0] * v[2]) / 2., (u[0] * v[1] - u[1] * v[0]) / 2.]
}
fn volume(tri: &[[V3; 3]]) -> f64 {
    tri.iter().map(|t| dot(t[0], area(t)) / 3.).sum()
}

/// Superfície com os vértices do mesmo lugar juntos e as normais para fora.
struct Soldada {
    pos: Vec<V3>,
    tri: Vec<[u32; 3]>,
    diag: f64,
}

fn soldar(s: &Superficie) -> Soldada {
    let (lo, hi) = s.caixa().unwrap_or_default();
    let diag = norma(sub(hi, lo)).max(1e-300);
    let mut nomes: HashMap<[i64; 3], u32> = HashMap::new();
    let mut pos = vec![];
    let id: Vec<u32> = s
        .pos
        .iter()
        .map(|p| {
            *nomes.entry(p.map(|v| (v / diag * 1e6).round() as i64)).or_insert_with(|| {
                pos.push(*p);
                pos.len() as u32 - 1
            })
        })
        .collect();
    let mut tri: Vec<[u32; 3]> = s.tri.iter().map(|t| t.map(|i| id[i as usize])).filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0]).collect();
    let v: f64 = tri.iter().map(|t| { let p = t.map(|i| pos[i as usize]); dot(p[0], area(&p)) }).sum();
    if v < 0. {
        tri.iter_mut().for_each(|t| t.swap(1, 2));
    }
    Soldada { pos, tri, diag }
}

impl Soldada {
    fn lados(t: &[u32; 3]) -> [(u32, u32); 3] {
        [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]
    }
    fn livres(&self) -> Vec<[V3; 2]> {
        // cada aresta de superfície fechada é percorrida o mesmo número de vezes nos dois sentidos
        let mut saldo: BTreeMap<(u32, u32), i32> = BTreeMap::new();
        for (a, b) in self.tri.iter().flat_map(Self::lados) {
            *saldo.entry((a.min(b), a.max(b))).or_insert(0) += if a < b { 1 } else { -1 };
        }
        saldo.into_iter().filter(|x| x.1 != 0).map(|((a, b), _)| [self.pos[a as usize], self.pos[b as usize]]).collect()
    }
}

/// Relatório de estanqueidade: as arestas por onde a superfície não fecha. Vazio = estanque.
pub fn arestas_livres(s: &Superficie) -> Vec<[V3; 2]> {
    soldar(s).livres()
}

/// Monta o domínio de fluido do caso.
pub fn dominio_fluido(s: &Superficie, g: &Grade, d: &Dominio) -> Result<DominioFluido, ErroDominio> {
    let m = soldar(s);
    let livres = m.livres();
    if !livres.is_empty() || m.tri.is_empty() {
        return Err(ErroDominio::Aberta(livres));
    }
    match d {
        Dominio::Fora { eixo, sentido } => por_fora(&m, g, *eixo, *sentido),
        Dominio::Dentro { entrada, saidas } => por_dentro(&m, s, g, *entrada, saidas),
    }
}

fn por_fora(m: &Soldada, g: &Grade, eixo: usize, sentido: f64) -> Result<DominioFluido, ErroDominio> {
    let lo = g.origem;
    let hi: V3 = std::array::from_fn(|k| lo[k] + g.dims[k] as f64 * g.passo);
    // face da caixa com a normal para fora do fluido
    let face = |lado: usize| -> Vec<[V3; 3]> {
        let (e, a, b) = (lado / 2, (lado / 2 + 1) % 3, (lado / 2 + 2) % 3);
        let p = |u: bool, v: bool| {
            let mut q = [0.; 3];
            q[e] = if lado % 2 == 0 { lo[e] } else { hi[e] };
            q[a] = if u { hi[a] } else { lo[a] };
            q[b] = if v { hi[b] } else { lo[b] };
            q
        };
        let c = [p(false, false), p(true, false), p(true, true), p(false, true)];
        if lado % 2 == 1 { vec![[c[0], c[1], c[2]], [c[0], c[2], c[3]]] } else { vec![[c[0], c[2], c[1]], [c[0], c[3], c[2]]] }
    };
    let (le, ls) = if sentido > 0. { (2 * eixo, 2 * eixo + 1) } else { (2 * eixo + 1, 2 * eixo) };
    let regioes = vec![
        Regiao { nome: "entrada".into(), papel: Papel::Entrada, tri: face(le) },
        Regiao { nome: "saida_1".into(), papel: Papel::Saida, tri: face(ls) },
        Regiao { nome: "lados".into(), papel: Papel::Lado, tri: (0..6).filter(|l| l / 2 != eixo).flat_map(face).collect() },
        Regiao { nome: "peca".into(), papel: Papel::Parede, tri: m.tri.iter().map(|t| [t[0], t[2], t[1]].map(|i| m.pos[i as usize])).collect() },
    ];
    // perto de um canto da caixa, longe da peça; as frações tortas evitam cair numa parede de célula
    let dentro = std::array::from_fn(|k| lo[k] + (hi[k] - lo[k]) * [0.031_7, 0.028_3, 0.035_9][k]);
    fechar(regioes, dentro, (lo, hi), Some((eixo, sentido)))
}

/// Contorno fechado da borda de uma abertura: vértices em ordem e os triângulos da parede ao longo dele.
struct Borda {
    pts: Vec<u32>,
    parede: Vec<usize>,
}

fn por_dentro(m: &Soldada, s: &Superficie, g: &Grade, entrada: usize, saidas: &[usize]) -> Result<DominioFluido, ErroDominio> {
    if entrada >= g.aberturas.len() || saidas.is_empty() || saidas.iter().any(|i| *i == entrada || *i >= g.aberturas.len()) {
        return Err(ErroDominio::Incompleto);
    }
    let caixa = s.caixa().ok_or(ErroDominio::Incompleto)?;
    let chave = |a: u32, b: u32| (a.min(b), a.max(b));
    let mut vizinhos: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, t) in m.tri.iter().enumerate() {
        for (a, b) in Soldada::lados(t) {
            vizinhos.entry(chave(a, b)).or_default().push(i);
        }
    }
    let bordas: Vec<Result<Borda, ErroDominio>> = g.aberturas.iter().enumerate().map(|(i, a)| achar_borda(m, g, caixa, a, i, &vizinhos)).collect();
    let da = |i: usize| bordas[i].as_ref().map_err(Clone::clone);
    // a parede não passa das bordas
    let mut corte: HashSet<(u32, u32)> = HashSet::new();
    for b in bordas.iter().flatten() {
        for k in 0..b.pts.len() {
            corte.insert(chave(b.pts[k], b.pts[(k + 1) % b.pts.len()]));
        }
    }
    let mut molhado = vec![false; m.tri.len()];
    let mut fila = da(entrada)?.parede.clone();
    fila.iter().for_each(|i| molhado[*i] = true);
    while let Some(i) = fila.pop() {
        for (a, b) in Soldada::lados(&m.tri[i]).into_iter().filter(|(a, b)| !corte.contains(&chave(*a, *b))) {
            for j in &vizinhos[&chave(a, b)] {
                if !molhado[*j] {
                    molhado[*j] = true;
                    fila.push(*j);
                }
            }
        }
    }
    let alcanca = |b: &Borda| b.parede.iter().any(|i| molhado[*i]);
    let mut regioes = vec![];
    let mut tampar = |nome: String, papel: Papel, b: &Borda, a: &Abertura, i: usize| -> Result<(), ErroDominio> {
        let tri = triangular(&b.pts.iter().map(|p| m.pos[*p as usize]).collect::<Vec<_>>(), a.lado / 2).ok_or(ErroDominio::Borda(i))?;
        regioes.push(Regiao { nome, papel, tri });
        Ok(())
    };
    tampar("entrada".into(), Papel::Entrada, da(entrada)?, &g.aberturas[entrada], entrada)?;
    for (k, i) in saidas.iter().enumerate() {
        let b = da(*i)?;
        if !alcanca(b) {
            return Err(ErroDominio::SemPassagem);
        }
        tampar(format!("saida_{}", k + 1), Papel::Saida, b, &g.aberturas[*i], *i)?;
    }
    let mut n = 0;
    for (i, a) in g.aberturas.iter().enumerate().filter(|(i, _)| *i != entrada && !saidas.contains(i)) {
        // abertura de outro duto, que o fluido não alcança, não entra; borda ruim só atrapalha se o fluido
        // chegar nela, e aí a superfície não fecha
        if let Some(b) = bordas[i].as_ref().ok().filter(|b| alcanca(b)) {
            n += 1;
            tampar(format!("tampa_{n}"), Papel::Tampa, b, a, i)?;
        }
    }
    let parede = m.tri.iter().zip(&molhado).filter(|x| *x.1).map(|(t, _)| [t[0], t[2], t[1]].map(|i| m.pos[i as usize])).collect();
    regioes.push(Regiao { nome: "parede".into(), papel: Papel::Parede, tri: parede });
    // um ponto logo atrás da entrada, testado pela volta completa da superfície em torno dele
    let boca = &regioes[0];
    let fora = boca.area_vet();
    let a = norma(fora);
    let mut tri: Vec<&[V3; 3]> = boca.tri.iter().collect();
    tri.sort_by(|x, y| norma(area(y)).total_cmp(&norma(area(x))));
    let todos: Vec<[V3; 3]> = regioes.iter().flat_map(|r| r.tri.iter().copied()).collect();
    let dentro = tri
        .iter()
        .take(12)
        .flat_map(|t| {
            // fora do centro exato, para não cair no plano entre duas células da malha
            let c: V3 = std::array::from_fn(|k| 0.35 * t[0][k] + 0.36 * t[1][k] + 0.29 * t[2][k]);
            [0.31, 0.11, 0.031, 0.007].map(|f| std::array::from_fn::<f64, 3, _>(|k| c[k] - fora[k] / a * f * a.sqrt()))
        })
        .find(|p| (voltas(&todos, *p) - 1.).abs() < 1e-3);
    fechar(regioes, dentro.ok_or(ErroDominio::Vaza)?, caixa, None)
}

/// Confere que as regiões juntas fecham e que o ponto está no fluido.
fn fechar(regioes: Vec<Regiao>, dentro: V3, caixa: (V3, V3), corrente: Option<(usize, f64)>) -> Result<DominioFluido, ErroDominio> {
    let todos: Vec<[V3; 3]> = regioes.iter().flat_map(|r| r.tri.iter().copied()).collect();
    let mut s = Superficie::default();
    for t in &todos {
        let n = s.pos.len() as u32;
        s.pos.extend(t);
        s.tri.push([n, n + 1, n + 2]);
    }
    let v = volume(&todos);
    if v <= 0. || !arestas_livres(&s).is_empty() {
        return Err(ErroDominio::Vaza);
    }
    if (voltas(&todos, dentro) - 1.).abs() > 1e-3 {
        return Err(ErroDominio::SemPonto);
    }
    Ok(DominioFluido { regioes, volume: v, dentro, caixa, corrente })
}

/// Quantas voltas a superfície dá em torno do ponto: 1 dentro, 0 fora (soma dos ângulos sólidos).
fn voltas(tri: &[[V3; 3]], p: V3) -> f64 {
    let soma: f64 = tri
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|q| sub(q, p));
            let (la, lb, lc) = (norma(a), norma(b), norma(c));
            let det = a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0]);
            2. * det.atan2(la * lb * lc + dot(a, b) * lc + dot(b, c) * la + dot(c, a) * lb)
        })
        .sum();
    soma / (4. * std::f64::consts::PI)
}

/// A borda da abertura: arestas entre a face plana do lado e a parede que entra na peça.
fn achar_borda(m: &Soldada, g: &Grade, (lo, hi): (V3, V3), a: &Abertura, numero: usize, vizinhos: &HashMap<(u32, u32), Vec<usize>>) -> Result<Borda, ErroDominio> {
    let e = a.lado / 2;
    let w = if a.lado % 2 == 0 { lo[e] } else { hi[e] };
    let no_lado = |i: usize| m.tri[i].iter().all(|p| (m.pos[*p as usize][e] - w).abs() < 1e-5 * m.diag);
    // cada aresta no sentido em que a parede a percorre
    let mut proximo: BTreeMap<u32, (u32, usize)> = BTreeMap::new();
    for i in (0..m.tri.len()).filter(|i| !no_lado(*i)) {
        for (p, q) in Soldada::lados(&m.tri[i]) {
            if vizinhos[&(p.min(q), p.max(q))].iter().any(|j| no_lado(*j)) && proximo.insert(p, (q, i)).is_some() {
                return Err(ErroDominio::Borda(numero));
            }
        }
    }
    let mut contornos: Vec<Borda> = vec![];
    while let Some((&ini, _)) = proximo.iter().next() {
        let mut b = Borda { pts: vec![], parede: vec![] };
        let mut p = ini;
        while let Some((q, t)) = proximo.remove(&p) {
            b.pts.push(p);
            b.parede.push(t);
            p = q;
        }
        if p != ini || b.pts.len() < 3 {
            return Err(ErroDominio::Borda(numero));
        }
        contornos.push(b);
    }
    let (x, y) = ((e + 1) % 3, (e + 2) % 3);
    let plano = |b: &Borda| -> Vec<[f64; 2]> { b.pts.iter().map(|p| { let q = m.pos[*p as usize]; [q[x], q[y]] }).collect() };
    // a casa da grade mais perto do centro da abertura está no vão
    let na = g.dims[x];
    let casa = a
        .celulas
        .iter()
        .map(|c| [g.origem[x] + ((*c as usize % na) as f64 + 0.5) * g.passo, g.origem[y] + ((*c as usize / na) as f64 + 0.5) * g.passo])
        .min_by(|p, q| {
            let d = |p: &[f64; 2]| (p[0] - a.centro[x]).hypot(p[1] - a.centro[y]);
            d(p).total_cmp(&d(q))
        })
        .ok_or(ErroDominio::Borda(numero))?;
    let poligonos: Vec<Vec<[f64; 2]>> = contornos.iter().map(plano).collect();
    let melhor = (0..contornos.len())
        .filter(|i| contem(&poligonos[*i], casa))
        .min_by(|i, j| area2(&poligonos[*i]).abs().total_cmp(&area2(&poligonos[*j]).abs()))
        .ok_or(ErroDominio::Borda(numero))?;
    if (0..contornos.len()).any(|i| i != melhor && contem(&poligonos[melhor], poligonos[i][0])) {
        return Err(ErroDominio::Ilha(numero));
    }
    Ok(contornos.swap_remove(melhor))
}

fn area2(p: &[[f64; 2]]) -> f64 {
    (0..p.len()).map(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); a[0] * b[1] - a[1] * b[0] }).sum::<f64>() / 2.
}

fn contem(p: &[[f64; 2]], q: [f64; 2]) -> bool {
    (0..p.len()).filter(|i| {
        let (a, b) = (p[*i], p[(i + 1) % p.len()]);
        (a[1] > q[1]) != (b[1] > q[1]) && q[0] < a[0] + (q[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
    }).count() % 2 == 1
}

/// Triângulos de um contorno plano perpendicular a `eixo`, no mesmo sentido dele, cortando orelhas.
fn triangular(pts: &[V3], eixo: usize) -> Option<Vec<[V3; 3]>> {
    let p: Vec<[f64; 2]> = pts.iter().map(|q| [q[(eixo + 1) % 3], q[(eixo + 2) % 3]]).collect();
    let total = area2(&p);
    if total == 0. {
        return None;
    }
    let s = total.signum();
    let giro = |a: usize, b: usize, c: usize| s * ((p[b][0] - p[a][0]) * (p[c][1] - p[a][1]) - (p[b][1] - p[a][1]) * (p[c][0] - p[a][0]));
    let mut resto: Vec<usize> = (0..p.len()).collect();
    let mut tri = vec![];
    while resto.len() > 3 {
        let n = resto.len();
        // entre as orelhas, a mais aberta: evita lasca
        let k = (0..n)
            .filter(|k| {
                let (a, b, c) = (resto[(k + n - 1) % n], resto[*k], resto[(k + 1) % n]);
                giro(a, b, c) > 1e-12 * total.abs() && resto.iter().all(|q| [a, b, c].contains(q) || giro(a, b, *q) < 0. || giro(b, c, *q) < 0. || giro(c, a, *q) < 0.)
            })
            .max_by(|i, j| {
                let f = |k: usize| {
                    let (a, b, c) = (resto[(k + n - 1) % n], resto[k], resto[(k + 1) % n]);
                    let l = |i: usize, j: usize| (p[i][0] - p[j][0]).powi(2) + (p[i][1] - p[j][1]).powi(2);
                    giro(a, b, c) / (l(a, b) + l(b, c) + l(c, a))
                };
                f(*i).total_cmp(&f(*j))
            });
        // só sobram pontos alinhados: tira um deles sem perder área, desde que o contorno continue fechado
        let k = match k {
            Some(k) => k,
            None => (0..n).find(|k| giro(resto[(k + n - 1) % n], resto[*k], resto[(k + 1) % n]).abs() <= 1e-12 * total.abs())?,
        };
        tri.push([resto[(k + n - 1) % n], resto[k], resto[(k + 1) % n]]);
        resto.remove(k);
    }
    tri.push([resto[0], resto[1], resto[2]]);
    Some(tri.into_iter().map(|t| t.map(|i| pts[i])).collect())
}

impl DominioFluido {
    pub fn regiao(&self, papel: Papel) -> impl Iterator<Item = &Regiao> {
        self.regioes.iter().filter(move |r| r.papel == papel)
    }

    /// STL de texto em metros, com um sólido por região. `quais` escolhe as regiões.
    pub fn stl(&self, quais: impl Fn(&Regiao) -> bool) -> String {
        use std::fmt::Write;
        let mut s = String::new();
        for r in self.regioes.iter().filter(|r| quais(r)) {
            let _ = writeln!(s, "solid {}", r.nome);
            for t in &r.tri {
                let a = area(t);
                let n = a.map(|v| v / norma(a).max(1e-300));
                let _ = writeln!(s, " facet normal {:.6} {:.6} {:.6}\n  outer loop", n[0], n[1], n[2]);
                for p in t {
                    let _ = writeln!(s, "   vertex {:.9e} {:.9e} {:.9e}", p[0] * 1e-3, p[1] * 1e-3, p[2] * 1e-3);
                }
                s += "  endloop\n endfacet\n";
            }
            let _ = writeln!(s, "endsolid {}", r.nome);
        }
        s
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Um L de 3 quadrados: área 3, e o canto de dentro não pode ser coberto.
    #[test]
    fn triangula_contorno_concavo_nos_dois_sentidos() {
        let l = [[0., 0.], [2., 0.], [2., 1.], [1., 1.], [1., 2.], [0., 2.]];
        for vira in [false, true] {
            let mut p: Vec<V3> = l.iter().map(|q| [7., q[0], q[1]]).collect();
            if vira {
                p.reverse();
            }
            let t = triangular(&p, 0).unwrap();
            let a: V3 = t.iter().map(area).fold([0.; 3], |s, a| [s[0] + a[0], s[1] + a[1], s[2] + a[2]]);
            assert_eq!(t.len(), 4);
            assert!((a[0] - if vira { -3. } else { 3. }).abs() < 1e-12, "{a:?}");
            assert!((t.iter().map(|t| norma(area(t))).sum::<f64>() - 3.).abs() < 1e-12);
        }
    }

    #[test]
    fn volta_completa_so_dentro() {
        // tetraedro com um canto na origem
        let p: [V3; 4] = [[0.; 3], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
        let t = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]].map(|t: [usize; 3]| t.map(|i| p[i]));
        assert!((voltas(&t, [0.1, 0.1, 0.1]) - 1.).abs() < 1e-12);
        assert!(voltas(&t, [1., 1., 1.]).abs() < 1e-12);
        assert!((volume(&t) - 1. / 6.).abs() < 1e-12);
    }
}
