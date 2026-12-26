// SPDX-License-Identifier: LGPL-2.1-or-later
//! B129: separação de uma peça em cavidade e macho.
//!
//! O comando lê o corpo de um coletor (a peça) e grava dois: a cavidade no coletor de destino e o
//! macho em [`Molde::macho`]. A cavidade é o lado para onde a direção de abertura aponta. A peça não
//! muda. A geometria está em `fenkra_solidos::molde`; aqui ficam só os campos gravados.

use crate::doc::Id;
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Molde {
    /// coletor da peça a moldar
    pub peca: Id,
    /// coletor que recebe o macho; a cavidade fica no destino do comando
    pub macho: Id,
    /// direção de abertura (x, y, z), sem precisar ser unitária
    pub direcao: [String; 3],
    /// quanto o material encolhe ao esfriar, em %; a peça sai do molde e encolhe até a medida desenhada
    pub contracao: String,
    /// altura do plano de partição ao longo da direção, medida da origem; vazio = achada pela silhueta
    #[serde(default)]
    pub altura: String,
    /// sobra de bloco em volta da peça, mm
    pub margem: String,
    /// sobra de bloco do lado da cavidade e do lado do macho, mm
    pub acima: String,
    pub abaixo: String,
    /// quanto afastar as duas metades para ver dentro, mm (não muda o volume delas)
    #[serde(default)]
    pub abertura: String,
}

impl Molde {
    /// Molde que abre em Z, sem contração: o valor dela vem da ficha do material, não do programa.
    pub fn novo(peca: Id, macho: Id) -> Molde {
        let s = |t: &str| t.to_string();
        Molde { peca, macho, direcao: [s("0"), s("0"), s("1")], contracao: s("0"), altura: String::new(), margem: s("15"), acima: s("20"), abaixo: s("20"), abertura: s("0") }
    }

    /// Ids e expressões, para renomear parâmetros e remapear cópias.
    pub fn walk(&mut self, ids: &mut dyn FnMut(&mut Id), exprs: &mut dyn FnMut(&mut String)) {
        ids(&mut self.peca);
        ids(&mut self.macho);
        for e in &mut self.direcao {
            exprs(e)
        }
        for e in [&mut self.contracao, &mut self.altura, &mut self.margem, &mut self.acima, &mut self.abaixo, &mut self.abertura] {
            if !e.trim().is_empty() {
                exprs(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arquivo_sem_os_campos_opcionais_abre() {
        let m: Molde = serde_json::from_str(r#"{"peca":3,"macho":4,"direcao":["0","0","1"],"contracao":"2","margem":"10","acima":"15","abaixo":"15"}"#).unwrap();
        assert_eq!((m.peca, m.macho), (Id(3), Id(4)));
        assert!(m.altura.is_empty() && m.abertura.is_empty());
    }

    #[test]
    fn walk_passa_pelos_dois_coletores_e_pula_campo_vazio() {
        let mut m = Molde::novo(Id(1), Id(2));
        let (mut ids, mut n) = (vec![], 0);
        m.walk(&mut |i| ids.push(*i), &mut |_| n += 1);
        assert_eq!(ids, [Id(1), Id(2)]);
        // três da direção, contração, margem, acima, abaixo e abertura; a altura está vazia
        assert_eq!(n, 8);
    }
}
