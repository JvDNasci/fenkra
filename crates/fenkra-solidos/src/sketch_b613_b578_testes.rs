// SPDX-License-Identifier: LGPL-2.1-or-later
//! Aceites de B613 e B578 no sólido: volumes calculados à mão.
use crate::{recompute, recompute_cached, Cache, RecomputeResult, Status};
use fenkra_core::doc::*;
use fenkra_core::sketch::{Curve, Kind};
use fenkra_core::sketch_padrao::TipoPadrao;
use fenkra_core::{Document, Id, SketchData};
use std::f64::consts::PI;

fn novo_sketch(d: &mut Document, monta: impl FnOnce(&mut SketchData, &mut dyn FnMut() -> Id)) -> Id {
    let mut s = SketchData::default();
    monta(&mut s, &mut || d.alloc());
    d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: s }))
}
fn extruda(d: &mut Document, sketch: Id, h: &str) -> Id {
    d.add_feature(FeatureKind::Extrude(Extrude {
        sketch,
        op: BoolOp::Add,
        extent: Extent::Blind(h.into()),
        reverse: false,
        taper: "0".into(),
        thin: None,
        thin_side: 0,
        dir: None,
        ends: Default::default(),
    }))
}
fn volume(r: &RecomputeResult) -> f64 {
    for (id, s) in &r.status {
        assert!(matches!(s, Status::Ok), "#{}: {s:?}", id.0);
    }
    r.bodies.iter().map(|b| b.mass.volume).sum()
}
fn perto(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6 * b.abs().max(1.), "{a} em vez de {b}");
}

/// Placa 100 × 100 × 10 com furos de 8 num círculo de 60, a quantidade por `n`.
fn flange(d: &mut Document, n: &str) -> (Id, Id) {
    let vars = std::collections::HashMap::from([("furos".to_string(), 6.)]);
    let mut padrao = Id(0);
    let sk = novo_sketch(d, |s, mut al| {
        s.add_rect(&mut al, [-50., -50.], [50., 50.], false);
        let o = s.add_point(&mut al, 0., 0.);
        s.add_constraint(&mut al, Kind::Fixed(o));
        let c = s.add_point(&mut al, 30., 0.);
        let f = s.add_curve(&mut al, Curve::Circle { c, r: 4. }, false);
        s.add_constraint(&mut al, Kind::Diameter(f, "8".into()));
        s.add_constraint(&mut al, Kind::DistanceX(o, c, "30".into()));
        padrao = s.add_padrao(&mut al, TipoPadrao::Circular { centro: o, angulo: "360".into() }, &[f], n, &vars).unwrap();
    });
    (sk, padrao)
}
fn furada(n: f64) -> f64 {
    100. * 100. * 10. - n * PI * 16. * 10.
}

#[test]
fn b613_seis_furos_viram_oito() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("t");
    let (sk, padrao) = flange(&mut d, "6");
    extruda(&mut d, sk, "10");
    let mut cache = Cache::default();
    perto(volume(&recompute_cached(&d, &mut cache)), furada(6.));
    d.dados_do_sketch_mut(sk).unwrap().padrao_mut(padrao).unwrap().n = "8".into();
    // o recompute já mostra oito, mesmo antes de o documento ganhar as cópias
    let r = recompute_cached(&d, &mut cache);
    perto(volume(&r), furada(8.));
    let com_ids_livres = d.clone();
    assert!(d.sincronizar_padroes(&Default::default()));
    assert!(!d.sincronizar_padroes(&Default::default()), "a segunda vez não muda nada");
    assert_ne!(d, com_ids_livres);
    perto(volume(&recompute_cached(&d, &mut cache)), furada(8.));
    // ida e volta pelo arquivo
    let volta = Document::from_json(&d.to_json()).unwrap();
    perto(volume(&recompute(&volta)), furada(8.));
}

#[test]
fn b613_quantidade_por_parametro() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("t");
    d.add_param("furos", "6", Unit::Numero).unwrap();
    let (sk, _) = flange(&mut d, "furos");
    extruda(&mut d, sk, "10");
    let mut cache = Cache::default();
    perto(volume(&recompute_cached(&d, &mut cache)), furada(6.));
    d.params[0].expr = "12".into();
    perto(volume(&recompute_cached(&d, &mut cache)), furada(12.));
    d.params[0].expr = "2.5".into();
    let r = recompute_cached(&d, &mut cache);
    assert!(matches!(&r.status[&sk], Status::Error(e) if e.contains("inteiro")), "{:?}", r.status[&sk]);
}

#[test]
fn b613_elipse_extrudada() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("t");
    let mut menor = Id(0);
    let sk = novo_sketch(&mut d, |s, mut al| {
        let e = s.add_elipse(&mut al, [0., 0.], [30., 10.], 8., false);
        s.add_constraint(&mut al, Kind::Length(e.maior, "80".into()));
        s.add_constraint(&mut al, Kind::Length(e.menor, "50".into()));
        menor = e.menor;
    });
    extruda(&mut d, sk, "10");
    // π · 40 · 25 · 10
    perto(volume(&recompute(&d)), 31415.926535897932);
    let s = d.dados_do_sketch_mut(sk).unwrap();
    let k = s.constraints.iter_mut().find(|c| matches!(c.kind, Kind::Length(l, _) if l == menor)).unwrap();
    *k.kind.value_mut().unwrap() = "120".into();
    perto(volume(&recompute(&d)), PI * 40. * 60. * 10.);
}

#[test]
fn b578_extruda_so_o_dominio_e_segue_a_cota() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("t");
    let (mut linhas, mut cota) = (vec![], Id(0));
    let sk = novo_sketch(&mut d, |s, mut al| {
        let (p, l) = s.add_rect(&mut al, [0., 0.], [40., 20.], false);
        s.add_constraint(&mut al, Kind::Fixed(p[0]));
        cota = s.add_constraint(&mut al, Kind::Length(l[0], "40".into()));
        s.add_constraint(&mut al, Kind::Length(l[1], "20".into()));
        linhas = l.to_vec();
        let c = s.add_point(&mut al, 100., 0.);
        let k = s.add_curve(&mut al, Curve::Circle { c, r: 10. }, false);
        s.add_constraint(&mut al, Kind::Diameter(k, "20".into()));
    });
    let dom = d.add_dominio(sk, &linhas).unwrap();
    let ex = extruda(&mut d, dom, "5");
    let mut cache = Cache::default();
    perto(volume(&recompute_cached(&d, &mut cache)), 40. * 20. * 5.);

    let k = d.dados_do_sketch_mut(sk).unwrap().constraints.iter_mut().find(|c| c.id == cota).unwrap();
    *k.kind.value_mut().unwrap() = "65".into();
    let r = recompute_cached(&d, &mut cache);
    perto(volume(&r), 65. * 20. * 5.);
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in r.bodies[0].mesh.positions.chunks_exact(3) {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i] as f64);
            hi[i] = hi[i].max(p[i] as f64);
        }
    }
    // as alças e a prévia acham o perfil pelo id do domínio
    assert_eq!(r.perfil(dom).unwrap().lines.len(), 8);
    for (a, b) in lo.iter().zip([0., 0., 0.]).chain(hi.iter().zip([65., 20., 5.])) {
        assert!((a - b).abs() < 1e-3, "{lo:?} {hi:?}");
    }
    // o comando depende do sketch dono, e o nome do domínio diz de onde ele vem
    assert!(d.dependents(sk).contains(&ex) && d.dependents(dom).contains(&ex));
    d.rename_item(dom, "Base").unwrap();
    assert!(d.name_of(dom).ends_with(" · Base"));
    let volta = Document::from_json(&d.to_json()).unwrap();
    perto(volume(&recompute(&volta)), 65. * 20. * 5.);
    // apagar o domínio com o que depende dele deixa o sketch
    let mut sem = d.clone();
    sem.delete(dom, true);
    assert!(sem.feature(ex).is_none() && sem.dados_do_sketch(sk).unwrap().dominios.is_empty());
    // curvas do domínio apagadas: o erro diz qual
    for l in &linhas {
        d.dados_do_sketch_mut(sk).unwrap().remove_curve(*l);
    }
    let r = recompute(&d);
    assert!(matches!(&r.status[&ex], Status::Error(e) if e.contains("Base") && e.contains("vazio")), "{:?}", r.status[&ex]);
}

#[test]
fn b578_varredura_por_um_grupo_do_mesmo_sketch() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let mut d = Document::new("t");
    // guia em YZ: reta de 50 e arco de raio 20 e 90°, com uma linha solta que não é da guia
    let mut guia = vec![];
    let caminho = novo_sketch(&mut d, |s, mut al| {
        let a = s.add_point(&mut al, 0., 0.);
        let b = s.add_point(&mut al, 0., 50.);
        let c = s.add_point(&mut al, 20., 50.);
        let e = s.add_point(&mut al, 20., 70.);
        guia.push(s.add_curve(&mut al, Curve::Line { a, b }, false));
        guia.push(s.add_curve(&mut al, Curve::Arc { c, s: e, e: b }, false));
        let p = s.add_point(&mut al, 80., 0.);
        let q = s.add_point(&mut al, 90., 5.);
        s.add_curve(&mut al, Curve::Line { a: p, b: q }, false);
    });
    if let Some(FeatureKind::Sketch(s)) = d.feature_mut(caminho).map(|f| &mut f.kind) {
        s.plane = PlaneRef::Origin(OriginPlane::YZ);
    }
    let dom = d.add_dominio(caminho, &guia).unwrap();
    let perfil = novo_sketch(&mut d, |s, mut al| {
        let c = s.add_point(&mut al, 0., 0.);
        s.add_curve(&mut al, Curve::Circle { c, r: 3. }, false);
    });
    d.add_feature(FeatureKind::Sweep(Sweep { sketch: perfil, spine: CurveRef::SketchCurve { sketch: caminho, curve: dom }, mode: SweepMode::Corrigido, op: BoolOp::Add, thin: None }));
    let r = recompute(&d);
    let v: f64 = r.bodies.iter().map(|b| b.mass.volume).sum();
    // Pappus: área do perfil vezes o comprimento da guia
    let esperado = PI * 9. * (50. + PI / 2. * 20.);
    assert!((v - esperado).abs() < 1e-4 * esperado, "{v} em vez de {esperado}: {:?}", r.status);
}

#[test]
fn b578_duplicar_o_sketch_da_ids_novos_aos_dominios() {
    let mut d = Document::new("t");
    let mut l = vec![];
    let sk = novo_sketch(&mut d, |s, mut al| l = s.add_rect(&mut al, [0., 0.], [10., 10.], false).1.to_vec());
    let dom = d.add_dominio(sk, &l).unwrap();
    let pasta = d.default_geometry_folder();
    let copia = d.duplicate_into(sk, pasta).unwrap();
    let novo = d.dados_do_sketch(copia).unwrap().dominios[0].id;
    assert_ne!(novo, dom);
    assert_eq!((d.sketch_dono(dom), d.sketch_dono(novo)), (sk, copia));
}

#[test]
fn b578_arquivo_antigo_abre_sem_dominios() {
    let mut d = Document::new("t");
    let sk = novo_sketch(&mut d, |s, mut al| {
        s.add_rect(&mut al, [0., 0.], [40., 20.], false);
    });
    extruda(&mut d, sk, "5");
    let json = d.to_json();
    // sem domínio o campo nem é gravado: é o mesmo texto de um arquivo de antes deles
    assert!(!json.contains("dominios"));
    let volta = Document::from_json(&json).unwrap();
    assert!(volta.dados_do_sketch(sk).unwrap().dominios.is_empty());
    if fenkra_kernel::AVAILABLE {
        perto(volume(&recompute(&volta)), 40. * 20. * 5.);
    }
}
