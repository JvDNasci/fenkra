// SPDX-License-Identifier: LGPL-2.1-or-later
//! Curva combinada: a curva 3D que tem uma forma vista de cima e outra vista de lado.
//!
//! Como funciona no kernel: cada curva é extrudada para os dois lados na normal do próprio plano, com
//! comprimento que passa da outra, e a curva é a interseção das duas superfícies. As curvas vão exatas, então
//! mudar um esboço muda a curva.

use super::*;

impl Ctx<'_> {
    /// Normal do plano de onde a curva veio: a do sketch, ou a do plano que contém a curva.
    fn normal_da_curva(&self, c: &CurveRef, calculada: &Curve3) -> Result<V3, String> {
        let sketch = match c {
            CurveRef::SketchLine { sketch, .. } | CurveRef::SketchCurve { sketch, .. } => Some(*sketch),
            _ => None,
        };
        match sketch {
            Some(sk) => Ok(self.sketch(self.doc.sketch_dono(sk))?.0.normal),
            None => Ok(calculada.plane().map_err(|e| format!("{e}; use a curva de um esboço, que já tem plano"))?.normal),
        }
    }

    pub(crate) fn curva_combinada(&self, id: Id, a: &CurveRef, b: &CurveRef, which: usize, near: Option<V3>, d: u32) -> Result<Curve3, String> {
        let (ca, cb) = (self.curve(a, d)?, self.curve(b, d)?);
        let (na, nb) = (self.normal_da_curva(a, &ca)?, self.normal_da_curva(b, &cb)?);
        if geo3d::norm(geo3d::cross(na, nb)) < 1e-6 {
            return Err("as duas curvas estão em planos paralelos: a curva combinada precisa de duas vistas diferentes".into());
        }
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for p in ca.pts.iter().chain(&cb.pts) {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        // cada faixa cobre a outra curva inteira, esteja ela onde estiver
        let l = geo3d::dist(lo, hi) + 1.;
        let faixa = |c: &Curve3, n: V3| {
            let recuada = c.transformada(&Xform::Translate(geo3d::mul(n, -l)));
            Shape::extrude_curva(&recuada.kernel(), n, 2. * l).map_err(|e| e.0)
        };
        let cs = faixa(&ca, na)?.section(&faixa(&cb, nb)?).map_err(|e| {
            if e.0.contains("não se cruzam") {
                "as duas curvas não se encontram: confira se elas cobrem o mesmo trecho nas duas vistas".to_string()
            } else {
                e.0
            }
        })?;
        if cs.is_empty() {
            return Err("as duas curvas não se encontram: confira se elas cobrem o mesmo trecho nas duas vistas".into());
        }
        let c = self.pick_curve(id, cs, which, near)?;
        let fechada = c.len() > 2 && geo3d::dist(c[0], c[c.len() - 1]) < 1e-4;
        Curve3::poly(c, fechada)
    }
}
