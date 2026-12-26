// SPDX-License-Identifier: LGPL-2.1-or-later
//! Substituir face: faces planas de um corpo passam a ser uma superfície, outra face ou um plano.
//!
//! Como funciona no kernel, em dois passos independentes:
//! - Onde o destino está à frente da face, ela é deslocada até passar dele (as vizinhas acompanham, como no
//!   Deslocar) e, do material que entrou, fica só o que está antes do destino.
//! - Onde o destino está atrás, a face é deslocada para dentro até passar dele e, do material que sairia, sai só o
//!   que está depois do destino.
//!
//! Assim só muda a região na frente ou atrás das faces escolhidas: uma torre ao lado não é cortada pelo plano.

use super::*;

/// Diferença de altura (mm) abaixo da qual a face já está no destino.
const RENTE: f64 = 1e-5;

impl Ctx<'_> {
    /// `None` quando a face já está no destino. `folga` afasta o destino da peça (negativa aproxima).
    pub(crate) fn substituir_face(&self, coletor: Id, b: &Shape, pts: &[V3], alvo: &SurfRef, folga: f64, tags: &[i32]) -> Result<Option<(Shape, Vec<i32>)>, String> {
        let k = |e: KernelError| e.0;
        let topo = b.topology().map_err(k)?;
        let mut faces: Vec<usize> = vec![];
        for p in pts {
            let i = b.face_index(*p, 1.).map_err(k)?.ok_or("a face escolhida não existe mais")?;
            if topo.faces[i].kind != 0 {
                return Err("substituir vale para faces planas; para uma face curva use Apagar face ou Deslocar face".into());
            }
            if !faces.contains(&i) {
                faces.push(i);
            }
        }
        let primeira = topo.faces[*faces.first().ok_or("escolha a face a substituir")?];
        let (n, base) = (geo3d::unit(primeira.dir).ok_or("a face não tem normal")?, primeira.point);
        let altura = |p: V3| dot(sub(p, base), n);
        if faces.iter().any(|i| dot(topo.faces[*i].dir, n) < 1. - 1e-9 || altura(topo.faces[*i].point).abs() > 1e-4) {
            return Err("escolha faces de um mesmo plano: as outras vão em outro Substituir".into());
        }
        let (destino, _) = self.end_cutter(&Extent::UpToSurface(*alvo), coletor)?.ok_or("escolha a superfície que toma o lugar da face")?;
        let destino = if folga.abs() > 1e-12 { destino.transformed(Xform::Translate(geo3d::mul(n, folga))).map_err(k)? } else { destino };
        let longe = self.model_size() * 2.;

        // de onde até onde o destino passa pela frente (ou por trás) das faces
        let (mut baixo, mut alto) = (f64::MAX, f64::MIN);
        for i in &faces {
            let coluna = b.nth_face(*i as u32).and_then(|f| f.extrude(n, longe, longe)).map_err(k)?;
            let trecho = destino.boolean(&coluna, Bool::Common).map_err(k)?;
            let Some((lo, hi)) = trecho.bbox().filter(|_| trecho.face_count() > 0) else {
                return Err("a superfície de destino não passa pela frente da face: ela precisa cobrir a face inteira".into());
            };
            for c in 0..8 {
                let h = altura([0, 1, 2].map(|j| if c >> j & 1 == 0 { lo[j] } else { hi[j] }));
                (baixo, alto) = (baixo.min(h), alto.max(h));
            }
        }
        if alto < RENTE && baixo > -RENTE {
            return Ok(None);
        }
        // tudo o que está depois do destino
        let depois = destino.extrude(n, longe, 0.).map_err(k)?;
        let margem = 0.1 + 0.05 * (alto - baixo);
        let (mut corpo, mut marcas) = (b.clone(), tags.to_vec());
        if alto > RENTE {
            let (cheio, _) = b.face_offset_tagged(pts, alto + margem, tags).map_err(k)?;
            let entra = cheio.boolean(b, Bool::Cut).and_then(|x| x.boolean(&depois, Bool::Cut)).map_err(k)?;
            if entra.mass().volume > 1e-9 {
                (corpo, marcas) = corpo.boolean_tagged(&entra, Bool::Fuse, &marcas).map_err(k)?;
            }
        }
        if baixo < -RENTE {
            let (raso, _) = b
                .face_offset_tagged(pts, baixo - margem, tags)
                .map_err(|e| format!("a superfície de destino atravessa o corpo de lado a lado e não sobra peça: afaste-a ({})", e.0))?;
            let sai = b.boolean(&raso, Bool::Cut).and_then(|x| x.boolean(&depois, Bool::Common)).map_err(k)?;
            if sai.mass().volume > 1e-9 {
                (corpo, marcas) = corpo.boolean_tagged(&sai, Bool::Cut, &marcas).map_err(k)?;
            }
        }

        // destino menor que a face: sobraria a tampa do deslocamento, ou um pedaço da face antiga
        let planas = |t: &fenkra_kernel::Topology, h: f64| -> f64 { t.faces.iter().filter(|f| f.kind == 0 && dot(f.dir, n) > 1. - 1e-9 && (altura(f.point) - h).abs() < 1e-4).map(|f| f.area).sum() };
        let novo = corpo.topology().map_err(k)?;
        let area: f64 = faces.iter().map(|i| topo.faces[*i].area).sum();
        let tampa = alto > RENTE && planas(&novo, alto + margem) > planas(&topo, alto + margem) + 1e-4 * area;
        if tampa || planas(&novo, 0.) > planas(&topo, 0.) - area * (1. - 1e-4) {
            return Err("a superfície de destino não cobre a face inteira: aumente-a ou escolha um plano".into());
        }
        Ok(Some((corpo, marcas)))
    }
}
