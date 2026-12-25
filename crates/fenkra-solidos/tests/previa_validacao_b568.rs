// SPDX-License-Identifier: LGPL-2.1-or-later
//! B568: com o comando aberto (prévia leve), a entrada inválida já aparece antes do Concluir.

use fenkra_core::*;
use fenkra_solidos::{recompute_cached, Cache, Status};

/// Bloco de 40 × 30 × 20 (volume 24000) com o comando `k` em cima, calculado como aberto.
fn aberto(k: FeatureKind) -> (Status, f64) {
    let mut d = Document::new("bloco");
    let mut dados = SketchData::default();
    dados.add_rect(&mut || d.alloc(), [-20., -15.], [20., 15.], false);
    let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: dados }));
    d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind("20".into()), reverse: false, taper: "0".into(), thin: None, thin_side: 0, dir: None, ends: Default::default() }));
    let id = d.add_feature(k);
    let mut cache = Cache::default();
    cache.leve = Some(id);
    let r = recompute_cached(&d, &mut cache);
    (r.status[&id].clone(), r.bodies.iter().map(|b| b.mass.volume).sum())
}

fn filete(raio: &str) -> FeatureKind {
    FeatureKind::Fillet(EdgeOp { value: raio.into(), edges: EdgeSel::Edges(vec![[0., -15., 20.]]), mode: EdgeMode::Constant, prop: Default::default(), keys: vec![], extra: Default::default() })
}

fn casca(e: &str) -> FeatureKind {
    FeatureKind::Shell(Shell { espessuras: vec![], faces: vec![[0., 0., 20.]], thickness: e.into(), outward: false, face_keys: vec![], closed: false, regras: vec![] })
}

#[test]
fn medida_impossivel_da_erro_com_o_comando_aberto() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    for (k, trecho) in [(filete("0"), "maior que zero"), (casca("0"), "maior que zero"), (casca("50"), "grande demais")] {
        let (st, v) = aberto(k);
        assert!(matches!(&st, Status::Error(m) if m.contains(trecho)), "{st:?}");
        assert!((v - 24000.).abs() < 0.1, "{v}");
    }
}

/// A face da frente tem 20 mm de altura: o raio 50 já sai com a ressalva, sem rodar o kernel.
#[test]
fn raio_maior_que_a_face_vizinha_avisa_antes() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (st, v) = aberto(filete("50"));
    assert!(matches!(&st, Status::Warning(m) if m.contains("pode não caber")), "{st:?}");
    assert!((v - 24000.).abs() < 0.1, "a prévia não mexe no corpo: {v}");
    assert!(matches!(aberto(filete("3")).0, Status::Ok));
}
