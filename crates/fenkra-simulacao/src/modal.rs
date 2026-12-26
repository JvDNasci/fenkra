// SPDX-License-Identifier: LGPL-2.1-or-later
//! Frequências naturais e modos de vibração (B194, ADR 0133).
//!
//! Resolve `K φ = ω² M φ` na mesma grade do cálculo estático, com a massa consistente. A busca é um espaço
//! de Krylov em blocos com a matriz invertida: cada bloco novo é `(K + σM)⁻¹ M` do anterior, tudo é
//! ortogonalizado pela massa e um problema pequeno e denso devolve as frequências. O bloco acha modos
//! repetidos (seção quadrada), e o deslocamento σ deixa a conta possível com a peça solta no espaço.

use super::comum::{self, Escalar, PorTamanho};
use super::{elemento_da_peca, ligar, na_superficie, pontos_da_celula, pontos_da_peca, Apoio, LIVRE, MOLA};
use crate::elemento::{forma, lame, rigidez};
use crate::grade::{caixa, norma, sub, Grade, V3};
use crate::sistema::{em_paralelo, escalar, resolver_com, Matriz, Precond};
use crate::{Controle, ErroSim, Modelo, Resultado};
use std::collections::HashMap;
use std::time::Instant;

/// Vetores que entram de cada vez: acha até quatro modos na mesma frequência.
const BLOCO: usize = 4;
/// Maior número de modos que a conta aceita.
pub const MAX_MODOS: usize = 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Modo {
    pub hertz: f64,
    /// movimento em cada ponto da superfície; o maior vale 1. A vibração livre não tem tamanho próprio
    pub desloc: Vec<[f32; 3]>,
}

#[derive(Clone, Debug, Default)]
pub struct ResultadoModal {
    pub pos: Vec<[f32; 3]>,
    pub nrm: Vec<[f32; 3]>,
    pub tri: Vec<[u32; 3]>,
    /// da frequência mais baixa para a mais alta, sem os movimentos de corpo rígido
    pub modos: Vec<Modo>,
    /// movimentos sem deformação (frequência zero): 6 na peça solta, 0 na bem presa
    pub rigidos: usize,
    /// kg
    pub massa: f64,
    pub nos: usize,
    pub elementos: usize,
    pub lado_max: f64,
    pub segundos: f64,
}

/// As `quantos` menores frequências naturais. As cargas do modelo não entram; sem `fixas` nem `apoios` a
/// peça vibra solta.
pub fn modos(m: &Modelo, apoios: &[Apoio], quantos: usize, ctl: &Controle) -> Result<ResultadoModal, ErroSim> {
    let inicio = Instant::now();
    let Some(e) = m.material.e.filter(|e| *e > 0.) else { return Err(ErroSim::Incompleto("módulo de elasticidade".into())) };
    if m.material.densidade <= 0. {
        return Err(ErroSim::Incompleto("densidade".into()));
    }
    if m.tamanho <= 0. || quantos == 0 {
        return Err(ErroSim::Incompleto("tamanho do elemento ou número de modos".into()));
    }
    let quantos = quantos.min(MAX_MODOS);
    let malha = comum::orientada(&m.malha)?;
    let g = Grade::nova(&malha, m.tamanho)?;
    ctl.progresso(0.05);
    let mt = ligar(&g)?;
    if ctl.cancelado() {
        return Err(ErroSim::Cancelado);
    }
    let (lambda, mu) = lame(e, m.material.nu);
    let ro = m.material.densidade * 1e-9; // g/cm³ → t/mm³
    let (lo, hi) = caixa(&g.pos);
    let tam = norma(sub(hi, lo));

    // ---- molas nas faces presas
    let mut mola: HashMap<u32, Vec<(V3, [V3; 3], f64)>> = HashMap::new();
    for p in &g.pecas {
        let presa = comum::presa(&g, &m.fixas, apoios, malha.face[p.tri as usize]);
        if presa != LIVRE {
            let Some(el) = elemento_da_peca(&g, &mt, p.celula) else { return Err(ErroSim::ElementoGrande) };
            mola.entry(el).or_default().extend(pontos_da_peca(&g, &malha, p).into_iter().map(|(x, _, w)| (x, presa, w)));
        }
    }

    // ---- rigidez e massa, na mesma estrutura de blocos
    let mut a = Matriz::nova(mt.pos_livres.len(), mt.elems.iter().map(|e| e.nos.clone()));
    let mut massa = vec![0.; a.col.len()];
    let do_elemento = |c: usize| {
        let pts = pontos_da_celula(&g, c);
        (rigidez(g.dim(c), &pts, lambda, mu), massa_do_elemento(&pts, ro))
    };
    let cheias = PorTamanho::nova(&g, mt.elems.iter().map(|e| e.celula), do_elemento);
    let ordem: Vec<u32> = (0..mt.elems.len() as u32).collect();
    for ids in ordem.chunks(1024) {
        if ctl.cancelado() {
            return Err(ErroSim::Cancelado);
        }
        let feitos = em_paralelo(ids, |i| {
            let el = &mt.elems[*i as usize];
            let (mut k, me) = cheias.da(&g, el.celula).cloned().unwrap_or_else(|| do_elemento(el.celula));
            let beta = MOLA * e / comum::lado(&g, el.celula);
            for (x, presa, w) in mola.get(i).into_iter().flatten() {
                let n = forma(g.ref_de(el.celula, *x));
                for p in 0..20 {
                    for q in 0..20 {
                        for r in 0..3 {
                            for s in 0..3 {
                                k[(p * 3 + r) * 60 + q * 3 + s] += beta * w * n[p] * n[q] * presa[r][s];
                            }
                        }
                    }
                }
            }
            (super::reduzir(el, &k), comum::reduzir_escalar(el, &me))
        });
        for (i, (k, me)) in ids.iter().zip(feitos) {
            let nos = &mt.elems[*i as usize].nos;
            for (p, np) in nos.iter().enumerate() {
                for (q, nq) in nos.iter().enumerate() {
                    a.somar(*np, *nq, &k[p * nos.len() + q]);
                    let (de, ate) = (a.ini[*np as usize], a.ini[*np as usize + 1]);
                    let j = a.col[de..ate].binary_search(nq).expect("bloco previsto na estrutura");
                    massa[de + j] += me[p * nos.len() + q];
                }
            }
        }
    }
    // σ em (velocidade do som no material / tamanho)²: pequeno perto da primeira frequência de uma peça
    // presa. Na peça solta (ou presa só em algumas direções) é ele que segura os movimentos de corpo rígido
    let solta = m.fixas.is_empty();
    let sigma = e / ro / (tam * tam) * if solta { 1e-3 } else { 1e-6 };
    for (b, v) in a.val.iter_mut().zip(&massa) {
        for k in [0, 4, 8] {
            b[k] += sigma * v;
        }
    }
    let massa_vezes = |x: &[V3]| -> Vec<V3> {
        (0..a.nos())
            .map(|i| {
                let mut s = [0.; 3];
                for k in a.ini[i]..a.ini[i + 1] {
                    let v = x[a.col[k] as usize];
                    s = [s[0] + massa[k] * v[0], s[1] + massa[k] * v[1], s[2] + massa[k] * v[2]];
                }
                s
            })
            .collect()
    };
    ctl.progresso(0.1);
    let pc = Precond::novo(&a, &mt.pos_livres);

    // ---- espaço de busca
    let graus = mt.pos_livres.len() * 3;
    let alvo = (quantos + if solta { 6 } else { 0 }).min(graus);
    let maximo = (alvo * 4 + 40).min(graus);
    let mut acaso = 0x9e37_79b9_7f4a_7c15_u64;
    let mut sorteio = || {
        acaso ^= acaso << 13;
        acaso ^= acaso >> 7;
        acaso ^= acaso << 17;
        (acaso >> 11) as f64 / (1u64 << 53) as f64 - 0.5
    };
    let mut novos: Vec<Vec<V3>> = (0..BLOCO).map(|_| (0..mt.pos_livres.len()).map(|_| [sorteio(), sorteio(), sorteio()]).collect()).collect();
    // cada vetor da base com a massa vezes ele
    let mut base: Vec<(Vec<V3>, Vec<V3>)> = vec![];
    let mut t: Vec<Vec<f64>> = vec![];
    let mut antes: Vec<f64> = vec![];
    // o progresso da conta de dentro não pode mexer no da conta inteira
    let dentro = Controle { parar: ctl.parar.clone(), feito: Default::default() };
    let (valores, vetores) = loop {
        let ini = base.len();
        for mut w in novos {
            if base.len() >= maximo {
                break;
            }
            let mut mw = massa_vezes(&w);
            let tamanho = escalar(&w, &mw).max(0.).sqrt();
            // duas vezes: a primeira deixa sobras do arredondamento
            for _ in 0..2 {
                for (v, mv) in &base {
                    let f = escalar(mv, &w);
                    for (x, y) in w.iter_mut().zip(v) {
                        *x = [x[0] - f * y[0], x[1] - f * y[1], x[2] - f * y[2]];
                    }
                }
            }
            mw = massa_vezes(&w);
            let n = escalar(&w, &mw).max(0.).sqrt();
            // direção que a base já tem
            if n <= 1e-9 * tamanho || n == 0. {
                continue;
            }
            for x in w.iter_mut().chain(mw.iter_mut()) {
                *x = x.map(|v| v / n);
            }
            base.push((w, mw));
        }
        let mut av = vec![[0.; 3]; mt.pos_livres.len()];
        for j in ini..base.len() {
            a.vezes(&base[j].0, &mut av);
            let coluna: Vec<f64> = base[..=j].iter().map(|b| escalar(&b.0, &av)).collect();
            for (i, v) in coluna[..j].iter().enumerate() {
                t[i].push(*v);
            }
            t.push(coluna);
        }
        let (val, vet) = jacobi(&t);
        let acabou = base.len() == ini || base.len() >= graus;
        let parou = val.len() >= alvo && antes.len() >= alvo && val.iter().zip(&antes).take(alvo).all(|(x, y)| (x - y).abs() <= 1e-6 * x.abs());
        if parou || acabou {
            break (val, vet);
        }
        if base.len() >= maximo {
            let pior = val.iter().zip(&antes).take(alvo).map(|(x, y)| ((x - y) / x).abs()).fold(0., f64::max);
            return Err(ErroSim::NaoConvergiu { passos: base.len(), residuo: pior });
        }
        ctl.progresso((0.1 + 0.8 * base.len() as f32 / (alvo * 2 + 3 * BLOCO) as f32).min(0.92));
        antes = val;
        novos = vec![];
        for (_, mv) in &base[ini..] {
            novos.push(resolver_com(&a, mv, &pc, 1e-9, &dentro)?.x);
        }
    };

    // ---- modos na superfície
    let (lado_max, _) = g.lados();
    let mut r = ResultadoModal { nos: mt.pos_livres.len(), elementos: mt.elems.len(), lado_max, massa: ro * g.volume_grade * 1e3, ..Default::default() };
    for (k, mu_k) in valores.iter().enumerate() {
        let l = mu_k - sigma;
        if l < 1e-2 * sigma {
            r.rigidos += 1;
            continue;
        }
        if r.modos.len() == quantos {
            break;
        }
        let mut x = vec![[0.; 3]; mt.pos_livres.len()];
        for (b, y) in base.iter().zip(&vetores[k]) {
            for (p, q) in x.iter_mut().zip(&b.0) {
                *p = [p[0] + y * q[0], p[1] + y * q[1], p[2] + y * q[2]];
            }
        }
        let mut s = Resultado { lado_max, ..Default::default() };
        na_superficie(&g, &malha, &mt, &x, m, (0., 0.), &mut s);
        let maior = s.desloc_max.max(1e-300);
        r.modos.push(Modo { hertz: l.sqrt() / std::f64::consts::TAU, desloc: s.desloc.iter().map(|d| d.map(|v| (f64::from(v) / maior) as f32)).collect() });
        if r.pos.is_empty() {
            (r.pos, r.nrm, r.tri) = (s.pos, s.nrm, s.tri);
        }
    }
    r.segundos = inicio.elapsed().as_secs_f64();
    ctl.progresso(1.);
    Ok(r)
}

/// `ρ ∫ N_a N_b`: a mesma nas três direções.
fn massa_do_elemento(pontos: &[(V3, f64)], ro: f64) -> Escalar {
    let mut m = [0.; 400];
    for (x, w) in pontos {
        let n = forma(*x);
        for a in 0..20 {
            for b in 0..20 {
                m[a * 20 + b] += ro * w * n[a] * n[b];
            }
        }
    }
    m
}

/// Autovalores em ordem crescente e os autovetores (um por linha) de uma matriz simétrica pequena, por
/// rotações de Jacobi.
fn jacobi(t: &[Vec<f64>]) -> (Vec<f64>, Vec<Vec<f64>>) {
    let n = t.len();
    let mut a: Vec<Vec<f64>> = t.to_vec();
    let mut v: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| if i == j { 1. } else { 0. }).collect()).collect();
    for _ in 0..60 {
        let mut maior = 0f64;
        for p in 0..n {
            for q in p + 1..n {
                let apq = a[p][q];
                let escala = (a[p][p].abs() * a[q][q].abs()).sqrt();
                if apq == 0. || apq.abs() <= 1e-15 * escala {
                    continue;
                }
                maior = maior.max(apq.abs() / escala.max(1e-300));
                let teta = (a[q][q] - a[p][p]) / (2. * apq);
                let tg = teta.signum() / (teta.abs() + (teta * teta + 1.).sqrt());
                let c = 1. / (tg * tg + 1.).sqrt();
                let s = tg * c;
                for linha in a.iter_mut() {
                    let (x, y) = (linha[p], linha[q]);
                    linha[p] = c * x - s * y;
                    linha[q] = s * x + c * y;
                }
                for m in [&mut a, &mut v] {
                    let (cima, baixo) = m.split_at_mut(q);
                    for (x, y) in cima[p].iter_mut().zip(baixo[0].iter_mut()) {
                        (*x, *y) = (c * *x - s * *y, s * *x + c * *y);
                    }
                }
            }
        }
        if maior < 1e-13 {
            break;
        }
    }
    let mut ordem: Vec<usize> = (0..n).collect();
    ordem.sort_by(|i, j| a[*i][*i].total_cmp(&a[*j][*j]));
    (ordem.iter().map(|i| a[*i][*i]).collect(), ordem.iter().map(|i| v[*i].clone()).collect())
}

#[cfg(test)]
mod testes {
    use super::*;

    /// [[2, 1], [1, 2]] tem 1 e 3; com uma terceira linha solta de valor 0,5, ela vem primeiro.
    #[test]
    fn jacobi_ordena_e_devolve_os_vetores() {
        let t = vec![vec![2., 1., 0.], vec![1., 2., 0.], vec![0., 0., 0.5]];
        let (l, v) = jacobi(&t);
        for (x, y) in l.iter().zip([0.5, 1., 3.]) {
            assert!((x - y).abs() < 1e-12, "{l:?}");
        }
        for (x, w) in l.iter().zip(&v) {
            for i in 0..3 {
                let av: f64 = (0..3).map(|j| t[i][j] * w[j]).sum();
                assert!((av - x * w[i]).abs() < 1e-12);
            }
        }
    }

    /// A massa do elemento somada é a densidade vezes o volume: 2 · 3 · 4 · 5 = 120.
    #[test]
    fn massa_do_elemento_soma_o_peso_dele() {
        let g = crate::elemento::G3;
        let mut p = vec![];
        for a in g {
            for b in g {
                for c in g {
                    p.push(([a.0, b.0, c.0], a.1 * b.1 * c.1 * 60. / 8.));
                }
            }
        }
        assert!((massa_do_elemento(&p, 2.).iter().sum::<f64>() - 120.).abs() < 1e-9);
    }
}
