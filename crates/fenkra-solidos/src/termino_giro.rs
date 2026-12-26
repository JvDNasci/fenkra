// SPDX-License-Identifier: LGPL-2.1-or-later
//! Término da revolução e da ranhura até uma face, a próxima parede ou um vértice.
//!
//! Como funciona no kernel: até o vértice é um ângulo (o do meio plano que passa pelo eixo e pelo ponto,
//! medido do plano do sketch no sentido do giro). Até a face e até a próxima parede, o perfil gira quase a
//! volta inteira, a face ou o corpo divide esse giro, e fica o trecho que sai do perfil.

use super::*;

/// Ângulo em graus, de 0 a 360, do meio plano do perfil ao que passa por `p`, girando em volta de `d`.
fn angulo_ate(o: V3, d: V3, perfil: V3, p: V3) -> Option<f64> {
    let d = geo3d::unit(d)?;
    let fora = |q: V3| {
        let v = sub(q, o);
        sub(v, geo3d::mul(d, dot(v, d)))
    };
    let u = geo3d::unit(fora(perfil))?;
    let w = fora(p);
    if geo3d::norm(w) < 1e-6 {
        return None;
    }
    let a = dot(w, geo3d::cross(d, u)).atan2(dot(w, u)).to_degrees();
    Some(if a < 0. { a + 360. } else { a })
}

impl Ctx<'_> {
    /// Ferramenta da revolução que para em `fim`, com o papel de cada face quando dá para dizer.
    pub(crate) fn revolucao_ate(&self, face: &Shape, origin: V3, dir: V3, fim: &RevolveEnd, r: &Revolve, target: Id) -> Result<(Shape, Option<Vec<i32>>), String> {
        let k = |e: KernelError| e.0;
        if r.symmetric || r.angle2.is_some() {
            return Err("o término até a face, a próxima parede ou o vértice vale para um lado só: desligue 'simétrico' e o segundo ângulo".into());
        }
        let tool = match fim {
            RevolveEnd::Vertex(p) => {
                let p = self.point(p, 0)?;
                let (lo, hi) = face.bbox().ok_or("o perfil não tem dimensões")?;
                let perfil = face.surface_near(geo3d::lerp(lo, hi, 0.5)).map_err(k)?.0;
                let a = angulo_ate(origin, dir, perfil, p).ok_or("o ponto de término está no eixo do giro: escolha outro")?;
                if !(1e-4..=360. - 1e-4).contains(&a) {
                    return Err("o ponto de término está no plano do perfil: escolha outro".into());
                }
                let (t, papeis) = face.revolve_roles(origin, dir, a, 0.).map_err(k)?;
                return Ok((t, Some(papeis)));
            }
            RevolveEnd::Next => {
                let corpo = self.body(target).ok_or("'até o próximo' precisa de um corpo no coletor")?;
                face.revolve_until(origin, dir, corpo, if r.op == BoolOp::Add { 2 } else { 1 }).map_err(k)?
            }
            RevolveEnd::Face(sf) => {
                let (alvo, _) = self.end_cutter(&Extent::UpToSurface(*sf), target)?.ok_or("escolha a face de término")?;
                face.revolve_until(origin, dir, &alvo, 0).map_err(k)?
            }
        };
        let papeis = crate::papeis::por_perfil(&tool, face, crate::papeis::Fim::Resto).filter(|p| p.len() == tool.face_count() as usize);
        Ok((tool, papeis))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angulo_do_vertice_segue_o_sentido_do_giro() {
        let (o, z) = ([0.; 3], [0., 0., 1.]);
        let a = angulo_ate(o, z, [10., 0., 4.], [0., 7., -3.]).unwrap();
        assert!((a - 90.).abs() < 1e-9);
        // o mesmo ponto pelo outro sentido
        let a = angulo_ate(o, [0., 0., -1.], [10., 0., 4.], [0., 7., -3.]).unwrap();
        assert!((a - 270.).abs() < 1e-9);
        assert!(angulo_ate(o, z, [10., 0., 0.], [0., 0., 5.]).is_none(), "ponto no eixo");
    }
}
