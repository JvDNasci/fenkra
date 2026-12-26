// SPDX-License-Identifier: LGPL-2.1-or-later
//! ADR 0156: filete de face, com a esfera que rola entre duas faces que não dividem aresta.
//!
//! Seção no plano XY, extrudada 40 em Z: chão em y = 10 e parede em x = 50 (até y = 50), espessura 10.
//! Num canto reto, a esfera de raio r soma r² − πr²/4 de área.

mod common;

use common::*;
use fenkra_core::*;
use fenkra_solidos::{recompute, Status};
use std::f64::consts::PI;

const XY: PlaneRef = PlaneRef::Origin(OriginPlane::XY);
const CHAO: [f64; 3] = [20., 10., 20.];
const PAREDE: [f64; 3] = [50., 35., 20.];

/// Área entre o canto reto e o arco de raio `r`.
fn canto(r: f64) -> f64 {
    r * r * (1. - PI / 4.)
}

fn filete_de_face(d: &mut Document, r: &str, a: [f64; 3], b: [f64; 3], lado: u8) -> Id {
    let extra = EdgeExtra { lado, ..Default::default() };
    d.add_feature(FeatureKind::Fillet(EdgeOp { value: r.into(), edges: EdgeSel::AllOfBody, mode: EdgeMode::FaceFace(a, b), prop: Default::default(), keys: vec![], extra }))
}

/// Chão e parede com o contorno `meio` entre o pé da parede e a ponta do chão.
fn chao_e_parede(meio: &[[f64; 2]]) -> Document {
    let mut d = Document::new("canto");
    let mut pts = vec![[0., 0.], [60., 0.], [60., 50.], [50., 50.]];
    pts.extend_from_slice(meio);
    pts.push([0., 10.]);
    let sk = sk_poligono(&mut d, XY, &pts);
    d.add_feature(ext(sk, BoolOp::Add, "40"));
    d
}

const VAO: [[f64; 2]; 3] = [[50., 6.], [46., 6.], [46., 10.]];
const DEGRAU: [[f64; 2]; 3] = [[50., 12.], [48., 12.], [48., 10.]];

fn erro(d: &Document, id: Id) -> String {
    match &recompute(d).status[&id] {
        Status::Error(m) => m.clone(),
        x => panic!("esperava erro: {x:?}"),
    }
}

#[test]
fn vao_entre_chao_e_parede_e_preenchido() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = chao_e_parede(&VAO);
    let v0 = volume_total(&recompute(&d));
    // seção: 60·10 + 10·40 − rasgo 4·4 = 984
    assert!((v0 - 984. * 40.).abs() < 1e-3, "{v0}");
    let id = filete_de_face(&mut d, "10", CHAO, PAREDE, 0);
    let r = recompute(&d);
    assert!(matches!(&r.status[&id], Status::Warning(m) if m.contains("Experimental")), "{:?}", r.status[&id]);
    // o rasgo 4 x 4 enche e o canto ganha o arco
    let esperado = (984. + 16. + canto(10.)) * 40.;
    let v = volume_total(&r);
    assert!((v - esperado).abs() < 0.05, "{v} != {esperado}");
    let (lo, hi) = caixa_envolvente(&d);
    assert!((hi[0] - lo[0] - 60.).abs() < 1e-3 && (hi[1] - lo[1] - 50.).abs() < 1e-3 && (hi[2] - lo[2] - 40.).abs() < 1e-3, "{lo:?} {hi:?}");
}

#[test]
fn esfera_menor_que_o_vao_pede_raio_maior() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = chao_e_parede(&VAO);
    // o contato no chão seria em x = 47, dentro do rasgo
    let id = filete_de_face(&mut d, "3", CHAO, PAREDE, 0);
    let e = erro(&d, id);
    assert!(e.contains("aumente o raio"), "{e}");
}

#[test]
fn degrau_e_engolido_e_o_raio_pequeno_da_erro() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = chao_e_parede(&DEGRAU);
    let id = filete_de_face(&mut d, "10", CHAO, PAREDE, 0);
    let r = recompute(&d);
    assert!(matches!(&r.status[&id], Status::Warning(_)), "{:?}", r.status[&id]);
    // o canto termina igual ao canto sem degrau: 1000 + arco
    let esperado = (1000. + canto(10.)) * 40.;
    let v = volume_total(&r);
    assert!((v - esperado).abs() < 0.05, "{v} != {esperado}");
    // raio 3: a quina do degrau fica a 1,41 do centro e fura a esfera
    let mut d = chao_e_parede(&DEGRAU);
    let id = filete_de_face(&mut d, "3", CHAO, PAREDE, 0);
    let e = erro(&d, id);
    assert!(e.contains("aumente o raio"), "{e}");
}

#[test]
fn quina_com_rebaixo_vira_quina_arredondada_e_o_lado_errado_falha() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let peca = || {
        let mut d = Document::new("quina");
        let sk = sk_poligono(&mut d, XY, &[[0., 0.], [40., 0.], [40., 28.], [38., 28.], [38., 30.], [0., 30.]]);
        d.add_feature(ext(sk, BoolOp::Add, "20"));
        d
    };
    let (a, b) = ([15., 30., 10.], [40., 12., 10.]);
    for lado in [0, 2] {
        let mut d = peca();
        let id = filete_de_face(&mut d, "10", a, b, lado);
        let r = recompute(&d);
        assert!(matches!(&r.status[&id], Status::Warning(_)), "{:?}", r.status[&id]);
        // o rebaixo 2 x 2 some dentro do que a esfera tira
        let esperado = (1200. - canto(10.)) * 20.;
        let v = volume_total(&r);
        assert!((v - esperado).abs() < 0.05, "{v} != {esperado}");
    }
    let mut d = peca();
    let id = filete_de_face(&mut d, "10", a, b, 1);
    erro(&d, id);
}

#[test]
fn aresta_comum_segue_pelo_caminho_de_sempre() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = chao_e_parede(&[[50., 10.]]);
    let id = filete_de_face(&mut d, "10", CHAO, PAREDE, 0);
    let r = recompute(&d);
    assert_eq!(r.status[&id], Status::Ok, "{:?}", r.status[&id]);
    let esperado = (1000. + canto(10.)) * 40.;
    assert!((volume_total(&r) - esperado).abs() < 0.05);
}

/// A seção exata sozinha (sem o filete do kernel), em planos e em volta de um eixo.
#[test]
fn secao_exata_em_plano_cilindro_e_cone() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let s = fenkra_solidos::final_shape(&chao_e_parede(&[[50., 10.]])).unwrap();
    let tags = vec![0; s.face_count() as usize];
    let (x, out, como) = s.filete_faces_tagged(CHAO, PAREDE, 10., 0, &tags).unwrap();
    assert_eq!(como, 2);
    assert_eq!(out.iter().filter(|t| **t < 0).count(), 1, "só a face do arco é nova");
    assert!(x.is_valid() && (x.mass().volume - (1000. + canto(10.)) * 40.).abs() < 0.01, "{}", x.mass().volume);

    // pino de raio 10 e altura 30 numa placa 60 x 60 x 10; filete 4 no pé, por Pappus:
    // o centroide do canto fica a r(10 − 3π)/(12 − 3π) da aresta
    let mut d = Document::new("pino");
    let sk = sk_rect(&mut d, XY, [-30., -30.], [30., 30.]);
    d.add_feature(ext(sk, BoolOp::Add, "10"));
    let c = sk_circulos(&mut d, XY, &[([0., 0.], 10.)]);
    d.add_feature(ext(c, BoolOp::Add, "30"));
    let s = fenkra_solidos::final_shape(&d).unwrap();
    let topo = s.topology().unwrap();
    let lado = topo.faces.iter().find(|f| f.kind != 0).expect("face do pino").point;
    let tags = vec![0; s.face_count() as usize];
    let (x, _, como) = s.filete_faces_tagged([25., 25., 10.], lado, 4., 0, &tags).unwrap();
    assert_eq!(como, 2);
    let soma = 2. * PI * (10. + 4. * (10. - 3. * PI) / (12. - 3. * PI)) * canto(4.);
    let v0 = 36000. + PI * 100. * 20.;
    assert!(x.is_valid() && (x.mass().volume - v0 - soma).abs() < 0.05, "{} != {}", x.mass().volume - v0, soma);

    // tronco de cone: a mesma aresta pelo filete do kernel e pela seção exata
    let mut d = Document::new("cone");
    d.add_feature(primitiva(PrimKind::Cone, "40", "20", "30", "0"));
    let s = fenkra_solidos::final_shape(&d).unwrap();
    let topo = s.topology().unwrap();
    let lado = topo.faces.iter().find(|f| f.kind != 0).expect("face do cone").point;
    let topo_p = topo.faces.iter().filter(|f| f.kind == 0).map(|f| f.point).max_by(|a, b| a[2].total_cmp(&b[2])).unwrap();
    let tags = vec![0; s.face_count() as usize];
    let (k, _) = s.face_face_fillet_tagged(topo_p, lado, 2., &tags).unwrap();
    let (x, _, _) = s.filete_faces_tagged(topo_p, lado, 2., 0, &tags).unwrap();
    let (vk, vx) = (k.mass().volume, x.mass().volume);
    assert!(x.is_valid() && vk < s.mass().volume && (vk - vx).abs() < 1e-3 * (s.mass().volume - vk), "{vk} {vx}");
}

#[test]
fn faces_paralelas_e_a_mesma_face_dao_erro_claro() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let s = fenkra_solidos::final_shape(&chao_e_parede(&[[50., 10.]])).unwrap();
    let tags = vec![0; s.face_count() as usize];
    let e = s.filete_faces_tagged(CHAO, CHAO, 5., 0, &tags).err().unwrap().0;
    assert!(e.contains("diferentes"), "{e}");
    assert!(s.filete_faces_tagged(CHAO, [30., 0., 20.], 5., 0, &tags).is_err());
}

#[test]
fn lado_salva_abre_e_nao_aparece_no_arquivo_antigo() {
    let novo = EdgeExtra { lado: 2, ..Default::default() };
    let txt = serde_json::to_string(&novo).unwrap();
    assert_eq!(serde_json::from_str::<EdgeExtra>(&txt).unwrap(), novo);
    let velho = serde_json::to_string(&EdgeExtra::default()).unwrap();
    assert!(!velho.contains("lado"), "{velho}");
    assert_eq!(serde_json::from_str::<EdgeExtra>(&velho).unwrap().lado, 0);
}

#[test]
fn previa_mostra_o_filete_e_o_erro_antes_de_concluir() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let leve = |r: &str| {
        let mut d = chao_e_parede(&VAO);
        let id = filete_de_face(&mut d, r, CHAO, PAREDE, 0);
        let mut cache = fenkra_solidos::Cache::default();
        cache.leve = Some(id);
        (fenkra_solidos::recompute_cached(&d, &mut cache), id)
    };
    let (r, id) = leve("10");
    let v = r.previas.iter().find(|p| p.feature == id).expect("prévia");
    // o arco vai de (40, 10) a (50, 20), em toda a altura
    assert!(!v.triangulos.is_empty());
    assert!(v.triangulos.iter().flatten().all(|p| p[0] > 39.9 && p[0] < 50.1 && p[1] > 9.9 && p[1] < 20.1), "{:?}", v.triangulos);
    assert!((volume_total(&r) - 984. * 40.).abs() < 1e-3, "a prévia não mexe na peça");
    let (r, id) = leve("3");
    assert!(matches!(&r.status[&id], Status::Error(m) if m.contains("aumente o raio")), "{:?}", r.status[&id]);
}
