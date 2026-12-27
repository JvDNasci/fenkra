// SPDX-License-Identifier: LGPL-2.1-or-later
//! O motor contra a teoria: cada caso tem solução fechada nos livros de mecanismos e de dinâmica.

use super::*;
use crate::kin::{levar_a, CouplingKind, Faixa, JFrame, JRef, Limite};
use std::f64::consts::{PI, TAU};

const Y: V3 = [0., 1., 0.];

/// Montagem com a base fixa.
struct M {
    a: Assembly,
    base: Id,
    ce: Cenario,
}

impl M {
    fn nova() -> M {
        let mut a = Assembly::new("m");
        let base = a.add_component("Base", NodeKind::Part { path: "base".into() }, Placement::default(), None);
        a.node_mut(base).unwrap().fixed = true;
        M { a, base, ce: Cenario::default() }
    }
    /// Peça com `kg` no ponto `c` e inércia `i` (kg·mm²) igual nos três eixos.
    fn peca(&mut self, kg: f64, c: V3, i: f64) -> Id {
        let id = self.a.add_component("P", NodeKind::Part { path: "p".into() }, Placement::default(), None);
        self.ce.massas.insert(id, Massa { kg, centro: c, inercia: [i, i, i, 0., 0., 0.] });
        id
    }
    fn junta(&mut self, k: JointKind, a: Id, b: Id, o: V3, z: V3) -> Id {
        let f = JFrame::from_axis(o, z);
        self.a.add_joint(k, JRef { comp: a, frame: f }, JRef { comp: b, frame: f })
    }
    fn mudar(&mut self, j: Id) -> &mut Joint {
        self.a.joints.iter_mut().find(|x| x.id == j).unwrap()
    }
    fn roda(&self, t: f64, n: usize) -> Resultado {
        simular(&self.a, &self.ce, t, n, |_| true).unwrap()
    }
}

fn perto(a: f64, b: f64, rel: f64, o: &str) {
    assert!((a - b).abs() <= rel * b.abs().max(1e-9), "{o}: deu {a}, a teoria diz {b}");
}

/// Caixa fechada de `a` a `b`, com as faces para fora.
fn caixa_malha(a: V3, b: V3) -> MalhaContato {
    let v = (0..8).map(|i| [if i & 1 > 0 { b[0] } else { a[0] }, if i & 2 > 0 { b[1] } else { a[1] }, if i & 4 > 0 { b[2] } else { a[2] }]).collect();
    let q = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    MalhaContato { v, t: q.iter().flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]).collect() }
}

#[test]
fn queda_livre_segue_meio_g_t_quadrado() {
    let mut m = M::nova();
    let p = m.peca(2., [0.; 3], 100.);
    let r = m.roda(0.2, 4);
    let z = r.instantes.last().unwrap().lugares[&p].origin[2];
    perto(z, -G * 0.2f64.powi(2) / 2., 0.004, "queda");
}

#[test]
fn pendulo_composto_tem_o_periodo_a_energia_e_a_reacao_da_teoria() {
    // 2 kg a 300 mm do eixo, solto na horizontal
    let (kg, l, i) = (2., 300., 15000.);
    let mut m = M::nova();
    let p = m.peca(kg, [l, 0., 0.], i);
    let j = m.junta(JointKind::Revolute, m.base, p, [0.; 3], Y);
    let r = m.roda(1.2, 600);
    // embaixo: ω² = 2·m·g·L/(I + m·L²) e a reação é m·g + m·ω²·L
    let w2 = 2. * kg * G * l / (i + kg * l * l);
    let fundo = r.instantes.iter().max_by(|a, b| a.cinetica.total_cmp(&b.cinetica)).unwrap();
    perto(fundo.juntas[&j].vel_giro.to_radians().abs(), w2.sqrt(), 0.003, "velocidade embaixo");
    perto(norm(fundo.juntas[&j].forca), (kg * G + kg * w2 * l) / 1e3, 0.005, "reação embaixo");
    // solta na horizontal: a reação vertical é m·g·(1 − m·L²/I₀)
    let i0 = i + kg * l * l;
    perto(r.instantes[1].juntas[&j].forca[2], kg * G / 1e3 * (1. - kg * l * l / i0), 0.02, "reação ao soltar");
    let e0 = r.instantes[0].cinetica + r.instantes[0].potencial;
    let ganho = kg * G * l * 1e-6;
    for q in &r.instantes {
        assert!((q.cinetica + q.potencial - e0).abs() < 0.005 * ganho, "energia em {}: {}", q.t, q.cinetica + q.potencial - e0);
        assert!(q.erro < 0.01, "juntas abertas {}", q.erro);
    }

    // pequeno: T = 2π·√(I₀/(m·g·L))
    let mut m = M::nova();
    let c = 3f64.to_radians();
    let p = m.peca(kg, [l * c.sin(), 0., -l * c.cos()], i);
    let j = m.junta(JointKind::Revolute, m.base, p, [0.; 3], Y);
    let t = TAU * (i0 / (kg * G * l)).sqrt();
    let r = m.roda(t, 200);
    assert!(r.instantes[200].juntas[&j].giro.abs() < 0.03, "um período volta ao começo: {}", r.instantes[200].juntas[&j].giro);
    perto(r.instantes[100].juntas[&j].giro.abs(), 6., 0.01, "meio período está do outro lado");
}

/// Quatro barras no plano XZ com ângulo da manivela `t2`: base 120, manivela 40, biela 110, balancim 80.
fn quatro_barras(t2: f64) -> (M, [Id; 4], [f64; 2]) {
    let (r1, r2, r3, r4) = (120., 40., 110., 80.);
    let b = [r2 * t2.cos(), 0., r2 * t2.sin()];
    // posição do ponto C pela diagonal
    let d = [r1 - b[0], -b[2]];
    let k = d[0].hypot(d[1]);
    let ac = ((r3 * r3 + k * k - r4 * r4) / (2. * r3 * k)).acos();
    let t3 = d[1].atan2(d[0]) + ac;
    let c = [b[0] + r3 * t3.cos(), 0., b[2] + r3 * t3.sin()];
    let t4 = c[2].atan2(c[0] - r1);
    let mut m = M::nova();
    let (man, bie, bal) = (m.peca(1e-6, b, 1e-3), m.peca(1e-6, b, 1e-3), m.peca(1e-6, c, 1e-3));
    let j = [
        m.junta(JointKind::Revolute, m.base, man, [0.; 3], Y),
        m.junta(JointKind::Revolute, man, bie, b, Y),
        m.junta(JointKind::Revolute, bie, bal, c, Y),
        m.junta(JointKind::Revolute, m.base, bal, [r1, 0., 0.], Y),
    ];
    // ω4/ω2 e ω3/ω2 pela equação de velocidades do quatro barras
    let w4 = r2 * (t2 - t3).sin() / (r4 * (t4 - t3).sin());
    let w3 = r2 * (t2 - t4).sin() / (r3 * (t4 - t3).sin()) * -1.;
    (m, j, [w3, w4])
}

#[test]
fn quatro_barras_tem_a_velocidade_e_o_torque_da_teoria() {
    for graus in [20f64, 60., 110., 200., 300.] {
        let (mut m, j, [_, w4]) = quatro_barras(graus.to_radians());
        assert_eq!(crate::kin::analyze(&m.a).0, 1, "um grau de liberdade");
        // manivela a 60°/s: o balancim anda na razão da teoria
        m.mudar(j[0]).drive_angle = Some("60*t".into());
        let r = m.roda(0.002, 1);
        perto(r.instantes[0].juntas[&j[3]].vel_giro / r.instantes[0].juntas[&j[0]].vel_giro, w4, 0.002, &format!("ω4/ω2 em {graus}°"));
        // 5 N·m no balancim: a manivela segura com −5·ω4/ω2 (trabalho virtual)
        m.mudar(j[0]).drive_angle = None;
        m.ce.gravidade = [0.; 3];
        m.ce.esforcos = vec![EsforcoJunta { junta: j[3], grau: Grau::Giro, formula: "5".into() }];
        let e = equilibrio(&m.a, &m.ce, &[(j[0], Grau::Giro)]).unwrap();
        perto(e.juntas[&j[0]].comando, -5. * w4, 0.002, &format!("torque de entrada em {graus}°"));
        assert!(equilibrio(&m.a, &m.ce, &[]).is_err(), "solto ele anda");
    }
}

#[test]
fn quatro_barras_da_a_volta_inteira_so_quando_grashof_deixa() {
    // 40 + 120 < 110 + 80: a menor barra gira 360°
    let (mut m, j, _) = quatro_barras(60f64.to_radians());
    m.mudar(j[0]).drive_angle = Some("360*t".into());
    let r = m.roda(1., 60);
    assert!(r.instantes.iter().all(|q| q.erro < 0.05), "as juntas ficam fechadas");
    perto(r.instantes[60].juntas[&j[0]].giro, 360., 0.001, "volta completa");
    assert!(r.instantes[60].juntas[&j[3]].giro.abs() < 0.1, "o balancim volta ao começo");
}

#[test]
fn tres_barras_e_estrutura_e_nao_se_move() {
    let mut m = M::nova();
    let (p, q) = (m.peca(1., [50., 0., 50.], 500.), m.peca(1., [150., 0., 50.], 500.));
    m.junta(JointKind::Revolute, m.base, p, [0.; 3], Y);
    m.junta(JointKind::Revolute, p, q, [100., 0., 100.], Y);
    m.junta(JointKind::Revolute, m.base, q, [200., 0., 0.], Y);
    assert_eq!(crate::kin::analyze(&m.a).0, 0);
    let e = equilibrio(&m.a, &m.ce, &[]).unwrap();
    // cada apoio leva o peso de uma barra
    let f: Vec<V3> = m.a.joints.iter().map(|j| e.juntas[&j.id].forca).collect();
    perto(f[0][2], G / 1e3, 1e-3, "apoio esquerdo");
    perto(f[2][2], G / 1e3, 1e-3, "apoio direito");
    // empuxo da treliça: W·(b/2)/h de cada lado
    perto(f[0][0].abs(), G / 1e3 / 2., 1e-3, "empuxo");
}

#[test]
fn biela_manivela_segue_a_formula_do_curso_e_do_torque() {
    let (r, l) = (30., 100.);
    let mut m = M::nova();
    m.ce.gravidade = [0.; 3];
    let man = m.peca(1e-6, [r, 0., 0.], 1e-3);
    let bie = m.peca(1e-6, [r + l / 2., 0., 0.], 1e-3);
    let pis = m.peca(0.5, [r + l, 0., 0.], 100.);
    let j = m.junta(JointKind::Revolute, m.base, man, [0.; 3], Y);
    m.junta(JointKind::Revolute, man, bie, [r, 0., 0.], Y);
    m.junta(JointKind::Revolute, bie, pis, [r + l, 0., 0.], Y);
    let c = m.junta(JointKind::Prismatic, m.base, pis, [r + l, 0., 0.], [1., 0., 0.]);
    // 10 voltas por segundo: x = r·cosθ + √(l² − r²·sen²θ)
    m.mudar(j).drive_angle = Some("3600*t".into());
    let x = |t: f64| {
        let q = 20. * PI * t;
        r * q.cos() + (l * l - (r * q.sin()).powi(2)).sqrt()
    };
    let res = m.roda(0.1, 50);
    let w = 20. * PI;
    for q in &res.instantes[2..] {
        let d = 1e-5;
        let (v, a) = ((x(q.t + d) - x(q.t - d)) / (2. * d), (x(q.t + d) - 2. * x(q.t) + x(q.t - d)) / (d * d));
        assert!((q.juntas[&c].curso - (x(q.t) - r - l)).abs() < 0.05, "curso em {}: {}", q.t, q.juntas[&c].curso);
        assert!((q.juntas[&c].vel_curso - v).abs() < 0.02 * w * r, "velocidade em {}: {} e {v}", q.t, q.juntas[&c].vel_curso);
        // o motor dá a potência que acelera o pistão: T·ω = m·a·v
        let torque = 0.5 * a * v / w * 1e-6;
        assert!((q.juntas[&j].comando - torque).abs() < 0.03 * 0.5 * w * w * r * r * 1e-6, "torque em {}: {} e {torque}", q.t, q.juntas[&j].comando);
    }
}

/// Came circular excêntrico (R 20, 5 mm fora do eixo) com o seguidor em cima: o centro do rolete anda
/// num círculo de R + ρ, y = e·senθ + √((R + ρ)² − e²·cos²θ), e o torque que segura o peso é m·g·dy/dθ.
#[test]
fn came_levanta_o_seguidor_com_o_curso_e_o_torque_da_formula() {
    for rho in [5., 0.] {
        let y = |g: f64| {
            let q = g.to_radians();
            5. * q.sin() + ((20f64 + rho).powi(2) - (5. * q.cos()).powi(2)).sqrt()
        };
        let mut m = M::nova();
        m.ce.gravidade = [0., -G, 0.];
        let (came, seg) = (m.peca(1e-6, [0.; 3], 1e-3), m.peca(2., [0., y(0.), 0.], 500.));
        let z = [0., 0., 1.];
        let j = m.junta(JointKind::Revolute, m.base, came, [0.; 3], z);
        let c = m.junta(JointKind::Prismatic, m.base, seg, [0., y(0.), 0.], Y);
        let profile = (0..3600).map(|i| (i as f64 / 10.).to_radians()).map(|t| [5. + 20. * t.cos(), 20. * t.sin(), 0.]).collect();
        m.a.add_joint(
            JointKind::Cam { profile, radius: rho.to_string() },
            JRef { comp: came, frame: JFrame::from_axis([0.; 3], z) },
            JRef { comp: seg, frame: JFrame::from_axis([0., y(0.), 0.], z) },
        );
        for g in [10., 40., 90., 150.] {
            assert!(levar_a(&mut m.a, j, Grau::Giro, g).converged, "rolete {rho}, {g}°");
            let e = equilibrio(&m.a, &m.ce, &[(j, Grau::Giro)]).unwrap();
            assert!((e.juntas[&c].curso - (y(g) - y(0.))).abs() < 0.01, "rolete {rho}, {g}°: curso {}", e.juntas[&c].curso);
            let t = 2. * G * (y(g + 0.01) - y(g - 0.01)) / 0.02f64.to_radians() * 1e-6;
            assert!((e.juntas[&j].comando - t).abs() < 0.01 * 0.1, "rolete {rho}, {g}°: {} e {t}", e.juntas[&j].comando);
        }
    }
}

#[test]
fn engrenagem_soma_a_inercia_pela_razao_ao_quadrado() {
    let mut m = M::nova();
    m.ce.gravidade = [0.; 3];
    let (p, c) = (m.peca(1., [0.; 3], 200.), m.peca(3., [90., 0., 0.], 5000.));
    let jp = m.junta(JointKind::Revolute, m.base, p, [0.; 3], Y);
    let jc = m.junta(JointKind::Revolute, m.base, c, [90., 0., 0.], Y);
    m.a.add_coupling(CouplingKind::Gear, jp, jc, "-1/3");
    m.ce.esforcos = vec![EsforcoJunta { junta: jp, grau: Grau::Giro, formula: "0.01".into() }];
    let r = m.roda(0.5, 5);
    let alfa = 0.01e6 / (200. + 5000. / 9.);
    let u = &r.instantes[5].juntas;
    perto(u[&jp].vel_giro.to_radians(), alfa * 0.5, 0.003, "pinhão");
    perto(u[&jc].vel_giro, -u[&jp].vel_giro / 3., 1e-3, "coroa");
}

#[test]
fn parafuso_segura_o_peso_com_o_torque_do_passo() {
    let mut m = M::nova();
    let p = m.peca(10., [0.; 3], 1000.);
    let j = m.junta(JointKind::Screw { pitch: "5".into() }, m.base, p, [0.; 3], [0., 0., 1.]);
    let e = equilibrio(&m.a, &m.ce, &[(j, Grau::Giro)]).unwrap();
    perto(e.juntas[&j].comando.abs(), 10. * G / 1e3 * 5. / TAU / 1e3, 1e-3, "T = W·p/2π");
    // com atrito acima do avanço da rosca ele não desce sozinho; com menos, desce
    let raio = 5.;
    let tan = 5. / (TAU * raio);
    for (mi, anda) in [(tan * 1.1, false), (tan * 0.7, true)] {
        m.ce.atritos = vec![AtritoJunta { junta: j, mi, raio }];
        let r = m.roda(0.3, 3);
        assert_eq!(r.instantes[3].juntas[&j].giro.abs() > 5., anda, "µ = {mi}: {}", r.instantes[3].juntas[&j].giro);
    }
}

#[test]
fn batente_para_a_peca_e_segura_o_peso_dela() {
    let mut m = M::nova();
    let p = m.peca(2., [200., 0., 0.], 5000.);
    let j = m.junta(JointKind::Revolute, m.base, p, [0.; 3], Y);
    m.mudar(j).limites.angulo = Faixa::nova(-30., 30.);
    let r = m.roda(1., 20);
    let f = r.instantes[20].juntas[&j];
    perto(f.giro.abs(), 30., 0.002, "para no limite");
    assert!(f.vel_giro.abs() < 0.1);
    perto(f.batente.abs(), 2. * G / 1e3 * 0.2 * 30f64.to_radians().cos(), 0.01, "torque do batente");
    assert!(f.batente * f.giro < 0., "o batente empurra de volta");
}

#[test]
fn bloco_na_rampa_desliza_como_a_teoria_ou_fica_parado() {
    let q = 25f64.to_radians();
    for mi in [0., 0.2, 0.6] {
        let mut m = M::nova();
        let p = m.peca(1.5, [0., 0., 10.], 200.);
        m.ce.malhas.insert(m.base, caixa_malha([-600., -50., -20.], [600., 50., 0.]));
        m.ce.malhas.insert(p, caixa_malha([-20., -20., 0.], [20., 20., 20.]));
        m.ce.contatos = vec![Contato { a: m.base, b: p, atrito: mi, restituicao: 0. }];
        // a rampa é a gravidade inclinada
        m.ce.gravidade = [G * q.sin(), 0., -G * q.cos()];
        let r = m.roda(0.3, 3);
        let u = &r.instantes[3];
        let a = (G * (q.sin() - mi * q.cos())).max(0.);
        let x = u.lugares[&p].origin;
        assert!((x[0] - a * 0.045).abs() < 0.01 * G * 0.045, "µ {mi}: andou {} e a teoria diz {}", x[0], a * 0.045);
        assert!(x[2].abs() < 0.05, "não afunda: {}", x[2]);
        perto(u.contatos[0].forca[2], 1.5 * G / 1e3 * q.cos(), 0.02, "força normal");
    }
}

#[test]
fn bloco_quica_com_a_restituicao_pedida() {
    let mut m = M::nova();
    let p = m.peca(1., [0., 0., 110.], 500.);
    m.a.node_mut(p).unwrap().placement.origin[2] = 100.;
    m.ce.malhas.insert(m.base, caixa_malha([-50., -50., -20.], [50., 50., 0.]));
    m.ce.malhas.insert(p, caixa_malha([-10., -10., 0.], [10., 10., 20.]));
    m.ce.massas.get_mut(&p).unwrap().centro = [0., 0., 10.];
    m.ce.contatos = vec![Contato { a: m.base, b: p, atrito: 0., restituicao: 0.5 }];
    let r = m.roda(0.36, 180);
    let bate = (2. * 100. / G).sqrt();
    let alto = r.instantes.iter().filter(|q| q.t > bate + 0.01).map(|q| q.lugares[&p].origin[2]).fold(0., f64::max);
    perto(alto, 25., 0.08, "volta a e²·h");
}

/// Trava por gravidade: a rampa corre e levanta a lingueta, que cai no encaixe depois dela.
#[test]
fn rampa_levanta_a_lingueta_e_ela_cai_sozinha_no_encaixe() {
    let mut m = M::nova();
    let l = m.peca(0.2, [50., 0., 3.], 200.);
    let c = m.peca(5., [100., 30., -20.], 1000.);
    let jl = m.junta(JointKind::Revolute, m.base, l, [0., 0., 3.], Y);
    m.mudar(jl).limites.angulo = Faixa::nova(-40., 0.);
    let jc = m.junta(JointKind::Prismatic, m.base, c, [100., 30., -20.], Y);
    // cunha que passa de lado: sobe 12 mm em 40 e cai na vertical atrás
    let v: Vec<V3> = [130., 70.].iter().flat_map(|x| [[*x, 10., -10.], [*x, 50., -10.], [*x, 50., 10.], [*x, 10., -2.]]).collect();
    let t = vec![[0, 1, 2], [0, 2, 3], [4, 6, 5], [4, 7, 6], [0, 5, 1], [0, 4, 5], [1, 6, 2], [1, 5, 6], [2, 7, 3], [2, 6, 7], [3, 4, 0], [3, 7, 4]];
    m.ce.malhas.insert(c, MalhaContato { v, t });
    m.ce.malhas.insert(l, caixa_malha([-5., -5., 0.], [100., 5., 6.]));
    m.ce.contatos = vec![Contato { a: c, b: l, atrito: 0.1, restituicao: 0. }];
    m.mudar(jc).drive_len = Some("-100*t".into());
    let r = m.roda(0.8, 80);
    let sobe = r.instantes.iter().map(|q| q.juntas[&jl].giro.abs()).fold(0., f64::max);
    assert!((5. ..8.5).contains(&sobe), "a rampa levanta a lingueta: {sobe}°");
    assert!(r.instantes.iter().any(|q| q.contatos.iter().any(|c| norm(c.forca) > 0.3)), "há força no contato");
    assert!(r.instantes[80].juntas[&jl].giro.abs() < 0.1, "caiu sozinha: {}", r.instantes[80].juntas[&jl].giro);
    // sem gravidade ela não volta
    m.ce.gravidade = [0.; 3];
    assert!(m.roda(0.8, 8).instantes[8].juntas[&jl].giro.abs() > 1.);
}

#[test]
fn porta_com_dobradica_em_cunha_fecha_sozinha_se_o_atrito_for_baixo() {
    // folha de 13,6 kg com 900 mm e a cunha que sobe 75,4 mm por volta, solta a 80°
    let porta = |mi: f64| {
        let mut m = M::nova();
        let p = m.peca(13.6, [450., 0., 0.], 13.6 * 900. * 900. / 12.);
        let j = m.junta(JointKind::Screw { pitch: "75.4".into() }, m.base, p, [0.; 3], [0., 0., 1.]);
        m.mudar(j).limites.angulo = Faixa::nova(0., 90.);
        levar_a(&mut m.a, j, Grau::Giro, 80.);
        m.ce.atritos = vec![AtritoJunta { junta: j, mi, raio: 12. }];
        let e = equilibrio(&m.a, &Cenario { atritos: vec![], ..m.ce.clone() }, &[(j, Grau::Giro)]).unwrap();
        perto(e.juntas[&j].comando.abs(), 13.6 * G / 1e3 * 75.4 / TAU / 1e3, 1e-3, "torque que fecha");
        let r = m.roda(4., 40);
        r.instantes[40].juntas[&j].giro
    };
    assert!(porta(0.05).abs() < 0.5, "fecha");
    assert!(porta(1.2) > 79., "com muito atrito fica onde parou");
}

#[test]
fn apoio_sobrando_avisa_que_a_divisao_nao_e_unica() {
    let mut m = M::nova();
    let p = m.peca(4., [200., 0., 0.], 1000.);
    let j = [0., 300.].map(|z| m.junta(JointKind::Revolute, m.base, p, [0., 0., z], [0., 0., 1.]));
    let r = m.roda(0.01, 1);
    assert!(r.hiperestatico);
    // a soma continua certa
    perto(j.iter().map(|j| r.instantes[1].juntas[j].forca[2]).sum(), 4. * G / 1e3, 1e-3, "peso");
}

#[test]
fn peca_sem_massa_e_passo_ruim_sao_recusados() {
    let mut m = M::nova();
    m.peca(0., [0.; 3], 0.);
    assert!(simular(&m.a, &m.ce, 0.1, 1, |_| true).unwrap_err().contains("sem massa"));
    m.ce.passo = 0.;
    assert!(simular(&m.a, &m.ce, 0.1, 1, |_| true).is_err());
}

#[test]
fn batida_entre_dois_quadros_aparece_no_toque_com_o_impulso_certo() {
    let mut m = M::nova();
    let b = m.peca(2., [0., 0., 50.], 500.);
    m.junta(JointKind::Prismatic, m.base, b, [0., 0., 50.], [0., 0., 1.]);
    let cubo = |c: [f64; 3], l: f64| {
        let v = (0..8).map(|i| [c[0] + l * ((i & 1) as f64 - 0.5), c[1] + l * ((i >> 1 & 1) as f64 - 0.5), c[2] + l * ((i >> 2) as f64 - 0.5)]).collect();
        let t = vec![[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]];
        MalhaContato { v, t }
    };
    m.ce.gravidade = [0., 0., -G];
    m.ce.malhas = [(m.base, cubo([0., 0., -20.], 40.)), (b, cubo([0., 0., 50.], 20.))].into_iter().collect();
    m.ce.contatos = vec![Contato { a: m.base, b, atrito: 0., restituicao: 0. }];
    // cai 40 mm e para: um quadro só, no fim
    let r = m.roda(0.2, 1);
    let t = r.toques[0].as_ref().expect("tocou");
    let queda = (0.08 / 9.80665f64).sqrt();
    assert!((t.tocou - queda).abs() < 0.004, "{}", t.tocou);
    let esperado = 2. * 9.80665 * 0.2;
    assert!((t.impulso - esperado).abs() < 0.05 * esperado, "{} e {esperado}", t.impulso);
    assert!(t.forca.valor > 2. * 9.80665, "{}", t.forca.valor);
}

/// Caixa alinhada, com a normal para fora.
fn bloco(lo: V3, hi: V3) -> MalhaContato {
    let v = (0..8).map(|i| std::array::from_fn(|k| if i >> k & 1 == 1 { hi[k] } else { lo[k] })).collect();
    let t = vec![[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]];
    MalhaContato { v, t }
}

fn toques_de(a: &MalhaContato, b: &MalhaContato, pb: Placement, margem: f64) -> Vec<(V3, V3, f64)> {
    let (la, lb, pa) = (Pele::nova(a), Pele::nova(b), Placement::default());
    let mut o = vec![];
    toques(&lb, &pb, &la, a, &pa, margem, &mut o);
    quinas(&lb, &pb, &la, &pa, margem, &mut o);
    let mut i = vec![];
    toques(&la, &pa, &lb, b, &pb, margem, &mut i);
    o.extend(i.into_iter().map(|(p, n, d)| (p, vezes(n, -1.), d)));
    o
}

/// Um bloco pousado de través na borda de outro só é empurrado para cima, nunca de lado, mesmo com 0,02 mm
/// de entrada; e duas quinas cruzadas se acham.
#[test]
fn contato_na_quina_so_empurra_na_direcao_que_as_faces_deixam() {
    let base = bloco([0., 0., 0.], [100., 100., 20.]);
    let cima = bloco([-30., 40., 0.], [60., 46., 10.]);
    let l = toques_de(&base, &cima, Placement { origin: [0., 0., 19.98], ..Default::default() }, 0.3);
    assert!(!l.is_empty());
    assert!(l.iter().all(|x| x.1[2] > 0.99 && (x.2 + 0.02).abs() < 1e-6), "{l:?}");
    // duas cunhas em cruz, quina com quina: 90° no topo, a de cima virada para baixo e a 90° dela
    let cunha = |z: f64| MalhaContato { v: vec![[-50., -20., 0.], [50., -20., 0.], [-50., 20., 0.], [50., 20., 0.], [-50., 0., z], [50., 0., z]], t: if z > 0. { vec![[0, 1, 5], [0, 5, 4], [2, 4, 5], [2, 5, 3], [0, 2, 3], [0, 3, 1], [0, 4, 2], [1, 3, 5]] } else { vec![[0, 5, 1], [0, 4, 5], [2, 5, 4], [2, 3, 5], [0, 3, 2], [0, 1, 3], [0, 2, 4], [1, 5, 3]] } };
    let pb = Placement { origin: [0.33, 0.41, 40.1], rot: [[0., -1., 0.], [1., 0., 0.], [0., 0., 1.]] };
    let l = toques_de(&cunha(20.), &cunha(-20.), pb, 0.3);
    assert!(l.iter().any(|x| x.1[2] > 0.999 && (x.2 - 0.1).abs() < 1e-6), "{l:?}");
}

/// Bloco pesado que corre e levanta um leve por uma rampa de 45°: quase não perde velocidade, porque só
/// entrega ao leve a energia dele. Um choque de frente, que não existe, o faria parar.
#[test]
fn rampa_levanta_o_leve_sem_parar_o_pesado() {
    let mut m = M::nova();
    m.ce.gravidade = [0., 0., -G];
    let (p, l) = (m.peca(10., [0.; 3], 1e4), m.peca(0.1, [0.; 3], 10.));
    let jp = m.junta(JointKind::Prismatic, m.base, p, [0.; 3], [1., 0., 0.]);
    let jl = m.junta(JointKind::Prismatic, m.base, l, [0.; 3], [0., 0., 1.]);
    // rampa de z = 0 em x = 0 até z = 10 em x = −10; o leve fica em x de 5 a 11
    let rampa = MalhaContato { v: vec![[0., -5., 0.], [0., 5., 0.], [-10., -5., 10.], [-10., 5., 10.], [-60., -5., 10.], [-60., 5., 10.], [-60., -5., 0.], [-60., 5., 0.]], t: vec![[0, 1, 3], [0, 3, 2], [2, 3, 5], [2, 5, 4], [4, 5, 7], [4, 7, 6], [6, 7, 1], [6, 1, 0], [0, 2, 4], [0, 4, 6], [1, 7, 5], [1, 5, 3]] };
    m.ce.malhas = [(p, rampa), (l, bloco([5., -20., 0.5], [11., 20., 6.5]))].into_iter().collect();
    m.ce.contatos = vec![Contato { a: p, b: l, atrito: 0., restituicao: 0. }];
    m.ce.inicio = vec![(jp, Grau::Curso, 500.)];
    m.a.joints.iter_mut().find(|j| j.id == jl).unwrap().limites.faixa_mut(Grau::Curso).min = Limite { ligado: true, valor: 0. };
    let r = m.roda(0.06, 60);
    // subiu a rampa toda: 9,5 mm acima do começo
    let alto = r.instantes.iter().map(|i| i.juntas[&jl].curso).fold(0., f64::max);
    assert!(alto > 9.4, "{alto}");
    let v = r.instantes.last().unwrap().juntas[&jp].vel_curso;
    // ½·10·500² contra ½·0,1·500²: sobra pelo menos 98 % da velocidade
    assert!(v > 0.98 * 500. && v <= 500.1, "{v}");
}

/// O fim de curso e a parede discordam: não cabe a peça entre os dois. Ela fica presa e parada, com força
/// limitada, em vez de ganhar um empurrão cada vez maior.
#[test]
fn apoios_que_discordam_nao_inventam_energia() {
    let mut m = M::nova();
    let p = m.peca(1., [0., 0., 5.], 100.);
    let j = m.junta(JointKind::Prismatic, m.base, p, [0.; 3], [0., 0., 1.]);
    m.mudar(j).limites.faixa_mut(Grau::Curso).max = Limite { ligado: true, valor: 0. };
    // o chão já está 0,5 mm acima da base da peça
    m.ce.malhas = [(m.base, bloco([-50., -50., -20.], [50., 50., 0.5])), (p, bloco([-10., -10., 0.], [10., 10., 10.]))].into_iter().collect();
    m.ce.contatos = vec![Contato { a: m.base, b: p, atrito: 0.3, restituicao: 0. }];
    let r = m.roda(0.5, 50);
    for i in &r.instantes {
        assert!(i.juntas[&j].curso.abs() < 0.6 && i.juntas[&j].vel_curso.abs() < 1., "{:?}", i.juntas[&j]);
        assert!(i.contatos.iter().all(|c| norm(c.forca) < 11.), "{:?}", i.contatos);
    }
}

/// Pino apertado entre duas rampas com muito atrito: emperra. O contato pode segurar ou soltar, mas nunca
/// devolver mais energia do que o peso e a velocidade de partida deram.
#[test]
fn peca_emperrada_nao_ganha_energia() {
    for mi in [0.15, 0.6, 1.5] {
        let mut m = M::nova();
        let p = m.peca(2., [0., 0., 0.], 2000.);
        m.junta(JointKind::Planar, m.base, p, [0.; 3], [0., 1., 0.]);
        // cunha de 20 mm que entra num vão em V de paredes a 80°
        let v = |s: f64| {
            let (a, b) = ([s * 10., -30., 0.], [s * 20., -30., 57.]);
            let mut v = vec![a, b, [s * 60., -30., 57.], [s * 60., -30., 0.]];
            v.extend(v.clone().iter().map(|p| [p[0], 30., p[2]]));
            let mut t = vec![[0, 1, 2], [0, 2, 3], [4, 6, 5], [4, 7, 6], [0, 4, 5], [0, 5, 1], [1, 5, 6], [1, 6, 2], [2, 6, 7], [2, 7, 3], [3, 7, 4], [3, 4, 0]];
            if s < 0. {
                t.iter_mut().for_each(|t| t.swap(1, 2));
            }
            (v, t)
        };
        let ((mut va, mut ta), (vb, tb)) = (v(1.), v(-1.));
        ta.extend(tb.iter().map(|t| t.map(|i: u32| i + 8)));
        va.extend(vb);
        m.ce.malhas = [(m.base, MalhaContato { v: va, t: ta }), (p, bloco([-14., -20., 30.], [14., 20., 60.]))].into_iter().collect();
        m.ce.contatos = vec![Contato { a: m.base, b: p, atrito: mi, restituicao: 0. }];
        let r = m.roda(0.5, 100);
        let e0 = r.instantes[0].cinetica + r.instantes[0].potencial;
        for i in &r.instantes {
            assert!(i.cinetica + i.potencial < e0 + 0.02, "mi {mi} t {}: {} contra {e0}", i.t, i.cinetica + i.potencial);
        }
    }
}

/// Prova com arquivo de verdade: `FENKRA_CENA=montagem.fka cargo test -p fenkra-montagem porta_real -- --ignored --nocapture`.
#[test]
#[ignore = "precisa do arquivo da montagem"]
fn porta_real_fecha_sem_ganhar_energia() {
    let arq = std::path::PathBuf::from(std::env::var("FENKRA_CENA").unwrap());
    let mut a = Assembly::from_json(&std::fs::read_to_string(&arq).unwrap()).unwrap();
    let (j, l) = (a.joints[0].id, a.joints[1].id);
    let (p, k) = (a.nodes[0].id, a.nodes[2].id);
    let mut ce = Cenario { contatos: vec![Contato { a: p, b: k, atrito: 0.15, restituicao: 0. }], atritos: vec![AtritoJunta { junta: j, mi: 0.1, raio: 12. }], ..Default::default() };
    carregar(&a, arq.parent(), &mut Default::default(), &mut ce).unwrap();
    levar_a(&mut a, j, Grau::Giro, -3.);
    for w in [30., 33., 34., 36., 40.] {
        ce.inicio = vec![(j, Grau::Giro, w)];
        let r = simular(&a, &ce, 0.4, 100, |_| true);
        match r {
            Ok(r) => {
                let m = r.instantes.iter().map(|i| i.cinetica).fold(0., f64::max);
                let f = r.instantes.last().unwrap();
                println!("{w}: energia máxima {m:.3} J, porta {:.3}, lingueta {:.3}, {:?}", f.juntas[&j].giro, f.juntas[&l].giro, r.toques);
            }
            Err(e) => println!("{w}: {e}"),
        }
    }
}

/// Eixo com motor: o atrito do mancal não muda a velocidade, mas o motor tem de vencê-lo (µ·r·F).
#[test]
fn atrito_pesa_no_motor_que_manda_no_movimento() {
    let (kg, mi, raio) = (4., 0.2, 10.);
    let mut m = M::nova();
    let p = m.peca(kg, [0.; 3], 500.);
    let j = m.junta(JointKind::Revolute, m.base, p, [0.; 3], Y);
    m.mudar(j).drive_angle = Some("90*t".into());
    let livre = m.roda(0.2, 20).instantes.last().unwrap().juntas[&j];
    m.ce.atritos = vec![AtritoJunta { junta: j, mi, raio }];
    let r = m.roda(0.2, 20).instantes.last().unwrap().juntas[&j];
    assert!(livre.comando.abs() < 1e-6, "{livre:?}");
    perto(r.vel_giro, 90., 1e-6, "velocidade");
    perto(r.comando, mi * raio * kg * G * 1e-6, 1e-3, "torque do motor");
}

/// Barra que cai no fim de curso: a pancada guardada leva a energia da queda, m·g·h.
#[test]
fn pancada_no_fim_de_curso_leva_a_energia_da_queda() {
    let mut m = M::nova();
    let p = m.peca(2., [300., 0., 0.], 15000.);
    let j = m.junta(JointKind::Revolute, m.base, p, [0.; 3], Y);
    m.mudar(j).limites.angulo = Faixa::nova(-30., 30.);
    let r = m.roda(0.6, 60);
    let b = &r.fins[&j];
    perto(b.energia, 2. * G * 150. * 1e-6, 0.03, "energia da pancada");
    assert!(b.pecas[&p].puxoes.iter().any(|x| x.origem == Origem::Junta(j)));
}
