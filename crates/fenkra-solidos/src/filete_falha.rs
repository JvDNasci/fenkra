// SPDX-License-Identifier: LGPL-2.1-or-later
//! B500: o que resolve um filete ou chanfro que falhou, dito na mensagem e lido de volta pela janela.
//!
//! Cada saída é testada no kernel antes de ser oferecida: a janela só mostra botão do que funciona.

const MANTER: &str = "; com 'Manter recursos' ligado este raio cabe";
const CULPADAS: &str = "; sem estas arestas da lista a medida cabe: ";
const MEIO: &str = "; a face do meio parece ser a escolhida número ";

/// Acima disto a busca das arestas culpadas custaria um filete inteiro por aresta à toa.
const MAX_ARESTAS: usize = 8;

/// Arestas (posição na lista) que não aceitam a medida: tirando-as, o resto cabe. `cabe` roda o
/// comando só com as arestas dadas. Vazio quando não há um grupo assim.
pub(crate) fn culpadas(n: usize, cabe: impl Fn(&[usize]) -> bool) -> Vec<usize> {
    if !(2..=MAX_ARESTAS).contains(&n) {
        return vec![];
    }
    let sem = |fora: &[usize]| (0..n).filter(|i| !fora.contains(i)).collect::<Vec<_>>();
    let sozinhas: Vec<usize> = (0..n).filter(|i| !cabe(&[*i])).collect();
    if sozinhas.is_empty() {
        // cada uma cabe sozinha e juntas não: basta tirar uma
        return (0..n).find(|i| cabe(&sem(&[*i]))).into_iter().collect();
    }
    let resto = sem(&sozinhas);
    if !resto.is_empty() && cabe(&resto) {
        sozinhas
    } else {
        vec![]
    }
}

pub(crate) fn dizer_culpadas(c: &[usize]) -> String {
    if c.is_empty() {
        return String::new();
    }
    format!("{CULPADAS}{}", c.iter().map(|i| (i + 1).to_string()).collect::<Vec<_>>().join(", "))
}

pub(crate) fn dizer_manter() -> &'static str {
    MANTER
}

/// `i`: posição (0 = meio, 1 e 2 = laterais) da face que deveria ser a do meio.
pub(crate) fn dizer_meio(i: usize) -> String {
    format!("{MEIO}{}", i + 1)
}

/// Posições, na lista de arestas do comando, das que não aceitam a medida.
pub fn arestas_culpadas(msg: &str) -> Vec<usize> {
    let Some(i) = msg.find(CULPADAS) else { return vec![] };
    let resto = &msg[i + CULPADAS.len()..];
    let fim = resto.find(|c: char| !(c.is_ascii_digit() || c == ',' || c == ' ')).unwrap_or(resto.len());
    resto[..fim].split(',').filter_map(|x| x.trim().parse::<usize>().ok()?.checked_sub(1)).collect()
}

pub fn manter_resolve(msg: &str) -> bool {
    msg.contains(MANTER)
}

/// Qual das três faces escolhidas do arredondamento completo é a do meio.
pub fn face_do_meio(msg: &str) -> Option<usize> {
    let resto = &msg[msg.find(MEIO)? + MEIO.len()..];
    resto.chars().next()?.to_digit(10)?.checked_sub(1).map(|x| x as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acha_as_que_nao_aceitam_a_medida() {
        // a 1 e a 3 não cabem nem sozinhas
        assert_eq!(culpadas(4, |q| !q.contains(&1) && !q.contains(&3)), vec![1, 3]);
        // 0 e 1 brigam entre si: tirar a primeira resolve
        assert_eq!(culpadas(3, |q| !(q.contains(&0) && q.contains(&1))), vec![0]);
        // nada cabe, uma só ou lista grande: não há o que apontar
        assert!(culpadas(3, |_| false).is_empty() && culpadas(1, |_| false).is_empty() && culpadas(9, |q| q.len() < 9).is_empty());
    }

    #[test]
    fn a_mensagem_volta_igual() {
        let m = format!("filete não cabe{}{} (kernel 7)", dizer_manter(), dizer_culpadas(&[1, 3]));
        assert_eq!(arestas_culpadas(&m), vec![1, 3]);
        assert!(manter_resolve(&m) && face_do_meio(&m).is_none());
        assert_eq!(face_do_meio(&format!("ordem{}", dizer_meio(2))), Some(2));
        assert!(arestas_culpadas("outra").is_empty() && dizer_culpadas(&[]).is_empty());
    }
}
