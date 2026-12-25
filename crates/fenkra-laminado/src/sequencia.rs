// SPDX-License-Identifier: LGPL-2.1-or-later
//! A sequência de camadas: a simetria aplicada, a notação de fábrica e o que chama atenção nela.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Simetria {
    #[default]
    Nenhuma,
    /// a lista se repete ao contrário
    Espelhada,
    /// idem, mas a última da lista é a do meio e não se repete
    MeioUnico,
}

/// Uma camada da pilha inteira, do molde para fora.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    /// posição na lista da pessoa
    pub base: usize,
    /// veio do espelho
    pub espelhada: bool,
}

/// A pilha inteira a partir da lista de `n` camadas.
pub fn expandir(n: usize, s: Simetria) -> Vec<Item> {
    let mut v: Vec<Item> = (0..n).map(|base| Item { base, espelhada: false }).collect();
    let volta = match s {
        Simetria::Nenhuma => 0,
        Simetria::Espelhada => n,
        Simetria::MeioUnico => n.saturating_sub(1),
    };
    v.extend((0..volta).rev().map(|base| Item { base, espelhada: true }));
    v
}

/// Ângulo de uma camada em (−90, 90].
pub fn reduzir(a: f64) -> f64 {
    let r = (a + 90.).rem_euclid(180.) - 90.;
    if r <= -90. + 1e-9 { r + 180. } else { r }
}

/// Notação usual: `[0/45/-45/90]s`; com a do meio única, ela leva o traço em cima.
pub fn notacao(angulos: &[f64], s: Simetria) -> String {
    let n = angulos.len();
    let v: Vec<String> = angulos
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let t = format!("{}", (reduzir(*a) * 100.).round() / 100.);
            if s == Simetria::MeioUnico && i + 1 == n { format!("{t}\u{305}") } else { t }
        })
        .collect();
    format!("[{}]{}", v.join("/"), if s == Simetria::Nenhuma { "" } else { "s" })
}

/// O que chama atenção na pilha. São regras gerais de laminação, não uma aprovação.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aviso {
    /// a peça empena ao curar e ao carregar
    NaoSimetrico,
    /// falta o par de alguma camada inclinada: puxar também torce de lado
    NaoBalanceado,
    /// muitas camadas seguidas no mesmo ângulo (a quantidade)
    Agrupadas(usize),
    /// alguma das quatro direções usuais (0, 45, −45 e 90) tem menos de um décimo das camadas
    FaltaDirecao,
}

/// Avisos de uma pilha dada por (material, ângulo), do molde para fora.
pub fn avisos(pilha: &[(usize, f64)]) -> Vec<Aviso> {
    let mut v = vec![];
    let igual = |a: &(usize, f64), b: &(usize, f64)| a.0 == b.0 && (reduzir(a.1) - reduzir(b.1)).abs() < 1e-6;
    let n = pilha.len();
    if (0..n / 2).any(|i| !igual(&pilha[i], &pilha[n - 1 - i])) {
        v.push(Aviso::NaoSimetrico);
    }
    // cada camada inclinada pede outra igual com o ângulo trocado
    let conta = |m: usize, a: f64| pilha.iter().filter(|x| igual(x, &(m, a))).count();
    if pilha.iter().any(|(m, a)| {
        let r = reduzir(*a);
        r.abs() > 1e-6 && (r.abs() - 90.).abs() > 1e-6 && conta(*m, r) != conta(*m, -r)
    }) {
        v.push(Aviso::NaoBalanceado);
    }
    let (mut maior, mut seguidas) = (0, 0);
    for i in 0..n {
        seguidas = if i > 0 && igual(&pilha[i], &pilha[i - 1]) { seguidas + 1 } else { 1 };
        maior = maior.max(seguidas);
    }
    if maior > 4 {
        v.push(Aviso::Agrupadas(maior));
    }
    let tem = |a: f64| pilha.iter().filter(|x| (reduzir(x.1) - a).abs() < 1e-6).count() * 10 >= n;
    if n > 0 && ![0., 45., -45., 90.].into_iter().all(tem) {
        v.push(Aviso::FaltaDirecao);
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn espelho_e_notacao() {
        let base = |s| expandir(3, s).iter().map(|i| i.base).collect::<Vec<_>>();
        assert_eq!(base(Simetria::Nenhuma), [0, 1, 2]);
        assert_eq!(base(Simetria::Espelhada), [0, 1, 2, 2, 1, 0]);
        assert_eq!(base(Simetria::MeioUnico), [0, 1, 2, 1, 0]);
        assert!(expandir(0, Simetria::MeioUnico).is_empty());
        assert_eq!(notacao(&[0., 45., -45., 90.], Simetria::Espelhada), "[0/45/-45/90]s");
        assert_eq!(notacao(&[0., 90.], Simetria::Nenhuma), "[0/90]");
        assert_eq!(notacao(&[-90., 135., 180.], Simetria::Nenhuma), "[90/-45/0]");
    }

    #[test]
    fn avisos_apontam_o_que_falta() {
        let p = |v: &[f64]| avisos(&v.iter().map(|a| (0, *a)).collect::<Vec<_>>());
        assert!(p(&[0., 45., -45., 90., 90., -45., 45., 0.]).is_empty());
        assert_eq!(p(&[0., 90.]), [Aviso::NaoSimetrico, Aviso::FaltaDirecao]);
        assert_eq!(p(&[45., 0., 45.]), [Aviso::NaoBalanceado, Aviso::FaltaDirecao]);
        assert_eq!(p(&[0.; 5]), [Aviso::Agrupadas(5), Aviso::FaltaDirecao]);
        assert!(p(&[]).is_empty());
        // materiais diferentes nas duas pontas não são espelho
        assert_eq!(avisos(&[(0, 0.), (1, 0.)]), [Aviso::NaoSimetrico, Aviso::FaltaDirecao]);
    }
}
