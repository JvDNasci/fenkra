// SPDX-License-Identifier: LGPL-2.1-or-later
//! Estilo das linhas do 3D (B599): uma struct só, com nomes de campo estáveis, usada pela interface e
//! pronta para a linha de comando. Espessura em pixel lógico; cor `None` = automática (vem da peça).

use serde::{Deserialize, Serialize};

pub const ESPESSURA_MIN: f32 = 0.3;
pub const ESPESSURA_MAX: f32 = 3.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum ClasseLinha {
    Viva,
    Tangente,
    /// contorno das faces curvas, muda com o ponto de vista
    Silhueta,
    /// trecho escondido atrás de uma face
    Oculta,
    Esboco,
    Referencia,
    Selecao,
}

impl ClasseLinha {
    pub const TODAS: [ClasseLinha; 7] = [Self::Viva, Self::Silhueta, Self::Tangente, Self::Oculta, Self::Esboco, Self::Referencia, Self::Selecao];
    pub fn nome(self) -> &'static str {
        match self {
            Self::Viva => "Aresta viva",
            Self::Tangente => "Aresta tangente",
            Self::Silhueta => "Contorno de face curva",
            Self::Oculta => "Linha escondida",
            Self::Esboco => "Esboço e planos",
            Self::Referencia => "Curvas de referência",
            Self::Selecao => "Seleção",
        }
    }
}

/// Como aparece a aresta entre faces que se continuam (a do filete, por exemplo).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum ModoTangente {
    #[default]
    Oculta,
    Suave,
    Cheia,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Traco {
    pub espessura: f32,
    pub opacidade: f32,
    pub cor: Option<[u8; 3]>,
}

impl Default for Traco {
    fn default() -> Self {
        Traco { espessura: 1., opacidade: 1., cor: None }
    }
}

const fn t(espessura: f32, opacidade: f32) -> Traco {
    Traco { espessura, opacidade, cor: None }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct EstiloLinhas {
    pub viva: Traco,
    pub tangente: Traco,
    pub silhueta: Traco,
    /// opacidade 0 = linhas escondidas não aparecem
    pub oculta: Traco,
    pub esboco: Traco,
    /// multiplica a espessura escolhida em cada curva de referência
    pub referencia: Traco,
    pub selecao: Traco,
    pub tangentes: ModoTangente,
    /// contraste da luz entre faces vizinhas: 1 é o normal
    pub luz: f32,
    pub fundo_topo: Option<[u8; 3]>,
    pub fundo_base: Option<[u8; 3]>,
}

impl Default for EstiloLinhas {
    fn default() -> Self {
        PredefinidoLinhas::Classico.estilo()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PredefinidoLinhas {
    Classico,
    Fino,
    Tecnico,
    Apresentacao,
    AltoContraste,
}

impl PredefinidoLinhas {
    pub const TODOS: [PredefinidoLinhas; 5] = [Self::Classico, Self::Fino, Self::Tecnico, Self::Apresentacao, Self::AltoContraste];
    pub fn nome(self) -> &'static str {
        match self {
            Self::Classico => "Clássico",
            Self::Fino => "Fino",
            Self::Tecnico => "Técnico",
            Self::Apresentacao => "Apresentação",
            Self::AltoContraste => "Alto contraste",
        }
    }
    pub fn estilo(self) -> EstiloLinhas {
        let base = EstiloLinhas {
            viva: t(1.3, 1.),
            tangente: t(0.8, 0.45),
            silhueta: t(1.2, 0.85),
            oculta: t(0.8, 0.),
            esboco: t(1.2, 1.),
            referencia: t(1., 1.),
            selecao: t(2., 1.),
            tangentes: ModoTangente::Oculta,
            luz: 1.15,
            fundo_topo: None,
            fundo_base: None,
        };
        match self {
            Self::Classico => base,
            Self::Fino => EstiloLinhas { viva: t(0.8, 1.), silhueta: t(1., 0.9), tangente: t(0.5, 0.35), esboco: t(1., 1.), selecao: t(1.6, 1.), tangentes: ModoTangente::Suave, luz: 1., ..base },
            Self::Tecnico => EstiloLinhas { viva: t(1.1, 1.), silhueta: t(1.1, 1.), tangente: t(0.6, 0.6), oculta: t(0.7, 0.35), tangentes: ModoTangente::Suave, luz: 0.9, ..base },
            Self::Apresentacao => EstiloLinhas { viva: t(0.9, 0.55), silhueta: t(0.9, 0.45), luz: 1.3, ..base },
            Self::AltoContraste => EstiloLinhas {
                viva: Traco { espessura: 2., opacidade: 1., cor: Some([0, 0, 0]) },
                silhueta: Traco { espessura: 2., opacidade: 1., cor: Some([0, 0, 0]) },
                tangente: t(1., 0.8),
                selecao: t(3., 1.),
                tangentes: ModoTangente::Cheia,
                luz: 1.3,
                fundo_topo: Some([255, 255, 255]),
                fundo_base: Some([255, 255, 255]),
                ..base
            },
        }
    }
    /// O estilo pronto igual a este, se houver.
    pub fn de(e: &EstiloLinhas) -> Option<Self> {
        Self::TODOS.into_iter().find(|p| p.estilo() == *e)
    }
}

impl EstiloLinhas {
    pub fn traco(&self, c: ClasseLinha) -> Traco {
        match c {
            ClasseLinha::Viva => self.viva,
            ClasseLinha::Tangente => match self.tangentes {
                ModoTangente::Oculta => Traco { opacidade: 0., ..self.tangente },
                ModoTangente::Suave => self.tangente,
                ModoTangente::Cheia => self.viva,
            },
            ClasseLinha::Silhueta => self.silhueta,
            ClasseLinha::Oculta => self.oculta,
            ClasseLinha::Esboco => self.esboco,
            ClasseLinha::Referencia => self.referencia,
            ClasseLinha::Selecao => self.selecao,
        }
    }
    pub fn traco_mut(&mut self, c: ClasseLinha) -> &mut Traco {
        match c {
            ClasseLinha::Viva => &mut self.viva,
            ClasseLinha::Tangente => &mut self.tangente,
            ClasseLinha::Silhueta => &mut self.silhueta,
            ClasseLinha::Oculta => &mut self.oculta,
            ClasseLinha::Esboco => &mut self.esboco,
            ClasseLinha::Referencia => &mut self.referencia,
            ClasseLinha::Selecao => &mut self.selecao,
        }
    }
}

/// Cobertura e largura de desenho para uma espessura em pixel lógico: abaixo de 1 px da tela a linha
/// continua com 1 px e perde opacidade, para não falhar nem serrilhar.
pub fn na_tela(t: Traco, pixels_por_ponto: f32) -> (f32, f32) {
    let px = t.espessura.clamp(ESPESSURA_MIN, ESPESSURA_MAX) * pixels_por_ponto;
    (px.max(1.), t.opacidade.clamp(0., 1.) * px.min(1.))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn antigo_vazio_abre_no_classico_e_volta_igual() {
        let e: EstiloLinhas = serde_json::from_str("{}").unwrap();
        assert_eq!(PredefinidoLinhas::de(&e), Some(PredefinidoLinhas::Classico));
        let mut f = PredefinidoLinhas::Fino.estilo();
        f.viva.cor = Some([10, 20, 30]);
        assert_eq!(serde_json::from_str::<EstiloLinhas>(&serde_json::to_string(&f).unwrap()).unwrap(), f);
    }

    #[test]
    fn linha_fina_vira_opacidade_e_tangente_segue_o_modo() {
        // 0,5 px lógico em tela 100%: 1 px desenhado com metade da opacidade
        assert_eq!(na_tela(t(0.5, 0.8), 1.), (1., 0.4));
        // 0,8 px lógico em 150%: 1,2 px cheios
        let (l, a) = na_tela(t(0.8, 1.), 1.5);
        assert!((l - 1.2).abs() < 1e-6 && a == 1.);
        let mut e = PredefinidoLinhas::Classico.estilo();
        assert_eq!(e.traco(ClasseLinha::Tangente).opacidade, 0.);
        e.tangentes = ModoTangente::Cheia;
        assert_eq!(e.traco(ClasseLinha::Tangente), e.viva);
    }
}
