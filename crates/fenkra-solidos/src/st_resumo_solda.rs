// SPDX-License-Identifier: LGPL-2.1-or-later
//! Resumo de solda para orçar o serviço: comprimento por perna, massa de metal depositado e tempo.
//!
//! A massa é a seção do triângulo do filete (perna² / 2) vezes o comprimento soldado vezes a
//! densidade. Reforço convexo, respingo e perda de consumível não entram. O tempo é a massa dividida
//! pela taxa de deposição que a pessoa digita.

use crate::CordaoCalculado;

#[derive(Clone, Debug, PartialEq)]
pub struct LinhaDeSolda {
    pub perna: f64,
    /// comprimento soldado (mm)
    pub comprimento: f64,
    /// metal depositado (kg)
    pub massa: f64,
    /// minutos de arco aberto
    pub minutos: f64,
}

/// Uma linha por perna. `densidade` em g/cm³, `taxa` em kg/h.
pub fn resumo(cordoes: &[CordaoCalculado], densidade: f64, taxa: f64) -> Vec<LinhaDeSolda> {
    let mut linhas: Vec<LinhaDeSolda> = vec![];
    for c in cordoes.iter().flat_map(|c| &c.caminhos) {
        let comprimento: f64 = c.trechos.iter().map(|t| t.comprimento).sum();
        match linhas.iter_mut().find(|l| (l.perna - c.perna).abs() < 1e-9) {
            Some(l) => l.comprimento += comprimento,
            None => linhas.push(LinhaDeSolda { perna: c.perna, comprimento, massa: 0., minutos: 0. }),
        }
    }
    linhas.sort_by(|a, b| a.perna.total_cmp(&b.perna));
    for l in &mut linhas {
        l.massa = l.perna * l.perna / 2. * l.comprimento * densidade * 1e-6;
        l.minutos = if taxa > 0. { l.massa / taxa * 60. } else { 0. };
    }
    linhas
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CaminhoCordao, TrechoCordao};
    use fenkra_core::{BeadMode, BeadPattern, BeadShape, Id};

    #[test]
    fn massa_e_tempo_a_mao() {
        let caminho = |perna: f64, l: f64| CaminhoCordao { pts: vec![], comprimento: l, fechado: false, trechos: vec![TrechoCordao { pts: vec![], comprimento: l }], pernas: vec![], perna };
        let c = CordaoCalculado { feature: Id(1), modo: BeadMode::Cosmetico, formato: BeadShape::Plano, padrao: BeadPattern::Continuo, alternado: false, perna: 5., comprimento_trecho: 0., vao: 0., caminhos: vec![caminho(5., 1000.), caminho(3., 500.), caminho(5., 1000.)], volume: 0., folga: 0., dois_lados: false, contorno: false };
        let r = resumo(&[c], 7.85, 1.5);
        assert_eq!(r.len(), 2);
        // perna 3: 4,5 mm² * 500 mm = 2250 mm³ = 0,0176625 kg
        assert!((r[0].massa - 0.017_662_5).abs() < 1e-9);
        // perna 5: 12,5 mm² * 2000 mm = 25 000 mm³ = 0,19625 kg; a 1,5 kg/h são 7,85 min
        assert!((r[1].massa - 0.196_25).abs() < 1e-9 && (r[1].minutos - 7.85).abs() < 1e-9);
    }
}
