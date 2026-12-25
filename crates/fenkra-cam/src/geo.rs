// SPDX-License-Identifier: LGPL-2.1-or-later
//! Geometria plana do CAM: regiões, deslocamento (Clipper2), corrente de arestas e arcos.
//!
//! Uma região é uma lista de laços: externos no sentido anti-horário e furos no horário, que é como o
//! Clipper2 devolve. O deslocamento usa junta redonda: em canto vivo externo a ferramenta contorna o
//! vértice num arco do próprio raio, sem se afastar da peça.

use clipper2_rust as c2;

pub type P2 = [f64; 2];
pub type P3 = [f64; 3];
pub type Laco = Vec<P2>;
pub type Regiao = Vec<Laco>;

/// Casas decimais da grade inteira do Clipper2 (0,00001 mm).
const CASAS: i32 = 5;
/// Flecha das cordas nos arcos que o deslocamento cria (mm).
pub const FLECHA: f64 = 0.001;

fn para(r: &[Laco]) -> c2::PathsD {
    r.iter().map(|l| l.iter().map(|p| c2::PointD::new(p[0], p[1])).collect()).collect()
}

fn de(r: c2::PathsD) -> Regiao {
    r.iter().map(|l| l.iter().map(|p| [p.x, p.y]).collect::<Laco>()).filter(|l| l.len() >= 3).collect()
}

/// Deslocamento da região: positivo engorda, negativo encolhe.
pub fn deslocar(r: &[Laco], d: f64) -> Regiao {
    if r.is_empty() || d.abs() < 1e-9 {
        return r.to_vec();
    }
    de(c2::inflate_paths_d(&para(r), d, c2::JoinType::Round, c2::EndType::Polygon, 2., CASAS, FLECHA))
}

/// Área varrida por um disco de raio `r` ao longo de linhas abertas.
pub fn varrer(linhas: &[Vec<P2>], r: f64) -> Regiao {
    if linhas.is_empty() || r <= 1e-6 {
        return vec![];
    }
    // o disco parado (furo) não tem comprimento: vira um traço mínimo
    let l: Vec<Vec<P2>> = linhas.iter().filter(|l| !l.is_empty()).map(|l| if comprimento(l) < 1e-4 { vec![l[0], [l[0][0] + 1e-4, l[0][1]]] } else { l.clone() }).collect();
    de(c2::inflate_paths_d(&para(&l), r, c2::JoinType::Round, c2::EndType::Round, 2., CASAS, FLECHA))
}

pub fn unir(a: &[Laco], b: &[Laco]) -> Regiao {
    de(c2::union_d(&para(a), &para(b), c2::FillRule::NonZero, CASAS))
}

/// Junta laços soltos numa região limpa, pela regra par-ímpar: laço dentro de laço vira furo.
pub fn normalizar(r: &[Laco]) -> Regiao {
    de(c2::union_subjects_d(&para(r), c2::FillRule::EvenOdd, CASAS))
}

/// Soma polígonos que se sobrepõem (todos no anti-horário).
pub fn somar(r: &[Laco]) -> Regiao {
    de(c2::union_subjects_d(&para(r), c2::FillRule::NonZero, CASAS))
}

pub fn intersectar(a: &[Laco], b: &[Laco]) -> Regiao {
    if a.is_empty() || b.is_empty() {
        return vec![];
    }
    de(c2::intersect_d(&para(a), &para(b), c2::FillRule::NonZero, CASAS))
}

pub fn subtrair(a: &[Laco], b: &[Laco]) -> Regiao {
    if a.is_empty() || b.is_empty() {
        return a.to_vec();
    }
    de(c2::difference_d(&para(a), &para(b), c2::FillRule::NonZero, CASAS))
}

/// Área com sinal: anti-horário positivo.
pub fn area_laco(l: &[P2]) -> f64 {
    (0..l.len()).map(|i| { let (a, b) = (l[i], l[(i + 1) % l.len()]); a[0] * b[1] - b[0] * a[1] }).sum::<f64>() * 0.5
}

/// Área líquida (os furos descontam).
pub fn area(r: &[Laco]) -> f64 {
    r.iter().map(|l| area_laco(l)).sum()
}

pub fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

pub fn comprimento(l: &[P2]) -> f64 {
    l.windows(2).map(|w| dist(w[0], w[1])).sum()
}

pub fn perimetro(l: &[P2]) -> f64 {
    comprimento(l) + if l.len() > 1 { dist(l[l.len() - 1], l[0]) } else { 0. }
}

pub fn dentro_do_laco(l: &[P2], p: P2) -> bool {
    let mut d = false;
    let mut j = l.len().wrapping_sub(1);
    for i in 0..l.len() {
        let (a, b) = (l[i], l[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            d = !d;
        }
        j = i;
    }
    d
}

pub fn dentro(r: &[Laco], p: P2) -> bool {
    r.iter().filter(|l| dentro_do_laco(l, p)).count() % 2 == 1
}

/// Caixa (mínimo, máximo).
pub fn caixa(r: &[Laco]) -> Option<(P2, P2)> {
    let mut it = r.iter().flatten();
    let p = *it.next()?;
    Some(it.fold((p, p), |(a, b), q| ([a[0].min(q[0]), a[1].min(q[1])], [b[0].max(q[0]), b[1].max(q[1])])))
}

/// Partes ligadas: cada laço externo com os furos que caem dentro dele.
pub fn partes(r: &[Laco]) -> Vec<Regiao> {
    let mut ext: Vec<Regiao> = r.iter().filter(|l| area_laco(l) > 0.).map(|l| vec![l.clone()]).collect();
    ext.sort_by(|a, b| area_laco(&a[0]).total_cmp(&area_laco(&b[0])));
    for f in r.iter().filter(|l| area_laco(l) < 0.) {
        // o menor externo que contém o furo
        if let Some(e) = ext.iter_mut().find(|e| dentro_do_laco(&e[0], f[0])) {
            e.push(f.clone());
        }
    }
    ext
}

/// O ponto mais longe das bordas e essa distância (por encolhimentos sucessivos).
pub fn centro_mais_fundo(r: &[Laco]) -> Option<(P2, f64)> {
    let (a, b) = caixa(r)?;
    let (mut lo, mut hi) = (0., 0.5 * (b[0] - a[0]).min(b[1] - a[1]) + 1e-3);
    let mut resta = r.to_vec();
    for _ in 0..18 {
        let m = 0.5 * (lo + hi);
        let e = deslocar(r, -m);
        if e.is_empty() {
            hi = m;
        } else {
            lo = m;
            resta = e;
        }
    }
    let l = resta.first()?;
    let n = l.len() as f64;
    let c = l.iter().fold([0., 0.], |s, p| [s[0] + p[0] / n, s[1] + p[1] / n]);
    // região comprida: a média pode cair fora do que restou, e o vértice nunca cai
    Some((if dentro(&resta, c) { c } else { l[0] }, lo))
}

/// O segmento fica dentro da região (com folga `tol` para a borda)?
pub fn segmento_dentro(r: &[Laco], a: P2, b: P2, tol: f64) -> bool {
    let folgada = deslocar(r, tol);
    if !dentro(&folgada, a) || !dentro(&folgada, b) {
        return false;
    }
    let cruza = |p: P2, q: P2| {
        let o = |a: P2, b: P2, c: P2| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        o(a, b, p) * o(a, b, q) < 0. && o(p, q, a) * o(p, q, b) < 0.
    };
    !folgada.iter().any(|l| (0..l.len()).any(|i| cruza(l[i], l[(i + 1) % l.len()])))
}

/// Junta polilinhas pelas pontas em laços fechados. `Err` traz a ponta solta.
pub fn encadear(mut trechos: Vec<Vec<P2>>, tol: f64) -> Result<Vec<Laco>, P2> {
    let mut lacos = vec![];
    trechos.retain(|t| t.len() >= 2);
    while let Some(mut l) = trechos.pop() {
        while dist(l[0], l[l.len() - 1]) > tol || l.len() < 3 {
            let fim = l[l.len() - 1];
            let achado = trechos.iter().enumerate().find_map(|(i, t)| {
                if dist(t[0], fim) <= tol {
                    Some((i, false))
                } else if dist(t[t.len() - 1], fim) <= tol {
                    Some((i, true))
                } else {
                    None
                }
            });
            let Some((i, vira)) = achado else { return Err(fim) };
            let mut t = trechos.swap_remove(i);
            if vira {
                t.reverse();
            }
            l.extend(t.into_iter().skip(1));
        }
        l.pop();
        lacos.push(l);
    }
    Ok(lacos)
}

/// Gira o laço para começar no ponto `s` (distância ao longo dele a partir do primeiro vértice).
pub fn comecar_em(l: &[P2], mut s: f64) -> Laco {
    let per = perimetro(l);
    if per <= 0. {
        return l.to_vec();
    }
    s = s.rem_euclid(per);
    for i in 0..l.len() {
        let (a, b) = (l[i], l[(i + 1) % l.len()]);
        let d = dist(a, b);
        if s <= d {
            let t = if d > 0. { s / d } else { 0. };
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            let mut out = vec![p];
            for k in 1..=l.len() {
                out.push(l[(i + k) % l.len()]);
            }
            out.dedup_by(|x, y| dist(*x, *y) < 1e-6);
            while out.len() > 1 && dist(out[0], out[out.len() - 1]) < 1e-6 {
                out.pop();
            }
            return out;
        }
        s -= d;
    }
    l.to_vec()
}

/// Distância, ao longo do laço, do vértice mais perto de `p`.
pub fn vertice_perto(l: &[P2], p: P2) -> f64 {
    let mut s = 0.;
    let mut melhor = (f64::MAX, 0.);
    for i in 0..l.len() {
        let d = dist(l[i], p);
        if d < melhor.0 {
            melhor = (d, s);
        }
        s += dist(l[i], l[(i + 1) % l.len()]);
    }
    melhor.1
}

/// Distância, ao longo do laço, do meio do trecho mais comprido: entrada longe dos cantos.
pub fn meio_do_maior(l: &[P2]) -> f64 {
    let (mut s, mut melhor) = (0., (0., 0.));
    for i in 0..l.len() {
        let d = dist(l[i], l[(i + 1) % l.len()]);
        if d > melhor.0 + 1e-9 {
            melhor = (d, s + 0.5 * d);
        }
        s += d;
    }
    melhor.1
}

/// Pedaço de um caminho plano: reta até o ponto ou arco até o ponto.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trecho {
    Reta(P2),
    Arco { fim: P2, centro: P2, horario: bool },
}

fn circulo(a: P2, b: P2, c: P2) -> Option<(P2, f64)> {
    let (bx, by, cx, cy) = (b[0] - a[0], b[1] - a[1], c[0] - a[0], c[1] - a[1]);
    let d = 2. * (bx * cy - by * cx);
    if d.abs() < 1e-9 {
        return None;
    }
    let (b2, c2) = (bx * bx + by * by, cx * cx + cy * cy);
    let u = [(cy * b2 - by * c2) / d, (bx * c2 - cx * b2) / d];
    Some(([a[0] + u[0], a[1] + u[1]], u[0].hypot(u[1])))
}

/// Troca corridas de cordas por arcos. Os pontos já estão no arco (as cordas vieram dele), então o
/// arco fica mais perto da curva exata do que a polilinha. `tol` é o desvio aceito dos pontos.
pub fn com_arcos(l: &[P2], tol: f64) -> Vec<Trecho> {
    const MAX_VARRIDO: f64 = 2.8;
    let mut out = vec![];
    let mut i = 0;
    while i + 1 < l.len() {
        let mut melhor: Option<(usize, P2, bool)> = None;
        let mut j = i + 3;
        while j < l.len() {
            let Some((c, r)) = circulo(l[i], l[(i + j) / 2], l[j]) else { break };
            if r > 5000. {
                break;
            }
            let mut varrido = 0.;
            let mut ok = true;
            let mut sinal = 0.;
            for k in i..j {
                let (p, q) = (l[k], l[k + 1]);
                let (u, v) = ([p[0] - c[0], p[1] - c[1]], [q[0] - c[0], q[1] - c[1]]);
                let ang = (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]);
                // a corda precisa ser curta: quina reta de um polígono não é arco
                let flecha = r * (1. - (ang * 0.5).cos());
                if (v[0].hypot(v[1]) - r).abs() > tol || flecha > 4. * tol || ang * sinal < 0. {
                    ok = false;
                    break;
                }
                sinal = ang.signum();
                varrido += ang;
            }
            if !ok || varrido.abs() > MAX_VARRIDO {
                break;
            }
            melhor = Some((j, c, varrido < 0.));
            j += 1;
        }
        match melhor {
            // arco curtíssimo arredondado para o mesmo ponto viraria uma volta completa na máquina
            Some((j, c, h)) if dist(l[i], l[j]) > 0.05 => {
                out.push(Trecho::Arco { fim: l[j], centro: c, horario: h });
                i = j;
            }
            _ => {
                out.push(Trecho::Reta(l[i + 1]));
                i += 1;
            }
        }
    }
    out
}

/// Pontos de um arco de `a` até `b`, com flecha até `flecha` (sem o ponto inicial).
pub fn pontos_do_arco(a: P2, b: P2, c: P2, horario: bool, flecha: f64) -> Vec<P2> {
    let r = dist(a, c);
    let (t0, mut t1) = ((a[1] - c[1]).atan2(a[0] - c[0]), (b[1] - c[1]).atan2(b[0] - c[0]));
    let volta = std::f64::consts::TAU;
    if horario {
        while t1 >= t0 - 1e-9 {
            t1 -= volta;
        }
    } else {
        while t1 <= t0 + 1e-9 {
            t1 += volta;
        }
    }
    let passo = 2. * (1. - (flecha / r.max(1e-9)).min(0.5)).acos();
    let n = (((t1 - t0).abs() / passo).ceil() as usize).max(1);
    (1..=n).map(|k| if k == n { b } else { let t = t0 + (t1 - t0) * k as f64 / n as f64; [c[0] + r * t.cos(), c[1] + r * t.sin()] }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn quadrado(a: f64) -> Laco {
        vec![[0., 0.], [a, 0.], [a, a], [0., a]]
    }
    fn circ(r: f64, n: usize) -> Laco {
        (0..n).map(|k| { let t = 2. * PI * k as f64 / n as f64; [r * t.cos(), r * t.sin()] }).collect()
    }

    #[test]
    fn quadrado_deslocado_confere_com_a_conta() {
        // fora: 20·20 + 4·20·3 + π·3² = 400 + 240 + 28,2743; dentro: 14·14
        let f = deslocar(&[quadrado(20.)], 3.);
        assert!((area(&f) - (640. + 9. * PI)).abs() < 0.02, "{}", area(&f));
        assert!((area(&deslocar(&[quadrado(20.)], -3.)) - 196.).abs() < 1e-3);
        assert!(deslocar(&[quadrado(20.)], -10.5).is_empty());
    }

    #[test]
    fn circulo_vira_poucos_arcos_exatos() {
        let mut l = circ(10., 400);
        l.push(l[0]);
        let t = com_arcos(&l, 0.002);
        assert!(t.len() <= 4, "{}", t.len());
        for x in t {
            let Trecho::Arco { centro, horario, .. } = x else { panic!("reta no círculo") };
            assert!(centro[0].hypot(centro[1]) < 1e-6 && !horario);
        }
    }

    #[test]
    fn quadrado_nao_vira_arco() {
        let mut l = quadrado(10.);
        l.push(l[0]);
        assert_eq!(com_arcos(&l, 0.002).len(), 4);
    }

    #[test]
    fn segmento_que_atravessa_a_ilha_nao_vale() {
        let r = normalizar(&[quadrado(20.), vec![[8., 8.], [12., 8.], [12., 12.], [8., 12.]]]);
        assert_eq!(r.len(), 2);
        assert!(!segmento_dentro(&r, [2., 10.], [18., 10.], 1e-3));
        assert!(segmento_dentro(&r, [2., 2.], [18., 2.], 1e-3));
    }

    #[test]
    fn corrente_aberta_diz_onde_parou() {
        assert!(encadear(vec![vec![[0., 0.], [1., 0.]], vec![[1., 0.], [1., 1.]]], 1e-6).is_err());
        let ok = encadear(vec![vec![[0., 0.], [1., 0.]], vec![[1., 1.], [1., 0.]], vec![[1., 1.], [0., 0.]]], 1e-6).unwrap();
        assert_eq!((ok.len(), ok[0].len()), (1, 3));
    }

    #[test]
    fn arco_horario_e_anti_horario() {
        // de (1,0) a (0,1): anti-horário é um quarto; horário, três quartos
        let a = comprimento(&[vec![[1., 0.]], pontos_do_arco([1., 0.], [0., 1.], [0., 0.], false, 1e-4)].concat());
        let h = comprimento(&[vec![[1., 0.]], pontos_do_arco([1., 0.], [0., 1.], [0., 0.], true, 1e-4)].concat());
        assert!((a - PI / 2.).abs() < 1e-3 && (h - 1.5 * PI).abs() < 1e-3);
    }
}
