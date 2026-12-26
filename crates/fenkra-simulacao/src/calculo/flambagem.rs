// SPDX-License-Identifier: LGPL-2.1-or-later
//! Flambagem linear (B160): por quanto a carga pode crescer até a peça perder a estabilidade.
//!
//! A tensão do cálculo estático muda a rigidez: comprimida, a peça fica mais mole de lado. Isso vira a
//! matriz geométrica `Kσ`. A carga crítica é o menor λ positivo de `(K + λ Kσ) φ = 0`. Resolvemos o
//! inverso, `−Kσ φ = μ K φ` com μ = 1/λ, por Lanczos no produto interno de `K`: ele acha primeiro as
//! pontas do espectro, e a ponta positiva é a que interessa.

use super::*;
use crate::elemento::derivadas;
use crate::sistema::{escalar, resolver_com, Precond};

/// Nós aceitos aqui: há duas matrizes na memória, contra uma da conta estática.
pub const MAX_NOS_FLAMBAGEM: usize = MAX_NOS / 2;
/// Tamanho máximo da base de Lanczos.
const BASE: usize = 40;
/// A partir daqui basta ter o primeiro modo.
const BASE_CURTA: usize = 24;

/// Deformação da peça na carga crítica acima da qual o modo não quer dizer nada: a conta é linear, e o
/// metal já teria escoado muito antes. Corta os modos locais da borda do engaste.
const DEFORMACAO: f64 = 0.2;

/// Um modo: a carga aplicada multiplicada por `fator` é a carga crítica.
#[derive(Clone, Debug)]
pub struct Modo {
    pub fator: f64,
    /// só `pos`, `nrm`, `tri` e `desloc` valem; o maior deslocamento é 1
    pub forma: Resultado,
}

#[derive(Clone, Debug)]
pub struct Flambagem {
    pub estatico: Resultado,
    /// do menor fator para o maior; vazio = esta carga não leva a peça a flambar
    pub modos: Vec<Modo>,
    /// sistemas lineares resolvidos
    pub contas: usize,
}

/// Calcula até `quantos` modos. As cargas são mortas: a pressão não acompanha a face que gira.
pub fn resolver_flambagem(m: &Modelo, apoios: &[Apoio], quantos: usize, ctl: &Controle) -> Result<Flambagem, ErroSim> {
    let mut modos = vec![];
    let mut contas = 0;
    let estatico = Interno.com_passo(m, apoios, None, ctl, &mut |s| {
        let nos = s.mt.pos_livres.len();
        if nos > MAX_NOS_FLAMBAGEM {
            return Err(ErroSim::MalhaGrande { nos, maximo: MAX_NOS_FLAMBAGEM });
        }
        let quieto = calado(s.ctl);
        let pc = Precond::novo(s.a, &s.mt.pos_livres);
        let est = resolver_com(s.a, s.b, &pc, 1e-9, &quieto)?;
        s.ctl.progresso(0.35);
        let (kg, pico) = geometrica(s, &est.x)?;
        s.ctl.progresso(0.45);
        let (pares, n) = lanczos(s.a, &kg, &pc, quantos.max(1), pico / (DEFORMACAO * s.e), s.ctl)?;
        contas = n + 1;
        for (mu, x) in pares {
            let mut f = Resultado { lado_max: s.g.lados().0, ..Default::default() };
            na_superficie(s.g, s.malha, s.mt, &x, s.m, s.lame, &mut f);
            let maior = f.desloc_max.max(1e-300) as f32;
            for d in &mut f.desloc {
                *d = d.map(|v| v / maior);
            }
            f.desloc_max = 1.;
            // a tensão de um modo não tem valor: só a forma tem
            (f.vm_max, f.vm_longe) = (0., 0.);
            f.vm.fill(0.);
            modos.push(Modo { fator: 1. / mu, forma: f });
        }
        Ok(est)
    })?;
    Ok(Flambagem { estatico, modos, contas })
}

/// `Kσ`: em cada ponto, `∇Nₐ · σ · ∇N_b` nas três direções. Devolve também a maior tensão de von Mises.
fn geometrica(s: &Sistema, x: &[V3]) -> Result<(Matriz, f64), ErroSim> {
    let (g, mt, (lambda, mu)) = (s.g, s.mt, s.lame);
    let mut kg = Matriz::nova(mt.pos_livres.len(), mt.elems.iter().map(|e| e.nos.clone()));
    let ordem: Vec<u32> = (0..mt.elems.len() as u32).collect();
    let mut pico = 0f64;
    for ids in ordem.chunks(1024) {
        if s.ctl.cancelado() {
            return Err(ErroSim::Cancelado);
        }
        let ks = em_paralelo(ids, |i| {
            let el = &mt.elems[*i as usize];
            let (d, u) = (g.dim(el.celula), el.local(x));
            let mut k = vec![0.; 3600];
            let mut vm = 0f64;
            for (p, w) in pontos_da_celula(g, el.celula) {
                let t = tensao(d, p, &u, lambda, mu);
                vm = vm.max(von_mises(t));
                let gr = derivadas(p).map(|n| [0, 1, 2].map(|i| n[i] * 2. / d[i]));
                for (a, ga) in gr.iter().enumerate() {
                    let sg = [dot([t[0], t[3], t[5]], *ga), dot([t[3], t[1], t[4]], *ga), dot([t[5], t[4], t[2]], *ga)];
                    for (b, gb) in gr.iter().enumerate() {
                        let v = w * dot(sg, *gb);
                        for r in 0..3 {
                            k[(a * 3 + r) * 60 + b * 3 + r] += v;
                        }
                    }
                }
            }
            (reduzir(el, &k), vm)
        });
        for (i, (k, vm)) in ids.iter().zip(ks) {
            pico = pico.max(vm);
            somar_elemento(&mut kg, &mt.elems[*i as usize], &k, 1.);
        }
    }
    Ok((kg, pico))
}

type Par = (f64, Vec<V3>);

/// Maiores μ acima de `piso` de `−Kσ φ = μ K φ`, com os vetores, e quantos sistemas foram resolvidos.
fn lanczos(k: &Matriz, kg: &Matriz, pc: &Precond, quantos: usize, piso: f64, ctl: &Controle) -> Result<(Vec<Par>, usize), ErroSim> {
    let n = k.nos();
    let quieto = calado(ctl);
    let vezes = |m: &Matriz, v: &[V3]| {
        let mut y = vec![[0.; 3]; n];
        m.vezes(v, &mut y);
        y
    };
    // partida repetível, com um pouco de tudo, amaciada pela própria peça
    let mut semente = 0x9e37_79b9_7f4a_7c15_u64;
    let r: Vec<V3> = (0..n)
        .map(|_| {
            [0; 3].map(|_: i32| {
                semente ^= semente << 13;
                semente ^= semente >> 7;
                semente ^= semente << 17;
                (semente >> 11) as f64 / (1u64 << 53) as f64 - 0.5
            })
        })
        .collect();
    let mut w = resolver_com(k, &r, pc, 1e-8, &quieto)?.x;
    let mut kw = vezes(k, &w);
    let mut norma_w = escalar(&w, &kw).max(0.).sqrt();
    let (mut vs, mut kvs): (Vec<Vec<V3>>, Vec<Vec<V3>>) = (vec![], vec![]);
    let (mut alfa, mut beta): (Vec<f64>, Vec<f64>) = (vec![], vec![]);
    let mut contas = 1;
    for j in 0..BASE {
        if ctl.cancelado() {
            return Err(ErroSim::Cancelado);
        }
        ctl.progresso(0.45 + 0.5 * j as f32 / BASE as f32);
        let f = 1. / norma_w.max(1e-300);
        vs.push(w.iter().map(|v| v.map(|x| x * f)).collect());
        kvs.push(kw.iter().map(|v| v.map(|x| x * f)).collect());
        let carga: Vec<V3> = vezes(kg, &vs[j]).into_iter().map(|v| v.map(|x| -x)).collect();
        w = resolver_com(k, &carga, pc, 1e-9, &quieto)?.x;
        contas += 1;
        alfa.push(escalar(&w, &kvs[j]));
        // duas passadas mantêm a base ortogonal apesar do arredondamento
        for _ in 0..2 {
            for (v, kv) in vs.iter().zip(&kvs) {
                let h = escalar(&w, kv);
                for (a, b) in w.iter_mut().zip(v) {
                    for c in 0..3 {
                        a[c] -= h * b[c];
                    }
                }
            }
        }
        kw = vezes(k, &w);
        norma_w = escalar(&w, &kw).max(0.).sqrt();
        let m = j + 1;
        let mut t = vec![0.; m * m];
        for i in 0..m {
            t[i * m + i] = alfa[i];
            if i + 1 < m {
                t[i * m + i + 1] = beta[i];
                t[(i + 1) * m + i] = beta[i];
            }
        }
        let (val, vec) = autovalores(t, m);
        let maior = val.iter().fold(0f64, |a, v| a.max(v.abs()));
        let esgotou = norma_w <= 1e-9 * maior || maior == 0.;
        let mut ordem: Vec<usize> = (0..m).filter(|i| val[*i] > piso.max(1e-6 * maior)).collect();
        ordem.sort_by(|a, b| val[*b].total_cmp(&val[*a]));
        let certos = ordem.iter().take_while(|i| esgotou || norma_w * vec[(m - 1) * m + **i].abs() <= 1e-4 * val[**i]).count();
        let fim = esgotou || certos >= quantos || (m >= BASE_CURTA && certos > 0) || m == BASE;
        if fim {
            if certos == 0 && !ordem.is_empty() {
                let i = ordem[0];
                return Err(ErroSim::NaoConvergiu { passos: contas, residuo: norma_w * vec[(m - 1) * m + i].abs() / val[i] });
            }
            let pares = ordem.iter().take(certos.min(quantos)).map(|&i| {
                let mut x = vec![[0.; 3]; n];
                for (l, v) in vs.iter().enumerate() {
                    let c = vec[l * m + i];
                    for (a, b) in x.iter_mut().zip(v) {
                        for q in 0..3 {
                            a[q] += c * b[q];
                        }
                    }
                }
                (val[i], x)
            });
            return Ok((pares.collect(), contas));
        }
        beta.push(norma_w);
    }
    unreachable!("a última volta do laço sempre devolve")
}

/// Autovalores e autovetores (colunas) de uma matriz simétrica pequena, por rotações de Jacobi.
fn autovalores(mut a: Vec<f64>, n: usize) -> (Vec<f64>, Vec<f64>) {
    let mut v = vec![0.; n * n];
    for i in 0..n {
        v[i * n + i] = 1.;
    }
    for _ in 0..60 {
        let fora: f64 = (0..n * n).filter(|i| i / n != i % n).map(|i| a[i] * a[i]).sum();
        let total: f64 = a.iter().map(|x| x * x).sum();
        if fora <= 1e-28 * total {
            break;
        }
        for p in 0..n {
            for q in p + 1..n {
                let apq = a[p * n + q];
                if apq == 0. {
                    continue;
                }
                let th = (a[q * n + q] - a[p * n + p]) / (2. * apq);
                let t = th.signum() / (th.abs() + (th * th + 1.).sqrt());
                let c = 1. / (t * t + 1.).sqrt();
                let s = t * c;
                for k in 0..n {
                    let (x, y) = (a[k * n + p], a[k * n + q]);
                    a[k * n + p] = c * x - s * y;
                    a[k * n + q] = s * x + c * y;
                }
                for k in 0..n {
                    let (x, y) = (a[p * n + k], a[q * n + k]);
                    a[p * n + k] = c * x - s * y;
                    a[q * n + k] = s * x + c * y;
                }
                for k in 0..n {
                    let (x, y) = (v[k * n + p], v[k * n + q]);
                    v[k * n + p] = c * x - s * y;
                    v[k * n + q] = s * x + c * y;
                }
            }
        }
    }
    ((0..n).map(|i| a[i * n + i]).collect(), v)
}

#[cfg(test)]
mod testes {
    use super::*;

    /// [[2, 1], [1, 2]] tem autovalores 1 e 3; a matriz de três nós em fila, 2 − √2, 2 e 2 + √2.
    #[test]
    fn jacobi_acha_os_autovalores() {
        let (mut v, _) = autovalores(vec![2., 1., 1., 2.], 2);
        v.sort_by(f64::total_cmp);
        assert!((v[0] - 1.).abs() < 1e-12 && (v[1] - 3.).abs() < 1e-12);
        let a = vec![2., -1., 0., -1., 2., -1., 0., -1., 2.];
        let (v, q) = autovalores(a.clone(), 3);
        let mut o = v.clone();
        o.sort_by(f64::total_cmp);
        let r = 2f64.sqrt();
        for (x, y) in o.iter().zip([2. - r, 2., 2. + r]) {
            assert!((x - y).abs() < 1e-12);
        }
        // A q = λ q em cada coluna
        for c in 0..3 {
            for l in 0..3 {
                let aq: f64 = (0..3).map(|k| a[l * 3 + k] * q[k * 3 + c]).sum();
                assert!((aq - v[c] * q[l * 3 + c]).abs() < 1e-12);
            }
        }
    }
}
