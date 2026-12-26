// SPDX-License-Identifier: LGPL-2.1-or-later
//! B129: linha de partição pela silhueta e separação do bloco em cavidade e macho.
//!
//! **Silhueta.** Na malha da peça, cada vértice tem `v = n · d`: positivo olha para a abertura
//! (lado da cavidade), negativo olha para o outro lado (macho). A linha de partição passa onde `v`
//! troca de sinal: dentro de um triângulo de face curva, por interpolação entre os vértices; entre
//! duas faces, pela aresta. Parede paralela à abertura tem `v = 0` e pode ir para qualquer lado:
//! primeiro ela toda conta como cavidade, depois como macho, e fica a escolha que deixa o contorno
//! de fora num plano perpendicular à abertura.
//!
//! **Separação.** A peça cresce por `1 / (1 - contração)` em volta de um ponto do plano de partição
//! (o plano não anda). O bloco é cortado no plano em duas caixas, e a peça sai de cada uma. O pedaço
//! da caixa de cima que não chega ao topo está preso dentro da peça: é do macho. O de baixo que não
//! chega ao fundo é da cavidade. No fim, `bloco = cavidade + macho + peça contraída` é conferido.
//!
//! O que esta versão não faz: partição em degraus ou curva, gavetas e fechamento de furos.

use super::*;
use fenkra_core::molde::Molde;
use std::collections::HashSet;

/// `|n · d|` até aqui é parede paralela à abertura (0,006°).
const PAREDE: f64 = 1e-4;

fn menos(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn soma(a: V3, b: V3, k: f64) -> V3 {
    [a[0] + k * b[0], a[1] + k * b[1], a[2] + k * b[2]]
}
fn esc(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norma(a: V3) -> f64 {
    esc(a, a).sqrt()
}

/// Direção unitária, ou o que corrigir.
pub fn unitaria(d: V3) -> Result<V3, String> {
    let n = norma(d);
    if !n.is_finite() || n < 1e-9 {
        return Err("a direção de abertura é zero: digite ao menos um valor diferente de zero em X, Y ou Z".into());
    }
    Ok(d.map(|x| x / n))
}

/// Eixos do bloco: `u` e `v` no plano de partição, com `v = d × u`.
pub fn eixos(d: V3) -> (V3, V3) {
    // o eixo do mundo mais afastado da direção (no empate, o primeiro)
    let mut k = 0;
    for i in 1..3 {
        if d[i].abs() < d[k].abs() - 1e-9 {
            k = i;
        }
    }
    let mut e = [0.; 3];
    e[k] = 1.;
    let u = soma(e, d, -esc(e, d));
    let n = norma(u);
    let u = u.map(|x| x / n);
    (u, fenkra_kernel::cross(d, u))
}

/// Pontos com identidade por posição, com tolerância.
struct Pontos {
    tol: f64,
    mapa: HashMap<[i64; 3], Vec<usize>>,
    p: Vec<V3>,
}

impl Pontos {
    fn novo(tol: f64) -> Self {
        Pontos { tol, mapa: HashMap::new(), p: vec![] }
    }

    fn id(&mut self, q: V3) -> usize {
        let c = q.map(|x| (x / self.tol).floor() as i64);
        for i in -1..=1 {
            for j in -1..=1 {
                for k in -1..=1 {
                    if let Some(l) = self.mapa.get(&[c[0] + i, c[1] + j, c[2] + k]) {
                        if let Some(x) = l.iter().find(|x| norma(menos(self.p[**x], q)) <= self.tol) {
                            return *x;
                        }
                    }
                }
            }
        }
        self.p.push(q);
        self.mapa.entry(c).or_default().push(self.p.len() - 1);
        self.p.len() - 1
    }
}

/// Um contorno da silhueta.
#[derive(Clone, Debug, PartialEq)]
pub struct Laco {
    pub pontos: Vec<V3>,
    pub fechado: bool,
}

impl Laco {
    /// Área da projeção no plano perpendicular a `d`.
    pub fn area(&self, d: V3) -> f64 {
        if !self.fechado {
            return 0.;
        }
        let (u, v) = eixos(d);
        let n = self.pontos.len();
        let c = |i: usize| (esc(self.pontos[i % n], u), esc(self.pontos[i % n], v));
        ((0..n).map(|i| c(i).0 * c(i + 1).1 - c(i + 1).0 * c(i).1).sum::<f64>() / 2.).abs()
    }

    fn faixa(&self, d: V3) -> (f64, f64) {
        self.pontos.iter().map(|p| esc(*p, d)).fold((f64::MAX, f64::MIN), |(a, b), h| (a.min(h), b.max(h)))
    }
}

/// Linha de partição de uma peça para uma direção de abertura.
#[derive(Clone, Debug)]
pub struct Particao {
    pub direcao: V3,
    pub lacos: Vec<Laco>,
    /// qual laço é o contorno de fora (o de maior área projetada)
    pub externo: usize,
    /// menor e maior altura do contorno de fora ao longo da direção
    pub faixa: (f64, f64),
    /// altura do plano, quando o contorno de fora é plano
    pub altura: Option<f64>,
}

fn pos(m: &Mesh, i: usize) -> V3 {
    [m.positions[3 * i] as f64, m.positions[3 * i + 1] as f64, m.positions[3 * i + 2] as f64]
}

fn diagonal(m: &Mesh) -> f64 {
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in m.positions.chunks_exact(3) {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k] as f64);
            hi[k] = hi[k].max(p[k] as f64);
        }
    }
    norma(menos(hi, lo)).max(1e-9)
}

/// Trechos onde `n · d` troca de sinal. `paredes` é o lado (+1 cavidade, -1 macho) das paredes retas.
fn trechos(m: &Mesh, d: V3, paredes: f64, tol: f64) -> Vec<[V3; 2]> {
    let v: Vec<f64> = m
        .normals
        .chunks_exact(3)
        .map(|n| {
            let x = esc([n[0] as f64, n[1] as f64, n[2] as f64], d);
            if x.abs() <= PAREDE { paredes * PAREDE } else { x }
        })
        .collect();
    let mut out = vec![];
    let mut nos = Pontos::novo(tol);
    // aresta da malha: (vértice menor, vértice maior) -> valores de cada triângulo nas duas pontas
    let mut arestas: HashMap<(usize, usize), Vec<[f64; 2]>> = HashMap::new();
    for t in m.indices.chunks_exact(3) {
        let i = [t[0] as usize, t[1] as usize, t[2] as usize];
        let p = i.map(|k| pos(m, k));
        let id = p.map(|q| nos.id(q));
        if id[0] == id[1] || id[1] == id[2] || id[0] == id[2] {
            continue;
        }
        let w = i.map(|k| v[k]);
        let mut corte = vec![];
        for (a, b) in [(0, 1), (1, 2), (2, 0)] {
            if (w[a] > 0.) != (w[b] > 0.) {
                corte.push(soma(p[a], menos(p[b], p[a]), w[a] / (w[a] - w[b])));
            }
            let (c, par) = if id[a] < id[b] { ((id[a], id[b]), [w[a], w[b]]) } else { ((id[b], id[a]), [w[b], w[a]]) };
            arestas.entry(c).or_default().push(par);
        }
        if let [a, b] = corte[..] {
            out.push([a, b]);
        }
    }
    for ((a, b), lados) in arestas {
        let [x, y] = lados[..] else { continue };
        // onde cada lado troca de sinal ao longo da aresta
        let mut ts = vec![0., 1.];
        for l in [x, y] {
            if (l[0] > 0.) != (l[1] > 0.) {
                ts.push(l[0] / (l[0] - l[1]));
            }
        }
        ts.sort_by(f64::total_cmp);
        let (pa, pb) = (nos.p[a], nos.p[b]);
        for w in ts.windows(2) {
            let meio = (w[0] + w[1]) / 2.;
            let em = |l: [f64; 2]| l[0] + (l[1] - l[0]) * meio;
            if w[1] - w[0] > 1e-9 && (em(x) > 0.) != (em(y) > 0.) {
                out.push([soma(pa, menos(pb, pa), w[0]), soma(pa, menos(pb, pa), w[1])]);
            }
        }
    }
    out
}

/// Emenda os trechos em contornos.
fn emendar(trechos: &[[V3; 2]], tol: f64) -> Vec<Laco> {
    let mut nos = Pontos::novo(tol);
    let mut vistos = HashSet::new();
    let mut segs: Vec<(usize, usize)> = vec![];
    for [a, b] in trechos {
        let (a, b) = (nos.id(*a), nos.id(*b));
        if a != b && vistos.insert((a.min(b), a.max(b))) {
            segs.push((a.min(b), a.max(b)));
        }
    }
    // a ordem dos trechos vem de um mapa: ordena para o resultado ser sempre o mesmo
    segs.sort_by(|x, y| {
        let c = |s: &(usize, usize)| {
            let (p, q) = (nos.p[s.0], nos.p[s.1]);
            [p[0] + q[0], p[1] + q[1], p[2] + q[2]]
        };
        let (a, b) = (c(x), c(y));
        a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])).then(a[2].total_cmp(&b[2]))
    });
    let mut viz: Vec<Vec<usize>> = vec![vec![]; nos.p.len()];
    for (i, s) in segs.iter().enumerate() {
        viz[s.0].push(i);
        viz[s.1].push(i);
    }
    let mut usado = vec![false; segs.len()];
    // pontas soltas primeiro, para um contorno aberto sair inteiro
    let mut inicios: Vec<usize> = (0..nos.p.len()).filter(|n| viz[*n].len() % 2 == 1).collect();
    inicios.extend(segs.iter().map(|s| s.0));
    let mut out = vec![];
    for ini in inicios {
        while viz[ini].iter().any(|s| !usado[*s]) {
            let (mut atual, mut caminho) = (ini, vec![nos.p[ini]]);
            let mut fechado = false;
            while let Some(s) = viz[atual].iter().copied().find(|s| !usado[*s]) {
                usado[s] = true;
                atual = if segs[s].0 == atual { segs[s].1 } else { segs[s].0 };
                if atual == ini {
                    fechado = true;
                    break;
                }
                caminho.push(nos.p[atual]);
            }
            out.push(Laco { pontos: caminho, fechado });
        }
    }
    out
}

/// Alturas exatas da peça ao longo de `d`: pontas de retas e centros de arcos deitados no plano.
fn alturas_exatas(m: &Mesh, d: V3) -> Vec<f64> {
    let mut out = vec![];
    for e in 0..m.edge_geom.len() / fenkra_kernel::EDGE_GEOM {
        match m.edge_formula(e) {
            Some(fenkra_kernel::EdgeFormula::Line { a, b }) => out.extend([esc(a, d), esc(b, d)]),
            Some(fenkra_kernel::EdgeFormula::Conic { c, u, v, .. }) if esc(u, d).abs() < 1e-7 && esc(v, d).abs() < 1e-7 => out.push(esc(c, d)),
            _ => {}
        }
    }
    out
}

/// Altura do equador, quando o contorno de fora está sobre uma esfera: é a altura do centro dela.
///
/// A troca de sinal é achada por interpolação dentro de triângulos planos, e em face curva a altura sai com
/// um erro pequeno, da ordem da malha. Na esfera cada vértice dá `centro = p - r·n`, com `n` a normal exata.
fn altura_do_equador(m: &Mesh, laco: &Laco, d: V3, folga: f64) -> Option<f64> {
    let normal = |i: usize| -> V3 { [m.normals[3 * i] as f64, m.normals[3 * i + 1] as f64, m.normals[3 * i + 2] as f64] };
    for (f, _) in m.face_info.iter().enumerate().filter(|(_, x)| x.kind == 3) {
        let ini = *m.face_ranges.get(f)? as usize;
        let fim = m.face_ranges.get(f + 1).map_or(m.indices.len(), |x| *x as usize);
        let ids: Vec<usize> = m.indices.get(ini..fim)?.iter().map(|i| *i as usize).collect();
        let Some(&a) = ids.first() else { continue };
        // o vértice de normal mais diferente dá o raio com menos erro (negativo em esfera côncava)
        let dn = |i: usize| menos(normal(i), normal(a));
        let Some(&b) = ids.iter().max_by(|x, y| norma(dn(**x)).total_cmp(&norma(dn(**y)))) else { continue };
        let q = esc(dn(b), dn(b));
        if q < 1e-6 {
            continue;
        }
        let r = esc(menos(pos(m, b), pos(m, a)), dn(b)) / q;
        let centros: Vec<V3> = ids.iter().map(|i| soma(pos(m, *i), normal(*i), -r)).collect();
        let c: V3 = std::array::from_fn(|k| centros.iter().map(|q| q[k]).sum::<f64>() / centros.len() as f64);
        if laco.pontos.iter().all(|p| (norma(menos(*p, c)) - r.abs()).abs() <= folga) {
            return Some(esc(c, d));
        }
    }
    None
}

/// Linha de partição da malha `m` para a abertura `d` (unitária). `None` quando a malha não tem
/// contorno fechado (superfície aberta, por exemplo).
pub fn particao(m: &Mesh, d: V3) -> Option<Particao> {
    if m.positions.is_empty() || m.normals.len() != m.positions.len() {
        return None;
    }
    let diag = diagonal(m);
    let tol = (diag * 2e-6).max(1e-5);
    let mut melhor: Option<Particao> = None;
    for paredes in [1., -1.] {
        let lacos = emendar(&trechos(m, d, paredes, tol), tol);
        let Some(externo) = (0..lacos.len()).filter(|i| lacos[*i].fechado).max_by(|a, b| lacos[*a].area(d).total_cmp(&lacos[*b].area(d))) else { continue };
        let faixa = lacos[externo].faixa(d);
        if melhor.as_ref().is_none_or(|x| faixa.1 - faixa.0 < x.faixa.1 - x.faixa.0 - tol) {
            melhor = Some(Particao { direcao: d, lacos, externo, faixa, altura: None });
        }
        // plano: não precisa tentar o outro lado
        if faixa.1 - faixa.0 <= (diag * 5e-4).max(1e-3) {
            break;
        }
    }
    let mut p = melhor?;
    if p.faixa.1 - p.faixa.0 <= (diag * 5e-4).max(1e-3) {
        let h = (p.faixa.0 + p.faixa.1) / 2.;
        // a malha guarda números simples: a altura exata vem da geometria, para o corte cair na aresta
        let perto = tol.max(1e-4);
        let exata = alturas_exatas(m, d).into_iter().min_by(|a, b| (a - h).abs().total_cmp(&(b - h).abs())).filter(|x| (x - h).abs() <= perto);
        let folga = (diag * 5e-4).max(1e-3);
        let h = if exata.is_some() { h } else { altura_do_equador(m, &p.lacos[p.externo], d, folga).filter(|x| (x - h).abs() <= folga).unwrap_or(h) };
        let redonda = (h * 1e4).round() / 1e4;
        p.altura = Some(exata.unwrap_or(if (redonda - h).abs() <= tol { redonda } else { h }));
    }
    Some(p)
}

/// Retângulo do bloco no plano de partição: menor e maior em `u` e em `v` (ver [`eixos`]).
pub type Quadro = [[f64; 2]; 2];

/// Extensão da malha nos eixos do bloco, alargada por `margem`.
pub fn quadro(m: &Mesh, d: V3, margem: f64) -> Quadro {
    let (u, v) = eixos(d);
    [u, v].map(|e| {
        let (a, b) = extensao(m, e);
        [a - margem, b + margem]
    })
}

fn extensao(m: &Mesh, e: V3) -> (f64, f64) {
    m.positions.chunks_exact(3).map(|p| esc([p[0] as f64, p[1] as f64, p[2] as f64], e)).fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)))
}

impl Particao {
    /// Superfície de partição simples: do contorno de fora até a borda do bloco, em linha reta a partir
    /// do meio do contorno, sem mudar de altura. Num contorno plano é o plano com o vão da peça.
    /// Vale para contorno que se vê inteiro do meio dele; num muito recortado as tiras se cruzam.
    pub fn superficie(&self, q: Quadro) -> Vec<[V3; 3]> {
        let (u, v) = eixos(self.direcao);
        let l = &self.lacos[self.externo].pontos;
        let n = l.len();
        let c2: Vec<[f64; 2]> = l.iter().map(|p| [esc(*p, u), esc(*p, v)]).collect();
        let faixa = |k: usize| c2.iter().map(|p| p[k]).fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)));
        let meio = [0, 1].map(|k| (faixa(k).0 + faixa(k).1) / 2.);
        // onde o raio que sai do meio e passa pelo ponto encontra a borda, e qual lado é
        let borda = |p: [f64; 2]| -> Option<([f64; 2], usize)> {
            let r = [p[0] - meio[0], p[1] - meio[1]];
            let mut melhor: Option<(f64, usize)> = None;
            for k in 0..2 {
                if r[k].abs() > 1e-12 {
                    let (alvo, lado) = if r[k] > 0. { (q[k][1], k) } else { (q[k][0], k + 2) };
                    let t = (alvo - meio[k]) / r[k];
                    if melhor.is_none_or(|m| t < m.0) {
                        melhor = Some((t, lado));
                    }
                }
            }
            melhor.map(|(t, lado)| ([meio[0] + t * r[0], meio[1] + t * r[1]], lado))
        };
        // lados na ordem em volta: 0 = +u, 1 = +v, 2 = -u, 3 = -v; o canto k fica entre o lado k e o k+1
        let canto = |k: usize| [[q[0][1], q[1][1]], [q[0][0], q[1][1]], [q[0][0], q[1][0]], [q[0][1], q[1][0]]][k % 4];
        let no3 = |p: [f64; 2], h: f64| -> V3 { std::array::from_fn(|i| p[0] * u[i] + p[1] * v[i] + h * self.direcao[i]) };
        let mut out = vec![];
        for i in 0..n {
            let j = (i + 1) % n;
            let (Some((bi, li)), Some((bj, lj))) = (borda(c2[i]), borda(c2[j])) else { continue };
            let (hi, hj) = (esc(l[i], self.direcao), esc(l[j], self.direcao));
            let (qi, qj) = (no3(bi, hi), no3(bj, hj));
            out.push([l[i], l[j], qj]);
            out.push([l[i], qj, qi]);
            // o trecho dobra um canto do bloco: completa até ele, pelo caminho mais curto
            let anti = (c2[i][0] - meio[0]) * (c2[j][1] - meio[1]) - (c2[i][1] - meio[1]) * (c2[j][0] - meio[0]) >= 0.;
            let (de, passos, volta) = match ((lj + 4 - li) % 4, anti) {
                (0, _) => continue,
                (1, _) => (li, 1, false),
                (3, _) => (lj, 1, true),
                (_, true) => (li, 2, false),
                (_, false) => (lj, 2, true),
            };
            let mut antes = if volta { qj } else { qi };
            let fim = if volta { qi } else { qj };
            for k in 0..passos {
                let c = no3(canto(de + k), (hi + hj) / 2.);
                out.push([antes, c, fim]);
                antes = c;
            }
        }
        out
    }
}

/// Medidas do comando já avaliadas e conferidas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoldeMedidas {
    pub direcao: V3,
    /// quanto a peça cresce para compensar a contração: `1 / (1 - contração)`
    pub fator: f64,
    pub altura: Option<f64>,
    pub margem: f64,
    pub acima: f64,
    pub abaixo: f64,
    pub abertura: f64,
}

pub fn medidas(m: &Molde, vars: &Vars) -> Result<MoldeMedidas, String> {
    let d = [ev(&m.direcao[0], vars, "direção X")?, ev(&m.direcao[1], vars, "direção Y")?, ev(&m.direcao[2], vars, "direção Z")?];
    let c = ev(&m.contracao, vars, "contração")?;
    if !(0. ..20.).contains(&c) {
        return Err("a contração é uma porcentagem de 0 a menos de 20: confira o valor na ficha do material".into());
    }
    let sobra = |t: &str, nome: &str| -> Result<f64, String> {
        let v = ev(t, vars, nome)?;
        if v > 0. { Ok(v) } else { Err(format!("{nome}: digite uma medida maior que zero, senão a peça sai do bloco")) }
    };
    let opcional = |t: &str, nome: &str| -> Result<Option<f64>, String> { if t.trim().is_empty() { Ok(None) } else { ev(t, vars, nome).map(Some) } };
    let abertura = opcional(&m.abertura, "afastamento das metades")?.unwrap_or(0.);
    if abertura < 0. {
        return Err("o afastamento das metades não pode ser negativo".into());
    }
    Ok(MoldeMedidas {
        direcao: unitaria(d)?,
        fator: 1. / (1. - c / 100.),
        altura: opcional(&m.altura, "altura da partição")?,
        margem: sobra(&m.margem, "margem em volta")?,
        acima: sobra(&m.acima, "bloco da cavidade")?,
        abaixo: sobra(&m.abaixo, "bloco do macho")?,
        abertura,
    })
}

/// Resultado da separação, com a conta dos volumes.
#[derive(Clone)]
pub struct Separacao {
    pub cavidade: Shape,
    pub macho: Shape,
    /// altura do plano de partição ao longo da direção
    pub altura: f64,
    pub vol_bloco: f64,
    pub vol_cavidade: f64,
    pub vol_macho: f64,
    /// volume da peça já aumentada pela contração
    pub vol_peca: f64,
    /// área, em mm², em que cada metade bate na peça ao abrir
    pub presa_cavidade: f64,
    pub presa_macho: f64,
    /// pedaços sem ligação com a metade deles
    pub soltos: usize,
}

impl Separacao {
    /// Quanto falta para `bloco = cavidade + macho + peça`, como fração do bloco.
    pub fn residuo(&self) -> f64 {
        (self.vol_bloco - self.vol_cavidade - self.vol_macho - self.vol_peca).abs() / self.vol_bloco
    }
}

fn malha_de_medida(s: &Shape) -> Result<Mesh, String> {
    let (lo, hi) = s.bbox().ok_or("a peça a moldar está vazia")?;
    s.mesh_angle((norma(menos(hi, lo)) * 2e-4).max(1e-4), 0.2).map_err(|e| e.0)
}

/// Extensão da peça ao longo de `e`, sem a folga da malha (ela entraria na margem do bloco): pela caixa exata quando `e` é um eixo do mundo, senão pela malha.
fn extensao_da_peca(s: &Shape, m: &Mesh, e: V3) -> (f64, f64) {
    match ((0..3).find(|k| e[*k].abs() > 1. - 1e-12), s.bbox_justa()) {
        (Some(k), Some((lo, hi))) if e[k] > 0. => (lo[k], hi[k]),
        (Some(k), Some((lo, hi))) => (-hi[k], -lo[k]),
        _ => extensao(m, e),
    }
}

/// Parte do triângulo em que `n · abre`, interpolado entre os vértices, passa de `lim` (de 0 a 1).
fn parte_acima(w: [f64; 3], lim: f64) -> f64 {
    let w = w.map(|x| x - lim);
    // vértice sozinho de um lado: o pedaço dele é a fração cortada em cada uma das duas arestas
    let ponta = |i: usize| {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        w[i] / (w[i] - w[j]) * (w[i] / (w[i] - w[k]))
    };
    match w.iter().filter(|x| **x > 0.).count() {
        0 => 0.,
        1 => (0..3).find(|i| w[*i] > 0.).map_or(0., ponta),
        2 => 1. - (0..3).find(|i| w[*i] <= 0.).map_or(0., ponta),
        _ => 1.,
    }
}

/// Área das faces que olham para `abre` e não são a face de fora do bloco: a peça está no caminho.
fn area_presa(s: &Shape, abre: V3, fora: f64, tol: f64) -> Result<f64, String> {
    let m = malha_de_medida(s)?;
    if m.normals.len() != m.positions.len() {
        return Ok(0.);
    }
    // pela normal exata dos vértices, e não pela do triângulo: numa face curva a tira do meio olha metade para
    // cada lado, e contar a tira inteira ou nada errava 1,6% num furo de 8 mm
    let w = |i: usize| esc([m.normals[3 * i] as f64, m.normals[3 * i + 1] as f64, m.normals[3 * i + 2] as f64], abre);
    let a: f64 = m
        .indices
        .chunks_exact(3)
        .map(|t| {
            let i = [t[0] as usize, t[1] as usize, t[2] as usize];
            let p = i.map(|k| pos(&m, k));
            if p.iter().map(|q| esc(*q, abre)).sum::<f64>() / 3. >= fora - tol {
                return 0.;
            }
            norma(fenkra_kernel::cross(menos(p[1], p[0]), menos(p[2], p[0]))) / 2. * parte_acima(i.map(w), 1e-3)
        })
        .sum();
    Ok(if a < 0.01 { 0. } else { a })
}

/// Separa o bloco em volta da peça em cavidade e macho.
pub fn separar(peca: &Shape, med: &MoldeMedidas) -> Result<Separacao, String> {
    if !peca.is_solid() {
        return Err("a peça a moldar precisa ser um corpo sólido fechado".into());
    }
    let d = med.direcao;
    let malha = malha_de_medida(peca)?;
    let tol = (diagonal(&malha) * 2e-6).max(1e-5);
    let (lo, hi) = extensao_da_peca(peca, &malha, d);
    let h = match med.altura {
        Some(h) if h < lo - tol || h > hi + tol => return Err(format!("a altura da partição ({h:.3}) está fora da peça, que vai de {lo:.3} a {hi:.3} nesta direção: digite um valor dentro dela")),
        Some(h) => h,
        None => match particao(&malha, d) {
            Some(Particao { altura: Some(h), .. }) => h,
            Some(p) => return Err(format!("a linha de partição não é plana (vai de {:.3} a {:.3} nesta direção): digite a altura da partição ou mude a direção", p.faixa.0, p.faixa.1)),
            None => return Err("não achei a linha de partição pela silhueta: digite a altura da partição".into()),
        },
    };
    let (u, v) = eixos(d);
    let k = med.fator;
    let redondo = |x: f64| (x * 1e4).round() / 1e4;
    let [(u0, u1), (v0, v1)] = [u, v].map(|e| extensao_da_peca(peca, &malha, e)).map(|(a, b)| (redondo(a), redondo(b)));
    let (cu, cv) = ((u0 + u1) / 2., (v0 + v1) / 2.);
    // depois de crescer em volta do centro, que está no plano de partição
    let (lu, lv) = ((u1 - u0) * k + 2. * med.margem, (v1 - v0) * k + 2. * med.margem);
    let (baixo, alto) = ((h + (redondo(lo) - h) * k).min(h), (h + (redondo(hi) - h) * k).max(h));
    let (fundo, topo) = (baixo - med.abaixo, alto + med.acima);
    let em = |a: f64, b: f64, c: f64| -> V3 { std::array::from_fn(|i| a * u[i] + b * v[i] + c * d[i]) };
    let k_err = |e: KernelError| e.0;
    let grande = if (k - 1.).abs() < 1e-12 { peca.clone() } else { peca.transformed(Xform::Scale(em(cu, cv, h), k)).map_err(k_err)? };
    let caixa = |de: f64, ate: f64| Shape::box_tool(em(cu - lu / 2., cv - lv / 2., de), u, d, [lu, lv, ate - de]).map_err(k_err);
    let sem_peca = |c: Shape| c.boolean(&grande, Bool::Cut).map_err(|e| format!("não consegui tirar a peça do bloco: {}", e.0));
    let mut cima = caixa(h, topo)?;
    if alto > h + tol {
        cima = sem_peca(cima)?;
    }
    let mut embaixo = caixa(fundo, h)?;
    if baixo < h - tol {
        embaixo = sem_peca(embaixo)?;
    }
    let (mut cav, mut mac) = (vec![], vec![]);
    let faixa_de = |s: &Shape| malha_de_medida(s).map(|m| extensao(&m, d));
    for s in cima.solidos().map_err(k_err)? {
        if faixa_de(&s)?.1 >= topo - tol { cav.push(s) } else { mac.push(s) }
    }
    for s in embaixo.solidos().map_err(k_err)? {
        if faixa_de(&s)?.0 <= fundo + tol { mac.push(s) } else { cav.push(s) }
    }
    if cav.is_empty() || mac.is_empty() {
        return Err("uma das metades ficou vazia: aumente o bloco ou mude a altura da partição".into());
    }
    let cavidade = Shape::unir(&cav).map_err(k_err)?;
    let macho = Shape::unir(&mac).map_err(k_err)?;
    let soltos = cavidade.solidos().map_err(k_err)?.len() + macho.solidos().map_err(k_err)?.len();
    let menos_d = d.map(|x| -x);
    let r = Separacao {
        altura: h,
        vol_bloco: lu * lv * (topo - fundo),
        vol_cavidade: cavidade.mass().volume,
        vol_macho: macho.mass().volume,
        vol_peca: grande.mass().volume,
        presa_cavidade: area_presa(&cavidade, d, topo, tol)?,
        presa_macho: area_presa(&macho, menos_d, -fundo, tol)?,
        soltos: soltos.saturating_sub(2),
        cavidade,
        macho,
    };
    if r.residuo() > 1e-4 {
        return Err(format!("a conta dos volumes não fechou (sobram {:.4}% do bloco), então o resultado não é confiável: mude a altura da partição ou repare a peça", r.residuo() * 100.));
    }
    Ok(r)
}

impl Ctx<'_> {
    pub(super) fn molde(&mut self, f: &Feature, m: &Molde) -> Result<Option<String>, String> {
        if m.peca == f.target || m.macho == f.target || m.peca == m.macho {
            return Err("a peça, a cavidade e o macho precisam de três coletores diferentes".into());
        }
        if !self.doc.collectors.iter().any(|c| c.id == m.macho) {
            return Err("escolha o coletor que recebe o macho".into());
        }
        for alvo in [f.target, m.macho] {
            if self.body(alvo).is_some() {
                return Err(format!("o coletor '{}' já tem corpo: o molde precisa de um coletor vazio para cada metade", self.doc.name_of(alvo)));
            }
        }
        let peca = self.body(m.peca).cloned().ok_or_else(|| format!("o coletor '{}' não tem corpo (ou vem depois)", self.doc.name_of(m.peca)))?;
        let med = medidas(m, &self.vars)?;
        let r = separar(&peca, &med)?;
        let afasta = |s: &Shape, lado: f64| -> Result<Shape, String> {
            if med.abertura <= 0. {
                return Ok(s.clone());
            }
            s.moved(Xform::Translate(med.direcao.map(|x| x * lado * med.abertura / 2.))).map_err(|e| e.0)
        };
        let (cav, mac) = (afasta(&r.cavidade, 1.)?, afasta(&r.macho, -1.)?);
        self.bodies.insert(f.target, fresh_body(cav, f.id));
        self.bodies.insert(m.macho, fresh_body(mac, f.id));
        let mut avisos = vec![];
        for (area, nome) in [(r.presa_cavidade, "a cavidade"), (r.presa_macho, "o macho")] {
            if area > 0. {
                avisos.push(format!("{nome} bate na peça ao abrir em {area:.2} mm²: há contra-saída, que pede gaveta, ou furo que atravessa a partição"));
            }
        }
        if r.soltos > 0 {
            avisos.push(format!("{} pedaço(s) do bloco ficaram soltos, sem ligação com a metade deles", r.soltos));
        }
        if r.residuo() > 1e-6 {
            avisos.push(format!("a soma dos volumes difere do bloco em {:.5}%", r.residuo() * 100.));
        }
        Ok((!avisos.is_empty()).then(|| avisos.join("; ")))
    }
}
