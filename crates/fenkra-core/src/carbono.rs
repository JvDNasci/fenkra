// SPDX-License-Identifier: LGPL-2.1-or-later
//! B147: pegada de carbono do material da peça: massa × fator de emissão (kg CO₂e por kg).
//!
//! O fator é sempre digitado pela pessoa, com a fonte dela: o programa não traz nenhum. Corpo sem
//! fator, ou com material fora da tabela (massa pela densidade padrão), deixa a conta incompleta, e
//! isso aparece. Só o material entra; fabricação, transporte e uso ficam de fora.

use crate::materiais::{densidade, material, material_do_corpo};
use crate::{Document, Id};
use serde::{Deserialize, Serialize};

/// Fator de um material, guardado na peça.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FatorCarbono {
    pub material: String,
    /// kg de CO₂ equivalente por kg de material; 0 = ainda não informado
    pub fator: f64,
    /// de onde a pessoa tirou o número
    pub fonte: String,
}

impl FatorCarbono {
    pub fn informado(&self) -> bool {
        self.fator.is_finite() && self.fator > 0.
    }
}

/// Nome da tabela para o nome escrito, para "borracha" e "Borracha natural" terem o mesmo fator.
pub fn nome_do_material(nome: &str) -> String {
    material(nome).map_or_else(|| nome.trim().to_string(), |m| m.nome.to_string())
}

/// Conta de um material da peça.
#[derive(Clone, PartialEq, Debug)]
pub struct LinhaCarbono {
    pub material: String,
    pub massa_kg: f64,
    /// `None` = sem fator
    pub kg_co2e: Option<f64>,
    /// a massa usou a densidade padrão porque o material não está na tabela
    pub densidade_padrao: bool,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Pegada {
    pub linhas: Vec<LinhaCarbono>,
}

impl Pegada {
    /// Soma do que tem fator.
    pub fn total(&self) -> f64 {
        self.linhas.iter().filter_map(|l| l.kg_co2e).sum()
    }
    /// Todo material tem fator e densidade conhecida?
    pub fn completa(&self) -> bool {
        !self.linhas.is_empty() && self.linhas.iter().all(|l| l.kg_co2e.is_some() && !l.densidade_padrao)
    }
}

/// Pegada da peça pelos corpos calculados: (coletor, volume em mm³), somada por material.
pub fn pegada(doc: &Document, corpos: &[(Id, f64)]) -> Pegada {
    let mut linhas: Vec<LinhaCarbono> = vec![];
    for (coletor, volume) in corpos {
        let nome = nome_do_material(&material_do_corpo(doc, *coletor));
        let massa = volume * densidade(&nome) * 1e-6;
        match linhas.iter_mut().find(|l| l.material == nome) {
            Some(l) => l.massa_kg += massa,
            None => linhas.push(LinhaCarbono { densidade_padrao: material(&nome).is_none(), material: nome, massa_kg: massa, kg_co2e: None }),
        }
    }
    for l in &mut linhas {
        l.kg_co2e = doc.carbono.iter().find(|f| f.material == l.material && f.informado()).map(|f| f.fator * l.massa_kg);
    }
    Pegada { linhas }
}

/// Grava fator e fonte de um material; sem nenhum dos dois, tira a linha.
pub fn definir(doc: &mut Document, novo: FatorCarbono) {
    let novo = FatorCarbono { material: nome_do_material(&novo.material), ..novo };
    let vazio = !novo.informado() && novo.fonte.is_empty();
    match doc.carbono.iter().position(|f| f.material == novo.material) {
        Some(i) if vazio => {
            doc.carbono.remove(i);
        }
        Some(i) => doc.carbono[i] = novo,
        None if vazio => {}
        None => doc.carbono.push(novo),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fator(material: &str, fator: f64) -> FatorCarbono {
        FatorCarbono { material: material.into(), fator, fonte: "número de teste".into() }
    }

    /// Dois corpos: alumínio 6061 (2,7 g/cm³) e cobre (8,96 g/cm³).
    fn peca() -> (Document, Id, Id) {
        let mut d = Document::new("p");
        d.props.material = "Alumínio 6061".into();
        let a = d.add_collector("A");
        let b = d.add_collector("B");
        d.collectors.iter_mut().find(|c| c.id == b).unwrap().material = "Cobre".into();
        (d, a, b)
    }

    #[test]
    fn massa_vezes_fator_bate_com_a_conta_a_mao() {
        let (mut d, a, b) = peca();
        definir(&mut d, fator("Alumínio 6061", 10.));
        definir(&mut d, fator("Cobre", 4.));
        // 1 dm³ de alumínio: 2,7 kg × 10 = 27; 0,5 dm³ de cobre: 4,48 kg × 4 = 17,92; soma 44,92
        let p = pegada(&d, &[(a, 1e6), (b, 5e5)]);
        assert!((p.linhas[0].kg_co2e.unwrap() - 27.).abs() < 1e-9);
        assert!((p.linhas[1].kg_co2e.unwrap() - 17.92).abs() < 1e-9);
        assert!((p.total() - 44.92).abs() < 1e-9 && p.completa());
    }

    #[test]
    fn sem_fator_a_conta_fica_incompleta_e_nada_e_inventado() {
        let (mut d, a, b) = peca();
        let p = pegada(&d, &[(a, 1e6), (b, 5e5)]);
        assert!(p.linhas.iter().all(|l| l.kg_co2e.is_none()) && p.total() == 0. && !p.completa());
        definir(&mut d, fator("Alumínio 6061", 10.));
        let p = pegada(&d, &[(a, 1e6), (b, 5e5)]);
        assert!((p.total() - 27.).abs() < 1e-9 && !p.completa(), "falta o cobre");
        for ruim in [-1., f64::NAN, f64::INFINITY] {
            definir(&mut d, fator("Cobre", ruim));
            assert!(pegada(&d, &[(b, 5e5)]).linhas[0].kg_co2e.is_none(), "{ruim}");
        }
        assert!(!pegada(&d, &[]).completa());
    }

    #[test]
    fn corpos_do_mesmo_material_somam_e_apelido_acha_o_fator() {
        let (mut d, a, b) = peca();
        d.props.material = "borracha".into();
        d.collectors.iter_mut().find(|c| c.id == b).unwrap().material = "Borracha natural".into();
        definir(&mut d, fator("Borracha", 2.));
        // 2 dm³ × 0,93 = 1,86 kg × 2 = 3,72
        let p = pegada(&d, &[(a, 1e6), (b, 1e6)]);
        assert_eq!(p.linhas.len(), 1);
        assert!((p.total() - 3.72).abs() < 1e-9);
    }

    #[test]
    fn material_fora_da_tabela_nao_fecha_a_conta() {
        let (mut d, a, _) = peca();
        d.props.material = "Unobtânio".into();
        definir(&mut d, fator("Unobtânio", 1.));
        let p = pegada(&d, &[(a, 1e6)]);
        assert!(p.linhas[0].densidade_padrao && !p.completa());
    }

    #[test]
    fn grava_abre_e_arquivo_sem_fator_continua_igual() {
        let (mut d, ..) = peca();
        assert!(!d.to_json().contains("carbono"));
        definir(&mut d, fator("Cobre", 4.));
        let aberto = Document::from_json(&d.to_json()).unwrap();
        assert_eq!(aberto.carbono, d.carbono);
        definir(&mut d, FatorCarbono { material: "Cobre".into(), ..Default::default() });
        assert!(d.carbono.is_empty());
    }
}
