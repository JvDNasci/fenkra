// SPDX-License-Identifier: LGPL-2.1-or-later
//! Região orgânica para superfície NURBS (B175, ADR 0136).
//!
//! A região é lida como altura sobre um plano: a B-spline bicúbica tem os polos numa grade regular desse
//! plano e só a altura deles é incógnita. A malha de polos começa pequena e cresce até o desvio máximo
//! caber na tolerância; se nem a maior couber, a superfície é recusada com o motivo. Uma pequena
//! resistência à dobra segura os polos que não têm ponto embaixo.

use crate::geo3d::*;
use crate::malha_primitivas::{base, centroide, covariancia, Amostra};
use fenkra_core::bspline_grade::FaceBspline;
use fenkra_core::{Document, Id, LinkedGeo, RefKind};
use fenkra_kernel::Shape;

/// Polos no lado menor, do mais simples ao mais detalhado.
const NIVEIS: [usize; 7] = [4, 6, 8, 11, 15, 20, 26];
/// Teto de polos: a conta cresce com o cubo deles.
const TETO_POLOS: usize = 900;
/// Menor cosseno entre a normal de um ponto e a do plano: abaixo disto a região está quase em pé.
const EM_PE: f64 = 0.2;
/// Quanto a dobra dos polos pesa perto dos pontos.
const RESISTENCIA: f64 = 1e-5;

/// Superfície ajustada e o quanto ela erra.
#[derive(Clone, Debug, PartialEq)]
pub struct Nurbs {
    pub face: FaceBspline,
    /// maior distância dos pontos da região à superfície, medida na direção do plano: nunca é menor que
    /// a distância real
    pub maximo: f64,
    pub rms: f64,
}

/// Nós uniformes de grau 3 presos nas pontas, de 0 a 1.
fn nos(n: usize) -> Vec<f64> {
    let m = (n - 3) as f64;
    (0..n + 4).map(|i| ((i as f64 - 3.) / m).clamp(0., 1.)).collect()
}

/// Primeiro polo e as quatro funções de base no parâmetro `t`.
fn funcoes(k: &[f64], n: usize, t: f64) -> (usize, [f64; 4]) {
    let vao = (((t * (n - 3) as f64) as usize) + 3).clamp(3, n - 1);
    let mut b = [1., 0., 0., 0.];
    for p in 1..=3 {
        let mut guardado = 0.;
        for r in 0..p {
            let (dir, esq) = (k[vao + r + 1] - t, t - k[vao + 1 + r - p]);
            let x = b[r] / (dir + esq);
            b[r] = guardado + dir * x;
            guardado = esq * x;
        }
        b[p] = guardado;
    }
    (vao - 3, b)
}

/// Parâmetro de cada polo: com eles em linha, a superfície anda por igual no plano.
fn greville(k: &[f64], n: usize) -> Vec<f64> {
    (0..n).map(|i| (k[i + 1] + k[i + 2] + k[i + 3]) / 3.).collect()
}

/// Resolve a matriz simétrica positiva por Cholesky, no lugar.
#[allow(clippy::needless_range_loop)]
fn cholesky(a: &mut [Vec<f64>], b: &mut [f64]) -> Option<()> {
    let n = b.len();
    for i in 0..n {
        for j in 0..=i {
            let (antes, daqui) = a.split_at_mut(i);
            let li = &mut daqui[0];
            let s: f64 = if i == j { li[..j].iter().map(|x| x * x).sum() } else { li[..j].iter().zip(&antes[j][..j]).map(|(x, y)| x * y).sum() };
            let v = li[j] - s;
            li[j] = if i == j {
                if v <= 0. || !v.is_finite() {
                    return None;
                }
                v.sqrt()
            } else {
                v / antes[j][j]
            };
        }
    }
    for i in 0..n {
        let s: f64 = (0..i).map(|j| a[i][j] * b[j]).sum();
        b[i] = (b[i] - s) / a[i][i];
    }
    for i in (0..n).rev() {
        let s: f64 = (i + 1..n).map(|j| a[j][i] * b[j]).sum();
        b[i] = (b[i] - s) / a[i][i];
    }
    Some(())
}

/// Alturas dos polos por mínimos quadrados e o desvio máximo e médio.
fn alturas(p: &[[f64; 3]], n: [usize; 2]) -> Option<(Vec<f64>, f64, f64)> {
    let (ku, kv) = (nos(n[0]), nos(n[1]));
    let total = n[0] * n[1];
    let mut a = vec![vec![0.; total]; total];
    let mut b = vec![0.; total];
    let linha = |q: &[f64; 3]| -> [(usize, f64); 16] {
        let ((iu, fu), (iv, fv)) = (funcoes(&ku, n[0], q[0]), funcoes(&kv, n[1], q[1]));
        std::array::from_fn(|k| ((iu + k / 4) * n[1] + iv + k % 4, fu[k / 4] * fv[k % 4]))
    };
    for q in p {
        let l = linha(q);
        for (i, x) in l {
            for (j, y) in l {
                a[i][j] += x * y;
            }
            b[i] += x * q[2];
        }
    }
    // três polos seguidos ficam em linha quando nada pede o contrário
    let peso = RESISTENCIA * p.len() as f64 / total as f64;
    let mut dobra = |ids: [usize; 3], g: [f64; 3]| {
        let t = (g[1] - g[0]) / (g[2] - g[0]);
        let c = [1. - t, -1., t];
        for i in 0..3 {
            for j in 0..3 {
                a[ids[i]][ids[j]] += peso * c[i] * c[j];
            }
        }
    };
    let (gu, gv) = (greville(&ku, n[0]), greville(&kv, n[1]));
    for i in 0..n[0] {
        for j in 0..n[1] {
            if i + 2 < n[0] {
                dobra([i * n[1] + j, (i + 1) * n[1] + j, (i + 2) * n[1] + j], [gu[i], gu[i + 1], gu[i + 2]]);
            }
            if j + 2 < n[1] {
                dobra([i * n[1] + j, i * n[1] + j + 1, i * n[1] + j + 2], [gv[j], gv[j + 1], gv[j + 2]]);
            }
        }
    }
    cholesky(&mut a, &mut b)?;
    let (mut maximo, mut soma) = (0f64, 0.);
    for q in p {
        let h: f64 = linha(q).iter().map(|(i, x)| b[*i] * x).sum();
        maximo = maximo.max((h - q[2]).abs());
        soma += (h - q[2]).powi(2);
    }
    Some((b, maximo, (soma / p.len() as f64).sqrt()))
}

/// Ajusta uma superfície B-spline bicúbica aberta à região. `tol` é o maior desvio aceito, em mm.
pub fn ajustar(am: &Amostra, tol: f64) -> Result<Nurbs, String> {
    if !(tol > 0. && tol.is_finite()) {
        return Err("a tolerância da superfície precisa ser maior que zero".into());
    }
    if am.pts.len() < 16 {
        return Err(format!("a região tem {} pontos: a superfície precisa de pelo menos 16", am.pts.len()));
    }
    let soma = am.nrm.iter().fold([0.; 3], |s, n| add(s, *n));
    let n = unit(soma).filter(|_| norm(soma) > 0.3 * am.nrm.len() as f64).ok_or("a região dá a volta em si mesma: separe em regiões menores, diminuindo o ângulo")?;
    let em_pe = am.nrm.iter().filter(|v| dot(**v, n) < EM_PE).count();
    if em_pe * 100 > am.nrm.len() {
        return Err("a região dobra demais para uma superfície só: separe em regiões menores, diminuindo o ângulo".into());
    }
    let c = centroide(&am.pts);
    // eixo mais comprido da região dentro do plano
    let (bx, by) = base(n);
    let m = covariancia(&am.pts, c);
    let forma = |a: V3, b: V3| (0..3).map(|i| (0..3).map(|j| a[i] * m[i][j] * b[j]).sum::<f64>()).sum::<f64>();
    let giro = 0.5 * (2. * forma(bx, by)).atan2(forma(bx, bx) - forma(by, by));
    let x = add(mul(bx, giro.cos()), mul(by, giro.sin()));
    let y = cross(n, x);
    let local: Vec<[f64; 3]> = am.pts.iter().map(|p| sub(*p, c)).map(|d| [dot(d, x), dot(d, y), dot(d, n)]).collect();
    let (lo, hi) = local.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(l, h), p| ([l[0].min(p[0]), l[1].min(p[1])], [h[0].max(p[0]), h[1].max(p[1])]));
    let lado = [hi[0] - lo[0], hi[1] - lo[1]];
    if lado[0].min(lado[1]) < 1e-6 * lado[0].max(lado[1]) || lado[0].max(lado[1]) <= 0. {
        return Err("a região é uma linha, sem largura para uma superfície".into());
    }
    let p: Vec<[f64; 3]> = local.iter().map(|q| [((q[0] - lo[0]) / lado[0]).clamp(0., 1.), ((q[1] - lo[1]) / lado[1]).clamp(0., 1.), q[2]]).collect();
    let mut melhor = f64::MAX;
    for nivel in NIVEIS {
        let menor = lado[0].min(lado[1]);
        let mut q = [0, 1].map(|i| ((nivel as f64 * lado[i] / menor).round() as usize).clamp(nivel, 60));
        if q[0] * q[1] > TETO_POLOS {
            let maior = usize::from(q[1] > q[0]);
            q[maior] = (TETO_POLOS / nivel).max(4);
        }
        // mais polos do que pontos decora o ruído
        if nivel > NIVEIS[0] && q[0] * q[1] * 2 > p.len() {
            break;
        }
        let Some((h, maximo, rms)) = alturas(&p, q) else { continue };
        melhor = melhor.min(maximo);
        if maximo <= tol {
            let (ku, kv) = (nos(q[0]), nos(q[1]));
            let (gu, gv) = (greville(&ku, q[0]), greville(&kv, q[1]));
            let polos = (0..q[0] * q[1])
                .map(|k| {
                    let (i, j) = (k / q[1], k % q[1]);
                    add(add(c, mul(x, lo[0] + gu[i] * lado[0])), add(mul(y, lo[1] + gv[j] * lado[1]), mul(n, h[k])))
                })
                .collect();
            return Ok(Nurbs { face: FaceBspline { grau: [3, 3], n: q, polos, nos: [ku, kv] }, maximo, rms });
        }
    }
    if melhor == f64::MAX {
        return Err("a região não tem pontos bem espalhados para uma superfície".into());
    }
    Err(format!("o menor desvio possível foi {melhor:.4} mm, acima da tolerância de {tol} mm: aumente a tolerância ou separe a região em partes menores"))
}

/// Põe a superfície no documento. Ela não segue a malha: é geometria própria, que os comandos de
/// superfície aparam, costuram e espessam.
pub fn criar(doc: &mut Document, n: &Nurbs, nome: &str) -> Result<Id, String> {
    let f = &n.face;
    let s = Shape::bspline_face(&f.polos, f.n, f.grau, &f.nos[0], &f.nos[1]).map_err(|e| e.0)?;
    let id = doc.add_geometry(RefKind::Isolated { geo: LinkedGeo::Surface(s.to_brep().map_err(|e| e.0)?) });
    crate::reversa::nomear(doc, id, nome);
    Ok(id)
}

/// Lombada de exemplo de 80 x 50 com ruído de até `ruido` mm: z = 6 sen(πx/80) cos(πy/50).
pub fn lombada_de_exemplo(ruido: f64) -> fenkra_malha::Malha {
    use std::f64::consts::PI;
    let mut r = fenkra_malha::nuvem::Ruido::novo(175);
    let mut m = fenkra_malha::Malha::default();
    let (a, b) = (64u32, 40u32);
    for j in 0..=b {
        for i in 0..=a {
            let (x, y) = (80. * f64::from(i) / f64::from(a), 50. * f64::from(j) / f64::from(b) - 25.);
            m.pos.push([x, y, 6. * (PI * x / 80.).sin() * (PI * y / 50.).cos() + ruido * r.proximo()]);
        }
    }
    for j in 0..b {
        for i in 0..a {
            let k = j * (a + 1) + i;
            m.tris.push([k, k + 1, k + a + 2]);
            m.tris.push([k, k + a + 2, k + a + 1]);
        }
    }
    m
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn funcoes_somam_um_e_a_base_segue_o_plano() {
        for n in [4, 6, 11] {
            let k = nos(n);
            let g = greville(&k, n);
            for i in 0..=20 {
                let t = f64::from(i) / 20.;
                let (i0, f) = funcoes(&k, n, t);
                assert!((f.iter().sum::<f64>() - 1.).abs() < 1e-12);
                // polos nos parâmetros de Greville reproduzem t
                let u: f64 = f.iter().enumerate().map(|(r, x)| x * g[i0 + r]).sum();
                assert!((u - t).abs() < 1e-12, "{n} {t} {u}");
            }
        }
    }

    #[test]
    fn cholesky_resolve() {
        let mut a = vec![vec![4., 2., 0.], vec![2., 5., 1.], vec![0., 1., 3.]];
        // x = (1, 2, 3): b = (8, 15, 11)
        let mut b = vec![8., 15., 11.];
        cholesky(&mut a, &mut b).unwrap();
        for (x, y) in b.iter().zip([1., 2., 3.]) {
            assert!((x - y).abs() < 1e-12);
        }
        assert!(cholesky(&mut [vec![0.]], &mut [1.]).is_none());
    }
}
