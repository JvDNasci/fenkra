// SPDX-License-Identifier: LGPL-2.1-or-later
//! ADR 0156: banco de filetes. Cerca de cem casos gerados em código, medidos com e sem as camadas novas.
//!
//! O teste imprime a taxa (`cargo test -p fenkra-solidos --test banco_filetes_0156 -- --nocapture`) e não
//! exige um número: exige que as camadas não percam caso que já saía e, desde o ADR 0165, que nenhum
//! resultado, venha do caminho que vier, saia inválido, com volume diferente da conta ou reprovado na
//! conferência. Aresta reta entre faces a 90 graus: a área que entra ou sai é r²(1 − π/4).

mod common;

use common::*;
use fenkra_core::*;
use fenkra_kernel::Shape;
use fenkra_solidos::{filete_camadas as fc, final_shape};
use std::f64::consts::PI;
use std::time::Instant;

const XY: PlaneRef = PlaneRef::Origin(OriginPlane::XY);
type V3 = [f64; 3];

enum Onde {
    Arestas(Vec<V3>),
    Faces(V3, V3),
}

struct Caso {
    nome: String,
    peca: Shape,
    onde: Onde,
    r: f64,
    /// volume esperado, quando há conta fechada
    volume: Option<f64>,
}

#[derive(Default)]
struct Soma {
    saiu: usize,
    ajustado: usize,
    ms: f64,
}

fn canto(r: f64) -> f64 {
    r * r * (1. - PI / 4.)
}

/// Canto de raio `r` girado em volta do eixo, com a aresta no raio `ra`; `s` = +1 se o canto fica para fora.
fn canto_girado(ra: f64, r: f64, s: f64) -> f64 {
    2. * PI * (ra + s * r * (10. - 3. * PI) / (12. - 3. * PI)) * canto(r)
}

/// Pé de um pino de raio 10 encostado numa borda reta: só conta o que fica sobre a placa.
fn anel_aparado(r: f64) -> f64 {
    let n = 200_000;
    let fatia = |i: usize| {
        let x = 10. + r * (i as f64 + 0.5) / n as f64;
        (r - (r * r - (10. + r - x).powi(2)).max(0.).sqrt()) * x * (2. * PI - 2. * (10. / x).acos())
    };
    (0..n).map(fatia).sum::<f64>() * r / n as f64
}

fn perfil(pts: &[[f64; 2]], h: f64) -> Shape {
    let mut d = Document::new("perfil");
    let sk = sk_poligono(&mut d, XY, pts);
    d.add_feature(ext(sk, BoolOp::Add, &h.to_string()));
    final_shape(&d).expect("perfil")
}

fn caixa(x: f64, y: f64, z: f64) -> Shape {
    perfil(&[[0., 0.], [x, 0.], [x, y], [0., y]], z)
}

/// Placa 60 x 60 x 10 centrada, com um círculo em `c` somado (altura 30) ou cortado.
fn placa_com_circulo(c: [f64; 2], r: f64, op: BoolOp) -> Shape {
    let mut d = Document::new("placa");
    let sk = sk_rect(&mut d, XY, [-30., -30.], [30., 30.]);
    d.add_feature(ext(sk, BoolOp::Add, "10"));
    let c = sk_circulos(&mut d, XY, &[(c, r)]);
    // o corte entra contra a normal do plano, e a placa está do lado dela: sem inverter, o furo saía no vazio
    let mut e = ext(c, op, "30");
    if let (FeatureKind::Extrude(x), BoolOp::Cut) = (&mut e, op) {
        x.reverse = true;
    }
    d.add_feature(e);
    final_shape(&d).expect("placa")
}

fn prim(k: PrimKind, a: &str, b: &str, c: &str) -> Shape {
    let mut d = Document::new("primitiva");
    d.add_feature(primitiva(k, a, b, c, "0"));
    final_shape(&d).expect("primitiva")
}

/// Pirâmide de `n` lados: o vértice de cima junta `n` arestas.
fn piramide(n: usize) -> Shape {
    let p = |i: usize| {
        let a = 2. * PI * (i % n) as f64 / n as f64;
        [30. * a.cos(), 30. * a.sin(), 0.]
    };
    let mut t: Vec<f64> = vec![];
    for i in 0..n {
        for q in [p(i), p(i + 1), [0., 0., 40.], [0., 0., 0.], p(i + 1), p(i)] {
            t.extend(q);
        }
    }
    Shape::from_mesh(&t, true).expect("pirâmide")
}

/// Caixa feita de triângulos: cada lado chega dividido em duas faces no mesmo plano.
fn caixa_de_triangulos(x: f64, y: f64, z: f64) -> Shape {
    let v = |i: usize| [if i & 1 > 0 { x } else { 0. }, if i & 2 > 0 { y } else { 0. }, if i & 4 > 0 { z } else { 0. }];
    let lados = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    let mut t: Vec<f64> = vec![];
    for q in lados {
        for i in [q[0], q[1], q[2], q[0], q[2], q[3]] {
            t.extend(v(i));
        }
    }
    Shape::from_mesh(&t, true).expect("caixa de triângulos")
}

/// Pontos médios das arestas que passam no critério (costuras ficam de fora).
fn meios(s: &Shape, f: impl Fn(&V3) -> bool) -> Vec<V3> {
    let topo = s.topology().expect("topologia");
    topo.edge_mids.iter().filter(|m| **m != [0.; 3] && f(m)).copied().collect()
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3
}

/// Os casos e, à parte, os que não deu para montar: um caso mal montado é relatado sem derrubar o banco.
fn casos() -> (Vec<Caso>, Vec<String>) {
    let mut v: Vec<Caso> = vec![];
    let mut mal: Vec<String> = vec![];
    let mut arestas = |nome: String, peca: &Shape, m: Vec<V3>, r: f64, dv: Option<f64>| {
        if m.is_empty() {
            mal.push(format!("{nome} r={r}: nenhuma aresta escolhida"));
            return;
        }
        let volume = dv.map(|d| peca.mass().volume + d);
        v.push(Caso { nome: format!("{nome} r={r}"), peca: peca.clone(), onde: Onde::Arestas(m), r, volume });
    };

    // bloco 40 x 30 x 20: uma aresta em pé, até quase a largura da face
    let b = caixa(40., 30., 20.);
    let em_pe = |s: &Shape| meios(s, |m| perto(m[2], 10.));
    for r in [0.5, 1., 2., 5., 10., 20., 29.9] {
        arestas("bloco, 1 aresta".into(), &b, em_pe(&b).into_iter().take(1).collect(), r, Some(-canto(r) * 20.));
    }
    for r in [2., 5., 10., 14.9] {
        arestas("bloco, 4 em pé".into(), &b, em_pe(&b), r, Some(-4. * canto(r) * 20.));
    }
    for r in [1., 3., 8., 12.] {
        // as três arestas do canto (0, 0, 0)
        let m = meios(&b, |m| m.iter().filter(|x| x.abs() < 1e-6).count() == 2);
        arestas("bloco, canto de 3".into(), &b, m, r, None);
    }
    for r in [1., 3., 5., 9.9] {
        arestas("bloco, todas".into(), &b, meios(&b, |_| true), r, None);
    }
    // prismas regulares: arestas em ângulo aberto e fechado
    for n in [3usize, 5, 6, 8] {
        let pts: Vec<[f64; 2]> = (0..n).map(|i| 2. * PI * i as f64 / n as f64).map(|a| [20. * a.cos(), 20. * a.sin()]).collect();
        let s = perfil(&pts, 20.);
        for r in [2., 6.] {
            // cada aresta tira r²(tan(π/n) − π/n)
            let a = PI / n as f64;
            arestas(format!("prisma de {n}"), &s, em_pe(&s), r, Some(-(n as f64) * r * r * (a.tan() - a) * 20.));
        }
    }
    // cantos de 3 a 6 arestas
    for n in 3..=6 {
        let s = piramide(n);
        for r in [1., 4.] {
            arestas(format!("pirâmide, canto de {n}"), &s, meios(&s, |m| perto(m[2], 20.)), r, None);
        }
    }
    // canto para dentro
    let l = perfil(&[[0., 0.], [60., 0.], [60., 50.], [50., 50.], [50., 10.], [0., 10.]], 40.);
    for r in [1., 5., 10., 25., 39.] {
        arestas("canto interno".into(), &l, vec![[50., 10., 20.]], r, Some(canto(r) * 40.));
    }
    // arestas redondas
    let cil = prim(PrimKind::Cilindro, "10", "30", "0");
    for r in [1., 3., 9., 9.9] {
        arestas("topo do cilindro".into(), &cil, meios(&cil, |m| perto(m[2], 30.)), r, Some(-canto_girado(10., r, -1.)));
    }
    let pino = placa_com_circulo([0., 0.], 10., BoolOp::Add);
    for r in [1., 4., 12., 19.] {
        arestas("pé do pino".into(), &pino, meios(&pino, |m| perto(m[2], 10.) && m[0].hypot(m[1]) < 11.), r, Some(canto_girado(10., r, 1.)));
    }
    let cone = prim(PrimKind::Cone, "40", "20", "30");
    for r in [1., 3., 8.] {
        arestas("topo do cone".into(), &cone, meios(&cone, |m| perto(m[2], 30.)), r, None);
    }
    let furo = placa_com_circulo([0., 0.], 10., BoolOp::Cut);
    for r in [1., 4., 9.9] {
        arestas("boca do furo".into(), &furo, meios(&furo, |m| perto(m[2], 10.) && m[0].hypot(m[1]) < 11.), r, Some(-canto_girado(10., r, 1.)));
    }
    // pino que tangencia a borda da placa, e um que passa dela
    for x in [20., 25.] {
        let s = placa_com_circulo([x, 0.], 10., BoolOp::Add);
        for r in [1., 4.] {
            arestas(format!("pino na borda x={x}"), &s, meios(&s, |m| perto(m[2], 10.) && (m[0] - x).hypot(m[1]) < 10.01 && m[0] < 29.9), r, (x == 20.).then(|| anel_aparado(r)));
        }
    }
    // booleana de dois cilindros cruzados
    let cruz = {
        let mut d = Document::new("cruz");
        d.add_feature(primitiva(PrimKind::Cilindro, "10", "60", "0", "0"));
        let sk = sk_circulos(&mut d, PlaneRef::Origin(OriginPlane::XZ), &[([0., 30.], 7.)]);
        d.add_feature(ext(sk, BoolOp::Add, "40"));
        final_shape(&d).expect("cruz")
    };
    for r in [0.5, 1., 2., 4.] {
        // o encontro dos cilindros: fora as tampas
        arestas("cilindros cruzados".into(), &cruz, meios(&cruz, |m| m[2] > 1. && m[2] < 59. && m[1].abs() < 30. && m[0].hypot(m[1]) > 9.), r, None);
    }
    // contorno com tangências: em pé r = 5, depois a volta de cima
    let tangente = fc::por_arestas(&b, 5., &em_pe(&b), false).ok();
    for r in [1., 2., 4.9, 5., 6.] {
        // sem a base, o caso vai sem aresta e entra na lista dos mal montados
        let (s, m) = tangente.as_ref().map_or((&b, vec![]), |(t, _)| (t, meios(t, |m| perto(m[2], 20.))));
        arestas("volta com tangências".into(), s, m, r, None);
    }
    // chapa de 2 mm dobrada em L, U e Z: por dentro e por fora
    let chapas: [(&str, Vec<[f64; 2]>, V3, V3); 3] = [
        ("L", vec![[0., 0.], [40., 0.], [40., 2.], [2., 2.], [2., 30.], [0., 30.]], [2., 2., 25.], [0., 0., 25.]),
        ("U", vec![[0., 0.], [40., 0.], [40., 30.], [38., 30.], [38., 2.], [2., 2.], [2., 30.], [0., 30.]], [38., 2., 25.], [40., 0., 25.]),
        ("Z", vec![[0., 0.], [22., 0.], [22., 28.], [40., 28.], [40., 30.], [20., 30.], [20., 2.], [0., 2.]], [20., 2., 25.], [22., 0., 25.]),
    ];
    for (nome, pts, dentro, fora) in chapas {
        let s = perfil(&pts, 50.);
        for r in [1., 3.] {
            arestas(format!("chapa {nome}, dentro"), &s, vec![dentro], r, Some(canto(r) * 50.));
        }
        // por fora, o raio passa da espessura no segundo caso
        for r in [1.9, 3.] {
            arestas(format!("chapa {nome}, fora"), &s, vec![fora], r, Some(-canto(r) * 50.));
        }
    }
    // faces iguais divididas e aresta minúscula: o que a preparação resolve
    let tri = caixa_de_triangulos(40., 30., 20.);
    for r in [1., 5., 12.] {
        arestas("faces divididas".into(), &tri, vec![[40., 30., 10.]], r, Some(-canto(r) * 20.));
    }
    let lasca = perfil(&[[0., 0.], [40., 0.], [40., 29.9995], [39.9995, 30.], [0., 30.]], 20.);
    for r in [1., 5., 12.] {
        arestas("aresta minúscula".into(), &lasca, vec![[0., 0., 10.], [40., 0., 10.]], r, Some(-2. * canto(r) * 20.));
    }

    // entre faces: canto com vão 4 x 4, degrau 2 x 2 e quina com rebaixo 2 x 2
    let base = |meio: &[[f64; 2]]| {
        let mut p = vec![[0., 0.], [60., 0.], [60., 50.], [50., 50.]];
        p.extend_from_slice(meio);
        p.push([0., 10.]);
        perfil(&p, 40.)
    };
    let (chao, parede) = ([20., 10., 20.], [50., 45., 20.]);
    let pecas = [
        ("vão", base(&[[50., 6.], [46., 6.], [46., 10.]]), chao, parede, 1000. * 40., 40., 1.),
        ("degrau", base(&[[50., 12.], [48., 12.], [48., 10.]]), chao, parede, 1000. * 40., 40., 1.),
        ("rebaixo", perfil(&[[0., 0.], [40., 0.], [40., 28.], [38., 28.], [38., 30.], [0., 30.]], 20.), [5., 30., 10.], [40., 3., 10.], 1200. * 20., 20., -1.),
    ];
    for (nome, s, a, c, cheio, h, sinal) in pecas {
        for r in [8., 10., 12., 15., 20.] {
            v.push(Caso { nome: format!("entre faces, {nome} r={r}"), peca: s.clone(), onde: Onde::Faces(a, c), r, volume: Some(cheio + sinal * canto(r) * h) });
        }
    }
    (v, mal)
}

/// Roda um caso: a peça que saiu (só se válida e diferente), o aviso e o tempo.
fn rodar(c: &Caso, camadas: bool, soma: &mut Soma) -> Option<(Shape, Option<String>)> {
    let t = Instant::now();
    let r = match &c.onde {
        Onde::Arestas(m) => fc::por_arestas(&c.peca, c.r, m, camadas),
        Onde::Faces(a, b) => fc::por_faces(&c.peca, *a, *b, c.r, camadas),
    };
    soma.ms += t.elapsed().as_secs_f64() * 1000.;
    let (s, aviso) = r.ok()?;
    let v0 = c.peca.mass().volume;
    if !s.is_valid() || (s.mass().volume - v0).abs() < 1e-9 * v0 {
        return None;
    }
    soma.saiu += 1;
    soma.ajustado += usize::from(aviso.is_some());
    Some((s, aviso))
}

#[test]
fn banco_de_filetes_com_e_sem_camadas() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (casos, mal) = casos();
    for m in &mal {
        println!("  mal montado: {m}");
    }
    let (mut antes, mut depois) = (Soma::default(), Soma::default());
    let mut falhas: Vec<String> = vec![];
    for c in &casos {
        let velho = rodar(c, false, &mut antes);
        let novo = rodar(c, true, &mut depois);
        if velho.is_some() && novo.is_none() {
            falhas.push(format!("{}: saía antes e agora não sai", c.nome));
        }
        let Some((s, aviso)) = &novo else {
            println!("  não saiu: {}", c.nome);
            continue;
        };
        let v = s.mass().volume;
        // 0,1% do que o filete muda, com folga para o raio 0,01% menor
        let erro = c.volume.map(|e| (v - e).abs() / (e - c.peca.mass().volume).abs().max(1e-9));
        if let Some(a) = aviso {
            println!("  ajustado: {} | volume {v:.3} | {a}", c.nome);
            if fc::Defeito::TODOS.iter().any(|d| d.texto() == a) {
                falhas.push(format!("{}: nenhuma camada passou na conferência: {a}", c.nome));
            }
        }
        if let Some(e) = erro.filter(|e| *e > 1e-3) {
            falhas.push(format!("{}: volume {v:.4}, esperado {:.4} ({:.2}% do que o filete muda)", c.nome, c.volume.unwrap_or_default(), e * 100.));
        }
    }
    let n = casos.len();
    println!("banco de filetes: {} caso(s) mal montado(s)", mal.len());
    for (nome, s) in [("sem camadas", &antes), ("com camadas", &depois)] {
        println!("banco de filetes {nome}: {} de {n} ({:.1}%), {} com ajuste, {:.0} ms", s.saiu, 100. * s.saiu as f64 / n as f64, s.ajustado, s.ms);
    }
    assert!(n >= 90, "o banco encolheu: {n} casos");
    assert!(falhas.is_empty(), "{falhas:#?}");
}
