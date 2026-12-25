// SPDX-License-Identifier: LGPL-2.1-or-later
//! B578: a geometria de exibição de cada domínio do sketch. As alças, a prévia e as listas de um comando
//! procuram o perfil pelo id que ele guarda; [`RecomputeResult::perfil`] responde pelo sketch e pelo
//! domínio, e a cena continua desenhando só os sketches.

use crate::profile::{sample, EvalSketch};
use crate::{to3d, RecomputeResult, SketchViz};
use fenkra_core::Id;
use fenkra_kernel::Frame;

/// Um item por domínio. As linhas seguem o percurso do contorno, para servir também de guia.
pub(crate) fn de(fr: &Frame, es: &EvalSketch) -> Vec<SketchViz> {
    let mut v: Vec<SketchViz> = es.dominios.iter().map(|(id, d)| um(*id, fr, d)).collect();
    v.sort_by_key(|x| x.feature);
    v
}

fn um(id: Id, fr: &Frame, es: &EvalSketch) -> SketchViz {
    let pares = |p: &[[f64; 2]]| p.windows(2).flat_map(|w| [to3d(fr, w[0]), to3d(fr, w[1])]).collect::<Vec<_>>();
    SketchViz {
        feature: id,
        frame: *fr,
        lines: es.cadeias.iter().flat_map(|c| pares(&sample(c))).collect(),
        construction: es.viz.iter().filter(|(cons, _)| *cons).flat_map(|(_, p)| pares(p)).collect(),
        points: es.points.iter().map(|p| to3d(fr, *p)).collect(),
        fill: vec![],
        regioes: crate::regioes_esboco::para_exibir(fr, es),
        dof: es.report.dof,
        converged: es.report.converged,
        link_pts: vec![],
        link_r: vec![],
        link_e: vec![],
        link_quebrados: vec![],
        link_ops: vec![],
        ents: es.curves.iter().map(|(c, p)| (*c, es.cons.contains(c), p.iter().map(|q| to3d(fr, *q)).collect())).collect(),
        pt_ids: es.pts.iter().map(|(p, q)| (*p, to3d(fr, *q))).collect(),
        dominios: vec![],
        regioes: vec![],
    }
}

impl RecomputeResult {
    /// O perfil que um comando usa: o sketch `id`, ou o domínio `id` de algum sketch.
    pub fn perfil(&self, id: Id) -> Option<&SketchViz> {
        self.sketches.iter().find(|s| s.feature == id).or_else(|| self.sketches.iter().flat_map(|s| &s.dominios).find(|d| d.feature == id))
    }
}
