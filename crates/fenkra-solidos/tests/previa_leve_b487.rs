// SPDX-License-Identifier: LGPL-2.1-or-later
//! B487: extrusão e furo abertos para edição mostram só a ferramenta, em arestas, e não refazem o corpo.
//! O bloco dos testes tem 60 x 40 x 20 (z de 0 a 20), volume 48000.

mod common;

use common::*;
use fenkra_core::*;
use fenkra_solidos::previa_leve::{cobre, cobre_no, PreviaViz};
use fenkra_solidos::{recompute_cached, Cache, RecomputeResult, Status};
use std::time::Instant;

const XY: PlaneRef = PlaneRef::Origin(OriginPlane::XY);

fn bloco() -> (Document, Id, PlaneRef) {
    let mut d = Document::new("bloco");
    let sk = sk_rect(&mut d, XY, [-30., -20.], [30., 20.]);
    let base = d.add_feature(ext(sk, BoolOp::Add, "20"));
    let topo = d.add_offset_plane(XY, "20");
    (d, base, PlaneRef::Datum(topo))
}

fn previa(r: &RecomputeResult, id: Id) -> &PreviaViz {
    assert_eq!(r.status[&id], Status::Ok);
    r.previas.iter().find(|p| p.feature == id).expect("prévia do comando aberto")
}

/// Caixa das linhas da prévia.
fn caixa(v: &PreviaViz) -> ([f64; 3], [f64; 3]) {
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in v.linhas.iter().flatten() {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    (lo, hi)
}

#[test]
fn extrusao_aberta_mostra_o_volume_que_entra_e_o_corpo_nao_muda() {
    if !kernel_disponivel() {
        return;
    }
    let (mut d, _, topo) = bloco();
    let sk = sk_rect(&mut d, topo, [-5., -5.], [5., 5.]);
    let id = d.add_feature(ext(sk, BoolOp::Add, "15"));
    let mut cache = Cache::default();
    cache.leve = Some(id);
    let leve = recompute_cached(&d, &mut cache);
    assert!((volume_total(&leve) - 48000.).abs() < 1e-6);
    let v = previa(&leve, id);
    let (lo, hi) = caixa(v);
    assert!((lo[2] - 20.).abs() < 1e-3 && (hi[2] - 35.).abs() < 1e-3, "{lo:?} {hi:?}");
    assert!((hi[0] - 5.).abs() < 1e-3 && !v.triangulos.is_empty());
    // mudar o campo muda a prévia, não o corpo
    if let FeatureKind::Extrude(e) = &mut d.feature_mut(id).unwrap().kind {
        e.extent = Extent::Blind("25".into());
    }
    let r = recompute_cached(&d, &mut cache);
    assert!((caixa(previa(&r, id)).1[2] - 45.).abs() < 1e-3);
    // concluir: 48000 + 10 x 10 x 25
    cache.leve = None;
    let r = recompute_cached(&d, &mut cache);
    assert!((volume_total(&r) - 50500.).abs() < 1e-3, "{}", volume_total(&r));
    assert!(r.previas.is_empty());
}

/// O corte "através de tudo" é bem mais comprido que a peça; as arestas param na face de baixo.
#[test]
fn corte_e_furo_abertos_mostram_arestas_dentro_da_peca() {
    if !kernel_disponivel() {
        return;
    }
    let pi = std::f64::consts::PI;
    for furo in [false, true] {
        let (mut d, _, topo) = bloco();
        let k = if furo {
            furo_passante(sk_pontos(&mut d, topo, &[[10., 0.]]), "4")
        } else {
            let sk = sk_rect(&mut d, topo, [8., -2.], [12., 2.]);
            FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Cut, extent: Extent::ThroughAll, reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() })
        };
        let id = d.add_feature(k);
        let mut cache = Cache::default();
        cache.leve = Some(id);
        let leve = recompute_cached(&d, &mut cache);
        assert!((volume_total(&leve) - 48000.).abs() < 1e-6);
        let v = previa(&leve, id);
        assert!(v.triangulos.is_empty(), "o que sai aparece só em arestas");
        let (lo, hi) = caixa(v);
        assert!(lo[2].abs() < 1e-3 && (hi[2] - 20.).abs() < 1e-3, "furo {furo}: {lo:?} {hi:?}");
        assert!(lo[0] > 7.99 && hi[0] < 12.01 && hi[0] - lo[0] > 3.5, "furo {furo}: {lo:?} {hi:?}");
        cache.leve = None;
        let r = recompute_cached(&d, &mut cache);
        let sai = if furo { pi * 4. * 20. } else { 16. * 20. };
        assert!((volume_total(&r) - (48000. - sai)).abs() < 0.01, "furo {furo}: {}", volume_total(&r));
    }
}

#[test]
fn so_fica_leve_no_fim_e_com_corpo_para_agir() {
    let (mut d, base, topo) = bloco();
    assert!(!cobre_no(&d, d.feature(base).unwrap()), "a primeira extrusão da peça aparece inteira");
    let sk = sk_rect(&mut d, topo.clone(), [-5., -5.], [5., 5.]);
    let id = d.add_feature(ext(sk, BoolOp::Add, "15"));
    assert!(cobre_no(&d, d.feature(id).unwrap()));
    let pts = sk_pontos(&mut d, topo, &[[10., 0.]]);
    let furo = d.add_feature(furo_passante(pts, "4"));
    assert!(!cobre_no(&d, d.feature(id).unwrap()), "o furo depois dela lê as faces novas");
    assert!(cobre_no(&d, d.feature(furo).unwrap()));
    // interseção não se entende pela ferramenta; rosca modelada tem a prévia própria (B351)
    assert!(!cobre(&ext(sk, BoolOp::Intersect, "15")));
    let mut k = furo_passante(pts, "6.8");
    if let FeatureKind::Hole(h) = &mut k {
        h.thread = Some("M8".into());
        h.thread_modeled = true;
    }
    assert!(!cobre(&k));
}

/// Numa placa com 48 furos, mudar a altura da extrusão aberta não paga a booleana. O tempo sai impresso
/// (meta de 50 ms em release); o teste só cobra que seja menor que o cálculo inteiro.
#[test]
fn extrusao_leve_custa_menos_que_a_inteira() {
    if !kernel_disponivel() {
        return;
    }
    let (mut d, _, topo) = bloco();
    let cs: Vec<[f64; 2]> = (0..48).map(|i| [-27. + 7.5 * (i % 8) as f64, -17. + 6.5 * (i / 8) as f64]).collect();
    let pts = sk_pontos(&mut d, topo.clone(), &cs);
    d.add_feature(furo_passante(pts, "2"));
    let sk = sk_rect(&mut d, topo, [-29., -19.], [29., 19.]);
    let id = d.add_feature(ext(sk, BoolOp::Add, "5"));
    let mede = |leve: Option<Id>| {
        let mut d = d.clone();
        let mut cache = Cache::default();
        cache.leve = leve;
        let _ = recompute_cached(&d, &mut cache);
        if let FeatureKind::Extrude(e) = &mut d.feature_mut(id).unwrap().kind {
            e.extent = Extent::Blind("6".into());
        }
        let t = Instant::now();
        let _ = recompute_cached(&d, &mut cache);
        t.elapsed()
    };
    let (inteira, leve) = (mede(None), mede(Some(id)));
    println!("B487 extrusão em placa com 48 furos: inteira {inteira:?}, leve {leve:?}");
    assert!(leve < inteira, "leve {leve:?}, inteira {inteira:?}");
}
