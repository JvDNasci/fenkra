// SPDX-License-Identifier: LGPL-2.1-or-later
//! Estrutura soldada com carga em vários sentidos contra a conta à mão.
//!
//! * pórtico em L (pilar e braço em tubo quadrado, chapa de base, filetes de 5 mm) feito pelos comandos;
//! * deslocamento, reação e tensão: conta à mão × pórtico de barras × sólido com os cordões;
//! * console com o tubo encostado na chapa e com 1 mm de folga. A grade não separa folga menor que o
//!   elemento, então a raiz do filete não se confere no sólido: vale a conta do cordão;
//! * esforço no cordão da base pelo método elástico, com a soma do cordão contra a carga.

use fenkra_core::*;
use fenkra_simulacao::{Carga, Controle, Interno, MalhaFechada, Material, Modelo, Resolvedor, Resultado};
use fenkra_solidos::st_portico::{analisar, modelo_da_estrutura, secoes};
use fenkra_solidos::{recompute, weld_beads, Status};

const E: f64 = 200_000.;
const F: f64 = 2000.;
/// altura do braço, comprimento do braço (eixo a ponta)
const H: f64 = 350.;
const L: f64 = 300.;
type V = [f64; 3];

fn casos() -> Vec<(&'static str, V)> {
    let (d, t) = (F / 2f64.sqrt(), F / 3f64.sqrt());
    vec![("+X", [F, 0., 0.]), ("-X", [-F, 0., 0.]), ("+Y", [0., F, 0.]), ("-Y", [0., -F, 0.]), ("+Z", [0., 0., F]), ("-Z", [0., 0., -F]), ("X+Y", [d, d, 0.]), ("X+Y-Z", [t, t, -t])]
}
fn s(x: &str) -> String {
    x.into()
}
fn norma(a: V) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
fn cruz(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn erro(a: f64, b: f64) -> f64 {
    100. * (a / b - 1.)
}
fn aco() -> Material {
    Material { e: Some(E), nu: 0.3, escoamento: Some(250.), densidade: 7.85 }
}

/// Conta à mão do L: trabalho virtual com flexão, torção e axial; `corte` soma a parcela do cortante.
fn desloc_a_mao(f: V, g: f64, corte: bool) -> V {
    desloc_com(f, g, corte, 4.)
}

fn desloc_com(f: V, g: f64, corte: bool, parede: f64) -> V {
    let (ac, ic, _, jc) = secoes::tubo_retangular(60., 60., parede);
    let (aa, ia, _, _) = secoes::tubo_retangular(50., 50., 4.);
    let k = |a: f64, l: f64| if corte { l / (g * a / 2.) } else { 0. };
    // o momento de X no pilar também gira o nó e baixa a ponta, e o de Z empurra a ponta em X
    let cruzado = L * H * H / (2. * E * ic);
    let xx = H.powi(3) / (3. * E * ic) + L / (E * aa) + k(ac, H);
    let yy = H.powi(3) / (3. * E * ic) + L.powi(3) / (3. * E * ia) + L * L * H / (g * jc) + k(ac, H) + k(aa, L);
    let zz = L.powi(3) / (3. * E * ia) + L * L * H / (E * ic) + H / (E * ac) + k(aa, L);
    [xx * f[0] - cruzado * f[2], yy * f[1], zz * f[2] - cruzado * f[0]]
}

/// Maior von Mises no pilar na altura `z` (canto do tubo): N, M e V de viga e torção de Bredt.
fn tensao_a_mao(f: V, z: f64) -> f64 {
    let (a, i, _, _) = secoes::tubo_retangular(60., 60., 4.);
    let m = cruz([L, 0., H - z], f);
    let tt = m[2].abs() / (2. * 56. * 56. * 4.);
    let mut pior = 0f64;
    // face com normal X (cortante de Y corre nela) e com normal Y, nos quatro cantos
    for (sx, sy) in [(1., 1.), (1., -1.), (-1., 1.), (-1., -1.)] {
        let sig = f[2] / a + m[0] * sy * 30. / i - m[1] * sx * 30. / i;
        for v in [f[0].abs(), f[1].abs()] {
            let tau = tt + v * (60. * 4. * 28.) / (i * 8.);
            pior = pior.max((sig * sig + 3. * tau * tau).sqrt());
        }
    }
    pior
}

fn membro(d: &mut Document, a: V, b: V, lado: &str, parede: &str, recuo: &str) -> Id {
    let l = CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(a), b: PointRef::Fixed(b), start: s("0"), end: s("0") }));
    d.add_feature(FeatureKind::StructMember(StructMember {
        paths: vec![l],
        family: s("Tubo quadrado"),
        designation: format!("{lado}x{parede}"),
        kind: SectionKind::TuboQuadrado,
        dims: vec![s(lado), s(parede)],
        anchor: 0,
        angle: s("0"),
        off_x: s("0"),
        off_y: s("0"),
        ext1: s(recuo),
        ext2: s("0"),
        corner: CornerMode::Nenhum,
        gap: s("0"),
        joints: vec![],
        material: String::new(),
        mirror: false,
        tube_bend: None,
        fit: Default::default(),
    }))
}

fn soldar(d: &mut Document, a: &[V], b: V) -> Id {
    let mut w = StructWeld::novo("5");
    w.mode = BeadMode::Solido;
    for p in a {
        w.adicionar(*p, None);
    }
    w.picking_b = true;
    w.adicionar(b, None);
    d.add_feature(FeatureKind::StructWeld(w))
}

fn estrutura() -> Document {
    estrutura_com("4")
}

fn estrutura_com(parede: &str) -> Document {
    let mut d = Document::new("L soldado");
    membro(&mut d, [0.; 3], [0., 0., 400.], "60", parede, "0");
    membro(&mut d, [0., 0., H], [L, 0., H], "50", "4", "-30");
    d.add_feature(FeatureKind::StructPlate(StructPlate::nova([0.; 3], "16", "50")));
    let s1 = soldar(&mut d, &[[30., 0., 200.], [-30., 0., 200.], [0., 30., 200.], [0., -30., 200.]], [60., 0., 0.]);
    let s2 = soldar(&mut d, &[[150., 25., H], [150., -25., H], [150., 0., H + 25.], [150., 0., H - 25.]], [30., 0., 200.]);
    let r = recompute(&d);
    for id in [s1, s2] {
        assert_eq!(r.status[&id], Status::Ok, "{:?}", r.status[&id]);
    }
    d
}

fn malha_do_corpo(k: &fenkra_kernel::Mesh) -> MalhaFechada {
    let mut m = MalhaFechada { pos: k.positions.chunks(3).map(|p| [p[0] as f64, p[1] as f64, p[2] as f64]).collect(), ..Default::default() };
    for f in 0..k.face_ranges.len() {
        let fim = k.face_ranges.get(f + 1).map_or(k.indices.len(), |x| *x as usize);
        for t in k.indices[k.face_ranges[f] as usize..fim].chunks(3) {
            m.tri.push([t[0], t[1], t[2]]);
            m.face.push(f as u32);
        }
    }
    m
}

fn faces_onde(m: &MalhaFechada, f: impl Fn(V) -> bool) -> Vec<u32> {
    let mut bons: std::collections::BTreeMap<u32, bool> = Default::default();
    for t in 0..m.tri.len() {
        let ok = m.pontos(t).iter().all(|p| f(*p));
        *bons.entry(m.face[t]).or_insert(true) &= ok;
    }
    bons.into_iter().filter(|x| x.1).map(|x| x.0).collect()
}

fn resolver(m: &MalhaFechada, fixas: &[u32], carga: &[u32], f: V, tamanho: f64) -> Resultado {
    let mo = Modelo { malha: m.clone(), material: aco(), fixas: fixas.to_vec(), cargas: vec![Carga::Forca { faces: carga.to_vec(), vetor: f }], tamanho };
    Interno.resolver(&mo, &Controle::default()).expect("simulação")
}

/// Deslocamento médio dos vértices que passam em `f`.
fn medio(r: &Resultado, f: impl Fn(V) -> bool) -> V {
    let (mut u, mut n) = ([0.; 3], 0.);
    for (p, d) in r.pos.iter().zip(&r.desloc) {
        if f(p.map(|x| x as f64)) {
            (0..3).for_each(|k| u[k] += d[k] as f64);
            n += 1.;
        }
    }
    u.map(|x| x / n)
}

fn vm_na_faixa(r: &Resultado, f: impl Fn(V) -> bool) -> f64 {
    r.pos.iter().zip(&r.vm).filter(|(p, _)| f(p.map(|x| x as f64))).map(|(_, v)| *v as f64).fold(0., f64::max)
}

fn despejar(r: &Resultado, nome: &str) {
    let Ok(p) = std::env::var("PROVA_SAIDA") else { return };
    let mut t = String::new();
    for i in 0..r.pos.len() {
        let (p, d) = (r.pos[i], r.desloc[i]);
        t += &format!("v {} {} {} {} {} {} {}\n", p[0], p[1], p[2], d[0], d[1], d[2], r.vm[i]);
    }
    for q in &r.tri {
        t += &format!("f {} {} {}\n", q[0], q[1], q[2]);
    }
    std::fs::write(format!("{p}/{nome}.txt"), t).unwrap();
}

#[test]
fn portico_em_l_contra_a_conta_a_mao() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (p0, _) = modelo_da_estrutura(&estrutura()).unwrap();
    println!("nós {} barras {}", p0.nos.len(), p0.barras.len());
    println!("caso | desloc. à mão | pórtico | reação F | reação M esperada | pórtico");
    for (nome, f) in casos() {
        let mut p = p0.clone();
        let no = |p: &fenkra_solidos::st_portico::Portico, q: V| p.nos.iter().position(|n| norma([n.p[0] - q[0], n.p[1] - q[1], n.p[2] - q[2]]) < 0.05).expect("nó");
        let (b, t) = (no(&p, [0.; 3]), no(&p, [L, 0., H]));
        p.nos[b].apoio = [true; 6];
        (0..3).for_each(|k| p.nos[t].carga[k] = f[k]);
        let r = analisar(&p).unwrap();
        let (u, um) = (r.deslocamentos[t], desloc_a_mao(f, 77_000., false));
        let me = cruz([L, 0., H], f);
        let re = r.reacoes[b];
        println!("{nome} | {um:.4?} | {:.4?} | {:.1?} | {me:.0?} | {:.0?}", &u[..3], &re[..3], &re[3..]);
        for k in 0..3 {
            assert!((u[k] - um[k]).abs() < 1e-4 * norma(um), "{nome} desloc {k}: {} {}", u[k], um[k]);
            assert!((re[k] + f[k]).abs() < 1e-3 * F, "{nome} força {k}");
            assert!((re[k + 3] + me[k]).abs() < 1e-3 * F * L, "{nome} momento {k}");
        }
    }
}

#[test]
fn solido_em_l_com_cordoes_contra_a_conta_a_mao() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let d = estrutura();
    let r = recompute(&d);
    println!("corpos {} volume {:.0}; cordões {:?}", r.bodies.len(), r.bodies[0].mass.volume, weld_beads(&d).iter().map(|b| (b.comprimento_total(), b.volume)).collect::<Vec<_>>());
    let m = malha_do_corpo(&r.bodies[0].mesh);
    let fixas = faces_onde(&m, |p| (p[2] + 16.).abs() < 1e-3);
    let carga = faces_onde(&m, |p| (p[0] - L).abs() < 1e-3);
    assert!(!fixas.is_empty() && !carga.is_empty(), "{fixas:?} {carga:?}");
    println!("caso | à mão (mm) | sólido (mm) | dif. na direção da força % | vm à mão z=150 | vm sólido | dif % | reação | deseq.");
    for (nome, f) in casos().into_iter().filter(|c| !c.0.starts_with('-')) {
        let q = resolver(&m, &fixas, &carga, f, 8.);
        let (u, um) = (medio(&q, |p| (p[0] - L).abs() < 0.01), desloc_a_mao(f, E / 2.6, true));
        let na = |v: V| (v[0] * f[0] + v[1] * f[1] + v[2] * f[2]) / F;
        let (vm, vt) = (vm_na_faixa(&q, |p| (p[2] - 150.).abs() < 5. && p[0].abs() < 31.), tensao_a_mao(f, 150.));
        // a parede fina do pilar cede em Y e Z: só o sentido que não passa por ela segue a viga
        assert!(q.desequilibrio < 1e-6, "{nome}");
        if nome.ends_with('X') {
            assert!(erro(na(u), na(um)).abs() < 4. && erro(vm, vt).abs() < 4., "{nome}");
        }
        println!("{nome} | {um:.4?} | {u:.4?} | {:.1} | {vt:.1} | {vm:.1} | {:.1} | {:.1?} | {:.1e} | nós {} {:.0}s vol {:.1e} vm_max {:.0} em {:.0?}", erro(na(u), na(um)), erro(vm, vt), q.reacao_total, q.desequilibrio, q.nos, q.segundos, q.erro_volume, q.vm_max, q.onde_vm);
        despejar(&q, &format!("L_{nome}"));
    }
}

/// Console de tubo 60x60x4 na chapa de 160x160x16: perfil (raio, z) levado em volta do quadrado.
fn console(folga: f64, solda: bool) -> MalhaFechada {
    let h = 400.;
    let mut c = vec![[0., -16.], [80., -16.], [80., 0.]];
    if solda {
        c.extend([[35., 0.], [30., 5.]]);
    } else {
        c.push([30., 0.]);
    }
    c.extend([[30., h], [26., h]]);
    if folga > 0. {
        c.extend([[26., folga], [30., folga], [30., 0.]]);
    } else {
        c.push([26., 0.]);
    }
    c.push([0., 0.]);
    let mut m = MalhaFechada::default();
    let q = [[1., 1.], [-1., 1.], [-1., -1.], [1., -1.]];
    for (j, w) in c.windows(2).enumerate() {
        for l in 0..4 {
            let p = |a: [f64; 2], k: usize| [a[0] * q[k % 4][0], a[0] * q[k % 4][1], a[1]];
            let (a, b, cc, d) = (p(w[0], l), p(w[0], l + 1), p(w[1], l + 1), p(w[1], l));
            for t in [[a, b, cc], [a, cc, d]] {
                let n = cruz([0, 1, 2].map(|i| t[1][i] - t[0][i]), [0, 1, 2].map(|i| t[2][i] - t[0][i]));
                if norma(n) < 1e-9 {
                    continue;
                }
                let i = m.pos.len() as u32;
                m.pos.extend(t);
                m.tri.push([i, i + 1, i + 2]);
                // face por anel e lado; tampas planas em z viram uma face só
                m.face.push(if w[0][1] == w[1][1] { j as u32 * 4 } else { (j * 4 + l) as u32 });
            }
        }
    }
    m
}

#[test]
fn console_encostado_e_so_pelo_filete() {
    let (a, i, _, _) = secoes::tubo_retangular(60., 60., 4.);
    let g = E / 2.6;
    let d = F / 2f64.sqrt();
    println!("modelo | carga | desloc. à mão | sólido | dif % | vm à mão z=200 | sólido | dif % | vm na região da solda");
    for (nome, folga) in [("encostado", 0.), ("1 mm de folga", 1.)] {
        let m = console(folga, true);
        let vol = 160. * 160. * 16. + a * (400. - folga) + 12.5 * (240. + 8. * 5. / 3.);
        assert!((m.volume().abs() - vol).abs() < 1e-3 * vol, "{} {vol}", m.volume());
        let fixas = faces_onde(&m, |p| p[2] == -16.);
        let topo = faces_onde(&m, |p| p[2] == 400.);
        for (cn, f) in [("+X", [F, 0., 0.]), ("+Y", [0., F, 0.]), ("-X", [-F, 0., 0.]), ("X+Y", [d, d, 0.]), ("tração", [0., 0., 10. * F]), ("compressão", [0., 0., -10. * F])] {
            let r = resolver(&m, &fixas, &topo, f, 8.);
            let u = medio(&r, |p| p[2] > 399.99);
            let fm = norma(f);
            let axial = f[2] != 0.;
            let um = if axial { fm * 400. / (E * a) } else { fm * 400f64.powi(3) / (3. * E * i) + fm * 400. / (g * a / 2.) };
            let us = (u[0] * f[0] + u[1] * f[1] + u[2] * f[2]) / fm;
            let vt = if axial { fm / a } else { (f[0].abs() + f[1].abs()) * 200. * 30. / i };
            let vm = vm_na_faixa(&r, |p| (p[2] - 200.).abs() < 5.);
            let pico = vm_na_faixa(&r, |p| p[2] > -0.01 && p[2] < 6. && p[0].abs() < 36. && p[1].abs() < 36.);
            assert!(erro(us, um).abs() < 5. && erro(vm, vt).abs() < 5., "{nome} {cn}");
            println!("{nome} | {cn} | {um:.4} | {us:.4} | {:.1} | {vt:.1} | {vm:.1} | {:.1} | {pico:.0} | nós {} {:.0}s deseq {:.1e} volume {:.1e}", erro(us, um), erro(vm, vt), r.nos, r.segundos, r.desequilibrio, r.erro_volume);
        }
    }
}

/// B631: a grade cola a folga de 1 mm sem dizer nada (mesmos nós que o encostado). Agora a medida da peça
/// vê a folga, e o elemento de 8 mm avisa; encostado não avisa.
#[test]
fn console_com_folga_avisa_antes_de_calcular() {
    use fenkra_simulacao::{medidas::medir, verificar::avisos, Aviso};
    let avisa = |folga: f64, h: f64| avisos(&medir(&console(folga, true)), h).into_iter().find(|a| matches!(a, Aviso::VaoEstreito { .. }));
    let Some(Aviso::VaoEstreito { vao, .. }) = avisa(1., 8.) else { panic!("a folga de 1 mm não foi vista") };
    assert!((vao - 1.).abs() < 1e-6, "{vao}");
    assert!(avisa(0., 8.).is_none() && avisa(1., 0.8).is_none());
}

/// Cordão da base tratado como linha (quadrado de 60): força por comprimento pelo método elástico.
#[test]
fn cordao_da_base_em_equilibrio_com_a_carga() {
    let (lado, n, perna) = (60., 400, 5.);
    let dl = lado / n as f64;
    let mut pts = vec![];
    for i in 0..n {
        let t = -lado / 2. + (i as f64 + 0.5) * dl;
        pts.extend([[t, 30., 0.], [t, -30., 0.], [30., t, 0.], [-30., t, 0.]]);
    }
    let lw = 4. * lado;
    let ix: f64 = pts.iter().map(|p| p[1] * p[1] * dl).sum();
    let ip = 2. * ix;
    let (rd, conta) = fenkra_solidos::st_ligacoes::filete(perna, lw, 485., 250.);
    println!("{conta}; caso | N/mm no pior ponto | aproveitamento | carga última");
    for (nome, f) in casos() {
        let m = cruz([L, 0., H], f);
        let (mut sf, mut sm, mut pior) = ([0.; 3], [0.; 3], 0f64);
        for p in &pts {
            let q = [f[0] / lw - m[2] * p[1] / ip, f[1] / lw + m[2] * p[0] / ip, f[2] / lw + m[0] * p[1] / ix - m[1] * p[0] / ix];
            let c = cruz(*p, q);
            for k in 0..3 {
                sf[k] += q[k] * dl;
                sm[k] += c[k] * dl;
            }
            pior = pior.max(norma(q));
        }
        for k in 0..3 {
            assert!((sf[k] - f[k]).abs() < 1e-6 * F, "{nome} força {k}: {} {}", sf[k], f[k]);
            assert!((sm[k] - m[k]).abs() < 1e-4 * F * L, "{nome} momento {k}: {} {}", sm[k], m[k]);
        }
        let u = pior / (rd / lw);
        println!("{nome} | {pior:.1} | {:.1}% | {:.0} N", 100. * u, F / u);
    }
}

/// De onde vem a diferença em Y e Z: refinar a malha (erro numérico?) e engrossar o pilar (parede cedendo?).
#[test]
fn no_soldado_refinado_e_com_pilar_grosso() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    for (parede, tamanhos) in [("4", vec![12., 8.]), ("8", vec![8.])] {
        let r = recompute(&estrutura_com(parede));
        let m = malha_do_corpo(&r.bodies[0].mesh);
        let fixas = faces_onde(&m, |p| (p[2] + 16.).abs() < 1e-3);
        let carga = faces_onde(&m, |p| (p[0] - L).abs() < 1e-3);
        for t in tamanhos {
            for (k, f) in [(1, [0., F, 0.]), (2, [0., 0., -F])] {
                let q = resolver(&m, &fixas, &carga, f, t);
                let u = medio(&q, |p| (p[0] - L).abs() < 0.01)[k];
                let um = desloc_com(f, E / 2.6, true, parede.parse().unwrap())[k];
                match parede {
                    "4" => assert!(erro(u, um) > 10., "parede fina cede"),
                    "8" => assert!(erro(u, um).abs() < 5., "parede grossa segue a viga"),
                    _ => {}
                }
                println!("parede {parede} | elemento {t} | eixo {k} | à mão {um:.4} | sólido {u:.4} | dif {:.1}% | nós {} lado_min {:.2} {:.0}s", erro(u, um), q.nos, q.lado_min, q.segundos);
            }
        }
    }
}
