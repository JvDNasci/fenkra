// SPDX-License-Identifier: LGPL-2.1-or-later
//! B558: parede base com um perfil de asa (spline fechada, ou spline mais a linha do bordo de fuga).
//! A chapa tem de sair como placa plana preenchida pelo perfil, na mesma curva da extrusão.

use super::*;
use fenkra_core::sketch::Curve;

/// Contorno de um aerofólio simétrico (corda 200 mm, espessura relativa 12 %), do bordo de fuga
/// pela face superior até o bordo de ataque e de volta pela inferior.
fn pontos_asa(n: usize) -> Vec<[f64; 2]> {
    let c = 200.0;
    let y = |x: f64| {
        let t = x / c;
        5. * 0.12 * c * (0.2969 * t.sqrt() - 0.126 * t - 0.3516 * t * t + 0.2843 * t.powi(3) - 0.1015 * t.powi(4))
    };
    let xs: Vec<f64> = (0..=n).map(|i| c * (1. - i as f64 / n as f64)).collect();
    let mut p: Vec<[f64; 2]> = xs.iter().map(|x| [*x, y(*x)]).collect();
    for x in xs.iter().rev().skip(1) {
        p.push([*x, -y(*x)]);
    }
    p
}

fn sketch_asa(fechada: bool, plane: PlaneRef) -> (Document, Id) {
    let mut d = Document::new("asa");
    d.sheet = Some(SheetParams::default());
    let mut data = SketchData::default();
    let mut n = 8_800_000u64;
    let mut al = || {
        n += 1;
        Id(n)
    };
    let p = pontos_asa(10);
    let mut ids: Vec<Id> = p.iter().map(|q| data.add_point(&mut al, q[0], q[1])).collect();
    if fechada {
        let primeiro = ids[0];
        *ids.last_mut().unwrap() = primeiro; // mesmo ponto no começo e no fim
        data.add_curve(&mut al, Curve::Spline { pts: ids }, false);
    } else {
        // bordo de fuga fechado por uma linha reta
        let (a, b) = (ids[0], *ids.last().unwrap());
        data.add_curve(&mut al, Curve::Spline { pts: ids }, false);
        data.add_curve(&mut al, Curve::Line { a: b, b: a }, false);
    }
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane, data }));
    (d, sk)
}

fn ok(st: Option<&Status>) -> bool {
    matches!(st, Some(Status::Ok | Status::Warning(_)))
}

fn confere(plane_de: impl Fn(&mut Document) -> PlaneRef, fechada: bool) {
    // referência: a extrusão do mesmo sketch
    let mut pre = Document::new("asa");
    let pl = plane_de(&mut pre);
    let (mut dc, sk) = sketch_asa(fechada, pl);
    dc.references = pre.references.clone();
    let ex = dc.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind("2".into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    let r = recompute(&dc);
    assert_eq!(r.status[&ex], Status::Ok, "extrusão: {:?}", r.status[&ex]);
    let vex = r.bodies[0].mass.volume;
    let bex = final_shape(&dc).unwrap().bbox().unwrap();
    // a chapa, no mesmo sketch
    let (mut ds, sk) = sketch_asa(fechada, pl);
    ds.references = pre.references.clone();
    let w = ds.add_feature(FeatureKind::SmWall(SmWall { sketch: sk, reverse: false, offset: String::new(), mid: false, surface: None }));
    let r = recompute(&ds);
    assert!(ok(r.status.get(&w)), "parede: {:?}", r.status.get(&w));
    assert_eq!(r.bodies.len(), 1);
    let v = r.bodies[0].mass.volume;
    assert!((v - vex).abs() < 1e-6 * vex.abs().max(1.), "volume da chapa {v} contra a extrusão {vex}");
    let b = final_shape(&ds).unwrap().bbox().unwrap();
    for i in 0..3 {
        assert!((b.0[i] - bex.0[i]).abs() < 1e-3 && (b.1[i] - bex.1[i]).abs() < 1e-3, "caixa {b:?} contra {bex:?}");
    }
}

#[test]
fn parede_base_com_asa_de_spline_fechada() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    confere(|_| PlaneRef::Origin(OriginPlane::XY), true);
}

#[test]
fn parede_base_com_asa_de_spline_e_linha() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    confere(|_| PlaneRef::Origin(OriginPlane::XY), false);
}

#[test]
fn parede_base_com_asa_em_plano_inclinado() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    for fechada in [true, false] {
        confere(
            |d| {
                let n = geo3d::unit([1., 2., 3.]).unwrap();
                let x = geo3d::unit(fenkra_kernel::cross(n, [0., 0., 1.])).unwrap();
                PlaneRef::Datum(d.add_face_plane([30., -20., 15.], x, n, None))
            },
            fechada,
        );
    }
}

/// Spline fechada (mesmo ponto no começo e no fim, como o clique no primeiro ponto) levada ao modo de
/// pontos de controle: a curva não pode sair da caixa do perfil (laço enorme).
#[test]
fn asa_fechada_no_modo_de_controle_fica_dentro_do_perfil() {
    let (mut d, _) = sketch_asa(true, PlaneRef::Origin(OriginPlane::XY));
    let FeatureKind::Sketch(s) = &mut d.features[0].kind else { unreachable!() };
    let sp = s.data.curves[0].id;
    assert!(s.data.spline_c2(sp));
    let uv = s.data.spline_uv(sp);
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for q in &uv {
        for i in 0..2 {
            lo[i] = lo[i].min(q[i]);
            hi[i] = hi[i].max(q[i]);
        }
    }
    assert!(lo[0] > -3. && hi[0] < 203. && lo[1] > -16. && hi[1] < 16., "a spline escapou do perfil: {lo:?} {hi:?}");
}

/// Spline pelos pontos dados, com o bordo de fuga fechado por uma linha, e a parede base sobre ela.
fn parede_dos_pontos(p: &[[f64; 2]]) -> (f64, ([f64; 3], [f64; 3])) {
    let mut d = Document::new("asa");
    d.sheet = Some(SheetParams::default()); // espessura 2
    let mut data = SketchData::default();
    let mut n = 8_900_000u64;
    let mut al = || {
        n += 1;
        Id(n)
    };
    let ids: Vec<Id> = p.iter().map(|q| data.add_point(&mut al, q[0], q[1])).collect();
    let (a, b) = (ids[0], ids[ids.len() - 1]);
    data.add_curve(&mut al, Curve::Spline { pts: ids }, false);
    data.add_curve(&mut al, Curve::Line { a: b, b: a }, false);
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    let w = d.add_feature(FeatureKind::SmWall(SmWall { sketch: sk, reverse: false, offset: String::new(), mid: false, surface: None }));
    let r = recompute(&d);
    assert!(ok(r.status.get(&w)), "parede: {:?}", r.status.get(&w));
    assert_eq!(r.bodies.len(), 1);
    // caixa pela malha: a caixa do kernel usa os polos da B-spline, que passam um pouco da curva
    let mut caixa = ([f64::MAX; 3], [f64::MIN; 3]);
    for q in r.bodies[0].mesh.positions.chunks_exact(3) {
        for i in 0..3 {
            caixa.0[i] = caixa.0[i].min(q[i] as f64);
            caixa.1[i] = caixa.1[i].max(q[i] as f64);
        }
    }
    // volume pela malha fina: `mass` erra em face plana limitada por spline longa
    let v = crate::chapa_fechada::volume_com(&final_shape(&d).unwrap(), 0.01);
    (v, caixa)
}

/// NACA 0012, corda 200: a área do perfil é a integral de 2·y(x), que dá
/// 10·0,12·200²·(0,2969·2/3 − 0,126/2 − 0,3516/3 + 0,2843/4 − 0,1015/5) = 3288,4 mm²;
/// com a espessura 2 o volume é 6576,8 mm³. A caixa é a corda, ±12 (6 % para cada lado) e 0 a 2.
#[test]
fn parede_base_naca_confere_area_e_volume() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let c = 200.0;
    let xs: Vec<f64> = (0..=12).map(|i| c * (1. + (std::f64::consts::PI * i as f64 / 12.).cos()) / 2.).collect();
    let y = |x: f64| {
        let t = x / c;
        5. * 0.12 * c * (0.2969 * t.max(0.).sqrt() - 0.126 * t - 0.3516 * t * t + 0.2843 * t.powi(3) - 0.1015 * t.powi(4))
    };
    let mut p: Vec<[f64; 2]> = xs.iter().map(|x| [*x, y(*x)]).collect();
    p.extend(xs.iter().rev().skip(1).map(|x| [*x, -y(*x)]));
    let (v, (lo, hi)) = parede_dos_pontos(&p);
    assert!((v / 6576.8 - 1.).abs() < 0.005, "volume {v}, esperado 6576,8 (área {})", v / 2.);
    for (a, e) in lo.iter().zip([0., -12., 0.]).chain(hi.iter().zip([200., 12., 2.])) {
        assert!((a - e).abs() < 0.2, "caixa {lo:?} {hi:?}");
    }
}

/// O caso do reporte: cliques muito desiguais (dois quase juntos no bordo de ataque e o seguinte lá no
/// bordo de fuga). A ponta da interpolação estourava e a chapa saía como um laço até y = 179, longe
/// dos pontos. Agora o contorno fica junto do perfil, e o volume é a área desse contorno vezes 2.
#[test]
fn parede_base_com_pontos_desiguais_nao_da_laco() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let y = |x: f64| {
        let t: f64 = x / 200.;
        120. * (0.2969 * t.sqrt() - 0.126 * t - 0.3516 * t * t + 0.2843 * t.powi(3) - 0.1015 * t.powi(4))
    };
    let mut p: Vec<[f64; 2]> = [200., 107., 67., 0.].iter().map(|x| [*x, y(*x)]).collect();
    p.extend([4., 6., 200.].iter().map(|x| [*x, -y(*x)]));
    let (v, (lo, hi)) = parede_dos_pontos(&p);
    assert!(lo[0] > -3. && hi[0] < 201. && lo[1] > -26. && hi[1] < 16., "a chapa escapou do perfil: {lo:?} {hi:?}");
    // área do mesmo contorno pela réplica em Rust da spline (sem o kernel de faces), mais a reta final
    let q = fenkra_core::spline::Hermite::interpolada(&p, false).unwrap().amostra(4000);
    let area = (0..q.len()).map(|i| { let (a, b) = (q[i], q[(i + 1) % q.len()]); a[0] * b[1] - b[0] * a[1] }).sum::<f64>().abs() / 2.;
    assert!((v / (2. * area) - 1.).abs() < 0.005, "volume {v}, contorno × espessura {}", 2. * area);
}
