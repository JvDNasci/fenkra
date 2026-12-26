// SPDX-License-Identifier: LGPL-2.1-or-later
//! Metas do escoamento (B196): compara um número do resultado com o limite pedido. Resultado com ressalva
//! não responde meta nenhuma: dizer "atende" com um número sem confiança é pior que não dizer.

use crate::Resultado;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grandeza {
    /// queda de pressão, Pa (por dentro)
    Queda,
    /// L/min (por dentro)
    Vazao,
    /// força na peça, N (por fora)
    Forca,
    /// maior velocidade, m/s
    Velocidade,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meta {
    pub grandeza: Grandeza,
    pub limite: f64,
    /// verdadeiro: o valor não pode passar do limite; falso: precisa chegar nele
    pub maximo: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Veredito {
    Atende(f64),
    NaoAtende(f64),
    /// o resultado tem ressalva, ou a grandeza não existe neste caminho
    SemNumero,
}

impl Grandeza {
    /// A grandeza no resultado; `None` se ela não existe neste caminho.
    pub fn em(self, r: &Resultado) -> Option<f64> {
        match self {
            Grandeza::Queda => r.queda,
            Grandeza::Vazao => r.queda.map(|_| r.vazao),
            Grandeza::Forca => r.arrasto.map(|_| r.forca.iter().map(|f| f * f).sum::<f64>().sqrt()),
            Grandeza::Velocidade => Some(r.veloc_max),
        }
    }
}

impl Meta {
    pub fn avaliar(&self, r: &Resultado) -> Veredito {
        match self.grandeza.em(r).filter(|v| r.vale() && v.is_finite()) {
            None => Veredito::SemNumero,
            Some(v) if (v <= self.limite) == self.maximo || v == self.limite => Veredito::Atende(v),
            Some(v) => Veredito::NaoAtende(v),
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::Ressalva;

    #[test]
    fn meta_compara_com_o_limite_e_cala_na_duvida() {
        let mut r = Resultado { queda: Some(400.), vazao: 12., veloc_max: 2., ..Default::default() };
        let m = |grandeza, limite, maximo| Meta { grandeza, limite, maximo };
        assert_eq!(m(Grandeza::Queda, 500., true).avaliar(&r), Veredito::Atende(400.));
        assert_eq!(m(Grandeza::Queda, 300., true).avaliar(&r), Veredito::NaoAtende(400.));
        assert_eq!(m(Grandeza::Vazao, 10., false).avaliar(&r), Veredito::Atende(12.));
        assert_eq!(m(Grandeza::Vazao, 15., false).avaliar(&r), Veredito::NaoAtende(12.));
        assert_eq!(m(Grandeza::Velocidade, 2., true).avaliar(&r), Veredito::Atende(2.));
        assert_eq!(m(Grandeza::Velocidade, 2., false).avaliar(&r), Veredito::Atende(2.));
        // por dentro não há força de arrasto
        assert_eq!(m(Grandeza::Forca, 1., true).avaliar(&r), Veredito::SemNumero);
        r.ressalvas.push(Ressalva::NaoEstabilizou);
        assert_eq!(m(Grandeza::Queda, 500., true).avaliar(&r), Veredito::SemNumero);
        // por fora: 3-4-0 dá 5 N
        let f = Resultado { arrasto: Some(1.), forca: [3., 4., 0.], ..Default::default() };
        assert_eq!(m(Grandeza::Forca, 6., true).avaliar(&f), Veredito::Atende(5.));
    }
}
