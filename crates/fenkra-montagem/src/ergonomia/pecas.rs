// SPDX-License-Identifier: LGPL-2.1-or-later
//! Peças que se movem junto com a pessoa (B676, ADR 0169): as trilhas de junta de uma animação viram a
//! posição de cada peça no tempo, resolvida pelo mesmo solucionador da montagem.

use super::animacao::{Animacao, Trilha};
use crate::estudo::falta_comandar;
use crate::kin::{medir_grau, Grau};
use crate::solve::solve;
use crate::{norm, sub, valor_cota, Assembly, Placement, V3};
use fenkra_core::Id;
use std::collections::HashMap;

/// Uma cópia da montagem com algumas juntas sob comando e as outras paradas onde estão: sem isto, a
/// lingueta solta do trinco andaria à toa enquanto a porta gira.
struct Comandada {
    a: Assembly,
}

/// Do valor de agora até o pedido vai em pedaços: um pulo grande não diz para que lado girar.
const PEDACO_GRAUS: f64 = 6.;
const PEDACO_MM: f64 = 20.;

impl Comandada {
    fn nova(a: &Assembly, juntas: &[(Id, Grau)]) -> Result<Comandada, String> {
        let mut c = Comandada { a: a.clone() };
        c.a.manequins.clear();
        for &(j, g) in juntas {
            if !matches!(g, Grau::Giro | Grau::Curso) {
                return Err("a pessoa só leva junta que gira ou corre no eixo".into());
            }
            let v = c.medir(j, g).ok_or("a junta não existe mais")?;
            c.comandar(j, g, v);
        }
        for (j, g) in falta_comandar(&c.a).graus {
            if let Some(v) = c.medir(j, g) {
                c.comandar(j, g, v);
            }
        }
        Ok(c)
    }

    fn medir(&self, junta: Id, g: Grau) -> Option<f64> {
        let j = self.a.joints.iter().find(|j| j.id == junta && !j.suppressed)?;
        Some(medir_grau(j, g, &self.a.lugar(j.a.comp)?, &self.a.lugar(j.b.comp)?))
    }

    fn comandar(&mut self, junta: Id, g: Grau, v: f64) {
        if let Some(j) = self.a.joints.iter_mut().find(|j| j.id == junta) {
            match g {
                Grau::Giro => j.drive_angle = Some(valor_cota(v)),
                _ => j.drive_len = Some(valor_cota(v)),
            }
        }
    }

    /// Leva as juntas aos valores. `false` quando a montagem não fecha neles.
    fn levar(&mut self, valores: &[(Id, Grau, f64)]) -> bool {
        let de: Vec<f64> = valores.iter().map(|(j, g, v)| self.medir(*j, *g).unwrap_or(*v)).collect();
        let pedacos = valores.iter().zip(&de).map(|((_, g, v), d)| (v - d).abs() / if g.angular() { PEDACO_GRAUS } else { PEDACO_MM }).fold(1., f64::max).ceil().min(200.) as usize;
        let mut fechou = true;
        for k in 1..=pedacos {
            for ((j, g, v), d) in valores.iter().zip(&de) {
                self.comandar(*j, *g, d + (v - d) * k as f64 / pedacos as f64);
            }
            fechou = solve(&mut self.a).converged;
        }
        fechou
    }

    fn lugares(&self) -> HashMap<Id, Placement> {
        self.a.nodes.iter().filter_map(|n| Some((n.id, self.a.lugar(n.id)?))).collect()
    }
}

/// Caminho de um ponto da peça enquanto a junta vai de um valor a outro: por onde a mão tem de passar.
/// `ponto` é dado no mundo, com a peça na posição de agora.
pub fn caminho_do_ponto(a: &Assembly, junta: Id, g: Grau, comp: Id, ponto: V3, de: f64, ate: f64) -> Result<Vec<(f64, V3)>, String> {
    const PARTES: usize = 90;
    let local = a.lugar(comp).ok_or("a peça da pegada não existe mais")?.to_local(ponto);
    let mut c = Comandada::nova(a, &[(junta, g)])?;
    let mut v = Vec::with_capacity(PARTES + 1);
    for k in 0..=PARTES {
        let x = de + (ate - de) * k as f64 / PARTES as f64;
        let fechou = c.levar(&[(junta, g, x)]);
        let chegou = c.medir(junta, g).is_some_and(|y| (y - x).abs() < 0.05);
        if !fechou || !chegou {
            return Err(format!("a junta não chega a {x:.1}: confira os limites dela e o que mais prende a peça"));
        }
        v.push((x, c.a.lugar(comp).ok_or("a peça da pegada não existe mais")?.point(local)));
    }
    if norm(sub(v[0].1, v[PARTES].1)) < 1. {
        return Err("a pegada não sai do lugar quando a junta se move: ela está numa peça que não anda, ou no eixo do giro".into());
    }
    Ok(v)
}

/// Posição das peças que se movem, instante a instante.
#[derive(Clone, Debug, Default)]
pub struct Pecas {
    quadros: Vec<(f64, HashMap<Id, Placement>)>,
    /// instantes em que a montagem não fechou
    pub falhas: usize,
}

impl Pecas {
    pub fn vazia(&self) -> bool {
        self.quadros.is_empty()
    }

    /// Lugar das peças no instante. Entre dois quadros vale o mais perto: a 30 por segundo não se nota.
    pub fn em(&self, t: f64) -> Option<&HashMap<Id, Placement>> {
        let i = self.quadros.partition_point(|q| q.0 <= t);
        let antes = i.checked_sub(1).map(|i| &self.quadros[i]);
        match (antes, self.quadros.get(i)) {
            (Some(a), Some(b)) => Some(if t - a.0 <= b.0 - t { &a.1 } else { &b.1 }),
            (a, b) => a.or(b).map(|q| &q.1),
        }
    }

    /// Peças que mudam de lugar em algum momento.
    pub fn moveis(&self) -> Vec<Id> {
        let Some((_, p)) = self.quadros.first() else { return vec![] };
        p.iter().filter(|(id, l)| self.quadros.iter().any(|(_, q)| q.get(id).is_some_and(|x| !igual(x, l)))).map(|(id, _)| *id).collect()
    }
}

fn igual(a: &Placement, b: &Placement) -> bool {
    norm(sub(a.origin, b.origin)) < 1e-6 && (0..3).all(|i| norm(sub(a.rot[i], b.rot[i])) < 1e-9)
}

/// Resolve as trilhas da animação. Sem trilha, volta vazia e nada se move.
pub fn no_tempo(a: &Assembly, an: &Animacao) -> Result<Pecas, String> {
    let trilhas: Vec<&Trilha> = an.trilhas.iter().filter(|t| !t.pontos.is_empty()).collect();
    if trilhas.is_empty() {
        return Ok(Pecas::default());
    }
    let mut c = Comandada::nova(a, &trilhas.iter().map(|t| (t.junta, t.grau)).collect::<Vec<_>>())?;
    let mut tempos: Vec<f64> = trilhas.iter().flat_map(|t| t.pontos.iter().map(|p| p.0)).collect();
    tempos.push(0.);
    tempos.sort_by(f64::total_cmp);
    tempos.dedup_by(|a, b| (*a - *b).abs() < 0.005);
    let mut r = Pecas::default();
    let mut antes: Option<Vec<f64>> = None;
    for t in tempos {
        let v: Vec<f64> = trilhas.iter().map(|x| x.valor(t).unwrap_or(0.)).collect();
        if let (Some(q), Some((_, l))) = (&antes, r.quadros.last()) {
            if q.iter().zip(&v).all(|(x, y)| (x - y).abs() < 1e-6) {
                // nada mudou: repete o lugar, para a parada terminar na hora certa
                let l = l.clone();
                r.quadros.push((t, l));
                continue;
            }
        }
        let valores: Vec<_> = trilhas.iter().zip(&v).map(|(x, v)| (x.junta, x.grau, *v)).collect();
        if !c.levar(&valores) {
            r.falhas += 1;
        }
        r.quadros.push((t, c.lugares()));
        antes = Some(v);
    }
    Ok(r)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::kin::{JFrame, JRef, JointKind};
    use crate::NodeKind;

    /// Porta de 900 mm girando em Z a partir de um batente fixo. São peças, e não grupos: para o solucionador o
    /// grupo é só uma pasta da árvore e nunca anda.
    pub(crate) fn porta() -> (Assembly, Id, Id) {
        let mut a = Assembly::new("Porta");
        let batente = a.add_component("Batente", NodeKind::Part { path: "batente.fkp".into() }, Placement::default(), None);
        let folha = a.add_component("Folha", NodeKind::Part { path: "folha.fkp".into() }, Placement::default(), None);
        let eixo = JFrame::from_axis([0.; 3], [0., 0., 1.]);
        let j = a.add_joint(JointKind::Revolute, JRef { comp: batente, frame: eixo }, JRef { comp: folha, frame: eixo });
        (a, j, folha)
    }

    /// A ponta da folha anda num quarto de círculo e a posição no tempo segue a trilha.
    #[test]
    fn ponto_da_porta_anda_no_arco() {
        let (a, j, folha) = porta();
        let v = caminho_do_ponto(&a, j, Grau::Giro, folha, [900., 0., 1000.], 0., 90.).unwrap();
        let (fim, meio) = (v[90].1, v[45].1);
        assert!(norm(sub(fim, [0., 900., 1000.])) < 0.01 || norm(sub(fim, [0., -900., 1000.])) < 0.01, "{fim:?}");
        assert!((meio[0] - 900. * 45f64.to_radians().cos()).abs() < 0.01);
        assert!(caminho_do_ponto(&a, j, Grau::Giro, folha, [0., 0., 500.], 0., 90.).is_err(), "no eixo não anda");

        let an = Animacao { trilhas: vec![Trilha { junta: j, grau: Grau::Giro, pontos: vec![(1., 0.), (2., 45.), (3., 90.)] }], ..Default::default() };
        let p = no_tempo(&a, &an).unwrap();
        assert_eq!(p.falhas, 0);
        assert_eq!(p.moveis(), vec![folha]);
        assert!((p.em(0.).unwrap()[&folha].point([900., 0., 0.])[0] - 900.).abs() < 1e-3);
        assert!(p.em(9.).unwrap()[&folha].point([900., 0., 0.])[0].abs() < 1e-2);
        assert!(no_tempo(&a, &Animacao::default()).unwrap().vazia());
    }
}
