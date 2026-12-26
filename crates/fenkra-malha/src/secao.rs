// SPDX-License-Identifier: LGPL-2.1-or-later
//! Corte da malha por um plano (B158): os segmentos de cada triângulo, encadeados em linhas.

use crate::{add, dot, mul, sub, Erro, Malha, V3};
use std::collections::HashMap;

/// Linha do corte. Na fechada, o primeiro ponto não se repete no fim.
#[derive(Clone, Debug, PartialEq)]
pub struct Linha {
    pub pts: Vec<V3>,
    pub fechada: bool,
}

/// Corta a malha pelo plano que passa em `o` com normal `n`. Ponto em cima do plano conta como do lado
/// da normal, e por isso uma face inteira no plano não gera linha repetida.
pub fn cortar(m: &Malha, o: V3, n: V3) -> Result<Vec<Linha>, Erro> {
    if m.tris.is_empty() {
        return Err(Erro::Operacao("a nuvem não tem triângulos: o corte precisa de uma malha".into()));
    }
    let lado: Vec<f64> = m.pos.iter().map(|p| dot(sub(*p, o), n)).collect();
    // um ponto por aresta cortada, sempre calculado no mesmo sentido
    let mut nos: HashMap<(u32, u32), usize> = HashMap::new();
    let mut pts: Vec<V3> = vec![];
    let mut segs: Vec<[usize; 2]> = vec![];
    for t in &m.tris {
        let mut c = [0usize; 2];
        let mut quantos = 0;
        for k in 0..3 {
            let (a, b) = (t[k].min(t[(k + 1) % 3]), t[k].max(t[(k + 1) % 3]));
            let (la, lb) = (lado[a as usize], lado[b as usize]);
            if (la >= 0.) == (lb >= 0.) || quantos == 2 {
                continue;
            }
            c[quantos] = *nos.entry((a, b)).or_insert_with(|| {
                let (pa, pb) = (m.pos[a as usize], m.pos[b as usize]);
                pts.push(add(pa, mul(sub(pb, pa), la / (la - lb))));
                pts.len() - 1
            });
            quantos += 1;
        }
        if quantos == 2 {
            segs.push(c);
        }
    }
    if segs.is_empty() {
        return Err(Erro::Operacao("o plano não corta a malha: mude o plano ou o deslocamento".into()));
    }
    let mut em: Vec<Vec<usize>> = vec![vec![]; pts.len()];
    for (i, s) in segs.iter().enumerate() {
        em[s[0]].push(i);
        em[s[1]].push(i);
    }
    let mut usado = vec![false; segs.len()];
    // primeiro as pontas soltas, depois os laços
    let comecos: Vec<usize> = (0..pts.len()).filter(|i| em[*i].len() == 1).chain(0..pts.len()).collect();
    let mut linhas = vec![];
    for i in comecos {
        while let Some(s0) = em[i].iter().copied().find(|s| !usado[*s]) {
            let mut cadeia = vec![i];
            let (mut atual, mut seg) = (i, s0);
            loop {
                usado[seg] = true;
                atual = if segs[seg][0] == atual { segs[seg][1] } else { segs[seg][0] };
                cadeia.push(atual);
                if atual == i {
                    break;
                }
                match em[atual].iter().copied().find(|s| !usado[*s]) {
                    Some(s) => seg = s,
                    None => break,
                }
            }
            let fechada = cadeia.len() > 3 && atual == i;
            if fechada {
                cadeia.pop();
            }
            let mut p: Vec<V3> = cadeia.iter().map(|k| pts[*k]).collect();
            // o corte por um vértice repete o ponto em arestas diferentes
            let perto = |a: V3, b: V3| dot(sub(a, b), sub(a, b)) < 1e-18;
            p.dedup_by(|a, b| perto(*a, *b));
            if fechada && p.len() > 1 && perto(p[0], p[p.len() - 1]) {
                p.pop();
            }
            if p.len() > 1 {
                linhas.push(Linha { pts: p, fechada });
            }
        }
    }
    Ok(linhas)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::teste::*;

    fn comprimento(l: &Linha) -> f64 {
        let n = l.pts.len();
        (0..if l.fechada { n } else { n - 1 }).map(|i| crate::norma(sub(l.pts[(i + 1) % n], l.pts[i]))).sum()
    }

    #[test]
    fn caixa_cortada_no_meio_da_um_retangulo() {
        let l = cortar(&caixa([40., 30., 20.]), [0., 0., 10.], [0., 0., 1.]).unwrap();
        assert_eq!(l.len(), 1);
        assert!(l[0].fechada);
        // perímetro de 40 x 30: 2 x 70 = 140
        assert!((comprimento(&l[0]) - 140.).abs() < 1e-9);
        assert!(l[0].pts.iter().all(|p| (p[2] - 10.).abs() < 1e-12));
    }

    #[test]
    fn esfera_cortada_no_equador_passa_pelos_vertices() {
        // n = 24: o anel do meio está exatamente em z = 0 e tem 48 lados
        let l = cortar(&esfera(20., 24), [0.; 3], [0., 0., 1.]).unwrap();
        assert_eq!((l.len(), l[0].fechada), (1, true));
        let c = 96. * 20. * (std::f64::consts::PI / 48.).sin();
        assert!((comprimento(&l[0]) - c).abs() < 1e-3, "{} {c}", comprimento(&l[0]));
        assert!(cortar(&esfera(20., 24), [0., 0., 50.], [0., 0., 1.]).unwrap_err().to_string().contains("não corta"));
        assert!(cortar(&Malha::default(), [0.; 3], [0., 0., 1.]).is_err());
    }

    #[test]
    fn malha_aberta_da_linha_aberta() {
        let m = Malha { pos: vec![[0., 0., 0.], [2., 0., 0.], [2., 2., 0.], [0., 2., 0.]], tris: vec![[0, 1, 2], [0, 2, 3]], ..Default::default() };
        let l = cortar(&m, [0., 0.5, 0.], [0., 1., 0.]).unwrap();
        assert_eq!((l.len(), l[0].fechada, l[0].pts.len()), (1, false, 3));
        assert!((comprimento(&l[0]) - 2.).abs() < 1e-12);
    }
}
