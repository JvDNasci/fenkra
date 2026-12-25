// SPDX-License-Identifier: LGPL-2.1-or-later
//! B616: texto gravado e em relevo. O volume é a área das letras vezes a distância.

use fenkra_core::{BoolOp, Document, Extent, Extrude, ExtrudeEnds, FeatureKind, Id, OriginPlane, PlaneRef, RefKind, Sketch, SketchData, TextoPerfil};
use fenkra_solidos::texto_perfil::contornos;
use fenkra_solidos::{recompute, Status};

/// Área dos contornos pela fórmula do cadarço, contando como vazio o laço dentro de um número ímpar
/// de outros.
fn area(c: &[Vec<[f64; 2]>]) -> f64 {
    let cadarco = |l: &[[f64; 2]]| (0..l.len()).map(|i| l[i][0] * l[(i + 1) % l.len()][1] - l[(i + 1) % l.len()][0] * l[i][1]).sum::<f64>().abs() / 2.;
    let dentro = |p: [f64; 2], l: &[[f64; 2]]| {
        (0..l.len()).filter(|i| {
            let (a, b) = (l[*i], l[(*i + 1) % l.len()]);
            (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        }).count() % 2 == 1
    };
    c.iter().enumerate().map(|(i, l)| if c.iter().enumerate().filter(|(j, o)| *j != i && dentro(l[0], o)).count() % 2 == 0 { cadarco(l) } else { -cadarco(l) }).sum()
}

/// Placa 80 × 30 × 5 = 12 000 mm³ com um sketch vazio no topo dela, onde vai o texto.
fn placa(texto: &str, op: BoolOp, dist: &str) -> (Document, Id) {
    let mut d = Document::new("texto");
    let xy = PlaneRef::Origin(OriginPlane::XY);
    let mut sk = SketchData::default();
    sk.add_rect(&mut || d.alloc(), [-40., -15.], [40., 15.], false);
    let base = d.add_feature(FeatureKind::Sketch(Sketch { plane: xy, data: sk }));
    let ex = |sketch, op, alto: &str, ends| Extrude { sketch, op, extent: Extent::Blind(alto.into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends };
    d.add_feature(FeatureKind::Extrude(ex(base, BoolOp::Add, "5", ExtrudeEnds::default())));
    let topo = d.add_geometry(RefKind::OffsetPlane { base: xy, offset: "5".into() });
    let s = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Datum(topo), data: Default::default() }));
    let ends = ExtrudeEnds { texto: Some(TextoPerfil { texto: texto.into(), altura: "10".into(), ..Default::default() }), ..Default::default() };
    let id = d.add_feature(FeatureKind::Extrude(ex(s, op, dist, ends)));
    (d, id)
}

fn volume(d: &Document, id: Id) -> f64 {
    let r = recompute(d);
    assert!(matches!(r.status[&id], Status::Ok), "{:?}", r.status[&id]);
    r.bodies.iter().map(|b| b.mass.volume).sum()
}

#[test]
fn letra_i_tem_a_area_da_fonte() {
    let c = contornos("I", "plex", 10., [0., 0.], 0.).unwrap();
    assert_eq!(c.len(), 1);
    let (lo, hi) = c[0].iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(a, b), p| ([a[0].min(p[0]), a[1].min(p[1])], [b[0].max(p[0]), b[1].max(p[1])]));
    // altura da maiúscula = 10. O "I" da IBM Plex tem serifas: em unidades da fonte são dois pés de
    // 280 × 70 e a haste de 84 × 558 = 46872; a maiúscula mede 698, logo a escala é 10/698
    assert!((hi[1] - lo[1] - 10.).abs() < 1e-6, "{lo:?} {hi:?}");
    let esperado = (2. * 280. * 70. + 84. * 558.) * (10_f64 / 698.).powi(2);
    assert!((area(&c) - esperado).abs() < 1e-6, "{} {esperado}", area(&c));
    assert!((lo[0] + hi[0]).abs() < 1e-9 && (lo[1] + hi[1]).abs() < 1e-9, "centrado na posição");
}

#[test]
fn texto_gravado_e_em_relevo_mudam_o_volume_pela_area_das_letras() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // "IO": o I com serifas mais um anel (o miolo do O fica vazio)
    let c = contornos("IO", "plex", 10., [0., 0.], 0.).unwrap();
    assert_eq!(c.len(), 3);
    let a = area(&c);
    assert!(a > 20. && a < 100., "{a}");
    let (d, id) = placa("IO", BoolOp::Cut, "1");
    let v = volume(&d, id);
    assert!((v - (12000. - a * 1.)).abs() < 1e-3, "{v} {a}");
    let (d, id) = placa("IO", BoolOp::Add, "2");
    let v = volume(&d, id);
    assert!((v - (12000. + a * 2.)).abs() < 1e-3, "{v} {a}");
}

#[test]
fn texto_vazio_e_caractere_ausente_dao_erro_claro() {
    assert!(contornos("  ", "plex", 10., [0., 0.], 0.).is_err());
    assert!(contornos("\u{4e00}", "plex", 10., [0., 0.], 0.).unwrap_err().contains("caractere"));
    assert!(contornos("A", "outra", 10., [0., 0.], 0.).is_err());
}
