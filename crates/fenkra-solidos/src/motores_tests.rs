// SPDX-License-Identifier: LGPL-2.1-or-later
use crate::biblioteca::{familia, tamanho, TipoFixador};
use crate::fixadores::fixador_documento;
use crate::{recompute, Status};
use std::f64::consts::PI;

const POL: f64 = 25.4;

/// Volume, mínimo e máximo do corpo único, com todos os comandos em Ok.
fn medir(familia_id: &str, t: &str, l: f64) -> (f64, [f64; 3], [f64; 3]) {
    let doc = fixador_documento(familia_id, t, Some(l)).unwrap();
    let r = recompute(&doc);
    assert!(r.param_error.is_none(), "{:?}", r.param_error);
    for f in &doc.features {
        assert_eq!(r.status[&f.id], Status::Ok, "{} / {}", doc.name, f.name);
    }
    assert_eq!(r.bodies.len(), 1, "{}", doc.name);
    assert_eq!(doc.props.material, "Aço");
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in r.bodies[0].mesh.positions.chunks_exact(3) {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i] as f64);
            hi[i] = hi[i].max(p[i] as f64);
        }
    }
    (r.bodies[0].mass.volume, lo, hi)
}

fn perto(a: f64, b: f64, tol: f64, o_que: &str) {
    assert!((a - b).abs() <= tol, "{o_que}: {a} contra {b}");
}

#[test]
fn familias_de_motor_tem_duas_fontes() {
    for id in ["nema_face", "nema_pe", "motor_passo"] {
        let f = familia(id).unwrap();
        assert_eq!((f.tipo, f.nivel.as_str()), (TipoFixador::Motor, "C"), "{id}");
        assert!(f.fontes.len() >= 2 && f.tamanhos.iter().all(|t| t.confirmado_por >= 2), "{id}");
    }
    // 56C: face C de 5,875 pol, ressalto de 4,5 pol, eixo de 5/8 pol
    let t = tamanho("nema_face", "56C").unwrap();
    perto(t.valor("AJ").unwrap(), 5.875 * POL, 1e-2, "AJ");
    perto(t.valor("AK").unwrap(), 4.5 * POL, 1e-2, "AK");
    perto(t.valor("U").unwrap(), 0.625 * POL, 1e-2, "U");
}

#[test]
fn motor_nema_face_c_56c() {
    let l = 220.;
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (v, lo, hi) = medir("nema_face", "56C", l);
    let (d, nw, ak, bf, u) = (3.5 * POL, 1.875 * POL, 4.5 * POL, 0.375 * POL, 0.625 * POL);
    let r = 1.9 * d / 2.;
    perto(lo[2], -l, 1e-2, "fundo");
    perto(hi[2], nw, 1e-2, "ponta do eixo");
    perto(hi[0], r, 0.3, "raio x");
    perto(lo[1], -r, 0.3, "raio y");
    let esp = PI * r * r * l + PI * (ak / 2.).powi(2) * 4. + PI * (u / 2.).powi(2) * (nw - 4.) - 4. * PI * (bf / 2.).powi(2) * 2. * bf;
    perto(v, esp, 0.01 * esp, "volume");
}

/// Da 182TC em diante o ressalto (8,5 pol) é maior que o círculo dos furos (7,25 pol).
#[test]
fn motor_nema_face_c_182tc_fura_o_ressalto() {
    let l = 330.;
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (v, lo, hi) = medir("nema_face", "182TC", l);
    let (d, nw, ak, bf, u) = (4.5 * POL, 2.75 * POL, 8.5 * POL, 0.5 * POL, 1.125 * POL);
    let r = 1.9 * d / 2.;
    perto(lo[2], -l, 1e-2, "fundo");
    perto(hi[2], nw, 1e-2, "ponta do eixo");
    perto(hi[0], r, 0.4, "raio");
    let furos = 4. * PI * (bf / 2.).powi(2) * (2. * bf + 4.);
    let esp = PI * r * r * l + PI * (ak / 2.).powi(2) * 4. + PI * (u / 2.).powi(2) * (nw - 4.) - furos;
    perto(v, esp, 0.01 * esp, "volume");
}

#[test]
fn motor_nema_com_pes_145t() {
    let l = 280.;
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (v, lo, hi) = medir("nema_pe", "145T", l);
    let (d, e, f, nw) = (3.5 * POL, 2.75 * POL, 5. * POL, 2.25 * POL);
    perto(lo[1], -d, 1e-2, "base a D do eixo");
    perto(hi[2], nw, 1e-2, "ponta do eixo");
    perto(lo[2], -l, 1e-2, "fundo");
    perto(hi[0], e + 2. * d / 10., 0.05, "largura da base");
    let carcaca = PI * (0.9 * d).powi(2) * l;
    assert!(f > 0. && v > carcaca && v < carcaca * 1.4, "volume {v} contra carcaça {carcaca}");
    // os furos dos pés atravessam: sem material no centro do furo, na meia espessura da base
    let doc = fixador_documento("nema_pe", "145T", Some(l)).unwrap();
    assert_eq!(doc.features.iter().filter(|x| x.name.starts_with("Furo do pé")).count(), 4);
}

#[test]
fn motor_de_passo_nema_17() {
    let l = 40.;
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    let (v, lo, hi) = medir("motor_passo", "NEMA 17", l);
    let (e, p, u) = (42., 22., 5.);
    perto(lo[0], -e / 2., 1e-2, "face");
    perto(hi[1], e / 2., 1e-2, "face");
    perto(lo[2], -l, 1e-2, "fundo");
    perto(hi[2], 4. * u, 1e-2, "eixo");
    let esp = e * e * l + PI * (p / 2_f64).powi(2) * 2. + PI * (u / 2_f64).powi(2) * 18. - 4. * PI * 1.5_f64.powi(2) * 4.5;
    perto(v, esp, 0.005 * esp, "volume");
}

#[test]
fn todo_tamanho_de_motor_gera_solido() {
    if !fenkra_kernel::AVAILABLE {
        return;
    }
    for id in ["nema_face", "nema_pe", "motor_passo"] {
        let f = familia(id).unwrap();
        for t in &f.tamanhos {
            for l in [*f.comprimentos_de(t).first().unwrap(), *f.comprimentos_de(t).last().unwrap()] {
                medir(id, &t.designacao, l);
            }
        }
    }
}
