// SPDX-License-Identifier: LGPL-2.1-or-later
//! B631: cordões de filete contra a conta à mão, com o modelo passando pelo pórtico e pela verificação.
//!
//! Modelo: barra vertical de H = 200 mm engastada no pé, sobre chapa de 16 mm, com força F e momento M0
//! aplicados no topo. No centro do cordão (no pé, fora do eixo por `c`) chega
//! `M = M0 + ((0,0,H) − c) × F`, e a barra recebe o oposto disso da estrutura.
//!
//! Resistência por mm de um filete de perna a (E70, fw 485; A36, fy 250):
//! solda 0,6·0,7·a·485/1,35 = 150,89·a; metal base 0,6·a·250/1,10 = 136,36·a. Manda o metal base.
//!
//! Força por mm (método elástico, o cordão como linha): `q = F/L + θ × r`, `θ = I⁻¹·M`.

use fenkra_core::*;
use fenkra_solidos::st_portico_doc::{analisar_documento, CasoPortico};
use fenkra_solidos::st_verifica_solda::*;

type V = [f64; 3];
const H: f64 = 200.;

fn s(x: &str) -> String {
    x.into()
}
fn norma(a: V) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
fn cruz(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn perto(a: f64, b: f64, tol: f64, que: &str) {
    assert!((a - b).abs() <= tol * b.abs().max(1e-9), "{que}: programa {a} contra {b} à mão");
}
/// resistência por mm (metal base)
fn rd(perna: f64) -> f64 {
    0.6 * perna * 250. / 1.10
}

#[derive(Clone, Copy)]
struct Giro([V; 3], V);
const PARADO: Giro = Giro([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]], [0.; 3]);
impl Giro {
    fn novo(graus: V, d: V) -> Giro {
        let mut m = PARADO.0;
        for (e, g) in graus.iter().enumerate() {
            let (s, c) = g.to_radians().sin_cos();
            let (i, j) = ((e + 1) % 3, (e + 2) % 3);
            let (a, b) = (m[i], m[j]);
            for k in 0..3 {
                m[i][k] = c * a[k] - s * b[k];
                m[j][k] = s * a[k] + c * b[k];
            }
        }
        Giro(m, d)
    }
    fn v(&self, p: V) -> V {
        [0, 1, 2].map(|i| (0..3).map(|k| self.0[i][k] * p[k]).sum::<f64>())
    }
    fn p(&self, p: V) -> V {
        let q = self.v(p);
        [q[0] + self.1[0], q[1] + self.1[1], q[2] + self.1[2]]
    }
}

/// A barra com o eixo X da seção na direção global X (girada por `g`).
fn barra(g: Giro, kind: SectionKind, dims: &[&str]) -> (Document, Id) {
    let mut d = Document::new("barra soldada");
    let l = CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(g.p([0.; 3])), b: PointRef::Fixed(g.p([0., 0., H])), start: s("0"), end: s("0") }));
    let id = d.add_feature(FeatureKind::StructMember(StructMember {
        paths: vec![l],
        family: s("Perfil"),
        designation: dims.join("x"),
        kind,
        dims: dims.iter().map(|x| s(x)).collect(),
        anchor: 0,
        angle: s("0"),
        off_x: s("0"),
        off_y: s("0"),
        ext1: s("0"),
        ext2: s("0"),
        corner: CornerMode::Nenhum,
        gap: s("0"),
        joints: vec![],
        material: String::new(),
        mirror: false,
        tube_bend: None,
        fit: Default::default(),
    }));
    let alvo = g.v([1., 0., 0.]);
    let ponto = |a: V, b: V| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    for sinal in [1., -1.] {
        let f = &fenkra_solidos::st_frames::member_frames(&d, id)[0];
        if ponto(f.x, alvo) > 1. - 1e-9 {
            break;
        }
        let falta = (sinal * ponto(cruz(f.x, alvo), f.z)).atan2(ponto(f.x, alvo)).to_degrees();
        if let Some(FeatureKind::StructMember(m)) = d.feature_mut(id).map(|f| &mut f.kind) {
            m.angle = format!("{:.12}", m.angle.parse::<f64>().unwrap() + falta);
        }
    }
    let f = &fenkra_solidos::st_frames::member_frames(&d, id)[0];
    assert!((0..3).all(|k| (f.x[k] - alvo[k]).abs() < 1e-6), "{:?} {alvo:?}", f.x);
    d.add_feature(FeatureKind::StructPlate(StructPlate::nova(g.p([0.; 3]), "16", "50")));
    (d, id)
}

/// Cordão nas faces (dadas pela posição, a meia altura) contra o topo da chapa.
fn soldar(d: &mut Document, g: Giro, faces: &[[f64; 2]], chapa: [f64; 2], perna: &str) -> Id {
    let mut w = StructWeld::novo(perna);
    for f in faces {
        w.adicionar(g.p([f[0], f[1], H / 2.]), None);
    }
    w.picking_b = true;
    w.adicionar(g.p([chapa[0], chapa[1], 0.]), None);
    d.add_feature(FeatureKind::StructWeld(w))
}

fn carregar(d: &mut Document, g: Giro, f: V, m: V) {
    let (f, m) = (g.v(f), g.v(m));
    let mut c = CasoPortico::default();
    c.por_apoio(g.p([0.; 3]), Some([true; 6]));
    c.por_carga(g.p([0., 0., H]), [f[0], f[1], f[2], m[0], m[1], m[2]]);
    c.gravar(d);
}

fn uma(d: &Document, id: Id) -> SoldaVerificada {
    let v = verificar_documento(d, &Opcoes::default());
    let l: Vec<_> = v.iter().filter(|s| s.feature == id).collect();
    assert_eq!(l.len(), 1, "{v:?}");
    l[0].clone()
}

/// Momento no ponto `c` do pé, do que é aplicado no topo.
fn no_pe(f: V, m0: V, c: V) -> V {
    let m = cruz([-c[0], -c[1], H], f);
    [m0[0] + m[0], m0[1] + m[1], m0[2] + m[2]]
}

/// O grupo devolve a força aplicada e o momento no centro (o oposto do que se aplica) e a soma das
/// linhas do cordão devolve o mesmo.
fn equilibrio(a: &SoldaVerificada, g: Giro, f: V, m: V, perna: f64) {
    let (f, m) = (g.v(f), g.v(m));
    let (fs, ms) = (norma(f).max(1.), norma(m).max(1e3));
    let linhas: Vec<Linha> = a.linhas.iter().map(|l| Linha { a: l[0], b: l[1], perna }).collect();
    let (sf, sm) = dividir(&linhas, a.forca, a.momento).unwrap().soma(&linhas);
    for k in 0..3 {
        assert!((a.forca[k] + f[k]).abs() < 2e-3 * fs, "força {:?} contra −{f:?}", a.forca);
        assert!((a.momento[k] + m[k]).abs() < 2e-3 * ms, "momento {:?} contra −{m:?}", a.momento);
        assert!((sf[k] + f[k]).abs() < 2e-3 * fs && (sm[k] + m[k]).abs() < 2e-3 * ms, "soma {sf:?} {sm:?}");
    }
}

// ---------------- barra chata 100 × 10, filete nas duas faces largas ----------------

const B: f64 = 100.;
const T: f64 = 10.;
const FACES: [[f64; 2]; 2] = [[0., 5.], [0., -5.]];

fn chata(g: Giro, perna: &str) -> (Document, Id) {
    let (mut d, _) = barra(g, SectionKind::BarraChata, &["100", "10"]);
    let w = soldar(&mut d, g, &FACES, [20., 30.], perna);
    (d, w)
}

/// Duas linhas de 100 em y = ±5: L = 200; Ix = 2·100·5² = 5000; Iy = 2·100³/12 = 166 666,7;
/// J = Ix + Iy = 171 666,7 mm³ por mm de perna. O pior ponto é uma das quatro pontas.
fn q_chata(f: V, m: V) -> f64 {
    let (l, ix, iy) = (2. * B, 2. * B * (T / 2.) * (T / 2.), 2. * B * B * B / 12.);
    let j = ix + iy;
    let mut pior = 0f64;
    for (x, y) in [(50., 5.), (50., -5.), (-50., 5.), (-50., -5.)] {
        let q = [f[0] / l - m[2] * y / j, f[1] / l + m[2] * x / j, f[2] / l + m[0] * y / ix - m[1] * x / iy];
        pior = pior.max(norma(q));
    }
    pior
}

fn casos_da_chata() -> Vec<(&'static str, V, V)> {
    vec![
        ("axial", [0., 0., -20_000.], [0.; 3]),
        ("tração", [0., 0., 20_000.], [0.; 3]),
        ("cortante X", [5_000., 0., 0.], [0.; 3]),
        ("cortante Y", [0., 1_000., 0.], [0.; 3]),
        ("momento X", [0.; 3], [2e5, 0., 0.]),
        ("momento Y", [0.; 3], [0., 2e6, 0.]),
        ("torção", [0.; 3], [0., 0., 1e6]),
        ("tudo", [3_000., 500., -8_000.], [1e5, 8e5, 4e5]),
    ]
}

#[test]
fn chata_com_filete_dos_dois_lados() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (d0, w) = chata(PARADO, "6");
    println!("caso | à mão N/mm | programa N/mm | dif %");
    for (nome, f, m0) in casos_da_chata() {
        let mut d = d0.clone();
        carregar(&mut d, PARADO, f, m0);
        let a = uma(&d, w);
        let m = no_pe(f, m0, [0.; 3]);
        let q = q_chata(f, m);
        println!("chata {nome} | {q:.3} | {:.3} | {:.3}", a.q, 100. * (a.q / q - 1.));
        perto(a.comprimento, 200., 1e-4, "cordão");
        perto(a.q, q, 2e-3, nome);
        perto(a.aproveitamento.expect(nome), q / rd(6.), 2e-3, nome);
        assert_eq!(a.estado, if q > rd(6.) { Estado::Reprovada } else { Estado::Verificada }, "{a:?}");
        equilibrio(&a, PARADO, f, m, 6.);
    }
}

#[test]
fn modelo_girado_e_forca_dobrada() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (_, f, m0) = casos_da_chata()[7];
    let q = q_chata(f, no_pe(f, m0, [0.; 3]));
    for g in [PARADO, Giro::novo([33., -47., 71.], [120., 340., -560.]), Giro::novo([0., 90., 180.], [-40., 0., 7.])] {
        let (mut d, w) = chata(g, "6");
        carregar(&mut d, g, f, m0);
        let a = uma(&d, w);
        perto(a.q, q, 2e-3, "girado");
        equilibrio(&a, g, f, no_pe(f, m0, [0.; 3]), 6.);
        carregar(&mut d, g, f.map(|x| 2. * x), m0.map(|x| 2. * x));
        perto(uma(&d, w).aproveitamento.unwrap(), 2. * a.aproveitamento.unwrap(), 1e-6, "dobro");
    }
}

/// F axial que dá 95 % e 105 %: u = F/200/rd(6).
#[test]
fn passa_a_95_e_reprova_a_105() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (mut d, w) = chata(PARADO, "6");
    for (u, estado) in [(0.95, Estado::Verificada), (1.05, Estado::Reprovada)] {
        carregar(&mut d, PARADO, [0., 0., u * rd(6.) * 200.], [0.; 3]);
        let a = uma(&d, w);
        perto(a.aproveitamento.unwrap(), u, 2e-3, "limite");
        assert_eq!(a.estado, estado, "{a:?}");
    }
}

/// Perna 8 na face +y e 4 na face −y, em dois comandos que trabalham juntos. Peso = perna:
/// centro em y = (8·5 − 4·5)/12 = 1,667; L pesado = 100·12; Ix = 100·(8·3,333² + 4·6,667²);
/// Iy = (8 + 4)·100³/12; J = Ix + Iy. Força no cordão de perna a: a·q.
#[test]
fn pernas_diferentes() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (mut d, _) = barra(PARADO, SectionKind::BarraChata, &["100", "10"]);
    let w8 = soldar(&mut d, PARADO, &[FACES[0]], [20., 30.], "8");
    let w4 = soldar(&mut d, PARADO, &[FACES[1]], [20., -30.], "4");
    let (f, m0) = ([2_000., 700., -30_000.], [1e5, 3e5, 2e5]);
    carregar(&mut d, PARADO, f, m0);
    let yc = (8. * 5. - 4. * 5.) / 12.;
    let m = no_pe(f, m0, [0., yc, 0.]);
    let peso = 12. * B;
    let ix = B * (8. * (5. - yc).powi(2) + 4. * (-5. - yc).powi(2));
    let iy = 12. * B * B * B / 12.;
    let j = ix + iy;
    for (w, perna, y) in [(w8, 8., 5.), (w4, 4., -5.)] {
        let mut pior = 0f64;
        for x in [-50., 50.] {
            let ry = y - yc;
            let q = [f[0] / peso - m[2] * ry / j, f[1] / peso + m[2] * x / j, f[2] / peso + m[0] * ry / ix - m[1] * x / iy];
            pior = pior.max(perna * norma(q));
        }
        let a = uma(&d, w);
        println!("pernas {perna} | {pior:.3} | {:.3} | {:.3}", a.q, 100. * (a.q / pior - 1.));
        perto(a.q, pior, 2e-3, "perna diferente");
        perto(a.aproveitamento.unwrap(), pior / rd(perna), 2e-3, "aproveitamento");
    }
}

/// NBR 8800: peça de 10 (a barra) pede perna mínima 5; a perna acima da espessura da peça é avisada.
#[test]
fn perna_fora_dos_limites_avisa() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    for (perna, trecho) in [("4", "abaixo da mínima de 5"), ("12", "mais fina que a perna")] {
        let (mut d, w) = chata(PARADO, perna);
        carregar(&mut d, PARADO, [0., 0., -1000.], [0.; 3]);
        let a = uma(&d, w);
        assert!(a.avisos.iter().any(|x| x.contains(trecho)), "perna {perna}: {:?}", a.avisos);
    }
    let (mut d, w) = chata(PARADO, "6");
    carregar(&mut d, PARADO, [0., 0., -1000.], [0.; 3]);
    let a = uma(&d, w);
    assert!(!a.avisos.iter().any(|x| x.contains("perna")), "{:?}", a.avisos);
    assert_eq!(perna_maxima(5.), 5.);
    assert_eq!(perna_maxima(8.), 6.5);
}

// ---------------- tubos 60 × 6 ----------------

const A: f64 = 60.;
const OESTE: [f64; 2] = [-30., 0.];
const LESTE: [f64; 2] = [30., 0.];
const SUL: [f64; 2] = [0., -30.];
const NORTE: [f64; 2] = [0., 30.];

fn casos_do_tubo() -> Vec<(&'static str, V, V)> {
    vec![
        ("axial", [0., 0., -30_000.], [0.; 3]),
        ("cortante X", [4_000., 0., 0.], [0.; 3]),
        ("torção", [0.; 3], [0., 0., 2e6]),
        ("tudo", [3_000., -2_000., -10_000.], [5e5, -3e5, 8e5]),
    ]
}

/// Quadrado em volta: L = 4a; Ix = Iy = 2a·(a/2)² + 2a³/12 = 2a³/3; J = 4a³/3.
#[test]
fn filete_em_volta_do_tubo_quadrado() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (mut d0, _) = barra(PARADO, SectionKind::TuboQuadrado, &["60", "6"]);
    let w = soldar(&mut d0, PARADO, &[LESTE, NORTE, OESTE, SUL], [60., 0.], "5");
    let (l, i) = (4. * A, 2. * A.powi(3) / 3.);
    for (nome, f, m0) in casos_do_tubo() {
        let mut d = d0.clone();
        carregar(&mut d, PARADO, f, m0);
        let a = uma(&d, w);
        let m = no_pe(f, m0, [0.; 3]);
        let mut q = 0f64;
        for (x, y) in [(30., 30.), (30., -30.), (-30., 30.), (-30., -30.)] {
            q = q.max(norma([f[0] / l - m[2] * y / (2. * i), f[1] / l + m[2] * x / (2. * i), f[2] / l + m[0] * y / i - m[1] * x / i]));
        }
        println!("quadrado {nome} | {q:.3} | {:.3} | {:.3}", a.q, 100. * (a.q / q - 1.));
        perto(a.comprimento, l, 1e-3, "cordão do quadrado");
        perto(a.q, q, 3e-3, nome);
        perto(a.aproveitamento.unwrap(), q / rd(5.), 3e-3, nome);
        equilibrio(&a, PARADO, f, m, 5.);
    }
}

/// Círculo: L = πd; Ix = Iy = πd³/8; J = πd³/4.
#[test]
fn filete_em_volta_do_tubo_redondo() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (mut d0, _) = barra(PARADO, SectionKind::TuboRedondo, &["60", "6"]);
    let w = soldar(&mut d0, PARADO, &[LESTE], [60., 0.], "5");
    let pi = std::f64::consts::PI;
    let (l, i) = (pi * A, pi * A.powi(3) / 8.);
    for (nome, f, m0) in casos_do_tubo() {
        let mut d = d0.clone();
        carregar(&mut d, PARADO, f, m0);
        let a = uma(&d, w);
        let m = no_pe(f, m0, [0.; 3]);
        let mut q = 0f64;
        for k in 0..3600 {
            let (s, c) = (k as f64 * pi / 1800.).sin_cos();
            let (x, y) = (30. * c, 30. * s);
            q = q.max(norma([f[0] / l - m[2] * y / (2. * i), f[1] / l + m[2] * x / (2. * i), f[2] / l + m[0] * y / i - m[1] * x / i]));
        }
        println!("redondo {nome} | {q:.3} | {:.3} | {:.3}", a.q, 100. * (a.q / q - 1.));
        perto(a.comprimento, l, 5e-3, "cordão do redondo");
        perto(a.q, q, 8e-3, nome);
        equilibrio(&a, PARADO, f, m, 5.);
    }
}

/// Momento de inércia de linha com produto: `I·θ = M` nos eixos do plano, `Ixx·θx − Ixy·θy = Mx`,
/// `−Ixy·θx + Iyy·θy = My`; `θz = Mz/(Ixx + Iyy)`.
#[allow(clippy::too_many_arguments)]
fn q_plano(pontos: &[[f64; 2]], c: [f64; 2], l: f64, ixx: f64, iyy: f64, ixy: f64, f: V, m: V) -> f64 {
    let det = ixx * iyy - ixy * ixy;
    let teta = [(iyy * m[0] + ixy * m[1]) / det, (ixy * m[0] + ixx * m[1]) / det, m[2] / (ixx + iyy)];
    pontos.iter().fold(0f64, |pior, p| {
        let t = cruz(teta, [p[0] - c[0], p[1] - c[1], 0.]);
        pior.max(norma([f[0] / l + t[0], f[1] / l + t[1], f[2] / l + t[2]]))
    })
}

/// L (faces oeste e sul): L = 2a, centro (−a/4, −a/4), ∫y² = ∫x² = 5a³/24, ∫xy = −a³/8.
/// U (oeste, sul e norte): L = 3a, centro (−a/6, 0); ∫y² = a³/12 + 2a·(a/2)² = 7a³/12;
/// ∫x² = a·(a/3)² (alma) + 2·(a³/12 + a·(a/6)²) (abas) = a³/3; ∫xy = 0.
#[test]
fn cordao_em_l_e_em_u_com_carga_excentrica() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let a3 = A.powi(3);
    let cantos = [[-30., -30.], [30., -30.], [-30., 30.], [30., 30.]];
    let casos: [(&str, &[[f64; 2]], &[[f64; 2]], [f64; 2], f64, f64, f64, f64); 2] = [
        ("L", &[OESTE, SUL], &cantos[..3], [-15., -15.], 2. * A, 5. * a3 / 24., 5. * a3 / 24., -a3 / 8.),
        ("U", &[OESTE, SUL, NORTE], &cantos[..], [-10., 0.], 3. * A, 7. * a3 / 12., a3 / 3., 0.),
    ];
    for (tipo, faces, pontas, c, l, ixx, iyy, ixy) in casos {
        let (mut d0, _) = barra(PARADO, SectionKind::TuboQuadrado, &["60", "6"]);
        let w = soldar(&mut d0, PARADO, faces, [60., 0.], "5");
        for (nome, f, m0) in [("excêntrica", [0., 0., -12_000.], [0.; 3]), ("tudo", [2_000., -1_500., -6_000.], [3e5, -2e5, 4e5])] {
            let mut d = d0.clone();
            carregar(&mut d, PARADO, f, m0);
            let a = uma(&d, w);
            let m = no_pe(f, m0, [c[0], c[1], 0.]);
            let q = q_plano(pontas, c, l, ixx, iyy, ixy, f, m);
            println!("{tipo} {nome} | {q:.3} | {:.3} | {:.3}", a.q, 100. * (a.q / q - 1.));
            perto(a.comprimento, l, 1e-3, "cordão aberto");
            assert!((a.centro[0] - c[0]).abs() < 0.05 && (a.centro[1] - c[1]).abs() < 0.05, "{:?}", a.centro);
            perto(a.q, q, 3e-3, nome);
            equilibrio(&a, PARADO, f, m, 5.);
        }
    }
}

// ---------------- barra chata no pórtico ----------------

/// Balanço de 200 mm, barra 100 × 10: flecha PL³/(3EI), I = t·b³/12 no eixo forte e b·t³/12 no fraco.
/// Verificação da barra: momento no pé P·H; no eixo forte sem reserva plástica, M_Rd ≤ (t·b²/6)·fy/1,1.
#[test]
fn barra_chata_no_portico() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    for (f, inercia) in [([1000., 0., 0.], 10. * B.powi(3) / 12.), ([0., 1000., 0.], B * 1000. / 12.)] {
        let (mut d, _) = barra(PARADO, SectionKind::BarraChata, &["100", "10"]);
        carregar(&mut d, PARADO, f, [0.; 3]);
        let (p, _, r) = analisar_documento(&d).unwrap();
        perto(p.barras[0].secao.area, 1000., 1e-9, "área");
        let flecha = r.barras[0].maximo(|e| e.v).max(r.barras[0].maximo(|e| e.w));
        let mao = 1000. * H.powi(3) / (3. * 200_000. * inercia);
        println!("flecha chata | {mao:.5} | {flecha:.5} | {:.3}", 100. * (flecha / mao - 1.));
        perto(flecha, mao, 5e-3, "flecha");
    }
}
