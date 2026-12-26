// SPDX-License-Identifier: LGPL-2.1-or-later
//! B192: as cotas do assistente determinam a peça. O teste refaz as posições só com o que as cotas
//! dizem (âncoras e valor), sem usar a conferência do programa, e compara com as do projeto.

mod common;

use common::*;
use fenkra_core::pmi::{Pmi, PmiKind};
use fenkra_core::*;
use fenkra_solidos::esquema_pmi::{self, ModoEsquema, RegrasEsquema};
use fenkra_solidos::recompute;

/// Bloco de 100 × 60 × 20 com degrau de x = 70 a 100 rebaixado até z = 12 e quatro furos Ø8.
fn peca() -> Document {
    let xy = PlaneRef::Origin(OriginPlane::XY);
    let mut d = Document::new("degrau");
    let base = sk_rect(&mut d, xy, [0., 0.], [100., 60.]);
    d.add_feature(ext(base, BoolOp::Add, "12"));
    let alto = sk_rect(&mut d, xy, [0., 0.], [70., 60.]);
    d.add_feature(ext(alto, BoolOp::Add, "20"));
    let topo = PlaneRef::Datum(d.add_offset_plane(xy, "20"));
    let centros = sk_pontos(&mut d, topo, &[[15., 15.], [55., 15.], [15., 45.], [55., 45.]]);
    d.add_feature(furo_passante(centros, "8"));
    d
}

/// Posições que as cotas dão no eixo `k`, partindo de 0, e quantas cotas há nele.
fn reconstruir(pmi: &[Pmi], k: usize) -> (Vec<f64>, usize) {
    let cotas: Vec<(f64, f64)> = pmi
        .iter()
        .filter(|p| matches!(p.kind, PmiKind::Linear))
        .map(|p| (p.anchors[0], p.anchors[1]))
        .filter(|(a, b)| (0..3).all(|j| j == k || (a[j] - b[j]).abs() < 1e-6))
        .map(|(a, b)| (a[k], b[k]))
        .collect();
    let mut achadas = vec![0.];
    let tem = |v: &[f64], x: f64| v.iter().any(|y: &f64| (y - x).abs() < 1e-6);
    loop {
        let antes = achadas.len();
        for (a, b) in &cotas {
            match (tem(&achadas, *a), tem(&achadas, *b)) {
                (true, false) => achadas.push(*b),
                (false, true) => achadas.push(*a),
                _ => {}
            }
        }
        if achadas.len() == antes {
            break;
        }
    }
    achadas.sort_by(f64::total_cmp);
    (achadas, cotas.len())
}

fn iguais(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
}

#[test]
fn as_cotas_refazem_a_peca_sem_repetir_e_sem_faltar() {
    if !kernel_disponivel() {
        return;
    }
    let d = peca();
    let r = recompute(&d);
    assert!(problema_de_status(&d, &r).is_none(), "{:?}", problema_de_status(&d, &r));
    // 100·60·12 + 70·60·8 − 4·π·4²·20 = 72 000 + 33 600 − 4 021,24 = 101 578,76 mm³
    let vol = 72_000. + 33_600. - 4. * std::f64::consts::PI * 16. * 20.;
    assert!((volume_total(&r) - vol).abs() < 1e-3, "{}", volume_total(&r));
    for modo in [ModoEsquema::MaisMenos, ModoEsquema::Geometrico] {
        let (drf, prop, c) = esquema_pmi::propor_e_conferir(&d, &RegrasEsquema { modo, ..Default::default() }).unwrap();
        // A embaixo, B em y = 0 e C em x = 0: as três posições de partida valem zero
        assert_eq!(drf.iter().map(|r| r.normal.map(f64::round)).collect::<Vec<_>>(), [[0., 0., -1.], [0., -1., 0.], [-1., 0., 0.]]);
        // faces e eixos do projeto; n posições pedem exatamente n − 1 cotas
        for (k, certas) in [vec![0., 15., 55., 70., 100.], vec![0., 15., 45., 60.], vec![0., 12., 20.]].iter().enumerate() {
            let (achadas, n) = reconstruir(&prop, k);
            assert!(iguais(&achadas, certas), "eixo {k}: {achadas:?}");
            assert_eq!(n, certas.len() - 1, "eixo {k}: {:?}", prop.iter().map(|p| &p.name).collect::<Vec<_>>());
        }
        let furo = prop.iter().find(|p| p.name.starts_with("Furo ")).unwrap();
        assert_eq!(furo.style.prefix, "4× ");
        assert!(c.determina() && c.sobram.is_empty(), "{c:?}");
        // nomes únicos: regenerar acha cada cota pelo nome
        let nomes: std::collections::HashSet<_> = prop.iter().map(|p| &p.name).collect();
        assert_eq!(nomes.len(), prop.len());
    }
}

#[test]
fn cota_manual_que_repete_e_regra_desligada_aparecem_na_conferencia() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = peca();
    let (_, prop) = esquema_pmi::propor(&d, &RegrasEsquema::default()).unwrap();
    let mut manual = prop.iter().find(|p| p.name == "Total A").unwrap().clone();
    manual.name = "minha altura".into();
    manual.folder = String::new();
    d.pmi.push(manual);
    let (_, _, c) = esquema_pmi::propor_e_conferir(&d, &RegrasEsquema::default()).unwrap();
    assert_eq!(c.sobram, ["minha altura"]);
    let mut sem = RegrasEsquema::default();
    sem.furo.gerar = false;
    let (_, _, c) = esquema_pmi::propor_e_conferir(&d, &sem).unwrap();
    // o diâmetro, dois x e dois y
    assert_eq!(c.faltam.len(), 5, "{c:?}");
}

#[test]
fn esquema_gravado_volta_igual_e_nao_duplica() {
    if !kernel_disponivel() {
        return;
    }
    let mut d = peca();
    esquema_pmi::gerar(&mut d, &RegrasEsquema::default(), false).unwrap();
    let mut aberto = Document::from_json(&d.to_json()).unwrap();
    assert_eq!(aberto.pmi, d.pmi);
    let r = esquema_pmi::gerar(&mut aberto, &RegrasEsquema::default(), false).unwrap();
    assert_eq!((r.novas, r.removidas), (0, 0));
}
