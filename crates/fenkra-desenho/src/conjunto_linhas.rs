// SPDX-License-Identifier: LGPL-2.1-or-later
//! B599: conjuntos de espessura das linhas do desenho (visível / fina, em mm no papel). Só preenche
//! a linha que não tem espessura própria: camada, DXF, DWG e destaque continuam valendo. Desenho
//! antigo abre como "médio", que é o traço de antes.

use crate::layout::{Item, Prim, Style};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum ConjuntoLinhas {
    /// 0,35 / 0,18
    Fino,
    /// 0,5 / 0,25
    #[default]
    Medio,
    /// 0,7 / 0,35
    Grosso,
}

impl ConjuntoLinhas {
    pub const TODOS: [ConjuntoLinhas; 3] = [ConjuntoLinhas::Fino, ConjuntoLinhas::Medio, ConjuntoLinhas::Grosso];

    pub fn rotulo(self) -> &'static str {
        match self {
            ConjuntoLinhas::Fino => "Fino (0,35 / 0,18)",
            ConjuntoLinhas::Medio => "Médio (0,5 / 0,25)",
            ConjuntoLinhas::Grosso => "Grosso (0,7 / 0,35)",
        }
    }

    /// `None` = fica a espessura do estilo (conjunto médio, moldura e linha de corte).
    pub fn largura(self, s: Style) -> Option<f64> {
        let (visivel, fina) = match self {
            ConjuntoLinhas::Fino => (0.35, 0.18),
            ConjuntoLinhas::Medio => return None,
            ConjuntoLinhas::Grosso => (0.7, 0.35),
        };
        match s {
            Style::Visible => Some(visivel),
            Style::Thin | Style::Hidden | Style::Center => Some(fina),
            Style::Thick => None,
        }
    }

    pub fn aplicar(self, itens: &mut [Item]) {
        for it in itens {
            if let Prim::Line { style, .. } = &it.prim {
                it.width = it.width.or_else(|| self.largura(*style));
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn linha(style: Style, width: Option<f64>) -> Item {
        Item { owner: None, prim: Prim::Line { pts: vec![[0., 0.], [10., 0.]], style }, color: None, width, bold: false, alert: false, camada: None }
    }

    /// Desenho novo nasce fino; o antigo (sem o campo) continua como era; espessura própria fica.
    #[test]
    fn fino_no_novo_e_antigo_nao_muda() {
        let mut itens = vec![linha(Style::Visible, None), linha(Style::Hidden, None), linha(Style::Thick, None), linha(Style::Visible, Some(0.7))];
        ConjuntoLinhas::Fino.aplicar(&mut itens);
        assert_eq!(itens.iter().map(|i| i.width).collect::<Vec<_>>(), [Some(0.35), Some(0.18), None, Some(0.7)]);
        let mut itens = vec![linha(Style::Visible, None)];
        ConjuntoLinhas::default().aplicar(&mut itens);
        assert_eq!(itens[0].width, None);
        let novo = crate::Drawing::new("d", crate::Format::A4);
        assert_eq!(novo.conjunto_linhas, ConjuntoLinhas::Fino);
        let mut antigo = serde_json::to_value(&novo).unwrap();
        antigo.as_object_mut().unwrap().remove("conjunto_linhas");
        let antigo: crate::Drawing = serde_json::from_value(antigo).unwrap();
        assert_eq!(antigo.conjunto_linhas, ConjuntoLinhas::Medio);
    }
}
