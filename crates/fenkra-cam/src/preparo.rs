// SPDX-License-Identifier: LGPL-2.1-or-later
//! Do modelo para a máquina: quadro de eixos, zero da peça e bloco bruto.

use crate::geo::{P2, P3};
use fenkra_core::cam::{BaseZero, Preparo};

/// Caixa alinhada aos eixos.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caixa {
    pub min: P3,
    pub max: P3,
}

impl Caixa {
    pub fn de(p: impl IntoIterator<Item = P3>) -> Option<Caixa> {
        let mut it = p.into_iter();
        let a = it.next()?;
        Some(it.fold(Caixa { min: a, max: a }, |c, q| Caixa { min: [0, 1, 2].map(|i| c.min[i].min(q[i])), max: [0, 1, 2].map(|i| c.max[i].max(q[i])) }))
    }
    pub fn tamanho(&self) -> P3 {
        [0, 1, 2].map(|i| self.max[i] - self.min[i])
    }
    pub fn retangulo(&self) -> Vec<P2> {
        vec![[self.min[0], self.min[1]], [self.max[0], self.min[1]], [self.max[0], self.max[1]], [self.min[0], self.max[1]]]
    }
}

/// Muda pontos do modelo para os eixos da máquina, com o zero da peça na origem.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quadro {
    eixos: [P3; 3],
    /// zero da peça, já nos eixos da máquina
    zero: P3,
}

fn ponto(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Quadro {
    /// Quadro com os eixos da máquina escritos no modelo e a origem em `origem` (no modelo).
    pub fn novo(eixos: [P3; 3], origem: P3) -> Self {
        Quadro { eixos, zero: eixos.map(|e| ponto(e, origem)) }
    }
    pub fn para_maquina(&self, p: P3) -> P3 {
        [0, 1, 2].map(|i| ponto(self.eixos[i], p) - self.zero[i])
    }
    pub fn direcao(&self, d: P3) -> P3 {
        self.eixos.map(|e| ponto(e, d))
    }
    pub fn para_modelo(&self, p: P3) -> P3 {
        let q = [0, 1, 2].map(|i| p[i] + self.zero[i]);
        [0, 1, 2].map(|i| (0..3).map(|k| self.eixos[k][i] * q[k]).sum())
    }
    pub fn direcao_no_modelo(&self, d: P3) -> P3 {
        [0, 1, 2].map(|i| (0..3).map(|k| self.eixos[k][i] * d[k]).sum())
    }
}

/// Peça e bloco nas coordenadas do programa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Montado {
    pub quadro: Quadro,
    pub peca: Caixa,
    pub bloco: Caixa,
    /// Z dos rápidos
    pub z_seguro: f64,
}

/// Monta o quadro a partir da caixa da peça no modelo.
pub fn montar(p: &Preparo, caixa: Caixa) -> Montado {
    let q = Quadro { eixos: p.eixo.eixos(), zero: [0.; 3] };
    let cantos = (0..8).map(|i| [if i & 1 == 0 { caixa.min[0] } else { caixa.max[0] }, if i & 2 == 0 { caixa.min[1] } else { caixa.max[1] }, if i & 4 == 0 { caixa.min[2] } else { caixa.max[2] }]);
    let peca = Caixa::de(cantos.map(|c| q.para_maquina(c))).unwrap_or(caixa);
    let s = p.sobra.map(|v| if v.is_finite() { v.max(0.) } else { 0. });
    let bloco = Caixa { min: [peca.min[0] - s[0], peca.min[1] - s[2], peca.min[2] - s[4]], max: [peca.max[0] + s[1], peca.max[1] + s[3], peca.max[2] + s[5]] };
    let mut zero = match p.zero_base {
        BaseZero::Modelo => [0.; 3],
        b => {
            let c = if b == BaseZero::Peca { peca } else { bloco };
            let em = |i: usize, k: i8| match k {
                i8::MIN..=-1 => c.min[i],
                0 => 0.5 * (c.min[i] + c.max[i]),
                _ => c.max[i],
            };
            [em(0, p.zero_canto[0]), em(1, p.zero_canto[1]), if p.zero_topo { c.max[2] } else { c.min[2] }]
        }
    };
    for i in 0..3 {
        zero[i] += p.zero_ajuste[i];
    }
    let muda = |c: Caixa| Caixa { min: [0, 1, 2].map(|i| c.min[i] - zero[i]), max: [0, 1, 2].map(|i| c.max[i] - zero[i]) };
    let bloco = muda(bloco);
    Montado { quadro: Quadro { zero, ..q }, peca: muda(peca), bloco, z_seguro: bloco.max[2] + p.altura_segura.max(0.5) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fenkra_core::cam::EixoFerramenta;

    #[test]
    fn zero_no_canto_do_bloco_e_ida_e_volta() {
        let c = Caixa { min: [10., 20., 30.], max: [110., 70., 50.] };
        // sobra 5 em volta e 1 em cima: o zero fica em (5, 15, 51) do modelo
        let m = montar(&Preparo::default(), c);
        assert_eq!(m.quadro.para_maquina([5., 15., 51.]), [0., 0., 0.]);
        assert_eq!(m.bloco.min, [0., 0., -21.]);
        assert_eq!(m.bloco.max, [110., 60., 0.]);
        assert_eq!(m.z_seguro, 10.);
        for e in EixoFerramenta::TODOS {
            let m = montar(&Preparo { eixo: e, ..Default::default() }, c);
            let p = m.quadro.para_modelo(m.quadro.para_maquina([1., 2., 3.]));
            assert!((0..3).all(|i| (p[i] - [1., 2., 3.][i]).abs() < 1e-9), "{e:?} {p:?}");
            // o eixo da ferramenta vira +Z
            assert_eq!(m.quadro.direcao(e.eixos()[2]), [0., 0., 1.]);
        }
    }
}
