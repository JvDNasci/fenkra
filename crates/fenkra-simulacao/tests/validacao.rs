// SPDX-License-Identifier: LGPL-2.1-or-later
//! B195: casos com solução conhecida. Cada teste imprime o valor de referência, o calculado e o erro em
//! cada tamanho de elemento (`cargo test -p fenkra-simulacao -- --nocapture`).

use fenkra_simulacao::medidas::{medir, Medidas};
use fenkra_simulacao::*;

const ACO: Material = Material { e: Some(200_000.), nu: 0.3, escoamento: Some(250.), densidade: 7.85 };

/// Caixa de `l` por `b` por `h` com um canto na origem.
fn caixa(l: f64, b: f64, h: f64) -> MalhaFechada {
    let p = |i: usize| [if i & 1 == 1 { l } else { 0. }, if i & 2 == 2 { b } else { 0. }, if i & 4 == 4 { h } else { 0. }];
    // faces: 0 x=0, 1 x=L, 2 y=0, 3 y=b, 4 z=0, 5 z=h
    let q = [[0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6]];
    let mut m = MalhaFechada { pos: (0..8).map(p).collect(), ..Default::default() };
    for (f, c) in q.iter().enumerate() {
        m.tri.push([c[0], c[1], c[2]]);
        m.tri.push([c[0], c[2], c[3]]);
        m.face.extend([f as u32; 2]);
    }
    assert!((m.volume() - l * b * h).abs() < 1e-6);
    m
}

/// Placa `l × b × t` centrada, com furo passante de raio `r`: 0 x−, 1 x+, 2 y−, 3 y+, 4 baixo, 5 cima, 6 furo.
fn placa_furada(l: f64, b: f64, t: f64, r: f64, n: usize) -> MalhaFechada {
    let n = n * 8;
    let mut m = MalhaFechada::default();
    // anel: cada ângulo tem um ponto no furo e um no contorno (nos cantos, o canto exato)
    let canto = (b / 2.).atan2(l / 2.);
    let ang = |i: usize| {
        let q = n / 4;
        let (s, k) = (i / q, i % q);
        // metade dos passos até o canto e metade depois, em cada quadrante
        let c = if s % 2 == 0 { canto } else { std::f64::consts::FRAC_PI_2 - canto };
        let h = q / 2;
        let a = if k < h { c * k as f64 / h as f64 } else { c + (std::f64::consts::FRAC_PI_2 - c) * (k - h) as f64 / h as f64 };
        s as f64 * std::f64::consts::FRAC_PI_2 + a
    };
    for z in [0., t] {
        for i in 0..n {
            let a = ang(i);
            m.pos.push([r * a.cos(), r * a.sin(), z]);
        }
        for i in 0..n {
            let a = ang(i);
            let e = (l / 2. / a.cos().abs().max(1e-12)).min(b / 2. / a.sin().abs().max(1e-12));
            m.pos.push([e * a.cos(), e * a.sin(), z]);
        }
    }
    let id = |z: usize, fora: usize, i: usize| (z * 2 * n + fora * n + i % n) as u32;
    let mut quad = |a: u32, b: u32, c: u32, d: u32, f: u32| {
        m.tri.push([a, b, c]);
        m.tri.push([a, c, d]);
        m.face.extend([f; 2]);
    };
    for i in 0..n {
        quad(id(1, 0, i), id(1, 1, i), id(1, 1, i + 1), id(1, 0, i + 1), 5);
        quad(id(0, 0, i), id(0, 0, i + 1), id(0, 1, i + 1), id(0, 1, i), 4);
        quad(id(0, 0, i), id(1, 0, i), id(1, 0, i + 1), id(0, 0, i + 1), 6);
        let am = (ang(i) + if i + 1 == n { std::f64::consts::TAU } else { ang(i + 1) }) / 2.;
        let lado = if (am.cos().abs() * b) > (am.sin().abs() * l) { if am.cos() > 0. { 1 } else { 0 } } else if am.sin() > 0. { 3 } else { 2 };
        quad(id(0, 1, i), id(0, 1, i + 1), id(1, 1, i + 1), id(1, 1, i), lado);
    }
    let v = m.volume();
    assert!((v / ((l * b - std::f64::consts::PI * r * r) * t) - 1.).abs() < 2e-3, "{v}");
    m
}

/// Gira em torno de (1, 2, 3).
fn girar(m: &mut MalhaFechada, a: f64) -> impl Fn([f64; 3]) -> [f64; 3] {
    let n = 14f64.sqrt();
    let k = [1. / n, 2. / n, 3. / n];
    let f = move |p: [f64; 3]| {
        let c = [k[1] * p[2] - k[2] * p[1], k[2] * p[0] - k[0] * p[2], k[0] * p[1] - k[1] * p[0]];
        let d = k[0] * p[0] + k[1] * p[1] + k[2] * p[2];
        [0, 1, 2].map(|i| p[i] * a.cos() + c[i] * a.sin() + k[i] * d * (1. - a.cos()))
    };
    for p in &mut m.pos {
        *p = f(*p);
    }
    f
}

fn roda(malha: MalhaFechada, fixas: Vec<u32>, cargas: Vec<Carga>, tamanho: f64) -> Resultado {
    let r = Interno.resolver(&Modelo { malha, material: ACO, fixas, cargas, tamanho }, &Controle::default()).unwrap();
    println!("  h {:6.2}  elem {:6}  nós {:6}  passos {:4}  u {:.5}  vm {:8.3}  longe {:8.3}  volume {:+.1e}  equilíbrio {:.1e}  {:.2} s", tamanho, r.elementos, r.nos, r.passos, r.desloc_max, r.vm_max, r.vm_longe, r.erro_volume, r.desequilibrio, r.segundos);
    r
}

fn erro(v: f64, reference: f64) -> f64 {
    let e = v / reference - 1.;
    println!("    referência {reference:.5}, calculado {v:.5}, erro {:+.2} %", e * 100.);
    e.abs()
}

/// Barra 100 × 10 × 10 puxada com 10 kN: σ = P/A = 100 MPa; δ = PL/AE = 1e4·100/(100·2e5) = 0,05 mm.
/// O engaste impede a contração lateral, o que encurta um pouco o alongamento (por isso 1 %).
#[test]
fn barra_tracionada() {
    for h in [10., 5., 2.5] {
        let r = roda(caixa(100., 10., 10.), vec![0], vec![Carga::Forca { faces: vec![1], vetor: [1e4, 0., 0.] }], h);
        assert!(erro(r.desloc_max, 0.05) < 0.01);
        assert!(r.desequilibrio < 1e-6);
        assert!((r.reacao_total[0] + 1e4).abs() < 0.01);
        // longe do engaste a tensão é a uniforme
        let m = r.pos.iter().zip(&r.vm).filter(|(p, _)| (p[0] - 50.).abs() < 6.).map(|x| *x.1).fold(0f32, f32::max);
        assert!((m - 100.).abs() < 0.5, "{m}");
    }
}

/// Viga 200 × 10 × 20 (altura em z), 1 kN para baixo na ponta. I = 10·20³/12 = 6666,67 mm⁴.
/// Flexão: PL³/3EI = 1000·8e6/(3·2e5·6666,67) = 2,0 mm. Cisalhamento: PL/(κGA), κ = 5/6,
/// G = 2e5/2,6 = 76923 MPa, A = 200 mm² → 2e5/(0,8333·76923·200) = 0,0156 mm. Total 2,0156 mm.
/// Tensão a meio vão: M c/I = 1000·100·10/6666,67 = 150 MPa.
#[test]
fn viga_engastada_converge() {
    let mut erros = vec![];
    for h in [20., 10., 5., 3.4] {
        let r = roda(caixa(200., 10., 20.), vec![0], vec![Carga::Forca { faces: vec![1], vetor: [0., 0., -1000.] }], h);
        // o deslocamento máximo inclui a parcela axial do giro da ponta: compara a flecha em z
        let w = r.pos.iter().zip(&r.desloc).filter(|(p, _)| p[0] > 199.99).map(|x| -x.1[2] as f64).sum::<f64>() / r.pos.iter().filter(|p| p[0] > 199.99).count() as f64;
        erros.push(erro(w, 2.0156));
        let s = r.pos.iter().zip(&r.vm).filter(|(p, _)| (p[0] - 100.).abs() < 0.01 && p[2] > 19.99).map(|x| *x.1 as f64).fold(0., f64::max);
        if h < 20. {
            assert!(erro(s, 150.) < 0.02);
        }
        assert!(r.desequilibrio < 1e-6);
    }
    assert!(erros[0] < 0.03, "um elemento na altura: {}", erros[0]);
    assert!(erros.last().unwrap() < &0.006);
}

/// A mesma viga girada no espaço dá o mesmo resultado: a grade segue as faces da peça.
#[test]
fn viga_girada_da_o_mesmo() {
    let reta = roda(caixa(200., 10., 20.), vec![0], vec![Carga::Forca { faces: vec![1], vetor: [0., 0., -1000.] }], 5.);
    let mut m = caixa(200., 10., 20.);
    let f = girar(&mut m, 0.7);
    let r = roda(m, vec![0], vec![Carga::Forca { faces: vec![1], vetor: f([0., 0., -1000.]) }], 5.);
    assert!((r.desloc_max / reta.desloc_max - 1.).abs() < 1e-3);
    assert!((r.vm_max / reta.vm_max - 1.).abs() < 1e-2);
}

/// Placa 200 × 100 × 4 com furo Ø10, tração de 100 MPa nas pontas. Na placa larga Kt → 3; com d/W = 0,1 o
/// ajuste de Heywood, Kt da seção líquida = 2 + (1 − d/W)³ = 2,729, dá pico de 2,729·100/(1 − 0,1) = 303,2
/// MPa, ou 3,03 vezes a tensão bruta.
#[test]
fn placa_com_furo_kt_perto_de_tres() {
    let mut erros = vec![];
    for h in [8., 4., 2.8, 2.] {
        let r = roda(placa_furada(200., 100., 4., 5., 24), vec![0], vec![Carga::Pressao { faces: vec![1], valor: -100. }], h);
        // na borda do furo, longe do engaste
        let s = r.pos.iter().zip(&r.vm).filter(|(p, _)| p[0].hypot(p[1]) < 5.01).map(|x| *x.1 as f64).fold(0., f64::max);
        println!("    Kt = {:.3} em {:?}", s / 100., r.onde_vm);
        erros.push(erro(s, 303.2));
        assert!(r.desequilibrio < 1e-6);
    }
    // com 8 mm (maior que o raio) o pico sai 17,8 % baixo: é a malha grosseira que a tela manda refinar.
    // Nas três seguintes o erro fica dentro de 5 % e cai
    assert!(erros[1..].iter().all(|e| *e < 0.05), "{erros:?}");
    assert!(erros[1] < erros[0] && erros[3] < erros[1], "{erros:?}");
}

/// Tubo com pressão por dentro: raio 20 a 30, p = 10 MPa. Lamé: σθ(a) = p(b²+a²)/(b²−a²) = 26 MPa e
/// σr(a) = −10; preso numa ponta e livre na outra (σz = 0), von Mises = √(26² + 26·10 + 10²) = 32,19 MPa.
/// Aqui quase toda célula é cortada: confere a integração na superfície curva.
#[test]
fn tubo_com_pressao_interna() {
    let n = 96;
    let (a, b, l) = (20., 30., 80.);
    let mut m = MalhaFechada::default();
    for (r, z) in [(a, 0.), (b, 0.), (a, l), (b, l)] {
        for i in 0..n {
            let t = std::f64::consts::TAU * (i as f64 + 0.3) / n as f64;
            m.pos.push([r * t.cos(), r * t.sin(), z]);
        }
    }
    let id = |anel: usize, i: usize| (anel * n + i % n) as u32;
    for i in 0..n {
        for (q, f) in [([id(0, i), id(0, i + 1), id(1, i + 1), id(1, i)], 0), ([id(2, i), id(3, i), id(3, i + 1), id(2, i + 1)], 1), ([id(0, i), id(2, i), id(2, i + 1), id(0, i + 1)], 2), ([id(1, i), id(1, i + 1), id(3, i + 1), id(3, i)], 3)] {
            m.tri.push([q[0], q[1], q[2]]);
            m.tri.push([q[0], q[2], q[3]]);
            m.face.extend([f; 2]);
        }
    }
    assert!(m.volume() > 0.);
    let mut ult = 1.;
    for h in [8., 5., 3.5] {
        let r = roda(m.clone(), vec![0], vec![Carga::Pressao { faces: vec![2], valor: 10. }], h);
        let v: Vec<f64> = r.pos.iter().zip(&r.vm).filter(|(p, _)| p[0].hypot(p[1]) < 20.01 && p[2] > 45. && p[2] < 70.).map(|x| *x.1 as f64).collect();
        let media = v.iter().sum::<f64>() / v.len() as f64;
        println!("    dispersão {:.2} a {:.2}", v.iter().copied().fold(f64::MAX, f64::min), v.iter().copied().fold(0., f64::max));
        ult = erro(media, 32.19);
        assert!(r.desequilibrio < 1e-6);
    }
    assert!(ult < 0.03);
}

/// Coluna 50 × 50 × 1000 pendurada pelo topo: δ = ρ g L²/2E = 7,85e-9·9806,65·1e6/(4e5) = 1,9245e-4 mm;
/// a reação é o peso, 7,85e-9·9806,65·2,5e6 = 192,45 N.
#[test]
fn peso_proprio() {
    let r = roda(caixa(50., 50., 1000.), vec![5], vec![Carga::Volume { aceleracao: [0., 0., -G] }], 25.);
    assert!(erro(r.desloc_max, 1.9245e-4) < 0.02);
    assert!(erro(r.reacao_total[2], 192.45) < 1e-3);
}

/// Força mais momento: carga fora do centro numa peça com furo; as reações fecham em força e momento.
#[test]
fn equilibrio_das_reacoes() {
    let r = roda(placa_furada(80., 60., 6., 12., 8), vec![6], vec![Carga::Forca { faces: vec![1], vetor: [300., -500., 700.] }, Carga::Pressao { faces: vec![5], valor: 0.2 }, Carga::Volume { aceleracao: [0., 0., -G] }], 5.);
    assert!(r.desequilibrio < 1e-6, "{}", r.desequilibrio);
    for k in 0..3 {
        assert!((r.carga_total[k] + r.reacao_total[k]).abs() < 1e-3);
    }
    assert!((r.carga_total[0] - 300.).abs() < 1e-3 && (r.carga_total[1] + 500.).abs() < 1e-3);
}

#[test]
fn duas_partes_e_uma_solta() {
    let mut m = caixa(10., 10., 10.);
    let o = caixa(10., 10., 10.);
    m.tri.extend(o.tri.iter().map(|t| t.map(|i| i + 8)));
    m.pos.extend(o.pos.iter().map(|p| [p[0] + 40., p[1], p[2]]));
    m.face.extend(o.face.iter().map(|f| f + 6));
    let md = Modelo { malha: m, material: ACO, fixas: vec![0], cargas: vec![Carga::Forca { faces: vec![1], vetor: [1., 0., 0.] }], tamanho: 5. };
    assert_eq!(Interno.resolver(&md, &Controle::default()).err(), Some(ErroSim::ParteSolta));
}

#[test]
fn malha_aberta_cancelamento_e_limite() {
    let mut m = caixa(10., 10., 10.);
    let md = |malha: MalhaFechada, h: f64| Modelo { malha, material: ACO, fixas: vec![0], cargas: vec![Carga::Forca { faces: vec![1], vetor: [1., 0., 0.] }], tamanho: h };
    let c = Controle::default();
    c.cancelar();
    assert_eq!(Interno.resolver(&md(m.clone(), 1.), &c).err(), Some(ErroSim::Cancelado));
    assert!(matches!(Interno.resolver(&md(m.clone(), 0.12), &Controle::default()), Err(ErroSim::MalhaGrande { .. })));
    m.tri.truncate(m.tri.len() - 1);
    m.face.truncate(m.tri.len());
    assert_eq!(Interno.resolver(&md(m, 2.), &Controle::default()).err(), Some(ErroSim::MalhaAberta));
}

#[test]
fn mede_espessura_e_vao() {
    let d = medir(&caixa(200., 100., 4.));
    assert!((d.espessura - 4.).abs() < 1e-6, "{d:?}");
    assert_eq!(d.vao, None);
    let av = |h| verificar::avisos(&d, h);
    assert!(av(2.).is_empty());
    assert!(matches!(av(4.)[..], [Aviso::Grosseira { .. }]));
    // duas chapas de 4 mm separadas por 1 mm
    let mut m = caixa(200., 100., 4.);
    let o = caixa(200., 100., 4.);
    m.tri.extend(o.tri.iter().map(|t| t.map(|i| i + 8)));
    m.pos.extend(o.pos.iter().map(|p| [p[0], p[1], p[2] + 5.]));
    m.face.extend(o.face.iter().map(|f| f + 6));
    assert!((medir(&m).vao.unwrap() - 1.).abs() < 1e-6);
}

/// B631: a ponta de um pino de 10 × 10 a 1 mm de uma chapa de 200 × 200. A face da ponta é 0,1 % da área:
/// a amostra geral não a vê, a medida por face vê, e o elemento de 8 avisa.
#[test]
fn folga_em_face_pequena_avisa() {
    let mut m = caixa(200., 200., 16.);
    for (b, d) in [([10., 10., 100.], [95., 95., 17.]), ([30., 200., 16.], [250., 0., 0.])] {
        let o = caixa(b[0], b[1], b[2]);
        let (n, f) = (m.pos.len() as u32, m.face.iter().max().unwrap() + 1);
        m.tri.extend(o.tri.iter().map(|t| t.map(|i| i + n)));
        m.pos.extend(o.pos.iter().map(|p| [0, 1, 2].map(|k| p[k] + d[k])));
        m.face.extend(o.face.iter().map(|x| x + f));
    }
    let d = medir(&m);
    assert!((d.vao.unwrap() - 1.).abs() < 1e-6, "{d:?}");
    let avisa = |h: f64| verificar::avisos(&d, h).iter().any(|a| matches!(a, Aviso::VaoEstreito { .. }));
    assert!(avisa(8.) && avisa(1.5) && !avisa(0.9));
}

/// Placa com furo Ø10 (raio 5): elemento de 8 avisa, de 2 não. Peça em L de canto vivo avisa sempre, mesmo
/// com cada face trazendo os próprios vértices, como a malha do corpo; caixa não tem côncavo nenhum.
#[test]
fn avisa_raio_pequeno_e_canto_vivo() {
    let d = medir(&placa_furada(200., 100., 4., 5., 24));
    assert!((d.raio_concavo.unwrap() - 5.).abs() < 0.1, "{d:?}");
    assert!(!d.canto_vivo);
    let pico = |d: &Medidas, h: f64| verificar::avisos(d, h).into_iter().filter(Aviso::pico_incerto).collect::<Vec<_>>();
    assert!(matches!(pico(&d, 8.)[..], [a @ Aviso::RaioPequeno { .. }] if (a.sugerido().unwrap() - 2.5).abs() < 0.05));
    assert!(pico(&d, 2.).is_empty());

    // L de 40 × 40 × 10 com abas de 10: canto vivo em (10, 10)
    let c = [[0., 0.], [40., 0.], [40., 10.], [10., 10.], [10., 40.], [0., 40.]];
    let mut m = MalhaFechada::default();
    let mut quad = |p: [[f64; 3]; 4], f: u32| {
        let n = m.pos.len() as u32;
        m.pos.extend(p);
        m.tri.extend([[n, n + 1, n + 2], [n, n + 2, n + 3]]);
        m.face.extend([f; 2]);
    };
    for i in 0..6 {
        let (a, b): ([f64; 2], [f64; 2]) = (c[i], c[(i + 1) % 6]);
        quad([[a[0], a[1], 0.], [b[0], b[1], 0.], [b[0], b[1], 10.], [a[0], a[1], 10.]], i as u32);
    }
    for q in [[0, 1, 2, 3], [0, 3, 4, 5]] {
        quad(q.map(|i: usize| [c[i][0], c[i][1], 10.]), 6);
        quad([q[3], q[2], q[1], q[0]].map(|i: usize| [c[i][0], c[i][1], 0.]), 7);
    }
    // 40·10 + 30·10 = 700 mm² por 10 de altura
    assert!((m.volume() - 7000.).abs() < 1e-6);
    let d = medir(&m);
    assert!(d.canto_vivo && d.raio_concavo.is_none(), "{d:?}");
    for h in [8., 2., 0.5] {
        assert_eq!(pico(&d, h), vec![Aviso::CantoVivo]);
    }
    let d = medir(&caixa(200., 100., 4.));
    assert!(!d.canto_vivo && d.raio_concavo.is_none());
}

#[test]
fn verificador_aponta_o_que_falta() {
    let md = Modelo { malha: caixa(10., 10., 10.), material: Material { nu: 0.3, ..Default::default() }, fixas: vec![], cargas: vec![], tamanho: 5. };
    assert_eq!(verificar(&md), vec![Problema::SemE, Problema::SemEscoamento, Problema::SemFixacao, Problema::SemCarga]);
    let md = Modelo { material: ACO, fixas: vec![0], cargas: vec![Carga::Pressao { faces: vec![0], valor: 0. }], ..md };
    assert_eq!(verificar(&md), vec![Problema::CargaNula, Problema::CargaSoNaFixa]);
}
