// SPDX-License-Identifier: LGPL-2.1-or-later
//! B631/B623: ligações parafusadas (esforço do pórtico) e rebites contra a conta à mão.
//!
//! Parafuso 8.8 (fub 800), chapa e perfil fu 400, γa2 = 1,35, furo padrão d + 1,5:
//! * corte por plano, rosca no plano: Fv,Rd = 0,4·(π d²/4)·800/1,35 (M16: 47 659 N; M12: 26 808 N);
//! * contato e rasgamento: Fc,Rd = min(1,2·lf·t·400, 2,4·d·t·400)/1,35, lf = distância livre até a
//!   borda (borda − furo/2) ou até o furo seguinte (passo − furo);
//! * tração: Ft,Rd = 0,75·(π d²/4)·800/1,35 (M16: 89 361 N);
//! * juntos: (Ft/Ft,Rd)² + (Fv/Fv,Rd)² ≤ 1, com Fv,Rd do PARAFUSO; o contato é conferido à parte
//!   (NBR 8800 6.3.3). O aproveitamento é o maior de √(soma) e Fv/Fc,Rd.
//!
//! Os esforços são os do nó do pórtico: momento no eixo do apoio (a favor da segurança).

use fenkra_core::*;
use fenkra_kernel::{Bool, Frame, Seg2, Shape, Xform};
use fenkra_solidos::ligacoes::criar;
use fenkra_solidos::st_frames::member_frames;
use fenkra_solidos::st_portico_doc::CasoPortico;
use fenkra_solidos::st_rebites::{verificar, Junta};
use fenkra_solidos::st_verifica_ligacao::{verificar_ligacoes, LigacaoVerificada};
use fenkra_solidos::st_verifica_solda::Estado;
use fenkra_solidos::{structural_members, MemberSolid, StructItem};

type V = [f64; 3];
const PI: f64 = std::f64::consts::PI;

fn s(x: &str) -> String {
    x.into()
}
fn perto(a: f64, b: f64, tol: f64, que: &str) {
    assert!((a - b).abs() <= tol * b.abs().max(1e-9), "{que}: programa {a} contra {b} à mão");
}
fn fv_rd(d: f64) -> f64 {
    0.4 * PI * d * d / 4. * 800. / 1.35
}
fn ft_rd(d: f64) -> f64 {
    0.75 * PI * d * d / 4. * 800. / 1.35
}
fn fc_rd(d: f64, t: f64, lf: f64) -> f64 {
    (1.2 * lf * t * 400.).min(2.4 * d * t * 400.) / 1.35
}

const W200: [&str; 4] = ["200", "100", "4.3", "5.2"];
const W250: [&str; 4] = ["250", "250", "9", "14"];

/// Perfil I (4 cotas) ou tubo quadrado (2 cotas), com o eixo Y da seção na direção `y`.
fn membro(d: &mut Document, a: V, b: V, dims: &[&str], y: V) -> Id {
    let l = CurveRef::Ref(d.add_geometry(RefKind::LinePoints { a: PointRef::Fixed(a), b: PointRef::Fixed(b), start: s("0"), end: s("0") }));
    let id = d.add_feature(FeatureKind::StructMember(StructMember {
        paths: vec![l],
        family: s("Perfil"),
        designation: dims.join("x"),
        kind: if dims.len() == 4 { SectionKind::PerfilI } else { SectionKind::TuboQuadrado },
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
    for giro in ["0", "90", "180", "270"] {
        if let Some(FeatureKind::StructMember(m)) = d.feature_mut(id).map(|f| &mut f.kind) {
            m.angle = s(giro);
        }
        let f = &member_frames(d, id)[0];
        if (f.y[0] * y[0] + f.y[1] * y[1] + f.y[2] * y[2]).abs() > 1. - 1e-9 {
            return id;
        }
    }
    panic!("a seção não gira até {y:?}");
}

type Campos<'a> = &'a [(&'a str, &'a str)];

fn ligacao(tipo: TipoLigacao, a: PontaRef, b: PontaRef, campos: Campos) -> Ligacao {
    let mut l = Ligacao::nova(tipo, a, Some(b));
    l.fixacao = Fixacao::Parafusado;
    for (k, v) in campos {
        let alvo = match *k {
            "parafuso" => &mut l.parafuso,
            "espessura" => &mut l.espessura,
            "linhas" => &mut l.linhas,
            "colunas" => &mut l.colunas,
            "borda" => &mut l.borda,
            "passo" => &mut l.passo,
            "altura" => &mut l.altura,
            "sem_mesas" => {
                l.sem_mesas = true;
                continue;
            }
            _ => panic!("campo {k}"),
        };
        *alvo = s(v);
    }
    l
}

fn ponta(membro: Id, fim: bool) -> PontaRef {
    PontaRef { membro, trecho: 0, fim }
}

/// Emenda em duas vigas alinhadas de 500 mm, engastadas em x = 0, com carga na ponta livre.
/// Só alma: viga Gerber, apoios nas duas pontas e a carga no meio do segundo trecho (V = P/2, M = 0).
fn emenda(secao: &[&str; 4], campos: Campos, f: V, momento: V) -> Document {
    let mut d = Document::new("emenda");
    let a = membro(&mut d, [0.; 3], [500., 0., 0.], secao, [0., 0., 1.]);
    let so_alma = campos.iter().any(|c| c.0 == "sem_mesas");
    let mut c = CasoPortico::default();
    c.por_apoio([0.; 3], Some([true; 6]));
    let b;
    if so_alma {
        b = membro(&mut d, [500., 0., 0.], [1000., 0., 0.], secao, [0., 0., 1.]);
        let cc = membro(&mut d, [1000., 0., 0.], [1500., 0., 0.], secao, [0., 0., 1.]);
        let _ = cc;
        c.por_apoio([1500., 0., 0.], Some([false, true, true, false, false, false]));
        c.por_carga([1000., 0., 0.], [f[0], f[1], f[2], momento[0], momento[1], momento[2]]);
    } else {
        b = membro(&mut d, [500., 0., 0.], [1000., 0., 0.], secao, [0., 0., 1.]);
        c.por_carga([1000., 0., 0.], [f[0], f[1], f[2], momento[0], momento[1], momento[2]]);
    }
    criar(&mut d, ligacao(TipoLigacao::Emenda, ponta(a, true), ponta(b, false), campos)).expect("emenda");
    c.gravar(&mut d);
    d
}

/// Viga em balanço de `l` mm saindo do eixo de um pilar em z = 1500, com a força `f` na ponta.
fn topo(pilar: &[&str], l: f64, campos: Campos, f: V, momento: V) -> Document {
    let mut d = Document::new("topo");
    let p = membro(&mut d, [0.; 3], [0., 0., 2000.], pilar, [1., 0., 0.]);
    let v = membro(&mut d, [0., 0., 1500.], [l, 0., 1500.], &W200, [0., 0., 1.]);
    criar(&mut d, ligacao(TipoLigacao::PlacaDeTopo, ponta(v, false), ponta(p, false), campos)).expect("placa de topo");
    let mut c = CasoPortico::default();
    c.por_apoio([0.; 3], Some([true; 6]));
    c.por_carga([l, 0., 1500.], [f[0], f[1], f[2], momento[0], momento[1], momento[2]]);
    c.gravar(&mut d);
    d
}

/// Viga de 1500 mm com q para baixo, apoiada na ponta e presa ao pilar pela cantoneira.
fn cantoneira(q: f64, articulada: bool, campos: Campos) -> Document {
    let mut d = Document::new("cantoneira");
    let p = membro(&mut d, [0.; 3], [0., 0., 2000.], &W250, [1., 0., 0.]);
    let v = membro(&mut d, [0., 0., 1500.], [1500., 0., 1500.], &W200, [0., 0., 1.]);
    criar(&mut d, ligacao(TipoLigacao::Cantoneira, ponta(v, false), ponta(p, false), campos)).expect("cantoneira");
    let mut c = CasoPortico::default();
    c.por_apoio([0.; 3], Some([true; 6]));
    c.por_apoio([1500., 0., 1500.], Some([true, true, true, true, false, false]));
    c.por_q((v, 0), [0., 0., -q]);
    c.por_articulacao((v, 0), false, articulada);
    c.gravar(&mut d);
    d
}

fn uma(d: &Document) -> LigacaoVerificada {
    let v = verificar_ligacoes(d);
    assert_eq!(v.len(), 1, "{v:?}");
    v[0].clone()
}

fn conferir(d: &Document, u: f64, que: &str) {
    let x = uma(d);
    let p = x.aproveitamento.unwrap_or_else(|| panic!("{que}: {x:?}"));
    println!("{que} | {u:.5} | {p:.5} | {:.3}", 100. * (p / u - 1.));
    perto(p, u, 2e-3, que);
    let estado = if u > 1. { Estado::Reprovada } else { Estado::Verificada };
    assert_eq!(x.estado, estado, "{que}: {x:?}");
}

/// Grupo de `n` parafusos: o mais carregado sob força −V e momento V·e, pela fórmula polar.
fn pior_do_grupo(pos: &[[f64; 2]], v: f64, e: f64) -> f64 {
    let n = pos.len() as f64;
    let c = [pos.iter().map(|p| p[0]).sum::<f64>() / n, pos.iter().map(|p| p[1]).sum::<f64>() / n];
    let j: f64 = pos.iter().map(|p| (p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2)).sum();
    [1., -1.]
        .iter()
        .flat_map(|sinal| pos.iter().map(move |p| {
            let m = sinal * v * e;
            (-m * (p[1] - c[1]) / j).hypot(-v / n + m * (p[0] - c[0]) / j)
        }).collect::<Vec<_>>())
        .fold(0., f64::max)
}

/// Alma W200 (4,3), duas chapas de 8 (corte duplo), 3 M16 por lado. V = P/2.
/// e = borda = 30: f = V·√((1/3)² + (30·50/5000)²) = 0,44845·V. lf = min(30 − 8,75; 50 − 17,5) = 21,25:
/// Fc = 1,2·21,25·4,3·400/1,35 = 32 489 N, menor que o corte duplo (95 318 N): manda o esmagamento da alma.
#[test]
fn emenda_de_alma() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let c: Campos = &[("parafuso", "M16"), ("linhas", "3"), ("colunas", "1"), ("borda", "30"), ("passo", "50"), ("espessura", "8"), ("sem_mesas", "")];
    let f = (1. / 9. + 0.09f64).sqrt();
    let rd = fc_rd(16., 4.3, 21.25).min(2. * fv_rd(16.));
    for u in [0.95, 1.05] {
        let v = u * rd / f;
        conferir(&emenda(&W200, c, [0., 0., -2. * v], [0.; 3]), u, "emenda alma");
    }
    // entre furos: borda 60, uma linha, duas colunas a 30: lf = 30 − 17,5 = 12,5; e = 60 + 15 = 75,
    // parafusos a ±15: f = V/2 + V·75·15/450 = 3·V
    let c: Campos = &[("parafuso", "M16"), ("linhas", "1"), ("colunas", "2"), ("borda", "60"), ("passo", "30"), ("espessura", "8"), ("sem_mesas", "")];
    let v = 2000.;
    conferir(&emenda(&W200, c, [0., 0., -2. * v], [0.; 3]), 3. * v / fc_rd(16., 4.3, 12.5), "emenda alma, entre furos");
}

/// W250×250×9×14 em balanço: V = P, M = P·500. Mesas: F = M/(h − tf) = M/236 em 4 parafusos por lado,
/// corte simples (Fv 47 659 contra contato 1,2·21,25·14·400/1,35 = 105 777 N): manda o corte.
/// Alma: 2 colunas × 3, e = 30 + 25 = 55, contato em 9 mm = 68 000 N, pior = V/3.
#[test]
fn emenda_com_chapas_de_mesa() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let c: Campos = &[("parafuso", "M16"), ("linhas", "3"), ("colunas", "2"), ("borda", "30"), ("passo", "50")];
    let pos: Vec<[f64; 2]> = [-50., 0., 50.].iter().flat_map(|y| [30., 80.].map(|x| [x, *y])).collect();
    let por_p = |p: f64| (p * 500. / 236. / 4. / fv_rd(16.)).max(pior_do_grupo(&pos, p, 55.) / fc_rd(16., 9., 21.25).min(2. * fv_rd(16.)));
    for u in [0.95, 1.05] {
        let p = u / por_p(1.);
        let d = emenda(&W250, c, [0., 0., -p], [0.; 3]);
        conferir(&d, u, "emenda mesas");
        let x = uma(&d);
        perto(x.v, p, 1e-3, "V na emenda");
        perto(x.m, p * 500., 1e-3, "M na emenda");
        assert!(x.contas.iter().any(|t| t.contains(&format!("mesa: força {:.0} N em 4", p * 500. / 236.))), "{:?}", x.contas);
    }
}

/// Eixo fraco (força em Y) e torção (momento em X) não podem sair verificados.
#[test]
fn eixo_fraco_e_torcao_nao_saem_verificados() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let c: Campos = &[("parafuso", "M16"), ("linhas", "3"), ("colunas", "2"), ("borda", "30"), ("passo", "50")];
    let base: Campos = &[("parafuso", "M16"), ("linhas", "4"), ("borda", "30")];
    for (que, d, trecho) in [
        ("emenda fraco", emenda(&W250, c, [0., 1000., 0.], [0.; 3]), "menor inércia"),
        ("emenda torção", emenda(&W250, c, [0.; 3], [1e6, 0., 0.]), "torção"),
        ("topo fraco", topo(&W250, 400., base, [0., 1000., 0.], [0.; 3]), "menor inércia"),
        ("topo torção", topo(&W250, 400., base, [0.; 3], [1e6, 0., 0.]), "torção"),
    ] {
        let x = uma(&d);
        assert!(matches!(&x.estado, Estado::NaoVerificada(m) if m.contains(trecho)), "{que}: {x:?}");
    }
}

/// M16, placa de 12,5, 4 por coluna com passo 51,2 (ys = ±25,6 e ±76,8), mesa comprimida em −97,4:
/// bracos 20,6 71,8 123 174,2; Ft = M·174,2/(2·Σb²) + N/8; Fv = V/8.
fn u_topo(l: f64, p: f64, n: f64, fc: f64) -> f64 {
    let passo = 2. * (100. - 5.2 - 18.) / 3.;
    let bracos: Vec<f64> = (0..4).map(|i| passo * (i as f64 - 1.5) + 97.4).collect();
    let soma: f64 = bracos.iter().map(|b| 2. * b * b).sum();
    let ft = p * l * bracos[3] / soma + n / 8.;
    let fv = p / 8.;
    ((ft / ft_rd(16.)).powi(2) + (fv / fv_rd(16.)).powi(2)).sqrt().max(fv / fc)
}

/// Cortante com momento, tração pura e combinado, num pilar W250 (mesa de 14).
/// Placa 120 × 220: borda horizontal 37,5, vertical 33,2; lf = 33,2 − 8,75 (vale a menor borda, porque
/// a ligação recebe só o módulo do cortante). Contato 108 667 N: não manda.
#[test]
fn placa_de_topo_tracao_e_combinado() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let c: Campos = &[("parafuso", "M16"), ("linhas", "4"), ("borda", "30"), ("espessura", "12.5")];
    let fc = fc_rd(16., 12.5, 24.45);
    conferir(&topo(&W250, 400., c, [0., 0., -5000.], [0.; 3]), u_topo(400., 5000., 0., fc), "topo M+V");
    let n = 200_000.;
    conferir(&topo(&W250, 400., c, [n, 0., 0.], [0.; 3]), n / 8. / ft_rd(16.), "topo tração");
    conferir(&topo(&W250, 400., c, [100_000., 0., -40_000.], [0.; 3]), u_topo(400., 40_000., 100_000., fc), "topo combinado");
    for u in [0.95, 1.05] {
        let p = u / u_topo(400., 1., 0., fc);
        conferir(&topo(&W250, 400., c, [0., 0., -p], [0.; 3]), u, "topo limite");
    }
}

/// Esmagamento na parede do apoio (tubo 150 × 3: Fc = 1,2·24,45·3·400/1,35 = 26 080 N, menor que o corte)
/// e na chapa de ligação (4,75 mm contra a mesa de 14). Balanço curto para o cortante pesar.
/// Rasgamento na borda (altura 180: borda de 13,2, lf 4,45) e entre furos (passo 30: lf 12,5).
#[test]
fn esmagamento_e_rasgamento_na_placa_de_topo() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let c: Campos = &[("parafuso", "M16"), ("linhas", "4"), ("borda", "30"), ("espessura", "12.5")];
    let fc = fc_rd(16., 3., 24.45);
    conferir(&topo(&["150", "3"], 400., c, [0., 0., -40_000.], [0.; 3]), u_topo(400., 40_000., 0., fc), "topo parede do apoio, M+V");
    conferir(&topo(&["150", "3"], 100., c, [0., 0., -150_000.], [0.; 3]), u_topo(100., 150_000., 0., fc), "topo parede do apoio manda");
    let c: Campos = &[("parafuso", "M16"), ("linhas", "4"), ("borda", "30"), ("espessura", "4.75")];
    conferir(&topo(&W250, 100., c, [0., 0., -150_000.], [0.; 3]), u_topo(100., 150_000., 0., fc_rd(16., 4.75, 24.45)), "topo chapa de ligação");
    let c: Campos = &[("parafuso", "M16"), ("linhas", "4"), ("borda", "30"), ("espessura", "4.75"), ("altura", "180")];
    conferir(&topo(&W250, 100., c, [0., 0., -40_000.], [0.; 3]), u_topo(100., 40_000., 0., fc_rd(16., 4.75, 90. - 76.8 - 8.75)), "topo rasgamento na borda");
    let c: Campos = &[("parafuso", "M16"), ("linhas", "4"), ("borda", "30"), ("espessura", "4.75"), ("passo", "30")];
    let bracos = [-45f64, -15., 15., 45.].map(|y| y + 97.4);
    let soma: f64 = bracos.iter().map(|b| 2. * b * b).sum();
    let (p, l) = (100_000., 100.);
    let u = ((p * l * bracos[3] / soma / ft_rd(16.)).powi(2) + (p / 8. / fv_rd(16.)).powi(2)).sqrt().max(p / 8. / fc_rd(16., 4.75, 30. - 17.5));
    conferir(&topo(&W250, l, c, [0., 0., -p], [0.; 3]), u, "topo rasgamento entre furos");
}

/// 2 L 76 × 6,35, 3 M12 com passo 40, gabarito 45. Alma: f = V·√((1/3)² + (45·40/3200)²) = 0,65384·V,
/// contato em 4,3 mm com lf = 30 − 6,75: 35 547 N (corte duplo 53 617 N). Apoio, por aba, V/2 em corte
/// simples: 26 808 N. Manda a alma.
#[test]
fn cantoneira_grupo_excentrico() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let c: Campos = &[("parafuso", "M12"), ("linhas", "3"), ("borda", "30"), ("passo", "40")];
    let f = (1. / 9. + (45. * 40. / 3200f64).powi(2)).sqrt();
    let por_v = (f / fc_rd(12., 4.3, 23.25).min(2. * fv_rd(12.))).max(f / 2. / fc_rd(12., 6.35, 23.25).min(fv_rd(12.)));
    for u in [0.95, 1.05] {
        let v = u / por_v;
        let d = cantoneira(2. * v / 1500., true, c);
        conferir(&d, u, "cantoneira");
        perto(uma(&d).v, v, 1e-3, "V na cantoneira");
    }
    // com o nó rígido o pórtico põe momento na ponta, que a conta da cantoneira não cobre
    let x = uma(&cantoneira(2., false, c));
    assert!(x.m > 1e5 && matches!(&x.estado, Estado::NaoVerificada(m) if m.contains("momento")), "{x:?}");
}

// ---------------- geometria ----------------

/// Sólido do referencial da peça para o mundo.
fn no_mundo(m: &MemberSolid) -> Shape {
    let c = [m.frame.x, m.frame.y(), m.frame.normal];
    let r = |i: usize, j: usize| c[j][i];
    let ang = ((r(0, 0) + r(1, 1) + r(2, 2) - 1.) / 2.).clamp(-1., 1.).acos();
    let mut sh = m.shape.clone();
    if ang > 1e-9 {
        let mut e = if PI - ang < 1e-6 {
            let j = (0..3).max_by(|a, b| r(*a, *a).total_cmp(&r(*b, *b))).unwrap();
            [0, 1, 2].map(|i| r(i, j) + f64::from(u8::from(i == j)))
        } else {
            [r(2, 1) - r(1, 2), r(0, 2) - r(2, 0), r(1, 0) - r(0, 1)]
        };
        let n = (e[0] * e[0] + e[1] * e[1] + e[2] * e[2]).sqrt();
        e = e.map(|x| x / n);
        sh = sh.transformed(Xform::Rotate([0.; 3], e, ang.to_degrees())).unwrap();
    }
    sh.transformed(Xform::Translate(m.frame.origin)).unwrap()
}

fn cilindro(base: V, eixo: V, d: f64, comp: f64) -> Shape {
    let x = if eixo[0].abs() < 0.9 { [1., 0., 0.] } else { [0., 1., 0.] };
    let k = x[0] * eixo[0] + x[1] * eixo[1] + x[2] * eixo[2];
    let x = [0, 1, 2].map(|i| x[i] - k * eixo[i]);
    let n = (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt();
    let fr = Frame { origin: base, x: x.map(|v| v / n), normal: eixo };
    Shape::face(&fr, &[vec![Seg2::Circle([0., 0.], d / 2.)]]).unwrap().extrude(eixo, comp, 0.).unwrap()
}

fn comum(a: &Shape, b: &Shape) -> f64 {
    a.boolean(b, Bool::Common).map(|c| c.mass().volume).unwrap_or(0.)
}

/// Em cada parafuso: furo de d + 1,5 no mesmo eixo em todas as peças da pega, comprimento que cobre
/// pega, duas arruelas, porca e dois passos, e nenhuma interferência de parafuso, arruela e porca com
/// as chapas e os perfis. M16: passo 2, porca 14,8, arruela 3 de espessura.
#[test]
fn geometria_dos_parafusos() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let emenda_c: Campos = &[("parafuso", "M16"), ("linhas", "3"), ("colunas", "2"), ("borda", "30"), ("passo", "50")];
    let topo_c: Campos = &[("parafuso", "M16"), ("linhas", "4"), ("borda", "30"), ("espessura", "12.5")];
    let cant_c: Campos = &[("parafuso", "M16"), ("linhas", "3"), ("borda", "30"), ("passo", "50")];
    for (que, d, quantos) in [
        ("emenda", emenda(&W250, emenda_c, [0., 0., -1000.], [0.; 3]), 12 + 16),
        ("topo", topo(&W250, 400., topo_c, [0., 0., -1000.], [0.; 3]), 8),
        ("topo em tubo", topo(&["150", "5"], 400., topo_c, [0., 0., -1000.], [0.; 3]), 8),
        ("cantoneira", cantoneira(1., true, cant_c), 6 + 3),
    ] {
        let todos = structural_members(&d);
        let pecas: Vec<Shape> = todos.iter().filter(|m| matches!(m.kind, StructItem::Member | StructItem::Plate)).map(no_mundo).collect();
        let fix: Vec<&MemberSolid> = todos.iter().filter(|m| m.kind == StructItem::Fixador).collect();
        let parafusos: Vec<&&MemberSolid> = fix.iter().filter(|m| m.name.starts_with("Parafuso")).collect();
        assert_eq!(parafusos.len(), quantos, "{que}");
        for m in &fix {
            let s = no_mundo(m);
            for p in &pecas {
                assert!(comum(&s, p) < 0.5, "{que}: {} interfere {:.1} mm³", m.name, comum(&s, p));
            }
        }
        for m in parafusos {
            let n = m.frame.normal;
            // o referencial do parafuso fica sob a cabeça; a chapa começa uma arruela abaixo
            let face = [0, 1, 2].map(|i| m.frame.origin[i] - 3. * n[i]);
            let comprimento: f64 = m.name.split(" x ").nth(1).and_then(|t| t.split(' ').next()).unwrap().parse().unwrap();
            // a porca (e a arruela dela) começa no fim da pega
            let pega = fix
                .iter()
                .filter(|p| p.name.starts_with("Porca"))
                .filter_map(|p| {
                    let v = [0, 1, 2].map(|i| face[i] - p.frame.origin[i]);
                    let t = v[0] * n[0] + v[1] * n[1] + v[2] * n[2];
                    ((0..3).all(|i| (v[i] - t * n[i]).abs() < 0.01) && t > 0.).then_some(t - 3.)
                })
                .fold(f64::MAX, f64::min);
            assert!(pega < 600., "{que}: {} sem porca no mesmo eixo", m.name);
            assert!(comprimento >= pega + 2. * 3. + 14.8 + 4. - 1e-6, "{que}: {} curto para pega de {pega:.1}", m.name);
            let desce = n.map(|x| -x);
            let justo = cilindro(face, desce, 17.45, pega);
            let folgado = cilindro(face, desce, 18.1, pega);
            let dentro: f64 = pecas.iter().map(|p| comum(&justo, p)).sum();
            let fora: f64 = pecas.iter().map(|p| comum(&folgado, p)).sum();
            assert!(dentro < 0.5, "{que}: furo menor que d + 1,5 ou fora do eixo em {}: {dentro:.1} mm³", m.name);
            assert!(fora > 1., "{que}: furo maior que d + 1,5 em {}", m.name);
        }
    }
}

// ---------------- rebites ----------------

const PSI: f64 = 0.006_894_757_293;
const LBF: f64 = 4.448_221_615_260_5;
const DF: f64 = 0.1285 * 25.4;
const T040: f64 = 0.040 * 25.4;

fn junta() -> Junta {
    Junta { d: 3.175, rebite: "2017-T3".into(), chapa: "2024-T3".into(), t: T040, planos: 1, n: 4, borda: 4.7625, passo: 12.7, na_fila: 0, cabeca_escareada: None, carga: 1000., tracao: 0. }
}

fn rebite(j: Junta, manda: &str, u: f64) {
    let v = verificar(&j);
    let p = v.aproveitamento.unwrap();
    println!("rebite {manda} | {u:.5} | {p:.5} | {:.3}", 100. * (p / u - 1.));
    assert!(v.manda.contains(manda), "{v:?}");
    perto(p, u, 2e-3, manda);
    assert_eq!(v.estado, if u > 1. { Estado::Reprovada } else { Estado::Verificada }, "{v:?}");
}

/// Borda de 1,5·D: rasgamento 2·t·(e − furo/2)·Fsu = 2·1,016·(4,7625 − 1,632)·41 000 psi = 1798 N,
/// abaixo do corte do rebite D de 1/8 (494 lbf × 0,996 = 2189 N). Carga última = 1,5·P/4.
#[test]
fn rebite_rasgamento_na_borda() {
    let r = 2. * T040 * (4.7625 - DF / 2.) * 41e3 * PSI;
    assert!(r < 494. * 0.996 * LBF);
    for u in [0.95, 1.05] {
        rebite(Junta { carga: u * r * 4. / 1.5, ..junta() }, "rasgamento", u);
    }
}

/// Passo 5,5: seção líquida (5,5 − 3,264)·1,016 por rebite. 2024-T3: manda a ruptura (1,5/70 > 1/50);
/// 6061-T4: manda o escoamento na carga sem fator (1/21 > 1,5/35).
#[test]
fn rebite_secao_liquida() {
    let area = (5.5 - DF) * T040;
    for u in [0.95, 1.05] {
        let j = Junta { passo: 5.5, borda: 6.35, ..junta() };
        rebite(Junta { carga: u * area * 70e3 * PSI * 4. / 1.5, ..j.clone() }, "ruptura", u);
        // só dois na primeira fila: ela leva a carga inteira em duas seções
        rebite(Junta { carga: u * area * 70e3 * PSI * 2. / 1.5, na_fila: 2, ..j.clone() }, "ruptura", u);
        rebite(Junta { chapa: "6061-T4".into(), carga: u * area * 21e3 * PSI * 4., ..j }, "escoamento", u);
    }
}
