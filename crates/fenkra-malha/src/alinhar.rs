// SPDX-License-Identifier: LGPL-2.1-or-later
//! Alinhamento rígido (B158): por pares de pontos escolhidos e por melhor encaixe.
//!
//! Por pares, a rotação sai do maior autovetor da matriz 4x4 dos quatérnios. O melhor encaixe procura,
//! a cada volta, o ponto mais perto na malha alvo e resolve o pequeno giro e deslocamento que leva cada
//! ponto ao plano do triângulo achado. Os pares mais afastados ficam de fora da conta.

use crate::nuvem::autovetores;
use crate::{add, compor, cena, cross, dot, mul, norma, normal_area, sub, unit, Bvh, Erro, Malha, IDENTIDADE, V3};

/// Matriz rígida que leva `de` a `para` com o menor erro quadrático. Precisa de três pares fora de reta.
pub fn por_pontos(de: &[V3], para: &[V3]) -> Result<[f64; 12], Erro> {
    if de.len() != para.len() || de.len() < 3 {
        return Err(Erro::Operacao("o alinhamento precisa de três pares de pontos".into()));
    }
    let k = 1. / de.len() as f64;
    let centro = |p: &[V3]| mul(p.iter().fold([0.; 3], |s, q| add(s, *q)), k);
    let (cd, cp) = (centro(de), centro(para));
    for (p, c, qual) in [(de, cd, "da malha"), (para, cp, "de destino")] {
        let mut m = [[0.; 3]; 3];
        for q in p {
            let d = sub(*q, c);
            (0..9).for_each(|i| m[i / 3][i % 3] += d[i / 3] * d[i % 3]);
        }
        let (l, _) = autovetores(m);
        if l[1] <= 1e-6 * l[2].max(1e-300) {
            return Err(Erro::Operacao(format!("os pontos {qual} estão em linha ou repetidos: escolha três que formem um triângulo")));
        }
    }
    let mut s = [[0.; 3]; 3];
    for (a, b) in de.iter().zip(para) {
        let (a, b) = (sub(*a, cd), sub(*b, cp));
        (0..9).for_each(|i| s[i / 3][i % 3] += a[i / 3] * b[i % 3]);
    }
    let [[xx, xy, xz], [yx, yy, yz], [zx, zy, zz]] = s;
    let n = [
        [xx + yy + zz, yz - zy, zx - xz, xy - yx],
        [yz - zy, xx - yy - zz, xy + yx, zx + xz],
        [zx - xz, xy + yx, yy - xx - zz, yz + zy],
        [xy - yx, zx + xz, yz + zy, zz - xx - yy],
    ];
    let [w, x, y, z] = autovetores(n).1[3];
    let r = [
        [1. - 2. * (y * y + z * z), 2. * (x * y - w * z), 2. * (x * z + w * y)],
        [2. * (x * y + w * z), 1. - 2. * (x * x + z * z), 2. * (y * z - w * x)],
        [2. * (x * z - w * y), 2. * (y * z + w * x), 1. - 2. * (x * x + y * y)],
    ];
    let t = [0, 1, 2].map(|i| cp[i] - dot(r[i], cd));
    Ok([r[0][0], r[0][1], r[0][2], t[0], r[1][0], r[1][1], r[1][2], t[1], r[2][0], r[2][1], r[2][2], t[2]])
}

/// Maior distância entre os pares depois de aplicar a matriz.
pub fn residuo(m: &[f64; 12], de: &[V3], para: &[V3]) -> f64 {
    de.iter().zip(para).map(|(a, b)| norma(sub(cena::aplicar(m, *a), *b))).fold(0., f64::max)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Encaixe {
    /// matriz que leva os pontos móveis ao alvo
    pub m: [f64; 12],
    /// distância quadrática média dos pares usados, em mm
    pub rms: f64,
    pub voltas: usize,
    /// o movimento parou antes do limite de voltas
    pub parou: bool,
}

/// Giro pequeno `w` (vetor de rotação) em volta de `c`, seguido do deslocamento `t`.
fn passo(w: V3, t: V3, c: V3) -> [f64; 12] {
    let ang = norma(w);
    let e = if ang > 0. { mul(w, 1. / ang) } else { [0., 0., 1.] };
    let (s, k) = ang.sin_cos();
    let mut m = [0.; 12];
    for j in 0..3 {
        let mut b = [0.; 3];
        b[j] = 1.;
        let r = add(add(mul(b, k), mul(cross(e, b), s)), mul(e, dot(e, b) * (1. - k)));
        (0..3).for_each(|i| m[i * 4 + j] = r[i]);
    }
    let rc = cena::aplicar(&m, c);
    (0..3).for_each(|i| m[i * 4 + 3] = c[i] - rc[i] + t[i]);
    m
}

/// Resolve `a x = b` por eliminação com pivô. `None` se a matriz é singular.
#[allow(clippy::needless_range_loop)]
pub fn resolver<const N: usize>(mut a: [[f64; N]; N], mut b: [f64; N]) -> Option<[f64; N]> {
    for i in 0..N {
        let p = (i..N).max_by(|x, y| a[*x][i].abs().total_cmp(&a[*y][i].abs()))?;
        a.swap(i, p);
        b.swap(i, p);
        if a[i][i].abs() < 1e-300 {
            return None;
        }
        for j in i + 1..N {
            let f = a[j][i] / a[i][i];
            for k in i..N {
                a[j][k] -= f * a[i][k];
            }
            b[j] -= f * b[i];
        }
    }
    for i in (0..N).rev() {
        let s: f64 = (i + 1..N).map(|k| a[i][k] * b[k]).sum();
        b[i] = (b[i] - s) / a[i][i];
    }
    b.iter().all(|x| x.is_finite()).then_some(b)
}

/// Pontos usados por volta: o bastante para o encaixe, sem pesar em varredura grande.
const AMOSTRA: usize = 4000;
/// Fração dos pares que entra na conta: os mais afastados costumam ser o que uma das peças não tem.
const USADOS: f64 = 0.9;

/// Melhor encaixe de `movel` na malha `alvo`, a partir de onde está.
pub fn melhor_encaixe(movel: &[V3], alvo: &Malha, voltas: usize) -> Result<Encaixe, Erro> {
    if movel.len() < 6 {
        return Err(Erro::Operacao("o melhor encaixe precisa de pelo menos seis pontos".into()));
    }
    if alvo.tris.is_empty() {
        return Err(Erro::Operacao("o alvo do encaixe precisa ter superfície: escolha uma malha ou um sólido".into()));
    }
    let bvh = Bvh::nova(alvo);
    let pts: Vec<V3> = movel.iter().step_by(movel.len().div_ceil(AMOSTRA)).copied().collect();
    let tamanho = alvo.diagonal().max(1e-9);
    let mut m = IDENTIDADE;
    let mut parou = false;
    let mut feitas = 0;
    // pares ordenados pela distância, só os que contam
    let pares = |m: &[f64; 12]| -> Vec<(f64, V3, V3, V3)> {
        let mut v: Vec<(f64, V3, V3, V3)> = pts
            .iter()
            .filter_map(|p| {
                let p = cena::aplicar(m, *p);
                let q = bvh.mais_proximo(p)?;
                let [a, b, c] = alvo.tris[q.triangulo as usize].map(|i| alvo.pos[i as usize]);
                Some((q.distancia, p, q.ponto, unit(normal_area(a, b, c))))
            })
            .collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v.truncate(((v.len() as f64 * USADOS).ceil() as usize).max(6));
        v
    };
    for _ in 0..voltas.max(1) {
        feitas += 1;
        let v = pares(&m);
        let c = mul(v.iter().fold([0.; 3], |s, x| add(s, x.1)), 1. / v.len() as f64);
        let (mut a, mut b) = ([[0.; 6]; 6], [0.; 6]);
        for (_, p, q, n) in &v {
            // o giro entra dividido pelo tamanho, para os seis números terem a mesma escala
            let g = mul(cross(sub(*p, c), *n), 1. / tamanho);
            let l = [g[0], g[1], g[2], n[0], n[1], n[2]];
            let r = dot(sub(*q, *p), *n);
            for i in 0..6 {
                (0..6).for_each(|j| a[i][j] += l[i] * l[j]);
                b[i] += l[i] * r;
            }
        }
        // um resto de peso segura o que a forma não prende, como o giro de um cilindro no próprio eixo
        (0..6).for_each(|i| a[i][i] += 1e-6 * v.len() as f64);
        let Some(x) = resolver(a, b) else { break };
        let mut w = mul([x[0], x[1], x[2]], 1. / tamanho);
        let giro = norma(w);
        if giro > 0.3 {
            w = mul(w, 0.3 / giro);
        }
        let t = [x[3], x[4], x[5]];
        m = compor(&passo(w, t, c), &m);
        if norma(w) * tamanho + norma(t) < 1e-6 * tamanho {
            parou = true;
            break;
        }
    }
    let v = pares(&m);
    let rms = (v.iter().map(|x| x.0 * x.0).sum::<f64>() / v.len() as f64).sqrt();
    Ok(Encaixe { m, rms, voltas: feitas, parou })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::nuvem::Ruido;
    use crate::teste::*;

    fn giro(eixo: V3, graus: f64, t: V3) -> [f64; 12] {
        passo(mul(unit(eixo), graus.to_radians()), t, [0.; 3])
    }

    #[test]
    fn tres_pontos_devolvem_a_matriz_certa() {
        let m = giro([1., 2., 3.], 130., [10., -4., 7.]);
        let de = [[0., 0., 0.], [30., 0., 0.], [0., 20., 5.]];
        let para = de.map(|p| cena::aplicar(&m, p));
        let r = por_pontos(&de, &para).unwrap();
        for i in 0..12 {
            assert!((r[i] - m[i]).abs() < 1e-9, "{i}: {r:?} {m:?}");
        }
        assert!(residuo(&r, &de, &para) < 1e-9);
        let reta = [[0., 0., 0.], [1., 0., 0.], [2., 0., 0.]];
        assert!(por_pontos(&reta, &reta).unwrap_err().to_string().contains("em linha"));
        assert!(por_pontos(&de[..2], &para[..2]).is_err());
    }

    /// Pontos na superfície de uma caixa 40 x 30 x 20, fora de lugar e com ruído de até 0,02 mm.
    #[test]
    fn melhor_encaixe_traz_a_caixa_de_volta() {
        let alvo = caixa([40., 30., 20.]);
        let mut r = Ruido::novo(11);
        let mut pts = vec![];
        for i in 0..3000 {
            let u = |r: &mut Ruido| (r.proximo() + 1.) / 2.;
            let mut p = [40. * u(&mut r), 30. * u(&mut r), 20. * u(&mut r)];
            let e = i % 3;
            p[e] = if i % 2 == 0 { 0. } else { [40., 30., 20.][e] } + 0.02 * r.proximo();
            pts.push(p);
        }
        let fora = giro([1., -1., 2.], 6., [1.5, -1., 0.8]);
        let movel: Vec<V3> = pts.iter().map(|p| cena::aplicar(&fora, *p)).collect();
        let e = melhor_encaixe(&movel, &alvo, 80).unwrap();
        assert!(e.parou, "{e:?}");
        assert!(e.rms < 0.02, "{e:?}");
        for (p, q) in movel.iter().zip(&pts).step_by(50) {
            assert!(norma(sub(cena::aplicar(&e.m, *p), *q)) < 0.01, "{e:?}");
        }
        assert!(cena::e_rigida(&e.m));
        assert!(melhor_encaixe(&movel, &Malha::default(), 10).unwrap_err().to_string().contains("superfície"));
    }
}
