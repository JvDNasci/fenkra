// SPDX-License-Identifier: LGPL-2.1-or-later
//! Análise linear de pórtico espacial 1D (B114): método da rigidez direta com barras de
//! Euler-Bernoulli, 6 graus de liberdade por nó (3 deslocamentos e 3 giros).
//!
//! Como funciona: cada barra tem uma matriz de rigidez 12×12 no referencial dela (x ao longo da
//! barra, y e z nos eixos principais da seção). A matriz é girada para o global e somada na matriz da
//! estrutura. Os apoios tiram os graus de liberdade presos; o sistema que sobra é resolvido por
//! eliminação de Gauss com pivô. Carga distribuída vira forças e momentos de engaste perfeito nas
//! pontas. Depois, os esforços nas pontas de cada barra saem de `k·u − f_engaste` e os diagramas de
//! N, V, T e M ao longo da barra saem do equilíbrio do trecho entre a ponta inicial e o corte.
//!
//! Convenção dos esforços internos: é o que a parte da barra depois do corte faz na parte de antes,
//! no referencial local. N > 0 é tração; com carga para baixo numa viga biapoiada, Mz > 0 no meio
//! (tração embaixo). A flecha é a deflexão da linha elástica no referencial local (cúbica de Hermite
//! mais a parcela da carga distribuída).
//!
//! Limites: linear, pequenos deslocamentos, sem cisalhamento de Timoshenko, sem flambagem e sem
//! não linearidade de apoio. Unidades coerentes à escolha de quem chama (o Fenkra usa N, mm e MPa).

use crate::geo3d::{self, V3};

/// Nó do pórtico.
#[derive(Clone, Debug, PartialEq)]
pub struct No {
    pub p: V3,
    /// graus presos: ux, uy, uz, rx, ry, rz (verdadeiro = preso)
    pub apoio: [bool; 6],
    /// carga no nó: Fx, Fy, Fz, Mx, My, Mz (global)
    pub carga: [f64; 6],
}

impl No {
    pub fn livre(p: V3) -> Self {
        No { p, apoio: [false; 6], carga: [0.; 6] }
    }
    pub fn engaste(p: V3) -> Self {
        No { p, apoio: [true; 6], carga: [0.; 6] }
    }
    /// Apoio de segundo gênero: deslocamentos presos, giros livres.
    pub fn rotula(p: V3) -> Self {
        No { p, apoio: [true, true, true, false, false, false], carga: [0.; 6] }
    }
}

/// Propriedades da seção e do material de uma barra.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Secao {
    /// módulo de elasticidade
    pub e: f64,
    /// módulo de cisalhamento
    pub g: f64,
    pub area: f64,
    /// momento de inércia em torno do eixo local y (flexão no plano x-z)
    pub iy: f64,
    /// momento de inércia em torno do eixo local z (flexão no plano x-y)
    pub iz: f64,
    /// constante de torção
    pub j: f64,
}

/// Barra entre dois nós.
#[derive(Clone, Debug, PartialEq)]
pub struct Barra {
    pub i: usize,
    pub j: usize,
    pub secao: Secao,
    /// vetor que define o eixo local y (projetado no plano normal à barra); `None` = global Z, ou
    /// global Y quando a barra é vertical
    pub ref_y: Option<V3>,
    /// carga distribuída uniforme no referencial global (força por comprimento)
    pub q: V3,
    /// ponta inicial e final articuladas: os dois giros de flexão ficam livres (momento zero ali); a
    /// torção continua presa (B631)
    pub articulada: [bool; 2],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Portico {
    pub nos: Vec<No>,
    pub barras: Vec<Barra>,
}

/// Esforços internos num ponto da barra, no referencial local.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Esforcos {
    /// posição a partir da ponta inicial
    pub x: f64,
    pub n: f64,
    pub vy: f64,
    pub vz: f64,
    pub t: f64,
    pub my: f64,
    pub mz: f64,
    /// deflexão local (v ao longo de y, w ao longo de z)
    pub v: f64,
    pub w: f64,
}

/// Resultado de uma barra: esforços de ponta (forças do nó na barra, local) e diagramas.
#[derive(Clone, Debug, PartialEq)]
pub struct ResultadoBarra {
    pub comprimento: f64,
    /// eixos locais x, y, z no global
    pub eixos: [V3; 3],
    /// forças que os nós fazem na barra, local: [Fx, Fy, Fz, Mx, My, Mz] em i e depois em j
    pub pontas: [f64; 12],
    pub diagrama: Vec<Esforcos>,
}

impl ResultadoBarra {
    /// Maior |valor| de um esforço ao longo do diagrama.
    pub fn maximo(&self, f: impl Fn(&Esforcos) -> f64) -> f64 {
        self.diagrama.iter().map(|e| f(e).abs()).fold(0., f64::max)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Resultado {
    /// deslocamentos de cada nó (global): ux, uy, uz, rx, ry, rz
    pub deslocamentos: Vec<[f64; 6]>,
    /// reações nos graus presos (global); zero nos livres
    pub reacoes: Vec<[f64; 6]>,
    pub barras: Vec<ResultadoBarra>,
}

/// Eixos locais da barra: x ao longo dela, y pelo vetor de referência, z = x × y.
pub fn eixos_locais(a: V3, b: V3, ref_y: Option<V3>) -> Result<[V3; 3], String> {
    let x = geo3d::unit(geo3d::sub(b, a)).ok_or("barra de comprimento zero")?;
    let r = ref_y.unwrap_or(if x[2].abs() > 0.999 { [0., 1., 0.] } else { [0., 0., 1.] });
    let y = geo3d::unit(geo3d::sub(r, geo3d::mul(x, geo3d::dot(r, x)))).ok_or("vetor de referência paralelo à barra")?;
    Ok([x, y, cross(x, y)])
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Rigidez 12×12 no referencial local.
fn rigidez_local(l: f64, s: &Secao) -> [[f64; 12]; 12] {
    let mut k = [[0.; 12]; 12];
    let mut put = |dofs: &[usize], m: &[&[f64]]| {
        for (a, ra) in dofs.iter().zip(m) {
            for (b, v) in dofs.iter().zip(ra.iter()) {
                k[*a][*b] += v;
            }
        }
    };
    let ea = s.e * s.area / l;
    put(&[0, 6], &[&[ea, -ea], &[-ea, ea]]);
    let gj = s.g * s.j / l;
    put(&[3, 9], &[&[gj, -gj], &[-gj, gj]]);
    let (l2, l3) = (l * l, l * l * l);
    let c = s.e * s.iz / l3;
    put(&[1, 5, 7, 11], &[&[12. * c, 6. * l * c, -12. * c, 6. * l * c], &[6. * l * c, 4. * l2 * c, -6. * l * c, 2. * l2 * c], &[-12. * c, -6. * l * c, 12. * c, -6. * l * c], &[6. * l * c, 2. * l2 * c, -6. * l * c, 4. * l2 * c]]);
    let c = s.e * s.iy / l3;
    put(&[2, 4, 8, 10], &[&[12. * c, -6. * l * c, -12. * c, -6. * l * c], &[-6. * l * c, 4. * l2 * c, 6. * l * c, 2. * l2 * c], &[-12. * c, 6. * l * c, 12. * c, 6. * l * c], &[-6. * l * c, 2. * l2 * c, 6. * l * c, 4. * l2 * c]]);
    k
}

/// Forças de engaste perfeito (as que os nós fazem na barra) para carga uniforme local `q`.
fn engaste_local(l: f64, q: V3) -> [f64; 12] {
    let mut f = [0.; 12];
    f[0] = q[0] * l / 2.;
    f[6] = q[0] * l / 2.;
    f[1] = q[1] * l / 2.;
    f[7] = q[1] * l / 2.;
    f[5] = q[1] * l * l / 12.;
    f[11] = -q[1] * l * l / 12.;
    f[2] = q[2] * l / 2.;
    f[8] = q[2] * l / 2.;
    f[4] = -q[2] * l * l / 12.;
    f[10] = q[2] * l * l / 12.;
    // são as cargas equivalentes nos nós; o nó faz na barra o oposto
    f.map(|v| -v)
}

/// Graus locais soltos de uma barra: os giros de flexão das pontas articuladas.
fn soltos(a: [bool; 2]) -> Vec<usize> {
    [(a[0], [4, 5]), (a[1], [10, 11])].into_iter().filter(|x| x.0).flat_map(|x| x.1).collect()
}

/// Tira os graus soltos da rigidez e das forças de engaste (condensação estática): sobra o que a barra
/// oferece com aqueles giros livres.
fn condensar(k: &mut [[f64; 12]; 12], f: &mut [f64; 12], soltos: &[usize]) {
    for &r in soltos {
        let (kr, fr, p) = (k[r], f[r], k[r][r]);
        for i in 0..12 {
            let c = kr[i] / p;
            for j in 0..12 {
                k[i][j] -= c * kr[j];
            }
            f[i] -= c * fr;
        }
        for i in 0..12 {
            k[r][i] = 0.;
            k[i][r] = 0.;
        }
        f[r] = 0.;
    }
}

fn para_local(e: &[V3; 3], v: V3) -> V3 {
    [geo3d::dot(e[0], v), geo3d::dot(e[1], v), geo3d::dot(e[2], v)]
}

fn para_global(e: &[V3; 3], v: V3) -> V3 {
    [0, 1, 2].map(|k| e[0][k] * v[0] + e[1][k] * v[1] + e[2][k] * v[2])
}

/// Resolve um sistema pequeno (os giros soltos de uma barra) por eliminação de Gauss com pivô parcial.
/// `None` = sistema singular.
fn gauss(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    let escala = a.iter().flat_map(|r| r.iter()).fold(0f64, |m, v| m.max(v.abs())).max(1e-300);
    for c in 0..n {
        let p = (c..n).max_by(|x, y| a[*x][c].abs().total_cmp(&a[*y][c].abs()))?;
        if a[p][c].abs() < escala * 1e-12 {
            return None;
        }
        a.swap(c, p);
        b.swap(c, p);
        for r in c + 1..n {
            let f = a[r][c] / a[c][c];
            for k in c..n {
                a[r][k] -= f * a[c][k];
            }
            b[r] -= f * b[c];
        }
    }
    let mut x = vec![0.; n];
    for r in (0..n).rev() {
        let s: f64 = (r + 1..n).map(|k| a[r][k] * x[k]).sum();
        x[r] = (b[r] - s) / a[r][r];
    }
    Some(x)
}

/// Fatora a matriz de rigidez (simétrica e positiva) sem trocar linhas, para resolver depois quantas
/// cargas se quiser. A coluna que fica sem rigidez, comparada com a que ela tinha, é um movimento livre:
/// `Err` devolve esse movimento (1 no grau que sobrou, os anteriores que acompanham, zero nos demais).
fn fatorar(a: &mut [Vec<f64>]) -> Result<(), Vec<f64>> {
    let n = a.len();
    let diag: Vec<f64> = (0..n).map(|i| a[i][i]).collect();
    let escala = diag.iter().fold(0f64, |m, v| m.max(v.abs())).max(1e-300);
    for c in 0..n {
        let piv = a[c][c];
        if !(piv > 1e-11 * diag[c] && piv > 1e-15 * escala) {
            let mut x = vec![0.; n];
            x[c] = 1.;
            for r in (0..c).rev() {
                let s: f64 = (r + 1..=c).map(|k| a[r][k] * x[k]).sum();
                x[r] = -s / a[r][r];
            }
            return Err(x);
        }
        for r in c + 1..n {
            let f = a[r][c] / piv;
            // o multiplicador fica guardado abaixo da diagonal
            a[r][c] = f;
            if f == 0. {
                continue;
            }
            for k in c + 1..n {
                a[r][k] -= f * a[c][k];
            }
        }
    }
    Ok(())
}

/// Aplica a matriz já fatorada a um vetor de cargas.
fn substituir(lu: &[Vec<f64>], mut b: Vec<f64>) -> Vec<f64> {
    let n = b.len();
    for c in 0..n {
        let v = b[c];
        if v == 0. {
            continue;
        }
        for r in c + 1..n {
            b[r] -= lu[r][c] * v;
        }
    }
    for r in (0..n).rev() {
        let s: f64 = (r + 1..n).map(|k| lu[r][k] * b[k]).sum();
        b[r] = (b[r] - s) / lu[r][r];
    }
    b
}

/// Grupos de barras ligadas entre si que não têm caminho até nenhum apoio (índices das barras).
pub fn grupos_sem_apoio(p: &Portico) -> Vec<Vec<usize>> {
    let n = p.nos.len();
    let mut pai: Vec<usize> = (0..n).collect();
    fn raiz(pai: &[usize], mut k: usize) -> usize {
        while pai[k] != k {
            k = pai[k];
        }
        k
    }
    for b in &p.barras {
        if b.i < n && b.j < n {
            let (a, c) = (raiz(&pai, b.i), raiz(&pai, b.j));
            pai[a.max(c)] = a.min(c);
        }
    }
    let mut apoiado = vec![false; n];
    for (k, no) in p.nos.iter().enumerate() {
        if no.apoio.iter().any(|a| *a) {
            apoiado[raiz(&pai, k)] = true;
        }
    }
    let mut grupos: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for (k, b) in p.barras.iter().enumerate() {
        if b.i < n && b.j < n && !apoiado[raiz(&pai, b.i)] {
            grupos.entry(raiz(&pai, b.i)).or_default().push(k);
        }
    }
    grupos.into_values().collect()
}

/// Por que o pórtico não pode ser resolvido.
#[derive(Clone, Debug, PartialEq)]
pub enum Falha {
    Dados(String),
    /// grupos de barras sem caminho até um apoio
    SemApoio(Vec<Vec<usize>>),
    /// nó que se move (graus 0 a 2) ou gira (3 a 5) sem resistência
    Mecanismo { no: usize, grau: usize },
}

impl Falha {
    /// A mensagem, com `nome` dizendo como chamar cada barra.
    pub fn texto(&self, p: &Portico, nome: impl Fn(usize) -> String) -> String {
        let nomes = |barras: &[usize]| {
            let mut v: Vec<String> = vec![];
            for &b in barras {
                let n = nome(b);
                if !v.contains(&n) {
                    v.push(n);
                }
            }
            v.join(", ")
        };
        match self {
            Falha::Dados(m) => m.clone(),
            Falha::SemApoio(g) => format!("estrutura instável: sem caminho até um apoio: {}. Apoie, ligue ao resto ou deixe fora do modelo", g.iter().map(|x| nomes(x)).collect::<Vec<_>>().join(" | ")),
            Falha::Mecanismo { no, grau } => {
                let q = p.nos[*no].p;
                let nas: Vec<usize> = p.barras.iter().enumerate().filter(|(_, b)| b.i == *no || b.j == *no).map(|x| x.0).collect();
                let como = if *grau < 3 { "se move em" } else { "gira em torno de" };
                format!("estrutura instável: há um mecanismo. O nó {} ({:.0}, {:.0}, {:.0}; {}) {como} {} sem resistência (apoios ou ligações insuficientes)", no + 1, q[0], q[1], q[2], nomes(&nas), ["X", "Y", "Z"][grau % 3])
            }
        }
    }
}

/// Uma barra já pronta para receber qualquer carga.
struct Pre {
    l: f64,
    e: [V3; 3],
    /// rigidez local com os giros articulados condensados
    kl: [[f64; 12]; 12],
    /// rigidez antes de soltar as pontas, para a carga de engaste e o giro da ponta articulada
    inteira: [[f64; 12]; 12],
}

/// A matriz da estrutura montada e fatorada uma vez: cada combinação de cargas só substitui.
pub struct Sistema {
    p: Portico,
    pre: Vec<Pre>,
    k: Vec<Vec<f64>>,
    lu: Vec<Vec<f64>>,
    livres: Vec<usize>,
    mola: Vec<f64>,
    /// nós que alguma barra usa
    usado: Vec<bool>,
}

/// Amostras dos diagramas por barra (inclui as duas pontas).
pub const AMOSTRAS: usize = 21;

/// Analisa o pórtico com as cargas que estão nos nós e nas barras.
pub fn analisar(p: &Portico) -> Result<Resultado, String> {
    let s = Sistema::montar(p).map_err(|f| f.texto(p, |b| format!("barra {}", b + 1)))?;
    let nos: Vec<[f64; 6]> = p.nos.iter().map(|n| n.carga).collect();
    let q: Vec<V3> = p.barras.iter().map(|b| b.q).collect();
    s.resolver(&nos, &q)
}

impl Sistema {
    /// Monta e fatora. As cargas do pórtico não entram aqui.
    pub fn montar(p: &Portico) -> Result<Sistema, Falha> {
        let n = p.nos.len();
        if n == 0 || p.barras.is_empty() {
            return Err(Falha::Dados("pórtico sem nós ou sem barras".into()));
        }
        let ndof = 6 * n;
        // mola de giro mínima nos nós com ponta articulada (ver adiante)
        let mut mola = vec![0f64; n];
        let mut usado = vec![false; n];
        let mut k = vec![vec![0.; ndof]; ndof];
        let mut pre = vec![];
        for (bi, b) in p.barras.iter().enumerate() {
            if b.i >= n || b.j >= n || b.i == b.j {
                return Err(Falha::Dados(format!("barra {}: nós inválidos", bi + 1)));
            }
            (usado[b.i], usado[b.j]) = (true, true);
            let (a, c) = (p.nos[b.i].p, p.nos[b.j].p);
            let l = geo3d::dist(a, c);
            let e = eixos_locais(a, c, b.ref_y).map_err(|m| Falha::Dados(format!("barra {}: {m}", bi + 1)))?;
            let s = &b.secao;
            if !(s.e > 0. && s.area > 0. && s.iy > 0. && s.iz > 0. && s.j > 0. && s.g > 0.) {
                return Err(Falha::Dados(format!("barra {}: seção ou material sem rigidez", bi + 1)));
            }
            let inteira = rigidez_local(l, s);
            let mut kl = inteira;
            condensar(&mut kl, &mut [0.; 12], &soltos(b.articulada));
            for (no, a) in [(b.i, b.articulada[0]), (b.j, b.articulada[1])] {
                if a {
                    mola[no] = mola[no].max(1e-7 * s.e * s.iy.min(s.iz) / l);
                }
            }
            // matriz de rotação 12×12 (blocos 3×3 com as linhas = eixos locais): K = Tᵀ·k·T
            let t = |r: usize, c: usize| -> f64 {
                if r / 3 != c / 3 {
                    0.
                } else {
                    e[r % 3][c % 3]
                }
            };
            let dofs: Vec<usize> = (0..6).map(|d| 6 * b.i + d).chain((0..6).map(|d| 6 * b.j + d)).collect();
            // kt = k·T
            let mut kt = [[0.; 12]; 12];
            for r in 0..12 {
                for c in 0..12 {
                    kt[r][c] = (0..12).filter(|m| m / 3 == c / 3).map(|m| kl[r][m] * t(m, c)).sum();
                }
            }
            for r in 0..12 {
                for c in 0..12 {
                    let v: f64 = (0..12).filter(|m| m / 3 == r / 3).map(|m| t(m, r) * kt[m][c]).sum();
                    k[dofs[r]][dofs[c]] += v;
                }
            }
            pre.push(Pre { l, e, kl, inteira });
        }
        let grupos = grupos_sem_apoio(p);
        if !grupos.is_empty() {
            return Err(Falha::SemApoio(grupos));
        }
        // com todas as barras articuladas num nó o giro dele não tem quem segure: sem a mola a matriz fica
        // singular, embora a estrutura seja estável. A mola é 1e-7 da rigidez da barra e não muda o resultado
        for (i, m) in mola.iter().enumerate() {
            for d in 3..6 {
                k[6 * i + d][6 * i + d] += m;
            }
        }
        // nó sem barra nenhuma (sobra de barra deixada de fora) não entra na conta
        let livres: Vec<usize> = (0..ndof).filter(|d| usado[d / 6] && !p.nos[d / 6].apoio[d % 6]).collect();
        let mut lu: Vec<Vec<f64>> = livres.iter().map(|r| livres.iter().map(|c| k[*r][*c]).collect()).collect();
        if let Err(modo) = fatorar(&mut lu) {
            // o nó que mais anda no movimento livre; sem translação, o que mais gira
            let maior = |translacao: bool| modo.iter().zip(&livres).filter(|(_, d)| (*d % 6 < 3) == translacao).map(|(v, d)| (v.abs(), *d)).max_by(|a, b| a.0.total_cmp(&b.0));
            let d = maior(true).filter(|x| x.0 > 1e-6).or_else(|| maior(false)).map_or(0, |x| x.1);
            return Err(Falha::Mecanismo { no: d / 6, grau: d % 6 });
        }
        Ok(Sistema { p: p.clone(), pre, k, lu, livres, mola, usado })
    }

    /// Resolve um caso: a carga de cada nó (global) e a distribuída de cada barra (global).
    pub fn resolver(&self, cargas: &[[f64; 6]], q: &[V3]) -> Result<Resultado, String> {
        let p = &self.p;
        let n = p.nos.len();
        let ndof = 6 * n;
        if cargas.len() != n || q.len() != p.barras.len() {
            return Err("cargas em número diferente dos nós ou das barras".into());
        }
        let mut f = vec![0.; ndof];
        for (i, c) in cargas.iter().enumerate() {
            if !self.usado[i] && c.iter().any(|x| *x != 0.) {
                return Err(format!("nó {}: há carga num nó que nenhuma barra usa", i + 1));
            }
            for d in 0..6 {
                f[6 * i + d] += c[d];
            }
        }
        let mut engastes: Vec<([f64; 12], V3)> = vec![];
        for ((b, pr), qg) in p.barras.iter().zip(&self.pre).zip(q) {
            let ql = para_local(&pr.e, *qg);
            let mut fe = engaste_local(pr.l, ql);
            let mut copia = pr.inteira;
            condensar(&mut copia, &mut fe, &soltos(b.articulada));
            let dofs: Vec<usize> = (0..6).map(|d| 6 * b.i + d).chain((0..6).map(|d| 6 * b.j + d)).collect();
            // a carga equivalente nos nós é o oposto do que o nó faz na barra no engaste
            for blk in 0..4 {
                let v = para_global(&pr.e, [fe[3 * blk], fe[3 * blk + 1], fe[3 * blk + 2]]);
                for d in 0..3 {
                    f[dofs[3 * blk + d]] -= v[d];
                }
            }
            engastes.push((fe, ql));
        }
        let x = substituir(&self.lu, self.livres.iter().map(|r| f[*r]).collect());
        let mut u = vec![0.; ndof];
        for (v, d) in x.iter().zip(&self.livres) {
            u[*d] = *v;
        }
        let maior_momento = f.iter().enumerate().filter(|(d, _)| d % 6 >= 3).fold(0f64, |a, (_, v)| a.max(v.abs()));
        for (i, m) in self.mola.iter().enumerate() {
            if (3..6).any(|d| !p.nos[i].apoio[d] && (m * u[6 * i + d]).abs() > 1e-3 * maior_momento.max(1.)) {
                return Err(format!("nó {}: há momento aplicado num nó em que todas as barras são articuladas", i + 1));
            }
        }
        let mut reacoes = vec![[0.; 6]; n];
        for d in 0..ndof {
            if self.usado[d / 6] && p.nos[d / 6].apoio[d % 6] {
                reacoes[d / 6][d % 6] = (0..ndof).map(|c| self.k[d][c] * u[c]).sum::<f64>() - f[d];
            }
        }
        let mut barras = vec![];
        for ((b, pr), (fe, ql)) in p.barras.iter().zip(&self.pre).zip(engastes) {
            let ug = |no: usize, o: usize| [u[6 * no + o], u[6 * no + o + 1], u[6 * no + o + 2]];
            let mut ul = [0.; 12];
            for (blk, (no, o)) in [(b.i, 0), (b.i, 3), (b.j, 0), (b.j, 3)].into_iter().enumerate() {
                let v = para_local(&pr.e, ug(no, o));
                ul[3 * blk..3 * blk + 3].copy_from_slice(&v);
            }
            let mut pontas = [0.; 12];
            for r in 0..12 {
                pontas[r] = (0..12).map(|c| pr.kl[r][c] * ul[c]).sum::<f64>() + fe[r];
            }
            // giro da própria ponta articulada (diferente do giro do nó), para a deformada
            let soltas = soltos(b.articulada);
            if !soltas.is_empty() {
                let (k0, f0) = (&pr.inteira, engaste_local(pr.l, ql));
                let a: Vec<Vec<f64>> = soltas.iter().map(|r| soltas.iter().map(|c| k0[*r][*c]).collect()).collect();
                let bb: Vec<f64> = soltas.iter().map(|r| -f0[*r] - (0..12).filter(|c| !soltas.contains(c)).map(|c| k0[*r][c] * ul[c]).sum::<f64>()).collect();
                if let Some(g) = gauss(a, bb) {
                    soltas.iter().zip(g).for_each(|(r, v)| ul[*r] = v);
                }
            }
            let (l, q) = (pr.l, ql);
            let fi: V3 = [pontas[0], pontas[1], pontas[2]];
            let mi: V3 = [pontas[3], pontas[4], pontas[5]];
            let s = &b.secao;
            let mut diagrama = vec![];
            for k in 0..AMOSTRAS {
                let xs = l * k as f64 / (AMOSTRAS - 1) as f64;
                // equilíbrio do trecho [0, xs]: forças da ponta i, carga distribuída e o corte
                let rf = geo3d::mul(geo3d::add(fi, geo3d::mul(q, xs)), -1.);
                let braco_i: V3 = [-xs, 0., 0.];
                let braco_q: V3 = [-xs / 2., 0., 0.];
                let rm = geo3d::mul(geo3d::add(geo3d::add(mi, cross(braco_i, fi)), cross(braco_q, geo3d::mul(q, xs))), -1.);
                let xi = xs / l;
                let (n1, n2, n3, n4) = (1. - 3. * xi * xi + 2. * xi.powi(3), l * (xi - 2. * xi * xi + xi.powi(3)), 3. * xi * xi - 2. * xi.powi(3), l * (xi.powi(3) - xi * xi));
                let bolha = xs * xs * (l - xs) * (l - xs) / 24.;
                let v = n1 * ul[1] + n2 * ul[5] + n3 * ul[7] + n4 * ul[11] + q[1] * bolha / (s.e * s.iz);
                let w = n1 * ul[2] - n2 * ul[4] + n3 * ul[8] - n4 * ul[10] + q[2] * bolha / (s.e * s.iy);
                // `rf` e `rm` agem na face +x do trecho: N > 0 é tração; o sinal de My acompanha o de Mz
                // (positivo quando a carga no sentido −local traciona o lado +local)
                diagrama.push(Esforcos { x: xs, n: rf[0], vy: rf[1], vz: rf[2], t: rm[0], my: -rm[1], mz: rm[2], v, w });
            }
            barras.push(ResultadoBarra { comprimento: l, eixos: pr.e, pontas, diagrama });
        }
        let deslocamentos = (0..n).map(|i| [0, 1, 2, 3, 4, 5].map(|d| u[6 * i + d])).collect();
        Ok(Resultado { deslocamentos, reacoes, barras })
    }
}

/// Propriedades de seções comuns, a partir das cotas em mm (cantos vivos, sem raios de
/// concordância). Devolve (área, Iy, Iz, J): `iz` é a inércia da flexão que usa a altura `h` (o eixo
/// local y da barra segue a altura) e `iy` a que usa a largura `b`.
pub mod secoes {
    use std::f64::consts::PI;

    /// Tubo redondo de diâmetro `d` e parede `t` (t = 0: barra maciça).
    pub fn tubo_redondo(d: f64, t: f64) -> (f64, f64, f64, f64) {
        let di = if t <= 0. || 2. * t >= d { 0. } else { d - 2. * t };
        let a = PI / 4. * (d * d - di * di);
        let i = PI / 64. * (d.powi(4) - di.powi(4));
        (a, i, i, 2. * i)
    }

    /// Tubo retangular `b` × `h` (largura × altura), parede `t` (t = 0: barra maciça). J de parede
    /// fina (Bredt) para tubo e a aproximação de Saint-Venant para a barra.
    pub fn tubo_retangular(b: f64, h: f64, t: f64) -> (f64, f64, f64, f64) {
        if t <= 0. || 2. * t >= b.min(h) {
            let (a, c) = (b.max(h), b.min(h));
            let j = a * c.powi(3) * (1. / 3. - 0.21 * c / a * (1. - c.powi(4) / (12. * a.powi(4))));
            return (b * h, h * b.powi(3) / 12., b * h.powi(3) / 12., j);
        }
        let (bi, hi) = (b - 2. * t, h - 2. * t);
        let a = b * h - bi * hi;
        let iy = (h * b.powi(3) - hi * bi.powi(3)) / 12.;
        let iz = (b * h.powi(3) - bi * hi.powi(3)) / 12.;
        let (bm, hm) = (b - t, h - t);
        let j = 2. * t * bm * bm * hm * hm / (bm + hm);
        (a, iy, iz, j)
    }

    /// Perfil I duplamente simétrico: altura `h`, mesa `b`, alma `tw`, mesa `tf`.
    pub fn perfil_i(h: f64, b: f64, tw: f64, tf: f64) -> (f64, f64, f64, f64) {
        let hw = h - 2. * tf;
        let a = 2. * b * tf + hw * tw;
        let iz = (b * h.powi(3) - (b - tw) * hw.powi(3)) / 12.;
        let iy = (2. * tf * b.powi(3) + hw * tw.powi(3)) / 12.;
        let j = (2. * b * tf.powi(3) + (h - tf) * tw.powi(3)) / 3.;
        (a, iy, iz, j)
    }
}

/// Aço dos membros quando o modelo nasce do documento (MPa).
pub const E_ACO: f64 = 200_000.;
pub const G_ACO: f64 = 77_000.;

/// Seção de pórtico de um membro estrutural, pelas cotas dele (mm, MPa). Perfis abertos fora do I
/// (U, T, cantoneira) ainda não entram: a torção e o eixo principal deles pedem outro cálculo.
pub fn secao_do_membro(kind: fenkra_core::SectionKind, d: &[f64]) -> Result<Secao, String> {
    use fenkra_core::SectionKind::*;
    let g = |i: usize| d.get(i).copied().ok_or_else(|| "cota da seção faltando".to_string());
    let (area, iy, iz, j) = match kind {
        TuboRedondo => secoes::tubo_redondo(g(0)?, g(1)?),
        BarraRedonda => secoes::tubo_redondo(g(0)?, 0.),
        TuboQuadrado => secoes::tubo_retangular(g(0)?, g(0)?, g(1)?),
        TuboRetangular => secoes::tubo_retangular(g(0)?, g(1)?, g(2)?),
        BarraQuadrada => secoes::tubo_retangular(g(0)?, g(0)?, 0.),
        BarraChata => secoes::tubo_retangular(g(0)?, g(1)?, 0.),
        PerfilI => secoes::perfil_i(g(0)?, g(1)?, g(2)?, g(3)?),
        _ => return Err(format!("seção {} ainda não entra na análise de pórtico", crate::structural::kind_label(kind))),
    };
    Ok(Secao { e: E_ACO, g: G_ACO, area, iy, iz, j })
}

/// Pórtico montado a partir dos membros retos do documento: as pontas viram nós (pontas a menos de
/// 0,01 mm são o mesmo nó) e a linha que tem um nó no meio (junta em T) é dividida nele. Sem apoios
/// nem cargas: quem chama escolhe. Devolve também, por barra, o (comando, linha) de origem.
pub fn modelo_da_estrutura(doc: &fenkra_core::Document) -> Result<(Portico, Vec<(fenkra_core::Id, usize)>), String> {
    let m = modelo_das_barras(doc, &[], &[], &[])?;
    Ok((m.portico, m.origem))
}

/// O modelo de barras com o que só alguns pedem.
#[derive(Clone, Debug, PartialEq)]
pub struct ModeloBarras {
    /// primeiro as barras dos membros (uma por item de `origem`), depois as ligações por encosto
    pub portico: Portico,
    pub origem: Vec<(fenkra_core::Id, usize)>,
    /// os dois comandos de cada ligação por encosto
    pub elos: Vec<(fenkra_core::Id, fenkra_core::Id)>,
    /// nós que são pé de pilar, pé de escada ou têm placa de base: (nó, comando, motivo)
    pub pes: Vec<(usize, fenkra_core::Id, &'static str)>,
}

/// Ponta de membro a até esta distância do pé é a parte que pode encostar de lado (o montante que desce
/// pela face da longarina ou da borda da plataforma).
const ALCANCE: f64 = 300.;

struct Linha {
    id: fenkra_core::Id,
    f: crate::st_frames::MemberFrame,
    sec: Secao,
    /// barra chata deitada: chapa de piso ou de apoio
    chapa: bool,
}

impl Linha {
    fn comp(&self) -> f64 {
        geo3d::dist(self.f.start, self.f.end)
    }
    fn u(&self) -> V3 {
        geo3d::unit(geo3d::sub(self.f.end, self.f.start)).unwrap_or([0., 0., 1.])
    }
    /// Do ponto da linha guia ao centro da seção.
    fn centro(&self) -> V3 {
        geo3d::sub(self.f.no_centro(self.f.start), self.f.start)
    }
    /// Se o ponto `p` cai no trecho da linha guia.
    fn passa_por(&self, p: V3) -> bool {
        let u = self.u();
        let t = geo3d::dot(geo3d::sub(p, self.f.start), u);
        t > -0.05 && t < self.comp() + 0.05 && geo3d::norm(geo3d::sub(geo3d::sub(p, self.f.start), geo3d::mul(u, t))) < 0.05
    }
}

/// Meia largura da seção de `f` na direção `n`.
fn meia(f: &crate::st_frames::MemberFrame, n: V3) -> f64 {
    geo3d::dot(f.x, n).abs() * f.w / 2. + geo3d::dot(f.y, n).abs() * f.h / 2.
}

/// Se a seção de `a`, com o centro em `x`, encosta na caixa da barra `b` (folga de 1 mm): devolve a
/// posição ao longo da linha de `b`.
fn encosta(a: &Linha, b: &Linha, x: V3) -> Option<f64> {
    let (u, comp) = (b.u(), b.comp());
    let d = geo3d::sub(x, geo3d::add(b.f.start, b.centro()));
    let t = geo3d::dot(d, u);
    if t < -meia(&a.f, u) - 1. || t > comp + meia(&a.f, u) + 1. {
        return None;
    }
    let r = geo3d::sub(d, geo3d::mul(u, t));
    (geo3d::dot(r, b.f.x).abs() <= b.f.w / 2. + meia(&a.f, b.f.x) + 1. && geo3d::dot(r, b.f.y).abs() <= b.f.h / 2. + meia(&a.f, b.f.y) + 1.).then(|| t.clamp(0., comp))
}

/// Onde a ponta `inicio` de `a` encosta em `b`: (distância ao longo de `a` a partir da ponta, posição
/// em `b`). Primeiro a própria ponta; depois, o trecho de até `ALCANCE` dela que passa ao lado de `b`.
fn contato(a: &Linha, b: &Linha, inicio: bool) -> Option<(f64, f64)> {
    let (p, v) = if inicio { (a.f.start, a.u()) } else { (a.f.end, geo3d::mul(a.u(), -1.)) };
    let x0 = geo3d::add(p, a.centro());
    if let Some(t) = encosta(a, b, x0) {
        return Some((0., t));
    }
    // mais perto entre as duas retas; paralelas só contam pela ponta
    let w = b.u();
    let c = geo3d::dot(v, w);
    if c.abs() > 0.99 {
        return None;
    }
    let r = geo3d::sub(x0, geo3d::add(b.f.start, b.centro()));
    let s = ((c * geo3d::dot(w, r) - geo3d::dot(v, r)) / (1. - c * c)).clamp(0., a.comp().min(ALCANCE));
    encosta(a, b, geo3d::add(x0, geo3d::mul(v, s))).map(|t| (s, t))
}

/// Modelo de barras com as ligações por encosto dos comandos de `ligar` (o que não encosta fica solto),
/// um nó no meio das linhas dos comandos de `meios` e os pés que podem virar apoio; os comandos de
/// `guarda` nunca são pé.
pub fn modelo_das_barras(doc: &fenkra_core::Document, ligar: &[fenkra_core::Id], meios: &[fenkra_core::Id], guarda: &[fenkra_core::Id]) -> Result<ModeloBarras, String> {
    use fenkra_core::FeatureKind;
    let vars = doc.eval_params().map_err(|e| e.to_string())?;
    let mut linhas: Vec<Linha> = vec![];
    for (_, f) in doc.active_features() {
        let FeatureKind::StructMember(m) = &f.kind else { continue };
        let dims: Vec<f64> = m.dims.iter().map(|x| fenkra_core::expr::eval_str(x.trim(), &vars).map_err(|e| format!("{}: {e}", f.name))).collect::<Result<_, _>>()?;
        let sec = secao_do_membro(m.kind, &dims).map_err(|e| format!("{}: {e}", f.name))?;
        for fr in crate::st_frames::eixos_do_membro(doc, f.id) {
            if !fr.straight {
                return Err(format!("{}: linha {} não é reta (curva ainda não entra no pórtico)", f.name, fr.line + 1));
            }
            let deitada = geo3d::unit(geo3d::sub(fr.end, fr.start)).is_some_and(|u| u[2].abs() < 0.1);
            let chapa = m.kind == fenkra_core::SectionKind::BarraChata && deitada && fr.w > 3. * fr.h;
            linhas.push(Linha { id: f.id, f: fr, sec, chapa });
        }
    }
    if linhas.is_empty() {
        return Err("não há membros estruturais".into());
    }
    let mut nos: Vec<No> = vec![];
    let no_de = |p: V3, nos: &mut Vec<No>| -> usize {
        match nos.iter().position(|n| geo3d::dist(n.p, p) < 0.01) {
            Some(k) => k,
            None => {
                nos.push(No::livre(p));
                nos.len() - 1
            }
        }
    };
    for l in &linhas {
        no_de(l.f.start, &mut nos);
        no_de(l.f.end, &mut nos);
    }
    for l in linhas.iter().filter(|l| meios.contains(&l.id)) {
        no_de(geo3d::mul(geo3d::add(l.f.start, l.f.end), 0.5), &mut nos);
    }
    // ligações por encosto: os dois pontos entram como nós antes de dividir as linhas
    let mut pares: Vec<(V3, V3, usize, usize)> = vec![];
    let mut criados: Vec<Vec<f64>> = vec![vec![]; linhas.len()];
    // junta o ponto à ponta da linha, ou a outro já criado nela, a menos de 5 mm: barra curtíssima
    // estraga a conta
    let ajustar = |t: f64, comp: f64, feitos: &mut Vec<f64>| -> f64 {
        if t < 5. {
            return 0.;
        }
        if t > comp - 5. {
            return comp;
        }
        if let Some(x) = feitos.iter().find(|x| (**x - t).abs() < 5.) {
            return *x;
        }
        feitos.push(t);
        t
    };
    for (i, a) in linhas.iter().enumerate() {
        for inicio in [true, false] {
            let (p, v) = if inicio { (a.f.start, a.u()) } else { (a.f.end, geo3d::mul(a.u(), -1.)) };
            for (j, b) in linhas.iter().enumerate() {
                if i == j || !(ligar.contains(&a.id) || ligar.contains(&b.id)) || b.passa_por(p) {
                    continue;
                }
                let Some((s, t)) = contato(a, b, inicio) else { continue };
                let s = ajustar(s, a.comp(), &mut criados[i]);
                let t = ajustar(t, b.comp(), &mut criados[j]);
                let pa = geo3d::add(p, geo3d::mul(v, s));
                let pb = geo3d::add(b.f.start, geo3d::mul(b.u(), t));
                no_de(pa, &mut nos);
                no_de(pb, &mut nos);
                pares.push((pa, pb, i, j));
            }
        }
    }
    let mut barras = vec![];
    let mut origem = vec![];
    for l in &linhas {
        let (a, b) = (l.f.start, l.f.end);
        let comp = geo3d::dist(a, b);
        let Some(u) = geo3d::unit(geo3d::sub(b, a)) else { continue };
        // nós no meio da linha, em ordem
        let mut meio: Vec<(f64, usize)> = nos
            .iter()
            .enumerate()
            .filter_map(|(k, n)| {
                let t = geo3d::dot(geo3d::sub(n.p, a), u);
                let fora = geo3d::norm(geo3d::sub(geo3d::sub(n.p, a), geo3d::mul(u, t)));
                (fora < 0.05 && t > 0.01 && t < comp - 0.01).then_some((t, k))
            })
            .collect();
        meio.sort_by(|x, y| x.0.total_cmp(&y.0));
        let seq: Vec<usize> = std::iter::once(no_de(a, &mut nos)).chain(meio.into_iter().map(|m| m.1)).chain(std::iter::once(no_de(b, &mut nos))).collect();
        for w in seq.windows(2) {
            barras.push(Barra { i: w[0], j: w[1], secao: l.sec, ref_y: Some(l.f.y), q: [0.; 3], articulada: [false; 2] });
            origem.push((l.id, l.f.line));
        }
    }
    let membros = barras.len();
    let mut elos = vec![];
    for (pa, pb, i, j) in pares {
        let (na, nb) = (no_de(pa, &mut nos), no_de(pb, &mut nos));
        if na == nb || barras.iter().skip(membros).any(|x: &Barra| (x.i, x.j) == (na, nb) || (x.i, x.j) == (nb, na)) {
            continue;
        }
        // nó rígido curto: a seção de quem encosta, dez vezes mais rígida
        let s = linhas[i].sec;
        barras.push(Barra { i: na, j: nb, secao: Secao { e: 10. * s.e, g: 10. * s.g, ..s }, ref_y: None, q: [0.; 3], articulada: [false; 2] });
        elos.push((linhas[i].id, linhas[j].id));
    }
    // pés: placa de base, ponta de baixo livre de pilar e pé de escada
    let mut pes: Vec<(usize, fenkra_core::Id, &'static str)> = vec![];
    let achar = |p: V3| nos.iter().position(|n| geo3d::dist(n.p, p) < 0.01);
    for (_, f) in doc.active_features() {
        let FeatureKind::StructLigacao(l) = &f.kind else { continue };
        if l.tipo != fenkra_core::TipoLigacao::PlacaDeBase {
            continue;
        }
        if let Some(x) = linhas.iter().find(|x| x.id == l.a.membro && x.f.line == l.a.trecho as usize) {
            if let Some(no) = achar(if l.a.fim { x.f.end } else { x.f.start }) {
                pes.push((no, x.id, "placa de base"));
            }
        }
    }
    for (i, a) in linhas.iter().enumerate() {
        let uz = a.u()[2].abs();
        if uz <= 0.1 || guarda.contains(&a.id) {
            continue;
        }
        let pilar = uz > 0.95;
        let inicio = a.f.start[2] < a.f.end[2];
        let p = if inicio { a.f.start } else { a.f.end };
        let Some(no) = achar(p) else { continue };
        // nenhuma outra linha de membro chega ali
        if barras.iter().zip(&origem).any(|(b, o)| (b.i == no || b.j == no) && *o != (a.id, a.f.line)) {
            continue;
        }
        if !pilar {
            // só a ponta mais baixa do comando é o pé da escada
            let chao = linhas.iter().filter(|x| x.id == a.id).map(|x| x.f.start[2].min(x.f.end[2])).fold(f64::MAX, f64::min);
            if p[2] > chao + 50. {
                continue;
            }
        }
        // quem encosta em outro membro (montante na face da longarina, poste sobre uma viga) não está
        // no chão; a chapa de apoio deitada não conta
        let apoiado_em_membro = linhas.iter().enumerate().any(|(j, b)| {
            if i == j || b.chapa || b.passa_por(a.f.start) || b.passa_por(a.f.end) {
                return false;
            }
            if pilar {
                contato(a, b, inicio).is_some()
            } else {
                let bz = b.u()[2].abs();
                (bz <= 0.1 || bz > 0.95) && !ligar.contains(&b.id) && encosta(a, b, geo3d::add(p, a.centro())).is_some()
            }
        });
        if !apoiado_em_membro && !pes.iter().any(|x| x.0 == no) {
            pes.push((no, a.id, if pilar { "pé de pilar" } else { "pé de escada" }));
        }
    }
    Ok(ModeloBarras { portico: Portico { nos, barras }, origem, elos, pes })
}

#[cfg(test)]
mod tests {
    use super::*;

    const E: f64 = 200_000.;
    const G: f64 = 77_000.;

    fn secao() -> Secao {
        let (area, iy, iz, j) = secoes::tubo_retangular(50., 100., 4.);
        Secao { e: E, g: G, area, iy, iz, j }
    }

    fn perto(a: f64, b: f64, rel: f64) -> bool {
        (a - b).abs() <= rel * b.abs().max(1e-9)
    }

    /// Balanço de 2 m com carga P na ponta: flecha PL³/3EI, giro PL²/2EI, momento no engaste PL.
    #[test]
    fn balanco_com_carga_na_ponta() {
        let s = secao();
        let (l, p) = (2000., -1000.);
        let mut ponta = No::livre([l, 0., 0.]);
        ponta.carga[2] = p;
        let pt = Portico { nos: vec![No::engaste([0., 0., 0.]), ponta], barras: vec![Barra { i: 0, j: 1, secao: s, ref_y: None, q: [0.; 3], articulada: [false; 2] }] };
        let r = analisar(&pt).unwrap();
        // barra em X: y local = Z global, então a flexão em Z usa Iz
        let flecha = p * l.powi(3) / (3. * E * s.iz);
        assert!(perto(r.deslocamentos[1][2], flecha, 1e-9), "{} {}", r.deslocamentos[1][2], flecha);
        assert!(perto(r.reacoes[0][2], -p, 1e-9));
        let b = &r.barras[0];
        assert!(perto(b.maximo(|e| e.mz), (p * l).abs(), 1e-9));
        // momento cai linear até zero na ponta, e a flecha do diagrama bate com a do nó
        assert!(b.diagrama.last().unwrap().mz.abs() < 1e-6);
        assert!(perto(b.diagrama.last().unwrap().v, flecha, 1e-9));
        // flecha no meio: P x²(3L − x)/6EI
        let m = &b.diagrama[AMOSTRAS / 2];
        assert!(perto(m.v, p * (l / 2.).powi(2) * (3. * l - l / 2.) / (6. * E * s.iz), 1e-9));
    }

    /// Viga biapoiada com carga uniforme: Mmáx = qL²/8 no meio, flecha 5qL⁴/384EI, reações qL/2.
    #[test]
    fn biapoiada_com_carga_uniforme() {
        let s = secao();
        let (l, q) = (6000., -2.);
        let mut a = No::rotula([0., 0., 0.]);
        // trava o giro em torno do eixo da barra e o deslocamento ao longo dela só num lado
        a.apoio[3] = true;
        let mut b = No::rotula([l, 0., 0.]);
        b.apoio[0] = false;
        let pt = Portico { nos: vec![a, b], barras: vec![Barra { i: 0, j: 1, secao: s, ref_y: None, q: [0., 0., q], articulada: [false; 2] }] };
        let r = analisar(&pt).unwrap();
        let br = &r.barras[0];
        let meio = &br.diagrama[AMOSTRAS / 2];
        assert!(perto(meio.mz, -q * l * l / 8., 1e-9), "Mz {} esperado {}", meio.mz, -q * l * l / 8.);
        assert!(perto(meio.v, 5. * q * l.powi(4) / (384. * E * s.iz), 1e-9));
        assert!(meio.vy.abs() < 1e-6, "cortante zero no meio: {}", meio.vy);
        assert!(perto(r.reacoes[0][2], -q * l / 2., 1e-9) && perto(r.reacoes[1][2], -q * l / 2., 1e-9));
        assert!(perto(br.maximo(|e| e.vy), (q * l / 2.).abs(), 1e-9));
    }

    /// B631: a mesma viga entre dois engastes: rígida é a biengastada, com as duas pontas articuladas é a
    /// biapoiada, e com uma só é a engastada e apoiada (qL²/8 no engaste, 5qL/8 e 3qL/8 de reação).
    #[test]
    fn pontas_articuladas_contra_biapoiada_e_biengastada() {
        let s = secao();
        let (l, q) = (5000., -3.);
        let viga = |articulada| {
            let b = Barra { i: 0, j: 1, secao: s, ref_y: None, q: [0., 0., q], articulada };
            analisar(&Portico { nos: vec![No::engaste([0.; 3]), No::engaste([l, 0., 0.])], barras: vec![b] }).unwrap()
        };
        let ql2 = (q * l * l).abs();
        let ei = E * s.iz;
        for (art, mi, mj, meio, flecha, ri) in [
            ([false, false], ql2 / 12., ql2 / 12., ql2 / 24., q * l.powi(4) / (384. * ei), 0.5),
            ([true, true], 0., 0., ql2 / 8., 5. * q * l.powi(4) / (384. * ei), 0.5),
            ([false, true], ql2 / 8., 0., ql2 / 16., q * l.powi(4) / (192. * ei), 0.625),
        ] {
            let r = viga(art);
            let d = &r.barras[0].diagrama;
            let (a, m, b) = (&d[0], &d[AMOSTRAS / 2], &d[AMOSTRAS - 1]);
            assert!((a.mz.abs() - mi).abs() < 1e-6 * ql2 && (b.mz.abs() - mj).abs() < 1e-6 * ql2, "{art:?} pontas {} {}", a.mz, b.mz);
            assert!((m.mz - meio).abs() < 1e-6 * ql2, "{art:?} meio {} {meio}", m.mz);
            assert!(perto(m.v, flecha, 1e-6), "{art:?} flecha {} {flecha}", m.v);
            assert!(perto(r.reacoes[0][2], -q * l * ri, 1e-6), "{art:?} reação {}", r.reacoes[0][2]);
        }
    }

    /// Duas barras articuladas no mesmo nó (treliça de duas barras): sem momento, e o nó não vira
    /// mecanismo. Com o momento aplicado nele não há quem segure: é recusado.
    #[test]
    fn no_so_com_pontas_articuladas() {
        let s = secao();
        let mut topo = No::livre([1000., 0., 1000.]);
        topo.carga[2] = -5000.;
        let bar = |i, j| Barra { i, j, secao: s, ref_y: Some([0., 1., 0.]), q: [0.; 3], articulada: [true; 2] };
        let mut p = Portico { nos: vec![No::engaste([0.; 3]), topo, No::engaste([2000., 0., 0.])], barras: vec![bar(0, 1), bar(1, 2)] };
        p.nos[1].apoio[1] = true;
        let r = analisar(&p).unwrap();
        for b in &r.barras {
            assert!(perto(b.diagrama[0].n, -5000. / 2f64.sqrt(), 1e-5), "{}", b.diagrama[0].n);
            assert!(b.maximo(|e| e.mz).max(b.maximo(|e| e.my)) < 1.);
        }
        p.nos[1].carga[4] = 1e5;
        assert!(analisar(&p).unwrap_err().contains("articuladas"));
    }

    /// Biengastada com carga uniforme: momento de ponta qL²/12, no meio qL²/24, flecha qL⁴/384EI.
    #[test]
    fn biengastada_com_carga_uniforme() {
        let s = secao();
        let (l, q) = (4000., -3.);
        let pt = Portico { nos: vec![No::engaste([0., 0., 0.]), No::engaste([l, 0., 0.])], barras: vec![Barra { i: 0, j: 1, secao: s, ref_y: None, q: [0., 0., q], articulada: [false; 2] }] };
        let r = analisar(&pt).unwrap();
        let d = &r.barras[0].diagrama;
        assert!(perto(d[0].mz, q * l * l / 12., 1e-9), "{}", d[0].mz);
        assert!(perto(d[AMOSTRAS / 2].mz, -q * l * l / 24., 1e-9));
        assert!(perto(d[AMOSTRAS / 2].v, q * l.powi(4) / (384. * E * s.iz), 1e-9));
    }

    /// Barra vertical em compressão: N = −P em toda a barra, encurtamento PL/EA.
    #[test]
    fn pilar_comprimido() {
        let s = secao();
        let mut topo = No::livre([0., 0., 3000.]);
        topo.carga[2] = -50_000.;
        let pt = Portico { nos: vec![No::engaste([0., 0., 0.]), topo], barras: vec![Barra { i: 0, j: 1, secao: s, ref_y: None, q: [0.; 3], articulada: [false; 2] }] };
        let r = analisar(&pt).unwrap();
        assert!(r.barras[0].diagrama.iter().all(|e| perto(e.n, -50_000., 1e-9)));
        assert!(perto(r.deslocamentos[1][2], -50_000. * 3000. / (E * s.area), 1e-9));
    }

    /// Pórtico plano engastado na base com força horizontal no topo: equilíbrio global e simetria
    /// dos momentos de base dos dois pilares iguais.
    #[test]
    fn portico_plano_em_equilibrio() {
        let s = secao();
        let (h, l, hx) = (3000., 5000., 10_000.);
        let mut c = No::livre([0., 0., h]);
        c.carga[0] = hx;
        let nos = vec![No::engaste([0., 0., 0.]), c, No::livre([l, 0., h]), No::engaste([l, 0., 0.])];
        let bar = |i, j| Barra { i, j, secao: s, ref_y: Some([0., 1., 0.]), q: [0.; 3], articulada: [false; 2] };
        let pt = Portico { nos, barras: vec![bar(0, 1), bar(1, 2), bar(3, 2)] };
        let r = analisar(&pt).unwrap();
        let rx: f64 = r.reacoes.iter().map(|x| x[0]).sum();
        assert!(perto(rx, -hx, 1e-9), "soma das reações horizontais {rx}");
        // momento global em torno de Y na origem: H·h + soma dos momentos de reação + Rz·x = 0
        let my: f64 = r.reacoes.iter().zip(&pt.nos).map(|(re, no)| re[4] + no.p[2] * re[0] - no.p[0] * re[2]).sum::<f64>() + h * hx;
        assert!(my.abs() < 1e-3 * hx * h, "momento global {my}");
        // os dois topos andam o mesmo (viga axialmente quase rígida)
        assert!(perto(r.deslocamentos[1][0], r.deslocamentos[2][0], 1e-3));
    }

    #[test]
    fn mecanismo_e_recusado() {
        let s = secao();
        let pt = Portico { nos: vec![No::rotula([0., 0., 0.]), No::livre([1000., 0., 0.])], barras: vec![Barra { i: 0, j: 1, secao: s, ref_y: None, q: [0., 0., -1.], articulada: [false; 2] }] };
        assert!(analisar(&pt).unwrap_err().contains("instável"));
    }

    /// Montante em balanço de 1,1 m com força horizontal no topo: momento F·h na base e flecha F·h³/3EI.
    /// Duas cargas saem da mesma matriz fatorada.
    #[test]
    fn montante_em_balanco_com_forca_no_topo() {
        let (area, iy, iz, j) = secoes::tubo_redondo(33.7, 2.6);
        let s = Secao { e: E, g: G, area, iy, iz, j };
        let (h, f) = (1100., 500.);
        let p = Portico { nos: vec![No::engaste([0.; 3]), No::livre([0., 0., h])], barras: vec![Barra { i: 0, j: 1, secao: s, ref_y: None, q: [0.; 3], articulada: [false; 2] }] };
        let sis = Sistema::montar(&p).unwrap();
        for k in [1., -2.] {
            let r = sis.resolver(&[[0.; 6], [k * f, 0., 0., 0., 0., 0.]], &[[0.; 3]]).unwrap();
            let b = &r.barras[0];
            let m = b.maximo(|e| e.my.hypot(e.mz));
            assert!(perto(m, (k * f * h).abs(), 1e-9), "{m}");
            assert!(perto(r.deslocamentos[1][0], k * f * h.powi(3) / (3. * E * iy), 1e-9), "{}", r.deslocamentos[1][0]);
            assert!(perto(r.reacoes[0][0], -k * f, 1e-9));
        }
    }

    #[test]
    fn barra_solta_aparece_pelo_nome_e_mecanismo_diz_o_no() {
        let s = secao();
        let bar = |i, j| Barra { i, j, secao: s, ref_y: None, q: [0.; 3], articulada: [false; 2] };
        let p = Portico { nos: vec![No::engaste([0.; 3]), No::livre([0., 0., 1000.]), No::livre([500., 0., 0.]), No::livre([900., 0., 0.])], barras: vec![bar(0, 1), bar(2, 3)] };
        let nome = |b: usize| ["Pilar", "Solta"][b].to_string();
        let falha = Sistema::montar(&p).err().unwrap();
        assert_eq!(falha, Falha::SemApoio(vec![vec![1]]));
        let t = falha.texto(&p, nome);
        assert!(t.contains("Solta") && !t.contains("Pilar"), "{t}");
        // apoiada numa rótula só, a barra gira: o nome e o nó aparecem
        let p = Portico { nos: vec![No::rotula([0.; 3]), No::livre([1000., 0., 0.])], barras: vec![bar(0, 1)] };
        let t = Sistema::montar(&p).err().unwrap().texto(&p, |_| "Braço".into());
        assert!(t.contains("mecanismo") && t.contains("Braço") && t.contains("nó"), "{t}");
    }

    #[test]
    fn propriedades_das_secoes() {
        let (a, iy, iz, j) = secoes::tubo_redondo(60.3, 3.6);
        assert!(perto(a, 641.2, 1e-3) && perto(iy, iz, 1e-12) && perto(j, 2. * iy, 1e-12));
        // IPE 200 com cantos vivos: Iz ≈ 1840 cm⁴ (a tabela, com raios, dá 1943)
        let (_, _, iz, _) = secoes::perfil_i(200., 100., 5.6, 8.5);
        assert!(iz > 1.75e7 && iz < 1.95e7, "{iz}");
        let (a, _, _, _) = secoes::tubo_retangular(50., 100., 4.);
        assert!(perto(a, 50. * 100. - 42. * 92., 1e-12));
    }

    /// Duas colunas e uma viga de tubo quadrado no documento; o montante do meio chega na viga em T
    /// e a divide. Com as bases engastadas e carga na viga, a soma das reações equilibra a carga.
    #[test]
    fn modelo_do_documento_divide_a_junta_em_t() {
        use fenkra_core::*;
        let s = |x: &str| x.to_string();
        let mut d = Document::new("p");
        let l = |d: &mut Document, a: V3, b: V3| CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(a), b: PointRef::Fixed(b), start: s("0"), end: s("0") }));
        let paths = vec![l(&mut d, [0., 0., 0.], [0., 0., 2000.]), l(&mut d, [0., 0., 2000.], [3000., 0., 2000.]), l(&mut d, [3000., 0., 0.], [3000., 0., 2000.]), l(&mut d, [1500., 0., 0.], [1500., 0., 2000.])];
        d.add_feature(FeatureKind::StructMember(StructMember {
            paths,
            family: s("Tubo quadrado"),
            designation: s("80x4"),
            kind: SectionKind::TuboQuadrado,
            dims: vec![s("80"), s("4")],
            anchor: 0,
            angle: s("0"),
            off_x: s("0"),
            off_y: s("0"),
            ext1: s("0"),
            ext2: s("0"),
            corner: CornerMode::Nenhum,
            gap: s("0"),
            joints: vec![],
            material: String::new(),
            mirror: false,
            tube_bend: None, fit: Default::default(),
        }));
        let (mut p, origem) = modelo_da_estrutura(&d).unwrap();
        assert_eq!(p.nos.len(), 6, "{:?}", p.nos.iter().map(|n| n.p).collect::<Vec<_>>());
        assert_eq!(p.barras.len(), 5, "a viga se divide no montante");
        assert_eq!(origem.len(), 5);
        for n in p.nos.iter_mut().filter(|n| n.p[2] < 1.) {
            n.apoio = [true; 6];
        }
        for b in p.barras.iter_mut() {
            if (p.nos[b.i].p[2] - 2000.).abs() < 1. && (p.nos[b.j].p[2] - 2000.).abs() < 1. {
                b.q = [0., 0., -5.];
            }
        }
        let r = analisar(&p).unwrap();
        let rz: f64 = r.reacoes.iter().map(|x| x[2]).sum();
        assert!(perto(rz, 5. * 3000., 1e-9), "{rz}");
        // o montante do meio leva mais carga que cada coluna da ponta
        let base = |x: f64| r.reacoes[p.nos.iter().position(|n| (n.p[0] - x).abs() < 1. && n.p[2] < 1.).unwrap()][2];
        assert!(base(1500.) > base(0.) && perto(base(0.), base(3000.), 1e-6));
    }
}
