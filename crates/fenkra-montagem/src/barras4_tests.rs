// SPDX-License-Identifier: LGPL-2.1-or-later
use super::*;

fn g(x: f64) -> f64 {
    x.to_radians()
}

#[test]
fn grashof_diz_quem_da_a_volta_e_a_conta_confirma() {
    // manivela, acoplador, balancim, base
    for (l, c, inteira) in [
        ([40., 120., 80., 100.], Classe::ManivelaBalancim, true),
        ([80., 120., 40., 100.], Classe::BalancimManivela, false),
        ([100., 120., 80., 40.], Classe::DuplaManivela, true),
        ([100., 40., 80., 120.], Classe::DuploBalancim, false),
        ([80., 50., 70., 120.], Classe::TriploBalancim, false),
        ([50., 100., 50., 100.], Classe::PontoDeMudanca, true),
    ] {
        assert_eq!(classe(l), c, "{l:?}");
        assert_eq!(Quatro::plano(l).volta(true, 360).inteira, inteira, "{l:?}");
    }
    assert!((Quatro::plano([100., 120., 80., 40.]).volta(true, 360).curso - std::f64::consts::TAU).abs() < 1e-9);
}

/// Posição conferida por construção: no paralelogramo a saída copia a entrada, com razão 1.
#[test]
fn paralelogramo_copia_o_angulo() {
    let q = Quatro::plano([50., 100., 50., 100.]);
    for a in [30., 75., 140.] {
        let p = [false, true].iter().filter_map(|r| q.em(g(a), *r)).min_by(|x, y| (x.saida - g(a)).abs().total_cmp(&(y.saida - g(a)).abs())).unwrap();
        assert!((p.saida - g(a)).abs() < 1e-9 && (p.razao - 1.).abs() < 1e-9, "{a}: {p:?}");
        assert!((p.transmissao - g(if a > 90. { 180. - a } else { a })).abs() < 1e-9);
    }
}

/// Extremos do balancim: manivela e acoplador em linha, com triângulos de lados b ± a, c e d.
#[test]
fn curso_e_tempo_batem_com_as_posicoes_em_linha() {
    let [a, b, c, d] = [40f64, 120., 80., 100.];
    let em = |l: f64| ((c * c + d * d - l * l) / (2. * c * d)).acos();
    let v = Quatro::plano([a, b, c, d]).volta(true, 3600);
    assert!((v.curso - (em(b + a) - em(b - a))).abs() < g(0.01), "{}", v.curso.to_degrees());
    // ângulo da manivela em cada extremo
    let na = |l: f64| ((l * l + d * d - c * c) / (2. * l * d)).acos();
    let x = (std::f64::consts::PI + na(b - a) - na(b + a)).to_degrees();
    let razao = x.max(360. - x) / x.min(360. - x);
    assert!((v.razao_tempo - razao).abs() < 0.01, "{} e {razao}", v.razao_tempo);
    // transmissão mínima com a manivela em linha com a base
    let mu = |l: f64| ((b * b + c * c - l * l) / (2. * b * c)).acos();
    let m = [mu(d - a), mu(d + a)].map(|m| m.min(std::f64::consts::PI - m));
    assert!((v.transmissao_min - m[0].min(m[1])).abs() < 1e-3);
}

/// A razão de velocidades é a derivada da posição, no plano e com eixos a 90°.
#[test]
fn velocidade_e_a_derivada_da_posicao() {
    let casos = [Quatro::plano([40., 120., 80., 100.]), Quatro::espacial([30., 160., 70., 120.], g(90.), 20., 40.), Quatro::espacial([25., 140., 60., 100.], g(35.), 0., 15.)];
    for q in casos {
        let mut vistos = 0;
        for a in (0..36).map(|i| i as f64 * 10. + 3.) {
            // o espacial pode não dar a volta inteira
            let Some(p) = q.em(g(a), true).filter(|p| p.transmissao > 0.05) else { continue };
            vistos += 1;
            let h = 1e-5;
            let d = (q.em(g(a) + h, true).unwrap().saida - q.em(g(a) - h, true).unwrap().saida) / (2. * h);
            assert!((p.razao - d).abs() < 1e-6 * (1. + d.abs()), "{a}: {} e {d}", p.razao);
            assert!((norm(sub(p.a, p.b)) - q.acoplador).abs() < 1e-9);
        }
        assert!(vistos > 12, "{vistos}");
    }
}

#[test]
fn tres_posicoes_sao_exatas() {
    let (e, s) = ([g(40.), g(75.), g(110.)], [g(90.), g(105.), g(130.)]);
    let (l, ramo) = por_tres_posicoes(e, s, 200.).expect("tem solução");
    let q = Quatro::plano(l);
    for i in 0..3 {
        assert!((q.em(e[i], ramo).unwrap().saida - s[i]).sin().abs() < 1e-9);
    }
    // e devolve as barras de um mecanismo conhecido
    let certo = Quatro::plano([40., 120., 80., 100.]);
    let e = [g(20.), g(80.), g(150.)];
    let (l, _) = por_tres_posicoes(e, e.map(|a| certo.em(a, true).unwrap().saida), 100.).unwrap();
    for (x, y) in l.iter().zip([40., 120., 80., 100.]) {
        assert!((x - y).abs() < 1e-6, "{l:?}");
    }
}

#[test]
fn sorteio_acha_o_que_foi_pedido_e_a_tabela_e_repetivel() {
    let p = Pedido { curso: Some(g(60.)), razao_tempo: Some(1.2), ..Default::default() };
    let e = sortear(&p, 4000, 3, 7);
    let m = &e.propostas[0];
    assert!((m.volta.curso.to_degrees() - 60.).abs() < 2.5 && (m.volta.razao_tempo - 1.2).abs() < 0.08, "{m:?}");
    assert!(m.volta.inteira && m.volta.transmissao_min > g(38.));
    assert_eq!(e.classes.iter().map(|c| c.1).sum::<usize>(), 4000);
    // toda manivela que dá a volta é de uma das duas classes
    let gira: usize = e.classes.iter().filter(|c| matches!(c.0, Classe::ManivelaBalancim | Classe::DuplaManivela)).map(|c| c.1).sum();
    assert!((e.inteiras as f64 - gira as f64).abs() < 0.02 * 4000., "{} e {gira}", e.inteiras);
    assert_eq!(e.propostas, sortear(&p, 4000, 3, 7).propostas);
    let e = sortear(&Pedido { torcao: g(90.), curso: Some(g(50.)), ..Default::default() }, 3000, 2, 7);
    assert!((e.propostas[0].volta.curso.to_degrees() - 50.).abs() < 2.5, "{:?}", e.propostas[0]);
}

/// Com ±0,1 mm, o erro da saída é pequeno e cresce em proporção com a tolerância.
#[test]
fn tolerancia_cresce_em_proporcao() {
    let t = |x| tolerancia([40., 120., 80., 100.], true, x, 400, 3);
    let (a, b) = (t(0.1), t(0.2));
    assert!(a.max < 0.6 && a.media > 0.01, "{a:?}");
    assert!((b.media / a.media - 2.).abs() < 0.1);
}

#[test]
fn cinco_barras_alcancam_o_ponto_das_duas_manivelas() {
    let m = Cinco([40., 90., 90., 40., 60.]);
    let p = m.ponta(g(90.), g(90.), true).unwrap();
    // simétrico: a ponta fica no meio, em cima
    assert!((p[0] - 30.).abs() < 1e-9 && (p[1] - (40. + (90f64 * 90. - 900.).sqrt())).abs() < 1e-9);
    assert_eq!(m.alcance(36), 1.);
    assert!(Cinco([40., 30., 30., 40., 60.]).alcance(36) < 0.7);
}
