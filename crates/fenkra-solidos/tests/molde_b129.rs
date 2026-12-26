// SPDX-License-Identifier: LGPL-2.1-or-later
//! B129: linha de partição pela silhueta e separação em cavidade e macho. Os volumes esperados estão
//! calculados à mão em cada teste.

mod common;

use common::*;
use fenkra_core::molde::Molde;
use fenkra_core::*;
use fenkra_solidos::dfm_saida::{self as saida, Limites};
use fenkra_solidos::molde::{medidas, particao, quadro, separar, unitaria};
use fenkra_solidos::{final_shape, recompute, BodyResult, RecomputeResult, Status};
use std::collections::HashMap;
use std::f64::consts::PI;

const XY: PlaneRef = PlaneRef::Origin(OriginPlane::XY);
const Z: [f64; 3] = [0., 0., 1.];

/// Põe o molde na peça que está no coletor ativo: margem 10, 15 acima e 15 abaixo.
fn moldar(d: &mut Document, muda: impl Fn(&mut Molde)) -> (Id, Id, Id, Id) {
    let peca = d.active_collector;
    let cav = d.add_collector("Cavidade");
    let mac = d.add_collector("Macho");
    let mut m = Molde::novo(peca, mac);
    m.margem = "10".into();
    m.acima = "15".into();
    m.abaixo = "15".into();
    muda(&mut m);
    d.active_collector = cav;
    let f = d.add_feature(FeatureKind::Molde(m));
    d.active_collector = peca;
    (f, peca, cav, mac)
}

fn corpo(r: &RecomputeResult, id: Id) -> &BodyResult {
    r.bodies.iter().find(|b| b.collector == id).unwrap_or_else(|| panic!("coletor {id:?} sem corpo; status {:?}", r.status))
}

fn perto(a: f64, b: f64, rel: f64) {
    assert!((a - b).abs() <= rel * b.abs().max(1.), "{a} devia ser {b}");
}

fn caixa(z: &str) -> Document {
    let mut d = Document::new("caixa");
    let a = sk_rect(&mut d, XY, [0., 0.], [40., 30.]);
    d.add_feature(ext(a, BoolOp::Add, z));
    d
}

/// Copo: por fora um cone de raio 18 embaixo e 20 em cima, altura 30; por dentro um cilindro de raio
/// 15 a partir de z = 3.
fn copo() -> Document {
    let mut d = Document::new("copo");
    d.add_feature(primitiva(PrimKind::Cone, "18", "20", "30", "0"));
    let piso = PlaneRef::Datum(d.add_offset_plane(XY, "3"));
    d.add_feature(FeatureKind::Primitive(Primitive { kind: PrimKind::Cilindro, plane: piso, a: "15".into(), b: "40".into(), c: "0".into(), d: "0".into(), op: BoolOp::Cut }));
    d
}

#[test]
fn caixa_reta_separa_no_fundo_e_os_volumes_batem() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = caixa("20");
    let (f, peca, cav, mac) = moldar(&mut d, |_| {});
    let r = recompute(&d);
    assert_eq!(r.status[&f], Status::Ok);
    // paredes retas vão para a cavidade: partição em z = 0
    // bloco 60 x 50 x (15 + 20 + 15) = 150000; macho 60 x 50 x 15 = 45000
    // cavidade 60 x 50 x 35 - 40 x 30 x 20 = 105000 - 24000 = 81000
    perto(corpo(&r, mac).mass.volume, 45000., 1e-6);
    perto(corpo(&r, cav).mass.volume, 81000., 1e-6);
    perto(corpo(&r, peca).mass.volume, 24000., 1e-6);
    // caixas: x de -10 a 50, y de -10 a 40, cavidade de z 0 a 35 e macho de -15 a 0
    let z = |b: &BodyResult| b.mesh.positions.chunks_exact(3).map(|p| p[2]).fold((f32::MAX, f32::MIN), |(a, b), z| (a.min(z), b.max(z)));
    assert_eq!(z(corpo(&r, cav)), (0., 35.));
    assert_eq!(z(corpo(&r, mac)), (-15., 0.));
    let x = corpo(&r, cav).mesh.positions.chunks_exact(3).map(|p| p[0]).fold((f32::MAX, f32::MIN), |(a, b), z| (a.min(z), b.max(z)));
    assert_eq!(x, (-10., 50.));
}

#[test]
fn contracao_aumenta_a_peca_e_o_bloco_continua_sendo_a_soma() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = caixa("20");
    let (f, _, cav, mac) = moldar(&mut d, |m| m.contracao = "2".into());
    let r = recompute(&d);
    assert_eq!(r.status[&f], Status::Ok);
    // a peça cresce 1 / 0,98: 40,8163 x 30,6122 x 20,4082, e volta à medida desenhada ao encolher 2%
    let k = 1. / 0.98;
    let (a, b, c) = (40. * k, 30. * k, 20. * k);
    let base = (a + 20.) * (b + 20.);
    perto(corpo(&r, mac).mass.volume, base * 15., 1e-6);
    perto(corpo(&r, cav).mass.volume, base * (c + 15.) - a * b * c, 1e-6);
}

#[test]
fn esfera_parte_no_equador() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("esfera");
    d.add_feature(primitiva(PrimKind::Esfera, "10", "0", "0", "0"));
    let forma = final_shape(&d).unwrap();
    let m = Molde { margem: "10".into(), acima: "15".into(), abaixo: "15".into(), ..Molde::novo(Id(1), Id(2)) };
    let s = separar(&forma, &medidas(&m, &HashMap::new()).unwrap()).unwrap();
    assert!(s.altura.abs() < 1e-6, "{}", s.altura);
    // cada metade: 40 x 40 x 25 menos meia esfera (2/3 pi 1000)
    let meia = 40000. - 2. / 3. * PI * 1000.;
    perto(s.vol_cavidade, meia, 1e-5);
    perto(s.vol_macho, meia, 1e-5);
    assert!(s.residuo() < 1e-6, "{}", s.residuo());
    assert_eq!((s.presa_cavidade, s.presa_macho, s.soltos), (0., 0., 0));
}

#[test]
fn no_copo_o_miolo_vai_para_o_lado_da_boca() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = copo();
    let (f, _, cav, mac) = moldar(&mut d, |_| {});
    let r = recompute(&d);
    assert_eq!(r.status[&f], Status::Ok);
    // a boca olha para a abertura: partição na borda de cima, z = 30; bloco 60 x 60 x (15 + 30 + 15)
    // cavidade: 60 x 60 x 15 mais o miolo do copo, pi 15² x 27
    // macho: 60 x 60 x 45 menos o cone cheio, pi 30/3 (18² + 18 x 20 + 20²)
    perto(corpo(&r, cav).mass.volume, 54000. + PI * 225. * 27., 1e-5);
    perto(corpo(&r, mac).mass.volume, 162000. - PI * 10. * 1084., 1e-5);
}

#[test]
fn furo_lateral_prende_a_cavidade_e_avisa_a_area() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = caixa("20");
    let c = sk_circulos(&mut d, PlaneRef::Origin(OriginPlane::XZ), &[([20., 10.], 4.)]);
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: c, op: BoolOp::Cut, extent: Extent::Symmetric("100".into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    let forma = final_shape(&d).unwrap();
    let vol = 24000. - PI * 16. * 30.;
    perto(forma.mass().volume, vol, 1e-6);
    let m = Molde { margem: "10".into(), acima: "15".into(), abaixo: "15".into(), ..Molde::novo(Id(1), Id(2)) };
    let s = separar(&forma, &medidas(&m, &HashMap::new()).unwrap()).unwrap();
    assert!(s.residuo() < 1e-6);
    // o pino da cavidade dentro do furo tem a metade de cima batendo na peça: pi 4 x 30 = 377 mm²
    perto(s.presa_cavidade, PI * 4. * 30., 0.01);
    let (f, ..) = moldar(&mut d, |_| {});
    let r = recompute(&d);
    assert!(matches!(&r.status[&f], Status::Warning(t) if t.contains("contra-saída")), "{:?}", r.status[&f]);
}

#[test]
fn superficie_de_particao_vai_da_peca_a_borda_do_bloco() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let r = recompute(&caixa("20"));
    let m = &r.bodies[0].mesh;
    let p = particao(m, Z).unwrap();
    assert_eq!(p.altura, Some(0.));
    // contorno de fora: o retângulo 40 x 30
    perto(p.lacos[p.externo].area(Z), 1200., 1e-6);
    // plano 60 x 50 com o vão de 40 x 30: 3000 - 1200 = 1800
    let area: f64 = p
        .superficie(quadro(m, Z, 10.))
        .iter()
        .map(|t| {
            let (a, b) = (std::array::from_fn::<f64, 3, _>(|i| t[1][i] - t[0][i]), std::array::from_fn::<f64, 3, _>(|i| t[2][i] - t[0][i]));
            assert!(t.iter().all(|q| q[2].abs() < 1e-6));
            fenkra_kernel::cross(a, b).iter().map(|x| x * x).sum::<f64>().sqrt() / 2.
        })
        .sum();
    perto(area, 1800., 1e-6);
}

#[test]
fn direcao_digitada_fora_dos_eixos_mede_o_angulo_certo() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let r = recompute(&caixa("20"));
    // abertura inclinada 3° para X: as paredes X ficam com 3°, as Y com 0° e as tampas com 87°
    let t = 3f64.to_radians();
    let d = unitaria([2. * t.sin(), 0., 2. * t.cos()]).unwrap();
    let a = saida::analisar_malha(&r.bodies[0].mesh, d, Limites { saida_min: 1., undercut_max: 0. }).unwrap();
    let mut g: Vec<f64> = a.faces.iter().map(|f| f.saida_min).collect();
    g.sort_by(f64::total_cmp);
    for (x, e) in g.iter().zip([0., 0., 3., 3., 87., 87.]) {
        assert!((x - e).abs() < 0.01, "{g:?}");
    }
}

#[test]
fn entrada_errada_diz_o_que_corrigir() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let erro = |muda: &dyn Fn(&mut Molde)| {
        let mut d = caixa("20");
        let (f, _, cav, mac) = moldar(&mut d, |m| muda(m));
        let r = recompute(&d);
        assert!(r.bodies.iter().all(|b| b.collector != cav && b.collector != mac), "molde em erro não deixa metade");
        match &r.status[&f] {
            Status::Error(e) => e.clone(),
            s => panic!("esperava erro, veio {s:?}"),
        }
    };
    assert!(erro(&|m| m.direcao[2] = "0".into()).contains("direção de abertura é zero"));
    assert!(erro(&|m| m.contracao = "30".into()).contains("contração"));
    assert!(erro(&|m| m.margem = "0".into()).contains("maior que zero"));
    assert!(erro(&|m| m.altura = "50".into()).contains("fora da peça"));
    // de canto, a silhueta da caixa é um hexágono que sobe e desce
    assert!(erro(&|m| m.direcao = ["1".into(), "1".into(), "1".into()]).contains("não é plana"));
    assert!(erro(&|m| m.macho = m.peca).contains("coletores diferentes"));
}

#[test]
fn altura_digitada_afastamento_e_salvar_e_abrir() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = caixa("20");
    let antes = d.clone();
    let (f, _, cav, mac) = moldar(&mut d, |m| {
        m.altura = "10".into();
        m.abertura = "40".into();
    });
    let aberto = Document::from_json(&d.to_json()).unwrap();
    assert_eq!(aberto.feature(f).map(|x| &x.kind), d.feature(f).map(|x| &x.kind));
    let r = recompute(&aberto);
    assert_eq!(r.status[&f], Status::Ok);
    // partição no meio: cada metade 60 x 50 x 25 - 40 x 30 x 10 = 63000, e o afastamento não muda volume
    perto(corpo(&r, cav).mass.volume, 63000., 1e-6);
    perto(corpo(&r, mac).mass.volume, 63000., 1e-6);
    // o centro das metades se afastou 20 para cada lado: o ponto mais baixo da cavidade sobe de 10 para 30
    let baixo = corpo(&r, cav).mesh.positions.chunks_exact(3).map(|p| p[2]).fold(f32::MAX, f32::min);
    assert!((baixo - 30.).abs() < 1e-4, "{baixo}");
    // desfazer volta ao documento de antes: só a peça
    assert_eq!(recompute(&antes).bodies.len(), 1);
}
