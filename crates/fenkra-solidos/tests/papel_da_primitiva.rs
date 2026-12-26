// SPDX-License-Identifier: LGPL-2.1-or-later
//! B523: as faces de uma primitiva têm papel, então podem ser pintadas e nomeadas. O papel segue a face, e
//! não a ordem dela, quando a medida muda.

mod common;

use common::*;
use fenkra_core::*;
use fenkra_solidos::{recompute, BodyResult, Status};

fn corpo(k: PrimKind, m: [&str; 4]) -> BodyResult {
    let mut d = Document::new("papel");
    let f = d.add_feature(primitiva(k, m[0], m[1], m[2], m[3]));
    let mut r = recompute(&d);
    assert_eq!(r.status[&f], Status::Ok);
    r.bodies.remove(0)
}

fn papeis(b: &BodyResult) -> Vec<i32> {
    let mut v: Vec<i32> = (0..b.face_owner.len()).map(|i| b.face_key(i).expect("face com papel").role).collect();
    v.sort_unstable();
    v
}

#[test]
fn toda_primitiva_tem_um_papel_por_face() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let casos: [(PrimKind, [&str; 4], Vec<i32>); 9] = [
        (PrimKind::Caixa, ["40", "20", "10", "0"], (0..6).collect()),
        (PrimKind::Cilindro, ["10", "30", "0", "0"], (0..3).collect()),
        (PrimKind::Esfera, ["10", "0", "0", "0"], vec![2]),
        (PrimKind::Cone, ["20", "10", "30", "0"], (0..3).collect()),
        // com ponta, o cone perde a tampa de cima e os outros papéis não andam
        (PrimKind::Cone, ["20", "0", "30", "0"], vec![0, 2]),
        (PrimKind::Toro, ["20", "5", "0", "0"], vec![2]),
        (PrimKind::Cunha, ["40", "20", "10", "15"], (0..6).collect()),
        (PrimKind::Prisma, ["6", "20", "10", "0"], (0..8).collect()),
        (PrimKind::Prisma, ["5", "20", "10", "0"], (0..7).collect()),
    ];
    for (k, m, esperado) in casos {
        assert_eq!(papeis(&corpo(k, m)), esperado, "{k:?} {m:?}");
    }
}

#[test]
fn o_papel_segue_a_face_quando_a_medida_muda() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    // caixa 40 x 20 x h: volume 800·h; a tampa de cima (papel 1) fica em z = h e a de baixo em z = 0
    for h in [10., 25.] {
        let b = corpo(PrimKind::Caixa, ["40", "20", &format!("{h}"), "0"]);
        assert!((b.mass.volume - 800. * h).abs() < 1e-6 * 800. * h, "{}", b.mass.volume);
        for i in 0..6 {
            let (k, p) = (b.face_key(i).unwrap(), b.mesh.face_info[i].point);
            match k.role {
                0 => assert!(p[2].abs() < 1e-6 && k.normal_or_axis[2] < -0.9),
                1 => assert!((p[2] - h).abs() < 1e-6 && k.normal_or_axis[2] > 0.9),
                2 => assert!((p[0] + 20.).abs() < 1e-6),
                3 => assert!((p[0] - 20.).abs() < 1e-6),
                4 => assert!((p[1] + 10.).abs() < 1e-6),
                _ => assert!((p[1] - 10.).abs() < 1e-6),
            }
        }
    }
}
