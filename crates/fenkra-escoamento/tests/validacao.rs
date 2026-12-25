// SPDX-License-Identifier: LGPL-2.1-or-later
//! Conferência contra soluções conhecidas. Os erros medidos estão na tabela do ADR 0120; as tolerâncias
//! daqui são as declaradas lá. As fontes estão em `docs/arquitetura/procedencia.md`.

use fenkra_escoamento::nucleo::{Boca, Lado, Nucleo};
use fenkra_escoamento::*;
use std::f64::consts::PI;
use std::time::Duration;

/// Fluido de conta fácil: 1000 kg/m³ e 1 Pa·s.
const MEL: Fluido = Fluido { densidade: 1000., viscosidade: 1. };

fn pedido(dominio: Dominio, fluido: Fluido, velocidade: f64) -> Pedido {
    Pedido { dominio, fluido, velocidade, so_desenho: false, tempo_max: Duration::from_secs(300) }
}

/// Bloco `caixa` ao longo de X com um furo passante de contorno `furo` (y, z), anti-horário.
fn bloco_furado(caixa: V3, furo: &[[f64; 2]]) -> Superficie {
    let n = furo.len();
    let mut s = Superficie::default();
    // o contorno de fora tem os mesmos pontos, levados à borda da caixa a partir do centro do furo
    let c = [caixa[1] / 2., caixa[2] / 2.];
    let fora: Vec<[f64; 2]> = furo.iter().map(|p| { let d = [p[0] - c[0], p[1] - c[1]]; let k = (c[0] / d[0].abs().max(1e-12)).min(c[1] / d[1].abs().max(1e-12)); [c[0] + d[0] * k, c[1] + d[1] * k] }).collect();
    for x in [0., caixa[0]] {
        s.pos.extend(furo.iter().map(|p| [x, p[0], p[1]]));
        s.pos.extend(fora.iter().map(|p| [x, p[0], p[1]]));
    }
    let i = |x: usize, anel: usize, k: usize| (x * 2 * n + anel * n + k % n) as u32;
    for k in 0..n {
        let mut quad = |a: u32, b: u32, c: u32, d: u32| s.tri.extend([[a, b, c], [a, c, d]]);
        quad(i(0, 1, k), i(0, 1, k + 1), i(1, 1, k + 1), i(1, 1, k)); // fora
        quad(i(0, 0, k), i(1, 0, k), i(1, 0, k + 1), i(0, 0, k + 1)); // furo
        quad(i(0, 0, k), i(0, 0, k + 1), i(0, 1, k + 1), i(0, 1, k)); // ponta x = 0
        quad(i(1, 0, k), i(1, 1, k), i(1, 1, k + 1), i(1, 0, k + 1)); // ponta x = fim
    }
    // os cantos da caixa ficam cortados entre dois pontos: não importa, o duto é o furo
    s
}

fn circulo(c: f64, r: f64, n: usize) -> Vec<[f64; 2]> {
    (0..n).map(|k| { let a = 2. * PI * (k as f64 + 0.5) / n as f64; [c + r * a.cos(), c + r * a.sin()] }).collect()
}

fn esfera(r: f64) -> Superficie {
    let (m, n) = (48, 96);
    let mut s = Superficie::default();
    for i in 0..=m {
        for j in 0..n {
            let (a, b) = (PI * i as f64 / m as f64, 2. * PI * j as f64 / n as f64);
            s.pos.push([r * a.sin() * b.cos(), r * a.sin() * b.sin(), r * a.cos()]);
        }
    }
    let k = |i: usize, j: usize| (i * n + j % n) as u32;
    for i in 0..m {
        for j in 0..n {
            s.tri.extend([[k(i, j), k(i + 1, j), k(i + 1, j + 1)], [k(i, j), k(i + 1, j + 1), k(i, j + 1)]]);
        }
    }
    s
}

/// Entre placas, u(y) = 6·U·y(1 − y) e dp/dx = 12 μ U / h². Duas dimensões (uma célula em Z).
#[test]
fn entre_placas() {
    let (nx, ny) = (120, 20);
    let (u, nu) = (0.03, 0.02);
    let perfil: Vec<f32> = (0..ny).map(|j| { let y = (j as f64 + 0.5) / ny as f64; (6. * u * y * (1. - y)) as f32 }).collect();
    let lados = [Lado::Bocas(vec![1; ny]), Lado::Bocas(vec![2; ny]), Lado::Parede, Lado::Parede, Lado::Periodico, Lado::Periodico];
    let mut n = Nucleo::novo([nx, ny, 1], &vec![true; nx * ny], &lados, &[Boca::Entrada(perfil.clone()), Boca::Saida], nu as f32);
    n.partida = 600;
    assert!(matches!(estabilizar(&mut n, ny as f64 / u, 1e-5, |n, _| (n.passos > 60_000).then_some(Parar::Tempo)), Fim::Estavel));
    let em = |x: usize, y: usize| n.celula(n.mapa[x + nx * y] as usize);
    // longe das pontas, onde a entrada e a saída não mexem no perfil
    let pior = (0..ny).map(|j| (em(nx / 2, j)[0] - perfil[j]).abs() as f64).fold(0., f64::max) / (1.5 * u);
    let queda = |a: usize, b: usize| (0..ny).map(|j| (em(a, j)[3] - em(b, j)[3]) as f64).sum::<f64>() / ny as f64 / (b - a) as f64;
    let dp = queda(40, 80);
    let certo = 12. * nu * u / (ny * ny) as f64;
    println!("placas por trecho: {:?}", [(5, 20), (20, 40), (40, 60), (60, 80), (80, 100), (100, 115)].map(|(a, b)| (queda(a, b) / certo - 1.) * 100.));
    println!("placas: perfil {:.3} %, queda {:+.3} %, {} passos", pior * 100., (dp / certo - 1.) * 100., n.passos);
    assert!(pior < 0.005 && (dp / certo - 1.).abs() < 0.01);
}

/// Tubo reto Ø10 × 40, pelo caminho inteiro do programa: Δp = 32 μ L U / D² (Hagen e Poiseuille).
#[test]
fn tubo() {
    // Re 1, com duas grades, e Re 100
    tubos(&[(16., MEL, 0.1), (24., MEL, 0.1), (24., Fluido { densidade: 1000., viscosidade: 0.1 }, 1.)]);
}

/// Grade mais fina, em Re 1 e no limite da faixa.
#[test]
#[ignore = "conferência demorada"]
fn tubo_na_faixa() {
    tubos(&[(32., MEL, 0.1), (32., Fluido { densidade: 1000., viscosidade: 0.1 }, 1.)]);
}

fn tubos(casos: &[(f64, Fluido, f64)]) {
    let tol = 0.04;
    let s = bloco_furado([40., 16., 16.], &circulo(8., 5., 180));
    for &(na_boca, fluido, v) in casos {
        let g = Grade::duto(&s, na_boca, &[]).unwrap();
        assert_eq!(g.aberturas.len(), 2, "{:?}", g.aberturas.iter().map(|a| a.lado).collect::<Vec<_>>());
        let a = &g.aberturas[0];
        let r = g.resolver(&pedido(g.sugestao().unwrap(), fluido, v), &Controle::default()).unwrap();
        let certo = 32. * fluido.viscosidade * 0.04 * v / 0.01f64.powi(2);
        let (erro, pico) = (r.queda.unwrap() / certo - 1., r.veloc_max / (2. * v) - 1.);
        println!("tubo {na_boca}: Re {:.1} área {:+.2} % Ø {:+.2} % queda {:+.2} % pico {:+.2} % massa {:.4} % | {} células {} passos {:.1} s {:?}", r.reynolds, (a.area / (25. * PI) - 1.) * 100., (a.diametro / 10. - 1.) * 100., erro * 100., pico * 100., r.desvio_massa * 100., r.celulas, r.passos, r.segundos, r.ressalvas);
        assert!(erro.abs() < tol && r.desvio_massa < 0.002 && r.vale(), "{erro}");
    }
}

/// Medidas da abertura: num duto de 8 × 6, área 48 e diâmetro hidráulico 4·48/28 = 6,857.
#[test]
fn abertura_retangular() {
    let s = bloco_furado([30., 12., 12.], &[[10., 3.], [10., 9.], [2., 9.], [2., 3.]]);
    let g = Grade::duto(&s, 16., &[]).unwrap();
    assert_eq!(g.aberturas.iter().map(|a| a.lado).collect::<Vec<_>>(), [0, 1]);
    for a in &g.aberturas {
        assert!((a.area / 48. - 1.).abs() < 0.03 && (a.diametro / (192. / 28.) - 1.).abs() < 0.03, "{} {}", a.area, a.diametro);
    }
}

/// Cavidade quadrada com tampa móvel, contra a tabela I de Ghia, Ghia e Shin (1982): velocidade
/// horizontal na linha vertical do meio.
#[test]
fn cavidade() {
    const Y: [f64; 15] = [0.9766, 0.9688, 0.9609, 0.9531, 0.8516, 0.7344, 0.6172, 0.5, 0.4531, 0.2813, 0.1719, 0.1016, 0.0703, 0.0625, 0.0547];
    const U100: [f64; 15] = [0.84123, 0.78871, 0.73722, 0.68717, 0.23151, 0.00332, -0.13641, -0.20581, -0.21090, -0.15662, -0.10150, -0.06434, -0.04775, -0.04192, -0.03717];
    const U400: [f64; 15] = [0.75837, 0.68439, 0.61756, 0.55892, 0.29093, 0.16256, 0.02135, -0.11477, -0.17119, -0.32726, -0.24299, -0.14612, -0.10338, -0.09266, -0.08186];
    const U1000: [f64; 15] = [0.65928, 0.57492, 0.51117, 0.46604, 0.33304, 0.18719, 0.05702, -0.06080, -0.10648, -0.27805, -0.38289, -0.29730, -0.22220, -0.20196, -0.18109];
    for (re, m, tab) in [(100., 64usize, U100), (400., 64, U400), (1000., 96, U1000)] {
        let u = 0.1;
        let lados = [Lado::Parede, Lado::Parede, Lado::Parede, Lado::Movel([u, 0., 0.]), Lado::Periodico, Lado::Periodico];
        let mut n = Nucleo::novo([m, m, 1], &vec![true; m * m], &lados, &[], u * m as f32 / re as f32);
        n.partida = 500;
        assert!(matches!(estabilizar(&mut n, m as f64 / u as f64, 1e-4, |n, _| (n.passos > 200_000).then_some(Parar::Tempo)), Fim::Estavel));
        // a linha do meio cai entre duas colunas de células; em Y, reta entre os centros
        let col = |j: usize| { let v = |i: usize| n.celula(n.mapa[i + m * j] as usize)[0] as f64; 0.5 * (v(m / 2 - 1) + v(m / 2)) / u as f64 };
        let em = |y: f64| { let t = y * m as f64 - 0.5; let j = (t as usize).min(m - 2); col(j) + (t - j as f64) * (col(j + 1) - col(j)) };
        let d: Vec<f64> = Y.iter().zip(tab).map(|(y, c)| em(*y) - c).collect();
        let pior = d.iter().map(|x| x.abs()).fold(0., f64::max);
        let media = (d.iter().map(|x| x * x).sum::<f64>() / 15.).sqrt();
        println!("cavidade Re {re} em {m}²: pior {:.2} % e média {:.2} % da velocidade da tampa, {} passos", pior * 100., media * 100., n.passos);
        assert!(pior < 0.03, "{d:?}");
    }
}

/// Cilindro num canal, Re = 20 (caso 2D-1 de Schäfer e Turek): arrasto 5,5795 e diferença de pressão
/// 0,11752 com U = 0,2 m/s, D = 0,1 m, ρ = 1 e ν = 0,001.
#[test]
fn cilindro_no_canal() {
    cilindro(20);
}

/// O mesmo com o dobro de células: mostra para onde o erro vai. Fora da rodada comum pelo tempo.
#[test]
#[ignore = "conferência demorada"]
fn cilindro_refinado() {
    cilindro(40);
}

fn cilindro(d: usize) {
    {
        let (nx, ny) = (22 * d, 41 * d / 10);
        let u = 0.05;
        let dentro = |x: usize, y: usize| (x as f64 + 0.5 - 2. * d as f64).hypot(y as f64 + 0.5 - 2. * d as f64) < d as f64 / 2.;
        let fluido: Vec<bool> = (0..nx * ny).map(|i| !dentro(i % nx, i / nx)).collect();
        let perfil: Vec<f32> = (0..ny).map(|j| { let y = (j as f64 + 0.5) / ny as f64; (6. * u * y * (1. - y)) as f32 }).collect();
        let lados = [Lado::Bocas(vec![1; ny]), Lado::Bocas(vec![2; ny]), Lado::Parede, Lado::Parede, Lado::Periodico, Lado::Periodico];
        let mut n = Nucleo::novo([nx, ny, 1], &fluido, &lados, &[Boca::Entrada(perfil), Boca::Saida], (u * d as f64 / 20.) as f32);
        n.partida = 4 * (d as f64 / u) as usize;
        let t = std::time::Instant::now();
        assert!(matches!(estabilizar(&mut n, d as f64 / u, 1e-4, |n, _| (n.passos > 200_000).then_some(Parar::Tempo)), Fim::Estavel));
        let k = 2. / (u * u * d as f64);
        let cd = n.forca()[0] * k;
        let em = |x: usize| 0.5 * (n.celula(n.mapa[x + nx * (2 * d - 1)] as usize)[3] + n.celula(n.mapa[x + nx * 2 * d] as usize)[3]) as f64;
        // de unidades da rede para as do caso: ρU² = 0,04
        let dp = (em(3 * d / 2 - 1) - em(5 * d / 2)) / (u * u) * 0.04;
        let [qe, qs] = n.vazoes();
        println!("cilindro D={d}: Cd {cd:.4} ({:+.2} %) Δp {dp:.5} ({:+.2} %) massa {:.4} % {} passos {:.1} s", (cd / 5.57953523384 - 1.) * 100., (dp / 0.11752016697 - 1.) * 100., (qs / qe - 1.) * 100., n.passos, t.elapsed().as_secs_f64());
        assert!((cd / 5.5795 - 1.).abs() < 0.04 && (dp / 0.11752 - 1.).abs() < 0.04 && (qs / qe - 1.).abs() < 0.002);
    }
}

/// Esfera Ø10 pelo caminho inteiro do programa, contra a correlação de Schiller e Naumann,
/// Cd = 24/Re·(1 + 0,15·Re^0,687), que vale para corrente sem paredes. O túnel aumenta a força.
fn esfera_no_tunel(re: f64, na_frente: f64, tolerancia: f64) {
    let g = Grade::tunel(&esfera(5.), 0, 1., na_frente).unwrap();
    // μ = ρ U D / Re, com ρ = 1000, U = 0,1 e D = 0,01
    let f = Fluido { densidade: 1000., viscosidade: 1. / re };
    let r = g.resolver(&pedido(Dominio::Fora { eixo: 0, sentido: 1. }, f, 0.1), &Controle::default()).unwrap();
    let certo = 24. / re * (1. + 0.15 * re.powf(0.687));
    let cd = r.arrasto.unwrap();
    println!("esfera Re {:.1} com {na_frente}: Cd {cd:.3} contra {certo:.3} ({:+.1} %) lado {:.1e} massa {:.4} % | {} células {} passos {:.1} s {:?}", r.reynolds, (cd / certo - 1.) * 100., r.forca[1].hypot(r.forca[2]) / r.forca[0], r.desvio_massa * 100., r.celulas, r.passos, r.segundos, r.ressalvas);
    assert!((cd / certo - 1.).abs() < tolerancia && r.desvio_massa < 0.002 && r.vale());
    // por simetria não há força de lado
    assert!(r.forca[1].hypot(r.forca[2]) < 0.01 * r.forca[0]);
}

#[test]
fn esfera_em_20() {
    esfera_no_tunel(20., 10., 0.10);
}

/// Os outros pontos da tabela do ADR, incluindo o limite da faixa.
#[test]
#[ignore = "conferência demorada"]
fn esfera_na_faixa() {
    for (re, n) in [(100., 10.), (100., 12.), (20., 12.), (1., 10.)] {
        esfera_no_tunel(re, n, if re < 2. { 0.20 } else { 0.10 });
    }
}

/// Acima da faixa não há número: o cálculo se recusa ou devolve só o desenho. E ele para quando mandam.
#[test]
fn fora_da_faixa_nao_ha_resposta() {
    let g = Grade::tunel(&esfera(5.), 2, -1., 6.).unwrap();
    let agua = FLUIDOS[0].1;
    let mut p = pedido(Dominio::Fora { eixo: 2, sentido: -1. }, agua, 1.);
    assert!(matches!(g.resolver(&p, &Controle::default()), Err(ErroEsc::ReynoldsAlto { re, .. }) if (re - 9960.).abs() < 40.));
    p.so_desenho = true;
    p.tempo_max = Duration::from_millis(300);
    let r = g.resolver(&p, &Controle::default()).unwrap();
    assert!(!r.vale() && r.ressalvas.contains(&Ressalva::SoDesenho { usado: RE_MAX_FORA }) && r.ressalvas.contains(&Ressalva::NaoEstabilizou), "{:?}", r.ressalvas);
    // a corrente vai para −Z
    assert!(r.em([12., 12., 0.]).unwrap()[2] < -0.5);
    let c = Controle::default();
    c.cancelar();
    assert_eq!(g.resolver(&p, &c).unwrap_err(), ErroEsc::Cancelado);
}

/// Abaixo do menor Reynolds conferido o número sai com ressalva.
#[test]
fn lento_demais_avisa() {
    let mut p = pedido(Dominio::Fora { eixo: 0, sentido: 1. }, Fluido { densidade: 1000., viscosidade: 10. }, 0.1);
    p.tempo_max = Duration::from_millis(300);
    let r = Grade::tunel(&esfera(5.), 0, 1., 6.).unwrap().resolver(&p, &Controle::default()).unwrap();
    assert!(!r.vale() && r.ressalvas.contains(&Ressalva::LentoDemais));
}

/// Superfície com um triângulo a menos não passa.
#[test]
fn superficie_aberta_e_recusada() {
    let mut s = esfera(5.);
    s.tri.truncate(s.tri.len() - 400);
    assert_eq!(Grade::tunel(&s, 0, 1., 8.).unwrap_err(), ErroEsc::MalhaAberta);
    assert_eq!(Grade::duto(&esfera(5.), 16., &[]).unwrap_err(), ErroEsc::SemBoca);
}
