// SPDX-License-Identifier: LGPL-2.1-or-later
//! Perfil externo da peça no plano do torno: pontos `[z, r]`, com z = 0 na ponta livre da peça e negativo
//! para a castanha.
//!
//! O perfil é o maior raio da malha em cada z. Numa peça de revolução os vértices estão na superfície
//! exata, então cilindros, cones e faces saem sem erro; curvas ficam dentro do desvio da malha.

use crate::geo::{self, Laco, Regiao, P2, P3};

/// Pontos mais próximos que isto em z são o mesmo degrau (mm).
const MESMO_Z: f64 = 1e-4;
/// Quanto as regiões descem abaixo do eixo: nenhuma ferramenta chega lá (mm).
pub const PISO: f64 = -50.;

#[derive(Clone, Debug, PartialEq)]
pub struct PecaTorno {
    /// perfil externo com z crescente; degrau = dois pontos no mesmo z
    pub externo: Vec<P2>,
    pub comprimento: f64,
    pub raio: f64,
    /// volume do sólido redondo que envolve a peça (mm³)
    pub envolvente: f64,
    /// volume da peça (mm³)
    pub volume: f64,
}

/// Lê o perfil da malha já nos eixos do torno (z ao longo do eixo, ponta livre no maior z). Devolve
/// também quanto a malha foi deslocada para a ponta livre ficar em z = 0.
pub fn da_malha(tris: &[[P3; 3]]) -> Option<(PecaTorno, f64)> {
    if tris.iter().flatten().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    let frente = tris.iter().flatten().map(|p| p[2]).fold(f64::MIN, f64::max);
    let mut zs: Vec<f64> = tris.iter().flatten().map(|p| p[2] - frente).collect();
    zs.sort_by(f64::total_cmp);
    zs.dedup_by(|a, b| *a - *b < MESMO_Z);
    if zs.len() < 2 {
        return None;
    }
    // z mais perto na lista
    let nivel = |z: f64| {
        let i = zs.partition_point(|v| *v < z);
        if i == 0 { 0 } else if i == zs.len() || z - zs[i - 1] <= zs[i] - z { i - 1 } else { i }
    };
    // maior raio nas duas pontas de cada intervalo, por dentro dele
    let mut faixa = vec![[0.0_f64; 2]; zs.len() - 1];
    for t in tris {
        for k in 0..3 {
            let (mut a, mut b) = (t[k], t[(k + 1) % 3]);
            if a[2] > b[2] {
                std::mem::swap(&mut a, &mut b);
            }
            let (ia, ib) = (nivel(a[2] - frente), nivel(b[2] - frente));
            if ia == ib {
                continue;
            }
            let (ra, rb) = (a[0].hypot(a[1]), b[0].hypot(b[1]));
            let em = |i: usize| ra + (rb - ra) * ((zs[i] - zs[ia]) / (zs[ib] - zs[ia]));
            for (i, f) in faixa.iter_mut().enumerate().take(ib).skip(ia) {
                f[0] = f[0].max(em(i));
                f[1] = f[1].max(em(i + 1));
            }
        }
    }
    let bruto: Vec<P2> = faixa.iter().enumerate().flat_map(|(i, f)| [[zs[i], f[0]], [zs[i + 1], f[1]]]).collect();
    let externo = limpar(&bruto);
    let cone = |a: P2, b: P2| std::f64::consts::PI / 3. * (b[0] - a[0]) * (a[1] * a[1] + a[1] * b[1] + b[1] * b[1]);
    let volume: f64 = tris.iter().map(|[a, b, c]| (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.).sum();
    let p = PecaTorno {
        comprimento: -zs[0],
        raio: externo.iter().map(|p| p[1]).fold(0., f64::max),
        envolvente: externo.windows(2).map(|w| cone(w[0], w[1])).sum(),
        volume: volume.abs(),
        externo,
    };
    (p.raio > 1e-6).then_some((p, frente))
}

/// Tira pontos repetidos e os que estão no meio de uma reta.
fn limpar(l: &[P2]) -> Vec<P2> {
    let mut v: Vec<P2> = vec![];
    for p in l {
        if v.last().is_some_and(|q| geo::dist(*q, *p) < 2. * MESMO_Z) {
            continue;
        }
        while v.len() > 1 {
            let (a, b) = (v[v.len() - 2], v[v.len() - 1]);
            let d = geo::dist(a, *p);
            let fora = ((p[0] - a[0]) * (b[1] - a[1]) - (p[1] - a[1]) * (b[0] - a[0])).abs() / d.max(1e-12);
            // na mesma direção: um degrau que volta não some
            let segue = (p[0] - b[0]) * (b[0] - a[0]) + (p[1] - b[1]) * (b[1] - a[1]) >= 0.;
            if fora < 2. * MESMO_Z && segue {
                v.pop();
            } else {
                break;
            }
        }
        v.push(*p);
    }
    v
}

/// Maior raio do perfil entre `a` e `b` (z), sem contar o que só encosta nas pontas.
pub fn maior_raio(l: &[P2], a: f64, b: f64) -> f64 {
    let (a, b) = (a.min(b) + 1e-6, a.max(b) - 1e-6);
    l.windows(2).filter(|w| w[1][0] > a && w[0][0] < b && w[1][0] > w[0][0]).flat_map(|w| {
        let em = |z: f64| w[0][1] + (w[1][1] - w[0][1]) * ((z - w[0][0]) / (w[1][0] - w[0][0])).clamp(0., 1.);
        [em(a), em(b)]
    }).fold(0., f64::max)
}

/// Menor raio do perfil entre `a` e `b` (z).
pub fn menor_raio(l: &[P2], a: f64, b: f64) -> f64 {
    let (a, b) = (a.min(b) + 1e-6, a.max(b) - 1e-6);
    l.windows(2).filter(|w| w[1][0] > a && w[0][0] < b && w[1][0] > w[0][0]).flat_map(|w| {
        let em = |z: f64| w[0][1] + (w[1][1] - w[0][1]) * ((z - w[0][0]) / (w[1][0] - w[0][0])).clamp(0., 1.);
        [em(a), em(b)]
    }).fold(f64::MAX, f64::min)
}

/// Região debaixo do perfil. Atrás de `limite` (z) fica uma parede de raio `muro`: ali é a barra presa,
/// onde a ferramenta não entra. O último raio da peça se estende até o limite.
pub fn regiao(l: &[P2], limite: f64, muro: f64) -> Regiao {
    let mut p: Vec<P2> = vec![];
    let ultimo = l.first().map_or(0., |p| p[1]);
    if l.first().is_some_and(|p| p[0] > limite) {
        p.push([limite, ultimo]);
        p.extend(l.iter().copied());
    } else {
        // a castanha segura a própria peça: o perfil começa no limite
        for w in l.windows(2) {
            if w[1][0] <= limite {
                continue;
            }
            if w[0][0] < limite && w[1][0] > w[0][0] {
                p.push([limite, w[0][1] + (w[1][1] - w[0][1]) * (limite - w[0][0]) / (w[1][0] - w[0][0])]);
            } else if p.is_empty() {
                p.push(w[0]);
            }
            p.push(w[1]);
        }
    }
    let frente = p.last().map_or(0., |p| p[0]);
    let tras = limite - 100.;
    p.insert(0, [limite, muro]);
    p.insert(0, [tras, muro]);
    p.insert(0, [tras, PISO]);
    p.push([frente, PISO]);
    geo::somar(&[anti_horario(p)])
}

fn anti_horario(mut l: Laco) -> Laco {
    if geo::area_laco(&l) < 0. {
        l.reverse();
    }
    l
}

/// Soma à região o que fica na sombra da ferramenta: andando para a castanha, ela só desce `angulo`
/// graus, e o que passa disso atrás de um ressalto é inalcançável.
pub fn com_sombra(r: &[Laco], angulo: f64) -> Regiao {
    let t = angulo.clamp(1., 89.).to_radians().tan();
    // atrás da região não há peça nem barra: a sombra acaba ali, e a parede do fundo não faz sombra
    let fundo = r.iter().flatten().map(|p| p[0]).fold(f64::MAX, f64::min);
    let mut v: Vec<Laco> = r.to_vec();
    for l in r {
        for i in 0..l.len() {
            let (a, p, b) = (l[(i + l.len() - 1) % l.len()], l[i], l[(i + 1) % l.len()]);
            // só vértice de cima de um trecho que desce para a castanha mais do que a ferramenta alcança
            let desce = |q: P2| q[0] <= p[0] + 1e-9 && q[1] < p[1] - (p[0] - q[0]) * t - 1e-6;
            if p[1] > PISO + 1. && p[0] > fundo + 1e-6 && (desce(a) || desce(b)) {
                let ponta = p[0] - (p[1] - PISO) / t;
                let mut sombra = vec![p];
                if ponta < fundo {
                    sombra.extend([[fundo, p[1] - (p[0] - fundo) * t], [fundo, PISO]]);
                } else {
                    sombra.push([ponta, PISO]);
                }
                sombra.push([p[0], PISO]);
                v.push(anti_horario(sombra));
            }
        }
    }
    geo::somar(&v)
}

/// Trechos em que a horizontal na altura `r` passa fora da região, entre `de` e `ate`, do maior z para o
/// menor.
pub fn livres(reg: &[Laco], r: f64, de: f64, ate: f64) -> Vec<[f64; 2]> {
    // um fio acima: borda horizontal exatamente nesta altura conta como livre
    let y = r + 1e-5;
    let mut x: Vec<f64> = reg.iter().flat_map(|l| (0..l.len()).map(move |i| (l[i], l[(i + 1) % l.len()]))).filter(|(a, b)| (a[1] > y) != (b[1] > y)).map(|(a, b)| a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1])).collect();
    x.sort_by(|a, b| b.total_cmp(a));
    let mut out = vec![];
    let mut fora_desde = Some(de);
    for z in x {
        match fora_desde.take() {
            Some(d) => {
                if d.min(de) - z.max(ate) > 1e-6 {
                    out.push([d.min(de), z.max(ate)]);
                }
            }
            None => fora_desde = Some(z),
        }
    }
    if let Some(d) = fora_desde.filter(|d| d.min(de) - ate > 1e-6) {
        out.push([d.min(de), ate]);
    }
    out
}

/// Borda de cima da região, da ponta livre para a castanha: começa na parede da frente na altura `r0` e
/// termina quando passa de `r_fim`.
pub fn borda(reg: &[Laco], r0: f64, r_fim: f64) -> Vec<P2> {
    let Some(l) = reg.iter().max_by(|a, b| geo::area_laco(a).total_cmp(&geo::area_laco(b))) else { return vec![] };
    let n = l.len();
    // no sentido anti-horário a parede da frente sobe
    let mut ini: Option<(usize, P2)> = None;
    for i in 0..n {
        let (a, b) = (l[i], l[(i + 1) % n]);
        if a[1] <= r0 && b[1] > r0 {
            let p = [a[0] + (b[0] - a[0]) * (r0 - a[1]) / (b[1] - a[1]), r0];
            if ini.is_none_or(|(_, q)| p[0] > q[0]) {
                ini = Some((i, p));
            }
        }
    }
    let Some((i, p)) = ini else { return vec![] };
    let mut v = vec![p];
    for k in 1..=n {
        let (a, b) = (v[v.len() - 1], l[(i + k) % n]);
        if b[1] > r_fim {
            if b[1] > a[1] {
                let t = (r_fim - a[1]) / (b[1] - a[1]);
                v.push([a[0] + (b[0] - a[0]) * t, r_fim]);
            }
            return v;
        }
        if b[1] < PISO + 1. {
            return v;
        }
        if geo::dist(a, b) > 1e-6 {
            v.push(b);
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eixo com ressalto: Ø20 de 0 a −30 e Ø40 de −30 a −50.
    fn eixo() -> Vec<P2> {
        vec![[-50., 20.], [-30., 20.], [-30., 10.], [0., 10.]]
    }

    #[test]
    fn malha_de_revolucao_da_o_perfil_exato() {
        let tris = super::super::revolver(&[[-50., 0.], [-50., 20.], [-30., 20.], [-30., 10.], [0., 10.], [0., 0.]], 48);
        // deslocada em z: a ponta livre volta para zero
        let tris: Vec<[P3; 3]> = tris.iter().map(|t| t.map(|p| [p[0], p[1], p[2] + 7.])).collect();
        let (p, desl) = da_malha(&tris).unwrap();
        assert_eq!(desl, 7.);
        assert_eq!(p.externo.len(), 4, "{:?}", p.externo);
        for (a, b) in p.externo.iter().zip(eixo()) {
            assert!(geo::dist(*a, b) < 1e-9, "{a:?} {b:?}");
        }
        // π·20²·20 + π·10²·30 = 34557,5
        assert!((p.envolvente - std::f64::consts::PI * (400. * 20. + 100. * 30.)).abs() < 1e-6);
        assert!(p.volume < p.envolvente && p.volume > 0.99 * p.envolvente, "malha por dentro do círculo");
    }

    #[test]
    fn raio_na_faixa_ignora_quem_so_encosta() {
        assert_eq!(maior_raio(&eixo(), -30., 0.), 10.);
        assert_eq!(maior_raio(&eixo(), -31., 0.), 20.);
        assert_eq!(menor_raio(&eixo(), -31., 0.), 10.);
    }

    #[test]
    fn horizontal_para_no_ressalto() {
        let r = regiao(&eixo(), -52., 30.);
        // a 15 de raio: livre da frente até o ressalto em −30
        let l = livres(&r, 15., 2., -60.);
        assert_eq!(l.len(), 1, "{l:?}");
        assert!((l[0][0] - 2.).abs() < 1e-9 && (l[0][1] + 30.).abs() < 1e-4);
        // rente ao cilindro de 10 também é livre
        assert_eq!(livres(&r, 10., 2., -60.).len(), 1);
        assert!(livres(&r, 5., 0., -60.).is_empty());
    }

    #[test]
    fn sombra_enche_atras_do_colar() {
        // colar Ø40 na frente e pescoço Ø20 atrás: com 45°, a sombra vai do topo do colar (−10; 20) até o
        // pescoço em −20
        let l = vec![[-60., 10.], [-10., 10.], [-10., 20.], [0., 20.]];
        let r = regiao(&l, -62., 30.);
        let s = com_sombra(&r, 45.);
        let x = livres(&s, 15., 2., -61.);
        // o primeiro trecho é o ar na frente do colar
        assert_eq!(x.len(), 2, "{x:?}");
        assert!((x[1][0] + 15.).abs() < 1e-3 && (x[1][1] + 61.).abs() < 1e-3, "{x:?}");
        assert!((geo::area(&s) - geo::area(&r) - 50.).abs() < 1e-2, "triângulo 10 × 10 / 2");
    }

    #[test]
    fn borda_vai_da_frente_para_a_castanha() {
        let b = borda(&regiao(&eixo(), -52., 30.), 5., 25.);
        assert_eq!(b.first(), Some(&[0., 5.]));
        assert!(b.last().is_some_and(|p| (p[1] - 25.).abs() < 1e-9 && (p[0] + 52.).abs() < 1e-4), "{b:?}");
        assert!(b.windows(2).all(|w| w[1][0] <= w[0][0] + 1e-9), "{b:?}");
    }
}
