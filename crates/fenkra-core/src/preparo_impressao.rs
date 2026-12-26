// SPDX-License-Identifier: LGPL-2.1-or-later
//! Corpo para impressão (B172, ADR 0142): a receita que leva a peça do projeto à peça que vai para a
//! impressora. Só a receita é gravada; o corpo de projeto e a árvore nunca mudam. A conta fica em
//! `fenkra-malha`. Os valores de partida são sugestões para começar, sem norma por trás.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum ProcessoImp {
    #[default]
    Filamento,
    Resina,
    Po,
}

impl ProcessoImp {
    pub const TODOS: [(ProcessoImp, &'static str); 3] = [(ProcessoImp::Filamento, "Filamento (FDM)"), (ProcessoImp::Resina, "Resina"), (ProcessoImp::Po, "Pó")];

    /// Limites sugeridos, para a pessoa trocar pelos da máquina dela.
    pub fn limites(self) -> LimitesImp {
        match self {
            ProcessoImp::Filamento => LimitesImp { parede: 0.8, furo: 2., pino: 2., folga: 0.4 },
            ProcessoImp::Resina => LimitesImp { parede: 0.6, furo: 1., pino: 0.8, folga: 0.3 },
            ProcessoImp::Po => LimitesImp { parede: 0.8, furo: 1.5, pino: 1., folga: 0.5 },
        }
    }

    /// Maior balanço sugerido, em graus com a vertical; 90 é sem limite, porque o pó sustenta a peça.
    pub fn balanco(self) -> f64 {
        match self {
            ProcessoImp::Filamento => 45.,
            ProcessoImp::Resina => 60.,
            ProcessoImp::Po => 90.,
        }
    }

    /// Material solto fica preso num vazio fechado?
    pub fn prende(self) -> bool {
        self != ProcessoImp::Filamento
    }
}

/// Limites da análise, em mm.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct LimitesImp {
    pub parede: f64,
    pub furo: f64,
    pub pino: f64,
    pub folga: f64,
}

impl Default for LimitesImp {
    fn default() -> Self {
        ProcessoImp::default().limites()
    }
}

/// Plano de corte: os pontos em que a projeção na normal vale `posicao`, na peça como foi modelada.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct CorteImp {
    pub normal: [f64; 3],
    pub posicao: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum TipoEncaixeImp {
    Liso,
    #[default]
    PinoSolto,
    MachoFemea,
}

impl TipoEncaixeImp {
    pub const TODOS: [(TipoEncaixeImp, &'static str); 3] = [(TipoEncaixeImp::Liso, "Liso, para colar"), (TipoEncaixeImp::PinoSolto, "Pino à parte"), (TipoEncaixeImp::MachoFemea, "Macho e fêmea")];
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct EncaixeImp {
    pub tipo: TipoEncaixeImp,
    pub diametro: f64,
    pub comprimento: f64,
    pub folga: f64,
    pub quantos: u32,
    pub parede: f64,
}

impl Default for EncaixeImp {
    fn default() -> Self {
        EncaixeImp { tipo: TipoEncaixeImp::PinoSolto, diametro: 6., comprimento: 16., folga: 0.3, quantos: 2, parede: 2. }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum CelulaImp {
    #[default]
    Giroide,
    SchwarzP,
    Diamante,
    CorpoCentrado,
    Octeto,
}

impl CelulaImp {
    pub const TODAS: [(CelulaImp, &'static str); 5] = [(CelulaImp::Giroide, "Giroide"), (CelulaImp::SchwarzP, "Schwarz-P"), (CelulaImp::Diamante, "Diamante"), (CelulaImp::CorpoCentrado, "Vigas de corpo centrado"), (CelulaImp::Octeto, "Vigas em octeto")];
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct MioloImp {
    pub celula: CelulaImp,
    pub tamanho: f64,
    /// parte cheia, em %
    pub cheio: f64,
    pub casca: f64,
}

impl Default for MioloImp {
    fn default() -> Self {
        MioloImp { celula: CelulaImp::Giroide, tamanho: 10., cheio: 25., casca: 1.6 }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PreparoImpressao {
    pub processo: ProcessoImp,
    pub limites: LimitesImp,
    /// quanto o material encolhe em X, Y e Z da mesa, em %
    pub contracao: [f64; 3],
    /// quanto o diâmetro dos furos redondos cresce, em mm
    pub folga_furo: f64,
    pub gota: bool,
    /// menor diâmetro que ganha gota, em mm
    pub gota_de: f64,
    pub cortes: Vec<CorteImp>,
    pub encaixe: EncaixeImp,
    pub miolo: Option<MioloImp>,
}

impl Default for PreparoImpressao {
    fn default() -> Self {
        PreparoImpressao { processo: ProcessoImp::Filamento, limites: LimitesImp::default(), contracao: [0.; 3], folga_furo: 0., gota: false, gota_de: 8., cortes: vec![], encaixe: EncaixeImp::default(), miolo: None }
    }
}

impl PreparoImpressao {
    /// A peça vai para a impressora diferente do projeto?
    pub fn muda_a_peca(&self) -> bool {
        self.contracao != [0.; 3] || self.folga_furo > 0. || self.gota || !self.cortes.is_empty() || self.miolo.is_some()
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::Document;

    #[test]
    fn arquivo_antigo_abre_sem_preparo_e_ele_volta_igual() {
        let mut d = Document::new("p");
        let antigo = serde_json::to_value(&d).unwrap();
        assert!(antigo.get("impressao").is_none());
        assert_eq!(serde_json::from_value::<Document>(antigo).unwrap().impressao, None);
        d.impressao = Some(PreparoImpressao { contracao: [0.5, 0.4, 0.], cortes: vec![CorteImp { normal: [1., 0., 0.], posicao: 40. }], miolo: Some(MioloImp::default()), ..Default::default() });
        let volta: Document = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(volta.impressao, d.impressao);
        // campo que faltar fica no valor de partida
        let p: PreparoImpressao = serde_json::from_str("{\"folga_furo\":0.2}").unwrap();
        assert!(p.muda_a_peca() && p.gota_de == 8.);
        assert!(!PreparoImpressao::default().muda_a_peca());
    }
}
