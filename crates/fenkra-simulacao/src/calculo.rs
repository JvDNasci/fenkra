// SPDX-License-Identifier: LGPL-2.1-or-later
//! O motor interno: monta o sistema da grade, resolve e devolve o resultado na superfície da peça.
//!
//! Três cuidados do método das células cortadas (ADR 0116):
//! - célula com pouco material não tem rigidez própria confiável: os nós que só ela usa seguem o
//!   polinômio da vizinha boa (agregação), e o sistema continua bem condicionado;
//! - a fixação entra como mola muito rígida na área da face, porque a face pode não passar pelos nós; a
//!   força dessas molas é a reação;
//! - as cargas são integradas na superfície de verdade, então a soma delas é exata.

use crate::elemento::{forma, rigidez, tensao, von_mises, G3, NOS};
use crate::grade::{area_vet, caixa, cruz, dot, norma, sub, Celula, Grade, V3};
use crate::sistema::{em_paralelo, resolver, Matriz, Solucao};
use crate::{Carga, Controle, ErroSim, MalhaFechada, Modelo, Resolvedor, Resultado};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

pub mod contato;
pub mod externo;
pub mod flambagem;
pub mod topologia;

// filhos deste módulo: usam a grade ligada e a montagem daqui sem abri-las para fora do crate
#[path = "comum.rs"]
mod comum;
#[path = "modal.rs"]
pub mod modal;
#[path = "termica.rs"]
pub mod termica;

/// Forças por elemento que vêm de outra física (a dilatação), calculadas na grade desta conta. Têm de se
/// equilibrar sozinhas: não entram na soma das cargas.
type ForcaExtra<'a> = &'a mut dyn FnMut(&Grade, &Montado, &MalhaFechada) -> Result<HashMap<u32, [V3; 20]>, ErroSim>;

/// Nós que o motor aceita: cerca de 5 KB por nó na matriz.
pub const MAX_NOS: usize = 160_000;
/// Fração de material a partir da qual a célula se sustenta sozinha.
const BOA: f64 = 0.3;
/// Rigidez das molas de fixação, em múltiplos de E sobre o lado do elemento.
const MOLA: f64 = 1e3;

/// Pontos de Gauss do triângulo (7 pontos, grau 5): coordenadas baricêntricas e peso.
const TRI7: [([f64; 3], f64); 7] = {
    const A: f64 = 0.101_286_507_323_456_3;
    const B: f64 = 0.470_142_064_105_115_1;
    const WA: f64 = 0.125_939_180_544_827_15;
    const WB: f64 = 0.132_394_152_788_506_2;
    [
        ([1. / 3., 1. / 3., 1. / 3.], 0.225),
        ([1. - 2. * A, A, A], WA),
        ([A, 1. - 2. * A, A], WA),
        ([A, A, 1. - 2. * A], WA),
        ([1. - 2. * B, B, B], WB),
        ([B, 1. - 2. * B, B], WB),
        ([B, B, 1. - 2. * B], WB),
    ]
};

/// Motor interno do Fenkra.
pub struct Interno;

/// Apoio que segura a face só em algumas direções (X, Y, Z da peça): plano de simetria ou apoio simples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Apoio {
    pub face: u32,
    pub eixos: [bool; 3],
}

const LIVRE: [V3; 3] = [[0.; 3]; 3];
const PRESA: [V3; 3] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];

/// Uma célula ativa e como os 20 nós dela dependem dos nós livres.
struct Elem {
    celula: usize,
    /// nós livres
    nos: Vec<u32>,
    /// 20 linhas × `nos.len()`; `None` = os 20 nós são livres, na ordem
    t: Option<Vec<f64>>,
}

impl Elem {
    fn peso(&self, a: usize, j: usize) -> f64 {
        match &self.t {
            None => (a == j) as u8 as f64,
            Some(t) => t[a * self.nos.len() + j],
        }
    }
    fn local(&self, x: &[V3]) -> [V3; 20] {
        let mut u = [[0.; 3]; 20];
        for (a, ua) in u.iter_mut().enumerate() {
            for (j, n) in self.nos.iter().enumerate() {
                let w = self.peso(a, j);
                if w != 0. {
                    for k in 0..3 {
                        ua[k] += w * x[*n as usize][k];
                    }
                }
            }
        }
        u
    }
}

/// Integração sobre pedaços da superfície: posição na grade, normal unitária para fora e área.
fn pontos_da_peca(g: &Grade, m: &MalhaFechada, p: &crate::grade::Peca) -> Vec<(V3, V3, f64)> {
    let a = area_vet(&m.tri[p.tri as usize].map(|i| g.pos[i as usize]));
    let l = norma(a);
    let n = a.map(|v| v / l);
    let mut out = vec![];
    for i in 1..p.pts.len() - 1 {
        let t = [p.pts[0], p.pts[i], p.pts[i + 1]];
        let ar = dot(area_vet(&t), n);
        for (b, w) in TRI7 {
            out.push(([0, 1, 2].map(|k| b[0] * t[0][k] + b[1] * t[1][k] + b[2] * t[2][k]), n, w * ar));
        }
    }
    out
}

struct Montado {
    elems: Vec<Elem>,
    /// célula → elemento
    de_celula: HashMap<usize, u32>,
    pos_livres: Vec<V3>,
}

/// Numera os nós, agrega as células fracas e descreve cada elemento pelos nós livres.
fn ligar(g: &Grade) -> Result<Montado, ErroSim> {
    let n = g.n();
    let fracao = |c: usize| match g.celulas[c] {
        Celula::Fora => 0.,
        Celula::Cheia => 1.,
        Celula::Cortada(i) => g.cortadas[i as usize].fracao,
    };
    let ativas: Vec<usize> = (0..g.celulas.len()).filter(|c| g.celulas[*c] != Celula::Fora).collect();
    if ativas.is_empty() {
        return Err(ErroSim::ElementoGrande);
    }
    let vizinhas = |c: usize| {
        let p = g.ijk(c);
        let mut v = vec![];
        for dz in -1i64..=1 {
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    let d = [dx, dy, dz];
                    let q = [0, 1, 2].map(|k| p[k] as i64 + d[k]);
                    if d != [0; 3] && (0..3).all(|k| q[k] >= 0 && q[k] < n[k] as i64) {
                        let c2 = g.indice(q.map(|x| x as usize));
                        if g.celulas[c2] != Celula::Fora {
                            v.push((d.iter().map(|x| x.abs()).sum::<i64>(), c2));
                        }
                    }
                }
            }
        }
        // vizinha de face antes da de aresta e da de canto; entre iguais, a mais cheia
        v.sort_by(|a, b| a.0.cmp(&b.0).then(fracao(b.1).total_cmp(&fracao(a.1))).then(a.1.cmp(&b.1)));
        v
    };
    // raiz de cada célula fraca: a vizinha boa mais próxima; onde não há, a fraca se sustenta sozinha
    let mut raiz: HashMap<usize, usize> = ativas.iter().filter(|c| fracao(**c) >= BOA).map(|c| (*c, *c)).collect();
    let mut fracas: Vec<usize> = ativas.iter().copied().filter(|c| fracao(*c) < BOA).collect();
    fracas.sort_by(|a, b| fracao(*b).total_cmp(&fracao(*a)).then(a.cmp(b)));
    while !fracas.is_empty() {
        let achadas: Vec<(usize, usize)> = fracas.iter().filter_map(|c| vizinhas(*c).iter().find_map(|(_, v)| raiz.get(v).filter(|r| *r == v).map(|r| (*c, *r)))).collect();
        if achadas.is_empty() {
            // parede mais fina que o elemento: a mais cheia da região vira raiz
            let c = fracas.remove(0);
            raiz.insert(c, c);
            continue;
        }
        raiz.extend(achadas.iter().copied());
        fracas.retain(|c| !raiz.contains_key(c));
    }
    let dn = [n[0] as u64 * 2 + 1, n[1] as u64 * 2 + 1];
    let chaves = |c: usize| {
        let p = g.ijk(c);
        NOS.map(|o| {
            let q = [0, 1, 2].map(|k| p[k] as u64 * 2 + o[k] as u64);
            (q[2] * dn[1] + q[1]) * dn[0] + q[0]
        })
    };
    let pos_no = |chave: u64| {
        let q = [chave % dn[0], chave / dn[0] % dn[1], chave / dn[0] / dn[1]];
        [0, 1, 2].map(|k| {
            let i = (q[k] / 2) as usize;
            if q[k] % 2 == 0 { g.linhas[k][i] } else { (g.linhas[k][i] + g.linhas[k][i + 1]) / 2. }
        })
    };
    let mut livre: HashMap<u64, u32> = HashMap::new();
    let mut pos_livres = vec![];
    for c in ativas.iter().filter(|c| raiz[*c] == **c) {
        for k in chaves(*c) {
            livre.entry(k).or_insert_with(|| {
                pos_livres.push(pos_no(k));
                pos_livres.len() as u32 - 1
            });
        }
    }
    if pos_livres.len() > MAX_NOS {
        return Err(ErroSim::MalhaGrande { nos: pos_livres.len(), maximo: MAX_NOS });
    }
    // cada nó preso segue a raiz mais próxima entre as das células que o usam
    let mut preso: HashMap<u64, (f64, usize)> = HashMap::new();
    for c in ativas.iter().filter(|c| raiz[*c] != **c) {
        let r = raiz[c];
        for k in chaves(*c).into_iter().filter(|k| !livre.contains_key(k)) {
            let x = g.ref_de(r, pos_no(k));
            let d = x.iter().map(|v| v.abs()).fold(0., f64::max);
            let e = preso.entry(k).or_insert((d, r));
            if (d, r) < *e {
                *e = (d, r);
            }
        }
    }
    let mut elems = vec![];
    let mut de_celula = HashMap::new();
    for &c in &ativas {
        let ks = chaves(c);
        de_celula.insert(c, elems.len() as u32);
        if ks.iter().all(|k| livre.contains_key(k)) {
            elems.push(Elem { celula: c, nos: ks.iter().map(|k| livre[k]).collect(), t: None });
            continue;
        }
        let linhas: Vec<Vec<(u32, f64)>> = ks
            .iter()
            .map(|k| match livre.get(k) {
                Some(i) => vec![(*i, 1.)],
                None => {
                    let r = preso[k].1;
                    let f = forma(g.ref_de(r, pos_no(*k)));
                    chaves(r).iter().zip(f).filter(|(_, w)| w.abs() > 1e-14).map(|(q, w)| (livre[q], w)).collect()
                }
            })
            .collect();
        let mut nos: Vec<u32> = linhas.iter().flatten().map(|x| x.0).collect();
        nos.sort_unstable();
        nos.dedup();
        let mut t = vec![0.; 20 * nos.len()];
        for (a, l) in linhas.iter().enumerate() {
            for (i, w) in l {
                t[a * nos.len() + nos.binary_search(i).expect("nó da raiz")] += w;
            }
        }
        elems.push(Elem { celula: c, nos, t: Some(t) });
    }
    Ok(Montado { elems, de_celula, pos_livres })
}

/// Elemento que responde por um pedaço da superfície: o da célula dele ou o ativo mais perto.
fn elemento_da_peca(g: &Grade, mt: &Montado, celula: usize) -> Option<u32> {
    if let Some(e) = mt.de_celula.get(&celula) {
        return Some(*e);
    }
    let p = g.ijk(celula).map(|v| v as i64);
    let n = g.n();
    for raio in 1i64..=2 {
        let mut melhor: Option<(i64, usize)> = None;
        for dz in -raio..=raio {
            for dy in -raio..=raio {
                for dx in -raio..=raio {
                    let q = [p[0] + dx, p[1] + dy, p[2] + dz];
                    if (0..3).all(|k| q[k] >= 0 && q[k] < n[k] as i64) {
                        let c = g.indice(q.map(|v| v as usize));
                        let d = (dx * dx + dy * dy + dz * dz, c);
                        if mt.de_celula.contains_key(&c) && melhor.is_none_or(|m| d < m) {
                            melhor = Some(d);
                        }
                    }
                }
            }
        }
        if let Some((_, c)) = melhor {
            return Some(mt.de_celula[&c]);
        }
    }
    None
}

/// Cada parte ligada da peça precisa de uma fixação.
fn partes_presas(mt: &Montado, com_mola: &HashSet<u32>) -> bool {
    let mut pai: Vec<u32> = (0..mt.pos_livres.len() as u32).collect();
    fn raiz(p: &mut [u32], mut i: u32) -> u32 {
        while p[i as usize] != i {
            p[i as usize] = p[p[i as usize] as usize];
            i = p[i as usize];
        }
        i
    }
    for e in &mt.elems {
        let a = raiz(&mut pai, e.nos[0]);
        for n in &e.nos[1..] {
            let b = raiz(&mut pai, *n);
            pai[b as usize] = a;
        }
    }
    let presas: HashSet<u32> = com_mola.iter().map(|e| raiz(&mut pai, mt.elems[*e as usize].nos[0])).collect();
    (0..pai.len() as u32).all(|i| presas.contains(&raiz(&mut pai, i)))
}

impl Resolvedor for Interno {
    fn nome(&self) -> &'static str {
        "Fenkra (interno)"
    }

    fn resolver(&self, m: &Modelo, ctl: &Controle) -> Result<Resultado, ErroSim> {
        self.com_apoios(m, &[], ctl)
    }
}

/// Ponto de mola: posição, direções presas (soma de d·dᵀ nos eixos da grade) e peso.
type Mola = (V3, [V3; 3], f64);

/// O sistema já montado, entregue a quem resolve. Flambagem, contato e otimização topológica entram aqui
/// sem repetir a montagem.
struct Sistema<'a> {
    m: &'a Modelo,
    g: &'a Grade,
    mt: &'a Montado,
    malha: &'a MalhaFechada,
    a: &'a mut Matriz,
    b: &'a [V3],
    /// molas por elemento; a reação sai delas depois da solução
    mola: &'a mut HashMap<u32, Vec<Mola>>,
    e: f64,
    lame: (f64, f64),
    ctl: &'a Controle,
}

/// Pontos de integração da parte com material da célula: posição na referência e volume.
fn pontos_da_celula(g: &Grade, c: usize) -> Vec<(V3, f64)> {
    match g.celulas[c] {
        Celula::Cortada(i) => g.cortadas[i as usize].pontos.clone(),
        _ => {
            let d = g.dim(c);
            let v = d[0] * d[1] * d[2] / 8.;
            let mut p = Vec::with_capacity(27);
            for a in G3 {
                for b in G3 {
                    for q in G3 {
                        p.push(([a.0, b.0, q.0], a.1 * b.1 * q.1 * v));
                    }
                }
            }
            p
        }
    }
}

/// Rigidez das molas de superfície da célula (N/mm³).
fn rigidez_da_mola(g: &Grade, e: f64, c: usize) -> f64 {
    let d = g.dim(c);
    MOLA * e / (d[0] * d[1] * d[2]).cbrt()
}

/// Soma à matriz os blocos já reduzidos de um elemento, multiplicados por `f`.
fn somar_elemento(a: &mut Matriz, el: &Elem, k: &[[f64; 9]], f: f64) {
    let n = el.nos.len();
    for (p, np) in el.nos.iter().enumerate() {
        for (q, nq) in el.nos.iter().enumerate() {
            a.somar(*np, *nq, &k[p * n + q].map(|v| v * f));
        }
    }
}

/// Controle para as contas de dentro de um laço: cancela junto, mas não mexe na barra de progresso.
fn calado(c: &Controle) -> Controle {
    Controle { parar: c.parar.clone(), ..Default::default() }
}

impl Interno {
    /// Como [`Resolvedor::resolver`], com apoios que seguram só algumas direções além das faces fixas.
    pub fn com_apoios(&self, m: &Modelo, apoios: &[Apoio], ctl: &Controle) -> Result<Resultado, ErroSim> {
        self.com_extra(m, apoios, None, ctl)
    }

    /// Como [`Interno::com_apoios`], com forças de outra física somadas às cargas.
    fn com_extra(&self, m: &Modelo, apoios: &[Apoio], extra: Option<ForcaExtra<'_>>, ctl: &Controle) -> Result<Resultado, ErroSim> {
        self.com_passo(m, apoios, extra, ctl, &mut |s| resolver(s.a, s.b, &s.mt.pos_livres, 1e-9, s.ctl))
    }

    /// O caminho de toda conta estática: monta o sistema com as cargas e a força `extra`, chama `passo` para
    /// resolver e lê a solução que ele devolve.
    fn com_passo(&self, m: &Modelo, apoios: &[Apoio], extra: Option<ForcaExtra<'_>>, ctl: &Controle, passo: &mut dyn FnMut(&mut Sistema) -> Result<Solucao, ErroSim>) -> Result<Resultado, ErroSim> {
        let inicio = Instant::now();
        let (Some(e), Some(_)) = (m.material.e.filter(|e| *e > 0.), Some(m.tamanho).filter(|t| *t > 0.)) else {
            return Err(ErroSim::Incompleto("material ou tamanho do elemento".into()));
        };
        if m.fixas.is_empty() && apoios.is_empty() || m.cargas.is_empty() && extra.is_none() {
            return Err(ErroSim::Incompleto("fixação ou carga".into()));
        }
        let mut malha = m.malha.clone();
        if malha.volume() < 0. {
            for t in &mut malha.tri {
                t.swap(1, 2);
            }
        }
        // superfície fechada: as áreas orientadas se anulam. Os raios da grade pegam só o buraco por onde passam
        let (soma, total) = malha.tri.iter().fold(([0.; 3], 0.), |(s, t), q| {
            let a = area_vet(&q.map(|i| malha.pos[i as usize]));
            ([s[0] + a[0], s[1] + a[1], s[2] + a[2]], t + norma(a))
        });
        if norma(soma) > 1e-4 * total {
            return Err(ErroSim::MalhaAberta);
        }
        let (lambda, mu) = crate::elemento::lame(e, m.material.nu);
        ctl.progresso(0.02);
        let g = Grade::nova(&malha, m.tamanho)?;
        ctl.progresso(0.1);
        let mt = ligar(&g)?;
        if ctl.cancelado() {
            return Err(ErroSim::Cancelado);
        }

        // ---- superfície: molas de fixação e cargas
        let ne = mt.elems.len();
        let mut fe: HashMap<u32, [V3; 20]> = HashMap::new();
        let mut mola: HashMap<u32, Vec<Mola>> = HashMap::new();
        let presa = |face: u32| -> [V3; 3] {
            if m.fixas.contains(&face) {
                return PRESA;
            }
            let mut p = LIVRE;
            for a in apoios.iter().filter(|a| a.face == face) {
                for (_, eixo) in a.eixos.iter().zip(PRESA).filter(|(sim, _)| **sim) {
                    let d = g.rot.ida(eixo);
                    for (i, l) in p.iter_mut().enumerate() {
                        for (j, v) in l.iter_mut().enumerate() {
                            *v += d[i] * d[j];
                        }
                    }
                }
            }
            p
        };
        let (lo, hi) = caixa(&g.pos);
        let centro = [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.);
        let tam = norma(sub(hi, lo));
        let (mut carga, mut momento, mut soma_abs) = ([0.; 3], [0.; 3], 0.);
        let mut por = |el: u32, x: V3, f: V3| {
            let n = forma(g.ref_de(mt.elems[el as usize].celula, x));
            let v = fe.entry(el).or_insert([[0.; 3]; 20]);
            for (va, na) in v.iter_mut().zip(n) {
                for k in 0..3 {
                    va[k] += na * f[k];
                }
            }
            let mo = cruz(sub(x, centro), f);
            for k in 0..3 {
                carga[k] += f[k];
                momento[k] += mo[k];
            }
            soma_abs += norma(f);
        };
        let areas: Vec<f64> = m.cargas.iter().map(|c| if let Carga::Forca { faces, .. } = c { malha.area(faces) } else { 0. }).collect();
        for p in &g.pecas {
            let face = malha.face[p.tri as usize];
            let presa = presa(face);
            let fixa = presa != LIVRE;
            let com: Vec<usize> = (0..m.cargas.len()).filter(|i| matches!(&m.cargas[*i], Carga::Forca { faces, .. } | Carga::Pressao { faces, .. } if faces.contains(&face))).collect();
            if !fixa && com.is_empty() {
                continue;
            }
            let Some(el) = elemento_da_peca(&g, &mt, p.celula) else { return Err(ErroSim::ElementoGrande) };
            let pts = pontos_da_peca(&g, &malha, p);
            for &i in &com {
                for (x, n, w) in &pts {
                    let f = match &m.cargas[i] {
                        Carga::Forca { vetor, .. } => g.rot.ida(*vetor).map(|v| v * w / areas[i]),
                        Carga::Pressao { valor, .. } => n.map(|v| -v * valor * w),
                        Carga::Volume { .. } => [0.; 3],
                    };
                    por(el, *x, f);
                }
            }
            if fixa {
                mola.entry(el).or_default().extend(pts.into_iter().map(|(x, _, w)| (x, presa, w)));
            }
        }
        let ro = m.material.densidade * 1e-9; // g/cm³ → t/mm³ (N = t·mm/s²)
        let acel = m.cargas.iter().fold([0.; 3], |a, c| if let Carga::Volume { aceleracao } = c { [a[0] + aceleracao[0], a[1] + aceleracao[1], a[2] + aceleracao[2]] } else { a });
        let acel = g.rot.ida(acel);
        let volume_de = |c: usize| pontos_da_celula(&g, c);
        if norma(acel) > 0. && ro > 0. {
            for (i, el) in mt.elems.iter().enumerate() {
                let (d, c) = (g.dim(el.celula), g.ijk(el.celula));
                for (x, w) in volume_de(el.celula) {
                    let p = [0, 1, 2].map(|k| g.linhas[k][c[k]] + (x[k] + 1.) / 2. * d[k]);
                    por(i as u32, p, acel.map(|a| a * ro * w));
                }
            }
        }
        let tem_extra = extra.is_some();
        if let Some(f) = extra {
            for (el, v) in f(&g, &mt, &malha)? {
                let soma = fe.entry(el).or_insert([[0.; 3]; 20]);
                for (s, x) in soma.iter_mut().zip(v) {
                    *s = [0, 1, 2].map(|k| s[k] + x[k]);
                    soma_abs += norma(x);
                }
            }
        }
        // peça na temperatura de referência: força nenhuma é a resposta certa
        if mola.is_empty() || soma_abs == 0. && !tem_extra {
            return Err(ErroSim::Incompleto("fixação ou carga com área".into()));
        }
        if !partes_presas(&mt, &mola.keys().copied().collect()) {
            return Err(ErroSim::ParteSolta);
        }

        // ---- montagem
        let mut a = Matriz::nova(mt.pos_livres.len(), mt.elems.iter().map(|e| e.nos.clone()));
        let mut b = vec![[0.; 3]; mt.pos_livres.len()];
        for (el, f) in &fe {
            let el = &mt.elems[*el as usize];
            for (i, fa) in f.iter().enumerate() {
                for (j, n) in el.nos.iter().enumerate() {
                    let w = el.peso(i, j);
                    for k in 0..3 {
                        b[*n as usize][k] += w * fa[k];
                    }
                }
            }
        }
        // células cheias do mesmo tamanho têm a mesma rigidez
        let chave = |c: usize| g.dim(c).map(|v| (v / tam * 1e9).round() as i64);
        let mut cheias: HashMap<[i64; 3], Vec<f64>> = HashMap::new();
        for el in &mt.elems {
            // grade com trechos finos tem muitos tamanhos: guarda só os primeiros, 28 KB cada
            if g.celulas[el.celula] == Celula::Cheia && cheias.len() < 1000 {
                cheias.entry(chave(el.celula)).or_insert_with(|| rigidez(g.dim(el.celula), &volume_de(el.celula), lambda, mu));
            }
        }
        let rig_mola = |c: usize| rigidez_da_mola(&g, e, c);
        let ordem: Vec<u32> = (0..ne as u32).collect();
        for (lote, ids) in ordem.chunks(1024).enumerate() {
            if ctl.cancelado() {
                return Err(ErroSim::Cancelado);
            }
            ctl.progresso(0.12 + 0.18 * (lote * 1024) as f32 / ne as f32);
            let ks = em_paralelo(ids, |i| {
                let el = &mt.elems[*i as usize];
                let mut k = match g.celulas[el.celula] {
                    Celula::Cheia if cheias.contains_key(&chave(el.celula)) => cheias[&chave(el.celula)].clone(),
                    _ => rigidez(g.dim(el.celula), &volume_de(el.celula), lambda, mu),
                };
                if let Some(pts) = mola.get(i) {
                    let beta = rig_mola(el.celula);
                    for (x, presa, w) in pts {
                        let n = forma(g.ref_de(el.celula, *x));
                        for p in 0..20 {
                            for q in 0..20 {
                                let v = beta * w * n[p] * n[q];
                                for (r, l) in presa.iter().enumerate() {
                                    for (s, d) in l.iter().enumerate() {
                                        k[(p * 3 + r) * 60 + q * 3 + s] += v * d;
                                    }
                                }
                            }
                        }
                    }
                }
                reduzir(el, &k)
            });
            for (i, k) in ids.iter().zip(ks) {
                let nos = &mt.elems[*i as usize].nos;
                for (p, np) in nos.iter().enumerate() {
                    for (q, nq) in nos.iter().enumerate() {
                        a.somar(*np, *nq, &k[p * nos.len() + q]);
                    }
                }
            }
        }

        // ---- solução
        let s = passo(&mut Sistema { m, g: &g, mt: &mt, malha: &malha, a: &mut a, b: &b, mola: &mut mola, e, lame: (lambda, mu), ctl })?;
        drop(a);
        let (mut reacao, mut mom_r) = ([0.; 3], [0.; 3]);
        for (i, pts) in &mola {
            let el = &mt.elems[*i as usize];
            let u = el.local(&s.x);
            let beta = rig_mola(el.celula);
            for (x, presa, w) in pts {
                let n = forma(g.ref_de(el.celula, *x));
                let anda = [0, 1, 2].map(|k| (0..20).map(|a| n[a] * u[a][k]).sum::<f64>());
                let f = presa.map(|l| -beta * w * dot(l, anda));
                let mo = cruz(sub(*x, centro), f);
                for k in 0..3 {
                    reacao[k] += f[k];
                    mom_r[k] += mo[k];
                }
            }
        }
        let falta = |a: V3, b: V3| norma([a[0] + b[0], a[1] + b[1], a[2] + b[2]]);
        let (lado_max, lado_min) = g.lados();
        let mut r = Resultado {
            carga_total: g.rot.volta(carga),
            reacao_total: g.rot.volta(reacao),
            desequilibrio: (falta(carga, reacao) / soma_abs.max(1e-300)).max(falta(momento, mom_r) / (soma_abs.max(1e-300) * tam)),
            lado_max,
            lado_min,
            elementos: ne,
            nos: mt.pos_livres.len(),
            passos: s.passos,
            residuo: s.residuo,
            erro_volume: (g.volume_grade - g.volume_malha) / g.volume_malha,
            ..Default::default()
        };
        na_superficie(&g, &malha, &mt, &s.x, m, (lambda, mu), &mut r);
        r.segundos = inicio.elapsed().as_secs_f64();
        ctl.progresso(1.);
        Ok(r)
    }
}

/// `Tᵀ K T` em blocos 3 × 3 dos nós livres do elemento.
fn reduzir(el: &Elem, k: &[f64]) -> Vec<[f64; 9]> {
    let n = el.nos.len();
    let bloco = |p: usize, q: usize| -> [f64; 9] { std::array::from_fn(|i| k[(p * 3 + i / 3) * 60 + q * 3 + i % 3]) };
    let Some(t) = &el.t else {
        return (0..400).map(|i| bloco(i / 20, i % 20)).collect();
    };
    // K T, depois Tᵀ (K T)
    let mut kt = vec![[0.; 9]; 20 * n];
    for p in 0..20 {
        for q in 0..20 {
            let b = bloco(p, q);
            for j in 0..n {
                let w = t[q * n + j];
                if w != 0. {
                    for (v, x) in kt[p * n + j].iter_mut().zip(&b) {
                        *v += w * x;
                    }
                }
            }
        }
    }
    let mut r = vec![[0.; 9]; n * n];
    for p in 0..20 {
        for i in 0..n {
            let w = t[p * n + i];
            if w != 0. {
                for j in 0..n {
                    for (v, x) in r[i * n + j].iter_mut().zip(&kt[p * n + j]) {
                        *v += w * x;
                    }
                }
            }
        }
    }
    r
}

/// Termos do ajuste da tensão: constante, lineares e quadráticos, em lados de célula.
fn termos(d: V3) -> [f64; 10] {
    [1., d[0], d[1], d[2], d[0] * d[0], d[1] * d[1], d[2] * d[2], d[0] * d[1], d[1] * d[2], d[2] * d[0]]
}

/// Tensão suave: para cada elemento da superfície, um polinômio do segundo grau ajustado por mínimos
/// quadrados às tensões dos elementos ligados a ele, lidas nos pontos de Gauss 2 × 2 × 2 (onde o
/// hexaedro de 20 nós é mais certo). Lida direto na borda, a derivada do elemento oscila, mais ainda na
/// célula cortada, e o pico de tensão pula de um tamanho de elemento para outro.
fn ajustar_tensao(g: &Grade, mt: &Montado, x: &[V3], els: &[u32], (lambda, mu): (f64, f64)) -> HashMap<u32, [[f64; 6]; 10]> {
    // freio dos termos quadráticos: só decide onde faltam amostras; onde elas sobram, pesa um milésimo
    let freio = 1e-3;
    let fracao = |c: usize| match g.celulas[c] {
        Celula::Fora => 0.,
        Celula::Cheia => 1.,
        Celula::Cortada(i) => g.cortadas[i as usize].fracao,
    };
    let centro = |c: usize| {
        let (p, d) = (g.ijk(c), g.dim(c));
        [0, 1, 2].map(|k| g.linhas[k][p[k]] + d[k] / 2.)
    };
    // elementos ligados: os das 27 células em volta que dividem algum nó livre
    let n = g.n();
    let ligados = |el: u32| {
        let e = &mt.elems[el as usize];
        let meus: HashSet<u32> = e.nos.iter().copied().collect();
        let p = g.ijk(e.celula);
        let mut v = vec![];
        for i in 0..27i64 {
            let q = [p[0] as i64 + i % 3 - 1, p[1] as i64 + i / 3 % 3 - 1, p[2] as i64 + i / 9 - 1];
            if (0..3).any(|k| q[k] < 0 || q[k] >= n[k] as i64) {
                continue;
            }
            let Some(o) = mt.de_celula.get(&g.indice(q.map(|v| v as usize))) else { continue };
            if *o == el || mt.elems[*o as usize].nos.iter().any(|a| meus.contains(a)) {
                v.push(*o);
            }
        }
        v
    };
    let viz: Vec<Vec<u32>> = els.iter().map(|e| ligados(*e)).collect();
    let mut usados: Vec<u32> = viz.iter().flatten().copied().collect();
    usados.sort_unstable();
    usados.dedup();
    let gauss = 1. / 3f64.sqrt();
    let amostras = em_paralelo(&usados, |el| {
        let e = &mt.elems[*el as usize];
        let (u, d, c) = (e.local(x), g.dim(e.celula), centro(e.celula));
        std::array::from_fn::<_, 8, _>(|i| {
            let xi = [0, 1, 2].map(|k| if i >> k & 1 == 1 { gauss } else { -gauss });
            ([0, 1, 2].map(|k| c[k] + xi[k] * d[k] / 2.), tensao(d, xi, &u, lambda, mu))
        })
    });
    let ids: Vec<u32> = (0..els.len() as u32).collect();
    let r = em_paralelo(&ids, |i| {
        let el = &mt.elems[els[*i as usize] as usize];
        let (c, d) = (centro(el.celula), g.dim(el.celula));
        let mut a = [[0.; 16]; 10];
        let mut soma = 0.;
        // a célula fraca só repete o polinômio da raiz dela: entra apenas se não houver nada melhor
        let boas = viz[*i as usize].iter().any(|o| fracao(mt.elems[*o as usize].celula) >= BOA);
        for o in &viz[*i as usize] {
            let f = fracao(mt.elems[*o as usize].celula);
            if boas && f < BOA {
                continue;
            }
            for (p, s) in &amostras[usados.binary_search(o).expect("elemento amostrado")] {
                let q = [0, 1, 2].map(|k| (p[k] - c[k]) / d[k]);
                let w = f * (-dot(q, q)).exp();
                let t = termos(q);
                soma += w;
                for (l, tl) in a.iter_mut().zip(t) {
                    for (v, y) in l.iter_mut().zip(t.iter().chain(s)) {
                        *v += w * tl * y;
                    }
                }
            }
        }
        // segura os termos que as amostras não definem (chapa com um elemento só na espessura)
        for (k, l) in a.iter_mut().enumerate() {
            l[k] += soma * if k == 0 { 0. } else if k < 4 { 1e-6 } else { freio };
        }
        for k in 0..10 {
            let pv = (k..10).max_by(|p, q| a[*p][k].abs().total_cmp(&a[*q][k].abs())).unwrap_or(k);
            a.swap(k, pv);
            let linha = a[k];
            for (j, l) in a.iter_mut().enumerate() {
                if j != k {
                    let f = l[k] / linha[k];
                    for (v, y) in l.iter_mut().zip(linha) {
                        *v -= f * y;
                    }
                }
            }
        }
        std::array::from_fn::<_, 10, _>(|k| std::array::from_fn::<_, 6, _>(|j| a[k][10 + j] / a[k][k]))
    });
    els.iter().copied().zip(r).collect()
}

type Chave = [i64; 3];

/// Deslocamento e tensão nos pontos da superfície cortada pela grade. No ponto comum a várias células, a
/// tensão é a média delas.
fn na_superficie(g: &Grade, malha: &MalhaFechada, mt: &Montado, x: &[V3], m: &Modelo, (lambda, mu): (f64, f64), r: &mut Resultado) {
    let (lo, hi) = caixa(&g.pos);
    let tam = norma(sub(hi, lo));
    let chave = |p: V3| -> Chave { p.map(|v| (v / tam * 2e5).round() as i64) };
    // normal suave por canto: média dos triângulos da mesma face no mesmo ponto
    let mut suave: HashMap<(Chave, u32), V3> = HashMap::new();
    for (t, tri) in malha.tri.iter().enumerate() {
        let p = tri.map(|i| g.pos[i as usize]);
        let a = area_vet(&p);
        for q in p {
            let e = suave.entry((chave(q), malha.face[t])).or_insert([0.; 3]);
            *e = [e[0] + a[0], e[1] + a[1], e[2] + a[2]];
        }
    }
    let fino = g.pecas.len() < 200_000;
    // (posição, elementos já somados, tensão, deslocamento)
    let mut campo: Vec<(V3, Vec<u32>, [f64; 6], V3)> = vec![];
    let mut de_ponto: HashMap<Chave, u32> = HashMap::new();
    let mut vert: HashMap<(u32, [i32; 3]), u32> = HashMap::new();
    let mut origem: Vec<u32> = vec![];
    let mut fixos: Vec<V3> = vec![];
    let mut local: HashMap<u32, [V3; 20]> = HashMap::new();
    let mut els: Vec<u32> = g.pecas.iter().filter_map(|p| elemento_da_peca(g, mt, p.celula)).collect();
    els.sort_unstable();
    els.dedup();
    let ajuste = ajustar_tensao(g, mt, x, &els, (lambda, mu));
    for p in &g.pecas {
        let Some(el) = elemento_da_peca(g, mt, p.celula) else { continue };
        let cel = mt.elems[el as usize].celula;
        let u = local.entry(el).or_insert_with(|| mt.elems[el as usize].local(x));
        let coef = &ajuste[&el];
        let q = malha.tri[p.tri as usize].map(|i| g.pos[i as usize]);
        let face = malha.face[p.tri as usize];
        let plana = area_vet(&q);
        let nq = q.map(|c| suave.get(&(chave(c), face)).copied().unwrap_or(plana)).map(|n| n.map(|v| v / norma(n).max(1e-300)));
        let fixa = m.fixas.contains(&face);
        let mut ponto = |pt: V3| -> u32 {
            let id = *de_ponto.entry(chave(pt)).or_insert_with(|| {
                campo.push((pt, vec![], [0.; 6], [0.; 3]));
                campo.len() as u32 - 1
            });
            let c = &mut campo[id as usize];
            if !c.1.contains(&el) {
                c.1.push(el);
                let xi = g.ref_de(cel, pt);
                let n = forma(xi);
                for (t, l) in termos(xi.map(|v| v / 2.)).iter().zip(coef) {
                    for (v, k) in c.2.iter_mut().zip(l) {
                        *v += t * k;
                    }
                }
                for (na, ua) in n.iter().zip(u.iter()) {
                    for k in 0..3 {
                        c.3[k] += na * ua[k];
                    }
                }
                if fixa {
                    fixos.push(pt);
                }
            }
            // normal pelas coordenadas baricêntricas no triângulo de origem
            let aa = dot(plana, plana);
            let w = [0, 1, 2].map(|k| dot(area_vet(&[pt, q[(k + 1) % 3], q[(k + 2) % 3]]), plana) / aa);
            let nn = [0, 1, 2].map(|k| w[0] * nq[0][k] + w[1] * nq[1][k] + w[2] * nq[2][k]);
            let nn = nn.map(|v| v / norma(nn).max(1e-300));
            *vert.entry((id, nn.map(|v| (v * 200.).round() as i32))).or_insert_with(|| {
                r.pos.push(g.rot.volta(pt).map(|v| v as f32));
                r.nrm.push(g.rot.volta(nn).map(|v| v as f32));
                origem.push(id);
                r.pos.len() as u32 - 1
            })
        };
        if fino {
            // do centro para os cantos e meios de lado: mostra a variação dentro do elemento
            let n = p.pts.len();
            let c = p.pts.iter().fold([0.; 3], |a, v| [0, 1, 2].map(|k| a[k] + v[k] / n as f64));
            let ic = ponto(c);
            let roda: Vec<u32> = (0..2 * n)
                .map(|i| {
                    let (a, b) = (p.pts[i / 2], p.pts[(i / 2 + 1) % n]);
                    ponto(if i % 2 == 0 { a } else { [0, 1, 2].map(|k| (a[k] + b[k]) / 2.) })
                })
                .collect();
            for i in 0..2 * n {
                r.tri.push([ic, roda[i], roda[(i + 1) % (2 * n)]]);
            }
        } else {
            let ids: Vec<u32> = p.pts.iter().map(|v| ponto(*v)).collect();
            for i in 1..ids.len() - 1 {
                r.tri.push([ids[0], ids[i], ids[i + 1]]);
            }
        }
    }
    // pontos perto da fixação, numa grade de busca com o passo da distância
    let perto = r.lado_max * 1.5;
    let casa = |p: V3| p.map(|v| (v / perto).floor() as i64);
    let mut busca: HashMap<[i64; 3], Vec<V3>> = HashMap::new();
    for p in fixos {
        busca.entry(casa(p)).or_default().push(p);
    }
    let dist_fixa = |p: V3| {
        let c = casa(p);
        let mut d = f64::MAX;
        for i in 0..27i64 {
            let k = [c[0] + i % 3 - 1, c[1] + i / 3 % 3 - 1, c[2] + i / 9 - 1];
            for q in busca.get(&k).into_iter().flatten() {
                d = d.min(norma(sub(p, *q)));
            }
        }
        d
    };
    let mut vms = Vec::with_capacity(campo.len());
    let mut us = Vec::with_capacity(campo.len());
    for (p, els, s, u) in &campo {
        let k = els.len() as f64;
        let vm = von_mises(s.map(|v| v / k));
        let u = g.rot.volta(u.map(|v| v / k));
        let du = norma(u);
        if du > r.desloc_max {
            r.desloc_max = du;
            r.onde_desloc = g.rot.volta(*p);
        }
        let d = dist_fixa(*p);
        if vm > r.vm_max {
            r.vm_max = vm;
            r.onde_vm = g.rot.volta(*p);
            r.pico_na_fixacao = d < r.lado_max;
        }
        if d > perto {
            r.vm_longe = r.vm_longe.max(vm);
        }
        vms.push(vm as f32);
        us.push(u.map(|v| v as f32));
    }
    r.vm = origem.iter().map(|i| vms[*i as usize]).collect();
    r.desloc = origem.iter().map(|i| us[*i as usize]).collect();
}
