// SPDX-License-Identifier: LGPL-2.1-or-later
//! B609: predefinições do acabamento do 3D (luz, sombra, reflexo e linhas) num clique. Cada ajuste
//! continua à mão logo abaixo nas Opções.

use crate::render_efeitos::Nivel;
use crate::settings::Settings;
use fenkra_core::linhas_cfg::PredefinidoLinhas;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Predefinicao3d {
    Tecnico,
    Estudio,
    Metal,
    Apresentacao,
}

impl Predefinicao3d {
    pub const TODAS: [Predefinicao3d; 4] = [Self::Tecnico, Self::Estudio, Self::Metal, Self::Apresentacao];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Tecnico => "Técnico",
            Self::Estudio => "Estúdio",
            Self::Metal => "Metal",
            Self::Apresentacao => "Apresentação",
        }
    }

    pub fn aplicar(self, s: &mut Settings) {
        // força, altura e ambiente da luz; nível, sombra e reflexo; estilo das linhas
        let (forca, altura, ambiente, nivel, sombra, pbr, linhas) = match self {
            Self::Tecnico => (0.9, 37.5, 1.3, Nivel::Equilibrado, false, false, PredefinidoLinhas::Tecnico),
            Self::Estudio => (1.0, 37.5, 1.0, Nivel::Equilibrado, true, true, PredefinidoLinhas::Classico),
            Self::Metal => (1.2, 45., 0.85, Nivel::Alto, true, true, PredefinidoLinhas::Fino),
            Self::Apresentacao => (1.1, 50., 1.05, Nivel::Alto, true, true, PredefinidoLinhas::Apresentacao),
        };
        s.acabamento.luz_forca = forca;
        s.acabamento.luz_altura = altura;
        s.acabamento.luz_ambiente = ambiente;
        s.acabamento.luz_giro = -45.;
        s.graficos.iluminacao_realista = true;
        let e = &mut s.graficos.efeitos;
        (e.nivel, e.sombra, e.oclusao, e.pbr, e.escolhidos) = (nivel, sombra, true, pbr, true);
        s.linhas = linhas.estilo();
    }

    /// A predefinição em uso; `None` depois de um ajuste à mão.
    pub fn de(s: &Settings) -> Option<Self> {
        Self::TODAS.into_iter().find(|p| {
            let mut t = s.clone();
            p.aplicar(&mut t);
            t.acabamento == s.acabamento && t.graficos.efeitos == s.graficos.efeitos && t.graficos.iluminacao_realista == s.graficos.iluminacao_realista && t.linhas == s.linhas
        })
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn predefinicao_marca_e_o_ajuste_a_mao_desmarca() {
        for p in Predefinicao3d::TODAS {
            let mut s = Settings::default();
            p.aplicar(&mut s);
            assert_eq!(Predefinicao3d::de(&s), Some(p));
            s.acabamento.luz_forca += 0.3;
            assert_eq!(Predefinicao3d::de(&s), None);
        }
    }
}
