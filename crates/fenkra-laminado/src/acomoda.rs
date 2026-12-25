// SPDX-License-Identifier: LGPL-2.1-or-later
//! Acomodação da fibra no molde pelo modelo de rede: a camada é uma malha de fios que não esticam, com
//! passo igual nas duas direções, e que só giram nos cruzamentos.
//!
//! Dois fios saem da semente, um na direção da fibra e o outro atravessado, e andam retos sobre a
//! superfície. Cada nó seguinte é o ponto da superfície a um passo dos dois vizinhos já colocados. O quanto
//! o cruzamento fecha em relação a 90° é o cisalhamento; acima do limite do material, a camada enruga. Como
//! o passo é conhecido, a mesma rede esticada na mesa é o molde plano da camada.
//!
//! É um modelo de geometria: não tem atrito, tensão nem prensa, e foi pensado para tecido. Em camada
//! unidirecional, que também escorrega entre os fios, serve de primeira estimativa.

use crate::molde::baricentro;
use crate::{add, cross, dot, mul, norma, sub, unit, Molde, P2, V3};
use fenkra_malha::{bvh::Bvh, cena::Malha};
use std::collections::{HashMap, HashSet};

/// O molde pronto para procurar o ponto mais perto.
pub struct Superficie<'a> {
    molde: &'a Molde,
    bvh: Bvh,
    beira: HashSet<u32>,
}

fn bvh_de(pos: Vec<V3>, tris: Vec<[u32; 3]>) -> Bvh {
    Bvh::nova(&Malha { pos, tris, ..Default::default() })
}

/// Onde um ponto cai na superfície.
#[derive(Clone, Copy)]
struct Pe {
    q: V3,
    n: V3,
    /// quanto passou da borda, no plano tangente
    fora: f64,
}

impl<'a> Superficie<'a> {
    pub fn nova(molde: &'a Molde) -> Self {
        Superficie { molde, bvh: bvh_de(molde.pos.clone(), molde.tris.clone()), beira: molde.borda.iter().flatten().copied().collect() }
    }

    /// Ponto da superfície mais perto de `p`, com a normal.
    pub fn perto(&self, p: V3) -> Option<(V3, V3)> {
        let a = self.bvh.mais_proximo(p)?;
        let t = a.triangulo as usize;
        Some((self.molde.na_curva(t, a.ponto), self.molde.normal(t, a.ponto)))
    }

    /// Como `perto`, mas fora da borda a superfície continua pelo plano tangente: é o que deixa a rede
    /// passar da beirada e cobrir a peça inteira.
    fn pe(&self, p: V3) -> Option<Pe> {
        let a = self.bvh.mais_proximo(p)?;
        let t = a.triangulo as usize;
        let n = self.molde.normal(t, a.ponto);
        let c = self.molde.cantos(t);
        let plana = unit(cross(sub(c[1], c[0]), sub(c[2], c[0])))?;
        let d = sub(p, a.ponto);
        let lado = norma(sub(d, mul(plana, dot(d, plana))));
        let q = self.molde.na_curva(t, a.ponto);
        // entre dois triângulos inclinados também há distância de lado: fora é só na beira
        if lado > 1e-7 * self.molde.diagonal && self.na_beira(t, a.ponto) {
            Some(Pe { q: sub(p, mul(n, dot(sub(p, q), n))), n, fora: lado })
        } else {
            Some(Pe { q, n, fora: 0. })
        }
    }

    /// O ponto do triângulo `t` está num lado ou num canto da borda do molde.
    fn na_beira(&self, t: usize, q: V3) -> bool {
        let (v, w) = (self.molde.tris[t], baricentro(self.molde.cantos(t), q));
        (0..3).any(|k| {
            let (i, j) = (k, (k + 1) % 3);
            w[k] > 1. - 1e-9 && self.beira.contains(&v[k]) || w[(k + 2) % 3] < 1e-9 && self.molde.borda.binary_search(&[v[i], v[j]]).is_ok()
        })
    }

    /// Direção de 0° em cada ponto: `eixo` deitado no plano tangente, girado `graus` em torno da normal.
    /// `None` onde o eixo fura a superfície de frente.
    pub fn direcao(&self, p: V3, eixo: V3, graus: f64) -> Option<V3> {
        let (_, n) = self.perto(p)?;
        girar(eixo, n, graus)
    }
}

/// `eixo` deitado no plano de normal `n` e girado `graus`.
pub fn girar(eixo: V3, n: V3, graus: f64) -> Option<V3> {
    let e = unit(eixo)?;
    let t = sub(e, mul(n, dot(e, n)));
    if norma(t) < 0.02 {
        return None;
    }
    let t = unit(t)?;
    let (s, c) = graus.to_radians().sin_cos();
    Some(add(mul(t, c), mul(cross(n, t), s)))
}

#[derive(Clone, Copy, Debug)]
struct No {
    p: V3,
    n: V3,
    fora: f64,
}

/// Como a camada está num ponto do molde.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Local {
    /// posição na mesa: x é a direção da fibra, com a semente em (0, 0)
    pub plano: P2,
    /// direção da fibra no molde
    pub fibra: V3,
    /// quanto o cruzamento fechou, em graus
    pub cisalhamento: f64,
    /// distância do ponto à rede
    pub distancia: f64,
}

struct Celula {
    i: i32,
    j: i32,
    fibra: V3,
    cis: f64,
    dentro: bool,
}

/// Rede de fios de uma direção de camada.
pub struct Rede {
    pub passo: f64,
    pub semente: V3,
    /// direção da fibra na semente
    pub direcao: V3,
    celulas: Vec<Celula>,
    /// malha da rede: dois triângulos por célula
    cantos: Vec<[V3; 3]>,
    bvh: Bvh,
    area_dentro: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErroRede {
    /// a direção de 0° fura o molde de frente na semente
    SemDirecao,
    /// a curvatura é forte demais para o passo, e a rede não sai da semente
    NaoCabe,
    /// o molde dá a volta e a rede passa por cima dela mesma
    DaAVolta,
    Cancelado,
}

/// Teto de nós: passo muito pequeno vira conta sem fim.
const MAX_NOS: usize = 160_000;

impl Rede {
    /// `eixo` é a direção de 0° e `graus` o ângulo da camada. `parar` cancela.
    pub fn nova(s: &Superficie, semente: V3, eixo: V3, graus: f64, passo: f64, parar: &dyn Fn() -> bool) -> Result<Rede, ErroRede> {
        let (p0, n0) = s.perto(semente).ok_or(ErroRede::NaoCabe)?;
        let dir = girar(eixo, n0, graus).ok_or(ErroRede::SemDirecao)?;
        let passo = passo.max(s.molde.diagonal / (MAX_NOS as f64).sqrt() * 1.6);
        let lateral = cross(n0, dir);
        let mut nos: HashMap<(i32, i32), No> = HashMap::new();
        nos.insert((0, 0), No { p: p0, n: n0, fora: 0. });
        // a rede pode sair da peça até esta distância; mais do que isso não alcança mais nada dela
        let limite = 0.6 * s.molde.diagonal;
        let maximo = (1.6 * s.molde.diagonal / passo).ceil() as i32 + 1;
        for (di, dj, d) in [(1, 0, dir), (-1, 0, mul(dir, -1.)), (0, 1, lateral), (0, -1, mul(lateral, -1.))] {
            let (mut no, mut t) = (nos[&(0, 0)], d);
            for k in 1..=maximo {
                let Some((prox, nt)) = reto(s, no, t, passo) else { break };
                if prox.fora > limite {
                    break;
                }
                nos.insert((di * k, dj * k), prox);
                (no, t) = (prox, nt);
            }
        }
        if nos.len() < 3 {
            return Err(ErroRede::NaoCabe);
        }
        for (si, sj) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
            for soma in 2..=2 * maximo {
                if parar() {
                    return Err(ErroRede::Cancelado);
                }
                let mut algum = false;
                for a in (soma - maximo).max(1)..=(soma - 1).min(maximo) {
                    let (i, j) = (a * si, (soma - a) * sj);
                    let (Some(x), Some(y), Some(c)) = (nos.get(&(i - si, j)), nos.get(&(i, j - sj)), nos.get(&(i - si, j - sj))) else { continue };
                    if let Some(no) = cruzar(s, *x, *y, *c, passo).filter(|n| n.fora <= limite) {
                        nos.insert((i, j), no);
                        algum = true;
                    }
                }
                if !algum || nos.len() > 2 * MAX_NOS {
                    break;
                }
            }
        }
        let mut chaves: Vec<(i32, i32)> = nos.keys().copied().collect();
        chaves.sort_unstable();
        let mut r = Rede { passo, semente: p0, direcao: dir, celulas: vec![], cantos: vec![], bvh: bvh_de(vec![], vec![]), area_dentro: 0. };
        for (i, j) in chaves {
            let (Some(a), Some(b), Some(c), Some(d)) = (nos.get(&(i, j)), nos.get(&(i + 1, j)), nos.get(&(i + 1, j + 1)), nos.get(&(i, j + 1))) else { continue };
            let v = [a, b, c, d];
            // célula longe da peça não serve para nada, e a extrapolação ali não vale
            if v.iter().all(|n| n.fora > 2. * passo) {
                continue;
            }
            let (u, w) = (add(sub(b.p, a.p), sub(c.p, d.p)), add(sub(d.p, a.p), sub(c.p, b.p)));
            let (Some(u), Some(w)) = (unit(u), unit(w)) else { continue };
            let cis = (dot(u, w)).clamp(-1., 1.).asin().to_degrees().abs();
            let dentro = v.iter().all(|n| n.fora == 0.);
            if dentro {
                r.area_dentro += norma(cross(sub(c.p, a.p), sub(d.p, b.p))) / 2.;
            }
            r.celulas.push(Celula { i, j, fibra: u, cis, dentro });
            r.cantos.push([a.p, b.p, c.p]);
            r.cantos.push([a.p, c.p, d.p]);
        }
        if r.celulas.is_empty() {
            return Err(ErroRede::NaoCabe);
        }
        let pos: Vec<V3> = r.cantos.iter().flatten().copied().collect();
        let tris = (0..r.cantos.len() as u32).map(|t| [3 * t, 3 * t + 1, 3 * t + 2]).collect();
        r.bvh = bvh_de(pos, tris);
        // a mesma área coberta duas vezes: tubo, esfera, cone inteiro
        if r.area_dentro > 1.03 * s.molde.area() {
            return Err(ErroRede::DaAVolta);
        }
        Ok(r)
    }

    /// A camada no ponto `p` do molde.
    pub fn em(&self, p: V3) -> Option<Local> {
        let a = self.bvh.mais_proximo(p)?;
        let t = a.triangulo as usize;
        let c = &self.celulas[t / 2];
        let w = baricentro(self.cantos[t], a.ponto);
        let (i, j) = (c.i as f64, c.j as f64);
        let uv: [P2; 3] = if t.is_multiple_of(2) { [[i, j], [i + 1., j], [i + 1., j + 1.]] } else { [[i, j], [i + 1., j + 1.], [i, j + 1.]] };
        let plano = [0, 1].map(|k| (0..3).map(|q| uv[q][k] * w[q]).sum::<f64>() * self.passo);
        Some(Local { plano, fibra: c.fibra, cisalhamento: c.cis, distancia: a.distancia })
    }

    /// A linha do molde levada à mesa, com pontos a cada meio passo no máximo. `None` se algum ponto fica
    /// longe da rede: a semente não alcança aquela parte.
    pub fn planificar(&self, l: &[V3]) -> Option<Vec<P2>> {
        let mut v = vec![];
        for (k, w) in l.windows(2).enumerate() {
            let n = (norma(sub(w[1], w[0])) / (0.5 * self.passo)).ceil().max(1.) as usize;
            for i in usize::from(k > 0)..=n {
                let a = self.em(crate::mistura(w[0], w[1], i as f64 / n as f64))?;
                if a.distancia > 0.5 * self.passo {
                    return None;
                }
                v.push(a.plano);
            }
        }
        Some(v)
    }

    /// Fios na direção da fibra, um a cada `cada` passos, em trechos que ficam sobre a peça. Para desenhar.
    pub fn fios(&self, cada: i32) -> Vec<[V3; 2]> {
        self.celulas.iter().enumerate().filter(|(_, c)| c.dentro && c.j.rem_euclid(cada.max(1)) == 0).map(|(k, _)| [self.cantos[2 * k][0], self.cantos[2 * k][1]]).collect()
    }

    /// Maior cisalhamento da rede dentro da peça, em graus.
    pub fn pior(&self) -> f64 {
        self.celulas.iter().filter(|c| c.dentro).map(|c| c.cis).fold(0., f64::max)
    }

    pub fn celulas(&self) -> usize {
        self.celulas.len()
    }
}

/// O próximo nó de um fio reto (geodésica): a um passo de `a`, com a direção com que o fio sai de lá.
///
/// Fio inclinado num cilindro é uma hélice: ela torce, e o plano da direção com a normal de `a` não passa
/// pelo ponto seguinte. O desvio é κ·τ·d³/6 a cada passo, sempre para o mesmo lado, e o fio entortaria meio
/// grau no fim da peça. A normal um terço adiante, na direção da do ponto novo, anula esse termo; a
/// saída usa a mesma conta vista do outro lado.
fn reto(s: &Superficie, a: No, t: V3, d: f64) -> Option<(No, V3)> {
    let terco = |de: V3, para: V3| add(mul(de, 2.), para);
    let mut x = add(a.p, mul(t, d));
    for _ in 0..24 {
        let pe = s.pe(x)?;
        let r = sub(pe.q, a.p);
        let lado = unit(cross(terco(a.n, pe.n), t))?;
        // no plano tangente: ficar no plano do fio e à distância d
        let y = ajustar(pe, [mul(r, 2.), lado], [d * d - dot(r, r), -dot(r, lado)])?;
        let muda = norma(sub(y, x));
        x = y;
        if muda < 1e-9 * d.max(1e-6) || muda < 1e-7 * d {
            let f = s.pe(x)?;
            let c = unit(sub(f.q, a.p))?;
            let sai = unit(cross(cross(terco(f.n, a.n), c), f.n))?;
            return (dot(c, t) > 0.3).then_some((No { p: f.q, n: f.n, fora: f.fora }, sai));
        }
    }
    None
}

/// O nó a um passo de `a` e de `b`, do lado contrário ao de `c`, que é vizinho dos dois.
fn cruzar(s: &Superficie, a: No, b: No, c: No, d: f64) -> Option<No> {
    let frente = sub(add(a.p, b.p), mul(c.p, 2.));
    let mut x = add(c.p, frente);
    for _ in 0..24 {
        let pe = s.pe(x)?;
        let (ra, rb) = (sub(pe.q, a.p), sub(pe.q, b.p));
        let y = ajustar(pe, [mul(ra, 2.), mul(rb, 2.)], [d * d - dot(ra, ra), d * d - dot(rb, rb)])?;
        let muda = norma(sub(y, x));
        x = y;
        if muda < 1e-7 * d {
            let f = s.pe(x)?;
            return (dot(sub(f.q, c.p), frente) > 0.).then_some(No { p: f.q, n: f.n, fora: f.fora });
        }
    }
    None
}

/// Passo de Newton no plano tangente: acha o deslocamento que zera as duas condições de gradiente `g`.
fn ajustar(pe: Pe, g: [V3; 2], alvo: [f64; 2]) -> Option<V3> {
    let u = unit(cross(pe.n, if pe.n[0].abs() < 0.8 { [1., 0., 0.] } else { [0., 1., 0.] }))?;
    let v = cross(pe.n, u);
    let m = [[dot(g[0], u), dot(g[0], v)], [dot(g[1], u), dot(g[1], v)]];
    let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    let tam = (m[0][0].hypot(m[0][1])) * (m[1][0].hypot(m[1][1]));
    if det.abs() < 1e-3 * tam {
        return None;
    }
    let (p, q) = ((alvo[0] * m[1][1] - alvo[1] * m[0][1]) / det, (alvo[1] * m[0][0] - alvo[0] * m[1][0]) / det);
    Some(add(pe.q, add(mul(u, p), mul(v, q))))
}

/// Área cercada por linhas na mesa, com os furos descontados (o laço de dentro de outro conta negativo).
pub fn area_plana(lacos: &[Vec<P2>]) -> f64 {
    let area = |l: &[P2]| (0..l.len()).map(|i| (l[i], l[(i + 1) % l.len()])).map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum::<f64>().abs() / 2.;
    let dentro = |p: P2, l: &[P2]| (0..l.len()).map(|i| (l[i], l[(i + 1) % l.len()])).filter(|(a, b)| (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]).count() % 2 == 1;
    lacos
        .iter()
        .enumerate()
        .filter(|(_, l)| l.len() > 2)
        .map(|(i, l)| {
            let fundo = lacos.iter().enumerate().filter(|(j, o)| *j != i && dentro(l[0], o)).count();
            if fundo % 2 == 0 { area(l) } else { -area(l) }
        })
        .sum()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::molde::testes::{cilindro, malha, no_xy, plano, retangulo};
    use std::f64::consts::PI;

    fn rede(m: &Molde, graus: f64, passo: f64) -> Rede {
        let s = Superficie::nova(m);
        Rede::nova(&s, m.centro(), [1., 0., 0.], graus, passo, &|| false).unwrap()
    }
    fn mesa(r: &Rede, m: &Molde) -> Vec<Vec<P2>> {
        m.linhas_do_contorno(None).iter().map(|l| r.planificar(l).expect("a rede cobre")).collect()
    }

    /// Placa: a rede é a própria mesa. Sem cisalhamento, mesma área (100×60 = 6000) e o canto (0, 0) fica
    /// onde a conta de girar diz: centro (50, 30), camada a 30°, x' = −50·cos30 − 30·sen30 = −58,3013.
    #[test]
    fn placa_plana_sai_igual() {
        let m = plano(100., 60.);
        for g in [0., 30., 45., -45., 90.] {
            let r = rede(&m, g, 4.);
            assert!(r.pior() < 1e-6, "{g}: {}", r.pior());
            assert!((area_plana(&mesa(&r, &m)) - 6000.).abs() < 1e-3, "{g}");
        }
        let l = rede(&m, 30., 4.).em([0., 0., 0.]).unwrap();
        assert!((l.plano[0] + 58.3013).abs() < 1e-3 && (l.plano[1] - (25. - 25.9808)).abs() < 1e-3, "{:?}", l.plano);
        assert!((l.fibra[0] - 0.866_025).abs() < 1e-5 && (l.fibra[1] - 0.5).abs() < 1e-5);
    }

    /// Cilindro abre sem deformar: cisalhamento perto de zero em qualquer ângulo e área de
    /// 100·(2π/3)·200 = 41887,90 mm² conservada; aberto a 0°, o lado mede 209,44 × 200.
    #[test]
    fn cilindro_abre_sem_cisalhar_e_conserva_a_area() {
        let m = cilindro(100., 200., PI * 2. / 3., 12);
        for g in [0., 45., 90., 20.] {
            let r = rede(&m, g, 5.);
            assert!(r.pior() < 0.3, "{g}: {}", r.pior());
            let a = area_plana(&mesa(&r, &m));
            assert!((a / 41_887.90 - 1.).abs() < 1e-3, "{g}: {a}");
        }
        let v = &mesa(&rede(&m, 0., 5.), &m)[0];
        let lado = |k: usize| v.iter().map(|p| p[k]).fold(f64::MIN, f64::max) - v.iter().map(|p| p[k]).fold(f64::MAX, f64::min);
        assert!((lado(0) - 200.).abs() < 0.1 && (lado(1) - 209.44).abs() < 0.2, "{} {}", lado(0), lado(1));
    }

    /// Cone (geratriz de 100 a 250, meio ângulo de 20°, um terço de volta): também abre sem deformar. Área
    /// = ½·(250² − 100²)·(2π/3)·sen 20° = 18803,54 mm².
    #[test]
    fn cone_abre_sem_cisalhar() {
        let (sn, cs) = 20f64.to_radians().sin_cos();
        let (p, n, t) = malha(1, 20, |u, v| {
            let (l, a) = (100. + 150. * u, (v - 0.5) * PI * 2. / 3.);
            ([l * cs, l * sn * a.sin(), l * sn * a.cos()], [-sn, cs * a.sin(), cs * a.cos()])
        });
        let m = Molde::novo(&p, &n, &t, false).unwrap();
        let conta = 0.5 * (250f64.powi(2) - 100f64.powi(2)) * PI * 2. / 3. * sn;
        assert!((conta - 18_803.54).abs() < 0.1, "{conta}");
        for g in [0., 45.] {
            let r = rede(&m, g, 4.);
            assert!(r.pior() < 0.6, "{g}: {}", r.pior());
            let a = area_plana(&mesa(&r, &m));
            assert!((a / conta - 1.).abs() < 2e-3, "{g}: {a} contra {conta}");
        }
    }

    fn calota(raio: f64, abre: f64) -> Molde {
        // pedaço quadrado (em ângulos) da esfera, centrado no topo
        let (p, n, t) = malha(16, 16, |u, v| {
            let (a, b) = ((u - 0.5) * abre, (v - 0.5) * abre);
            let d = unit([a.tan(), b.tan(), 1.]).unwrap();
            (mul(d, raio), d)
        });
        Molde::novo(&p, &n, &t, false).unwrap()
    }

    /// Esfera não abre: com a semente no topo, os dois fios principais ficam retos (cisalhamento zero) e o pior
    /// fica na diagonal, igual nos quatro cantos. À mão: numa rede de fios que não esticam, com comprimentos u e
    /// v ao longo deles, o cisalhamento γ obedece a ∂²γ/∂u∂v = K·cos γ, com K = 1/R². Com s = u·v/R², a série
    /// que nasce de zero nos eixos é γ = s − s³/18.
    #[test]
    fn esfera_cisalha_na_diagonal() {
        let m = calota(100., PI / 2.);
        let r = rede(&m, 0., 4.);
        let em = |a: f64, b: f64| r.em(mul(unit([a.to_radians().tan(), b.to_radians().tan(), 1.]).unwrap(), 100.)).unwrap().cisalhamento;
        assert!(em(35., 0.) < 3. && em(0., -35.) < 3., "{} {}", em(35., 0.), em(0., -35.));
        assert!(em(15., 15.) > 2. && em(25., 25.) > em(15., 15.) && em(35., 35.) > em(25., 25.));
        for (a, b) in [(-30., 30.), (30., -30.), (-30., -30.)] {
            assert!((em(a, b) - em(30., 30.)).abs() < 2.5, "{a} {b}: {} {}", em(a, b), em(30., 30.));
        }
        for (a, b) in [(10., 10.), (20., 20.), (25., 15.), (-20., 25.)] {
            let l = r.em(mul(unit([f64::to_radians(a).tan(), f64::to_radians(b).tan(), 1.]).unwrap(), 100.)).unwrap();
            let q = (l.plano[0] * l.plano[1] / 1e4).abs();
            let conta = (q - q.powi(3) / 18.).to_degrees();
            assert!((l.cisalhamento - conta).abs() < 1., "{a} {b}: {} contra {conta}", l.cisalhamento);
        }
        assert!(r.pior() > 20.);
    }

    #[test]
    fn tubo_inteiro_e_direcao_de_frente_sao_recusados() {
        let m = cilindro(20., 100., 2. * PI, 24);
        let s = Superficie::nova(&m);
        let topo = [50., 0., 20.];
        assert_eq!(Rede::nova(&s, topo, [1., 0., 0.], 0., 3., &|| false).err(), Some(ErroRede::DaAVolta));
        assert_eq!(Rede::nova(&s, topo, [0., 0., 1.], 0., 3., &|| false).err(), Some(ErroRede::SemDirecao));
        assert_eq!(Rede::nova(&s, topo, [1., 0., 0.], 0., 3., &|| true).err(), Some(ErroRede::Cancelado));
    }

    /// Molde em L com a semente num braço: a rede passa pelo canto e cobre o outro.
    #[test]
    fn peca_em_l_e_furo_ficam_cobertos() {
        let m = plano(100., 60.);
        let c = no_xy(vec![vec![[5., 5.], [95., 5.], [95., 20.], [20., 20.], [20., 55.], [5., 55.]], retangulo(60., 8., 70., 16.)]);
        let r = rede(&m, 45., 3.);
        let l: Vec<Vec<P2>> = m.linhas_do_contorno(Some(&c)).iter().map(|l| r.planificar(l).unwrap()).collect();
        // 90·50 − 75·35 − 10·8 = 1795
        assert!((area_plana(&l) - 1795.).abs() < 1e-3, "{}", area_plana(&l));
        assert!(!r.fios(3).is_empty());
    }
}
