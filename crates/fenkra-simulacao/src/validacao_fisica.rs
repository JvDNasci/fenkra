// SPDX-License-Identifier: LGPL-2.1-or-later
//! B194: os casos de frequência, calor e tensão térmica da suíte de `validacao.rs`.

use crate::modal::modos;
use crate::termica::{conduzir, tensao_termica, Campo, Dilatacao, ModeloTermico, Termica};
use crate::validacao::{caixa, media, Caso, ACO};
use crate::{Apoio, Controle, ErroSim, Modelo};

/// Valor calculado e segundos.
pub(crate) fn rodar(caso: Caso, ctl: &Controle) -> Result<(f64, f64), ErroSim> {
    let viga = |fixas: Vec<u32>| Modelo { malha: caixa(200., 10., 20.), material: ACO, fixas, cargas: vec![], tamanho: 5. };
    match caso {
        Caso::BalancoFrequencia => {
            let r = modos(&viga(vec![0]), &[], 1, ctl)?;
            Ok((r.modos.first().map_or(f64::NAN, |m| m.hertz), r.segundos))
        }
        // meia viga: simetria no meio do vão, apoio simples na ponta. O primeiro modo é simétrico
        Caso::BiapoiadaFrequencia => {
            let r = modos(&viga(vec![]), &[Apoio { face: 0, eixos: [true, false, false] }, Apoio { face: 1, eixos: [false, true, true] }], 1, ctl)?;
            Ok((r.modos.first().map_or(f64::NAN, |m| m.hertz), r.segundos))
        }
        Caso::BarraCalor => {
            let condicoes = vec![Termica::Temperatura { faces: vec![0], valor: 100. }, Termica::Temperatura { faces: vec![1], valor: 20. }];
            let r = conduzir(&ModeloTermico { malha: caixa(100., 10., 10.), condutividade: 50., condicoes, tamanho: 5. }, ctl)?;
            Ok((r.calor[0], r.segundos))
        }
        Caso::ParedeConveccao => {
            let condicoes = vec![Termica::Temperatura { faces: vec![0], valor: 100. }, Termica::Conveccao { faces: vec![1], h: 25., ambiente: 20. }];
            let r = conduzir(&ModeloTermico { malha: caixa(20., 100., 100.), condutividade: 15., condicoes, tamanho: 10. }, ctl)?;
            let v: Vec<f64> = r.pos.iter().zip(&r.temp).filter(|(p, _)| p[0] > 19.99).map(|x| f64::from(*x.1)).collect();
            Ok((v.iter().sum::<f64>() / v.len() as f64, r.segundos))
        }
        // presa em X nas duas pontas e livre para engrossar: a tensão é a mesma na barra toda
        Caso::BarraTermica => {
            let m = Modelo { malha: caixa(100., 10., 10.), material: ACO, fixas: vec![], cargas: vec![], tamanho: 5. };
            let so = |face, k: usize| Apoio { face, eixos: [k == 0, k == 1, k == 2] };
            let (_, r) = tensao_termica(&m, &[so(0, 0), so(1, 0), so(2, 1), so(4, 2)], &Campo::Uniforme(120.), Dilatacao { coeficiente: 1.2e-5, referencia: 20. }, ctl)?;
            Ok((media(&r, |p| (p[0] - 50.).abs() < 0.01, |i| f64::from(r.vm[i])), r.segundos))
        }
        _ => Err(ErroSim::Incompleto("caso de outra suíte".into())),
    }
}
