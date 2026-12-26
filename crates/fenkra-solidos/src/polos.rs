// SPDX-License-Identifier: LGPL-2.1-or-later
//! B154: leva a curva e a superfície por polos ao kernel, com a forma exata (ADR 0146).

use super::*;
use fenkra_core::polos::{ControleCurva, CurvaNurbs, GradePolos, SuperficieNurbs};
use geo3d::{Curva3, Curve3, Trecho3};

/// Pontos desenhados por vão, como na spline pelo polígono de controle.
const POR_VAO: usize = 24;

pub(super) fn curva(polos: &[V3], fechada: bool, c: &ControleCurva) -> Result<Curve3, String> {
    let n = CurvaNurbs::nova(polos, c, fechada)?;
    if polos.windows(2).all(|w| geo3d::dist(w[0], w[1]) < 1e-9) {
        return Err("os polos estão todos no mesmo lugar".into());
    }
    let pesos = if n.pesos.iter().any(|w| (w - n.pesos[0]).abs() > 1e-14) { n.pesos.clone() } else { vec![] };
    let exata = Trecho3::BSpline { grau: n.grau as u32, polos: n.polos.clone(), pesos, nos: n.nos.clone() };
    Ok(Curve3::poly(n.amostras(POR_VAO), fechada)?.com_exata(Curva3(vec![exata])))
}

pub(super) fn superficie(polos: &[V3], g: &GradePolos) -> Result<Shape, String> {
    let s = SuperficieNurbs::nova(polos, g)?;
    let r = if s.racional() {
        Shape::bspline_face_racional(&s.polos, &s.pesos, s.n, s.grau, &s.nos[0], &s.nos[1])
    } else {
        Shape::bspline_face(&s.polos, s.n, s.grau, &s.nos[0], &s.nos[1])
    };
    let sh = r.map_err(|e| e.0)?;
    if !sh.is_valid() || sh.mass().area < 1e-9 {
        return Err("os polos não formam uma superfície: afaste as fileiras que estão uma em cima da outra".into());
    }
    Ok(sh)
}
