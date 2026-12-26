// SPDX-License-Identifier: LGPL-2.1-or-later
//! Rosca de furo representada na vista: três quartos de círculo no diâmetro maior.

use fenkra_core::sketch::Curve;
use fenkra_core::*;
use fenkra_desenho::layout::{view_items, Prim};
use fenkra_desenho::source::Models;
use fenkra_desenho::*;

/// Placa 80 × 60 × 20 com um furo M8 em (40, 30).
fn placa() -> Document {
    let mut d = Document::new("Placa");
    let mut data = SketchData::default();
    let mut n = 18_000_000u64;
    let mut al = move || {
        n += 1;
        Id(n)
    };
    let ids: Vec<Id> = [[0., 0.], [80., 0.], [80., 60.], [0., 60.]].iter().map(|p| data.add_point(&mut al, p[0], p[1])).collect();
    for i in 0..4 {
        data.add_curve(&mut al, Curve::Line { a: ids[i], b: ids[(i + 1) % 4] }, false);
    }
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind("20".into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    let mut data = SketchData::default();
    let p = data.add_point(&mut al, 40., 30.);
    data.add_curve(&mut al, Curve::Point { p }, false);
    let sketch = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data }));
    d.add_feature(FeatureKind::Hole(Hole { sketch, kind: HoleKind::Simples, diameter: "6.8".into(), depth: Extent::ThroughAll, thread: Some("M8x1.25".into()), thread_modeled: false, standard: None, points: vec![], dir: None, reverse: true, tip: None, taper: "0".into(), left_hand: false, extra: Default::default() }));
    d
}

#[test]
fn furo_m8_ganha_arco_de_raio_quatro_na_superior() {
    assert_eq!(fenkra_desenho::roscas::diametro_maior("M8x1,25-6H"), Some(8.));
    assert_eq!(fenkra_desenho::roscas::diametro_maior("1/4-20"), None);
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let dir = std::env::temp_dir().join(format!("fenkra_rosca_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("p.fkp"), placa().to_json()).unwrap();
    let mut m = Models::new(Some(dir));
    let mut d = Drawing::new("rosca", Format::A4);
    let folha = d.sheets[0].id;
    let fonte = Source { path: "p.fkp".into(), display_state: String::new(), hidden: vec![] };
    let v = d.add_view(folha, fonte, ViewKind::Standard(Dir::Topo), [150., 100.], 1.);
    let arcos = |d: &Drawing, m: &mut Models| {
        view_items(d, v, m)
            .iter()
            .filter(|i| match &i.prim {
                Prim::Line { pts, .. } if pts.len() == 55 => {
                    // o arco não fecha: três quartos de volta
                    let c = [(pts[0][0] + pts[36][0]) / 2., (pts[0][1] + pts[36][1]) / 2.];
                    pts.iter().all(|q| ((q[0] - c[0]).hypot(q[1] - c[1]) - 4.).abs() < 0.01)
                }
                _ => false,
            })
            .count()
    };
    assert_eq!(arcos(&d, &mut m), 1);
    d.views[0].roscas = false;
    assert_eq!(arcos(&d, &mut m), 0);
    // vista gravada antes abre sem a representação
    let mut velho: serde_json::Value = serde_json::to_value(&d.views[0]).unwrap();
    velho.as_object_mut().unwrap().remove("roscas");
    assert!(!serde_json::from_value::<View>(velho).unwrap().roscas);
}
