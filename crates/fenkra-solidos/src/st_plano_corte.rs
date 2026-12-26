// SPDX-License-Identifier: LGPL-2.1-or-later
//! Plano de corte das barras comerciais: distribui as peças da lista de corte em barras de estoque,
//! contando a largura da serra entre as peças.
//!
//! É o empacotamento em uma dimensão: cada peça ocupa `comprimento + serra` numa barra de capacidade
//! `barra + serra` (assim `n` peças pagam `n - 1` cortes quando fecham a barra justa). Primeiro cabe a
//! maior que entra na primeira barra com folga (FFD); depois uma busca com poda tenta usar menos
//! barras. Quando a busca termina, a quantidade de barras é a menor possível e o plano diz isso.

use crate::CutRow;

/// Nós que a busca pode visitar antes de ficar com o melhor plano achado.
const LIMITE_DE_NOS: usize = 200_000;
const EPS: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ajustes {
    /// comprimento da barra comercial (mm)
    pub barra: f64,
    /// largura do corte da serra (mm)
    pub serra: f64,
    /// sobra a partir da qual o retalho volta para o estoque (mm)
    pub sobra_minima: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Barra {
    /// (número do item da lista de corte, comprimento), na ordem de corte
    pub pecas: Vec<(usize, f64)>,
    pub sobra: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlanoDoPerfil {
    pub perfil: String,
    pub material: String,
    pub barras: Vec<Barra>,
    /// peças maiores que a barra (item, comprimento): precisam de emenda e ficam fora do plano
    pub fora: Vec<(usize, f64)>,
    /// parte do material comprado que não é peça nem sobra reaproveitável, em %
    pub perda: f64,
    /// a quantidade de barras é comprovadamente a menor
    pub minimo: bool,
}

/// Distribui `pecas` (item, comprimento) em barras. Devolve as barras, as que não cabem e se a
/// quantidade de barras é a mínima.
pub fn distribuir(pecas: &[(usize, f64)], aj: Ajustes) -> Result<(Vec<Barra>, Vec<(usize, f64)>, bool), String> {
    if !(aj.barra > 0.) {
        return Err("informe o comprimento da barra comercial, maior que 0".into());
    }
    if !(aj.serra >= 0.) || !(aj.sobra_minima >= 0.) {
        return Err("a largura da serra e a sobra mínima não podem ser negativas".into());
    }
    let mut cabem: Vec<(usize, f64)> = pecas.iter().copied().filter(|p| p.1 > 0. && p.1 <= aj.barra + EPS).collect();
    let fora: Vec<(usize, f64)> = pecas.iter().copied().filter(|p| p.1 > aj.barra + EPS).collect();
    cabem.sort_by(|a, b| b.1.total_cmp(&a.1));
    let cap = aj.barra + aj.serra;
    let tamanhos: Vec<f64> = cabem.iter().map(|p| p.1 + aj.serra).collect();

    // ponto de partida: a maior primeiro, na primeira barra que couber
    let mut livres: Vec<f64> = vec![];
    let mut melhor: Vec<usize> = Vec::with_capacity(tamanhos.len());
    for t in &tamanhos {
        match livres.iter().position(|l| *l + EPS >= *t) {
            Some(i) => {
                livres[i] -= t;
                melhor.push(i);
            }
            None => {
                livres.push(cap - t);
                melhor.push(livres.len() - 1);
            }
        }
    }
    let piso = (tamanhos.iter().sum::<f64>() / cap - EPS).ceil().max(0.) as usize;
    let mut n = livres.len();
    let mut nos = 0usize;
    while n > piso {
        let mut onde = vec![0usize; tamanhos.len()];
        if !encaixa(&tamanhos, 0, &mut vec![cap; n - 1], &mut onde, &mut nos) {
            break;
        }
        melhor = onde;
        n -= 1;
    }
    let minimo = n == piso || nos < LIMITE_DE_NOS;

    let mut barras: Vec<Barra> = (0..n).map(|_| Barra { pecas: vec![], sobra: 0. }).collect();
    for (k, p) in cabem.iter().enumerate() {
        barras[melhor[k]].pecas.push(*p);
    }
    barras.retain(|b| !b.pecas.is_empty());
    for b in &mut barras {
        let usado: f64 = b.pecas.iter().map(|p| p.1 + aj.serra).sum();
        b.sobra = (aj.barra - usado).max(0.);
    }
    Ok((barras, fora, minimo))
}

/// Cabem as peças de `k` em diante nas barras com os espaços `livres`?
fn encaixa(t: &[f64], k: usize, livres: &mut [f64], onde: &mut [usize], nos: &mut usize) -> bool {
    if k == t.len() {
        return true;
    }
    *nos += 1;
    if *nos >= LIMITE_DE_NOS {
        return false;
    }
    for i in 0..livres.len() {
        // barras com o mesmo espaço livre dão o mesmo resultado
        if livres[i] + EPS < t[k] || livres[..i].iter().any(|l| (l - livres[i]).abs() < EPS) {
            continue;
        }
        livres[i] -= t[k];
        onde[k] = i;
        let ok = encaixa(t, k + 1, livres, onde, nos);
        livres[i] += t[k];
        if ok {
            return true;
        }
    }
    false
}

/// Comprimento de matéria-prima de uma linha: a ponta longa quando o corte é inclinado.
pub fn comprimento_de_compra(r: &CutRow) -> f64 {
    if r.tubo.is_some() {
        r.length
    } else {
        r.length.max(r.long)
    }
}

/// Um plano por perfil e material.
pub fn planejar(linhas: &[CutRow], aj: Ajustes) -> Result<Vec<PlanoDoPerfil>, String> {
    let mut grupos: Vec<(String, String, Vec<(usize, f64)>)> = vec![];
    for r in linhas {
        let pecas = std::iter::repeat((r.item, comprimento_de_compra(r))).take(r.count);
        match grupos.iter_mut().find(|g| g.0 == r.designation && g.1 == r.material) {
            Some(g) => g.2.extend(pecas),
            None => grupos.push((r.designation.clone(), r.material.clone(), pecas.collect())),
        }
    }
    grupos
        .into_iter()
        .map(|(perfil, material, pecas)| {
            let (barras, fora, minimo) = distribuir(&pecas, aj)?;
            let comprado = aj.barra * barras.len() as f64;
            let util: f64 = barras.iter().map(|b| b.pecas.iter().map(|p| p.1).sum::<f64>() + if b.sobra + EPS >= aj.sobra_minima { b.sobra } else { 0. }).sum();
            let perda = if comprado > 0. { 100. * (comprado - util) / comprado } else { 0. };
            Ok(PlanoDoPerfil { perfil, material, barras, fora, perda, minimo })
        })
        .collect()
}

/// Uma linha por peça cortada, na ordem de corte.
pub fn csv(planos: &[PlanoDoPerfil]) -> String {
    let limpo = |s: &str| s.replace([';', '\n'], " ");
    let mut t = String::from("perfil;material;barra;ordem;item;comprimento_mm;sobra_da_barra_mm\n");
    for p in planos {
        for (i, b) in p.barras.iter().enumerate() {
            for (k, (item, len)) in b.pecas.iter().enumerate() {
                t += &format!("{};{};{};{};{};{:.1};{:.1}\n", limpo(&p.perfil), limpo(&p.material), i + 1, k + 1, item, len, b.sobra);
            }
        }
        for (item, len) in &p.fora {
            t += &format!("{};{};emenda;;{};{:.1};\n", limpo(&p.perfil), limpo(&p.material), item, len);
        }
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    const AJ: Ajustes = Ajustes { barra: 6000., serra: 3., sobra_minima: 300. };

    #[test]
    fn acha_o_otimo_que_se_tira_a_mao() {
        // barra 10, serra 0, peças 5, 4, 3, 3, 3, 2 (total 20). A maior primeiro dá três barras
        // (5+4, 3+3+3, 2); o ótimo são duas: 5+3+2 e 4+3+3.
        let aj = Ajustes { barra: 10., serra: 0., sobra_minima: 0. };
        let pecas: Vec<(usize, f64)> = [5., 4., 3., 3., 3., 2.].iter().enumerate().map(|(i, l)| (i, *l)).collect();
        let (barras, fora, minimo) = distribuir(&pecas, aj).unwrap();
        assert_eq!((barras.len(), fora.len(), minimo), (2, 0, true));
        let mut itens: Vec<usize> = barras.iter().flat_map(|b| b.pecas.iter().map(|p| p.0)).collect();
        itens.sort_unstable();
        assert_eq!(itens, (0..6).collect::<Vec<_>>(), "nenhuma peça some nem repete");
        assert!(barras.iter().all(|b| b.pecas.iter().map(|p| p.1).sum::<f64>() <= 10. + 1e-6));
    }

    #[test]
    fn a_serra_conta_e_a_peca_grande_fica_fora() {
        // 2997 + 3 + 3000 = 6000: uma barra sem sobra; com 2998 já são duas
        let (b, _, _) = distribuir(&[(1, 3000.), (2, 2997.)], AJ).unwrap();
        assert_eq!((b.len(), b[0].sobra), (1, 0.));
        let (b, _, _) = distribuir(&[(1, 3000.), (2, 2998.)], AJ).unwrap();
        assert_eq!(b.len(), 2);
        let (b, fora, _) = distribuir(&[(1, 6500.), (2, 6000.)], AJ).unwrap();
        assert_eq!((b.len(), fora), (1, vec![(1, 6500.)]));
        assert!(distribuir(&[(1, 1.)], Ajustes { barra: 0., ..AJ }).is_err());
    }
}
