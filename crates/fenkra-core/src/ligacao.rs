// SPDX-License-Identifier: LGPL-2.1-or-later
//! Ligações estruturais (B628): placa de base, emenda, placa de topo, cantoneira e dobradiça.
//! A ligação guarda o membro e a ponta, nunca coordenadas. Campo de texto vazio quer dizer "valor
//! sugerido a partir do perfil": trocar o perfil refaz a ligação inteira.

use crate::Id;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum TipoLigacao {
    #[default]
    PlacaDeBase,
    /// chapas de alma e de mesas unindo duas vigas alinhadas
    Emenda,
    /// placa na ponta: contra o apoio (perfil que cruza) ou contra a placa da outra viga (alinhada)
    PlacaDeTopo,
    Cantoneira,
    Dobradica,
}

impl TipoLigacao {
    pub const TODOS: [TipoLigacao; 5] = [TipoLigacao::PlacaDeBase, TipoLigacao::Emenda, TipoLigacao::PlacaDeTopo, TipoLigacao::Cantoneira, TipoLigacao::Dobradica];

    pub fn rotulo(self) -> &'static str {
        match self {
            TipoLigacao::PlacaDeBase => "Placa de base",
            TipoLigacao::Emenda => "Emenda parafusada",
            TipoLigacao::PlacaDeTopo => "Placa de topo",
            TipoLigacao::Cantoneira => "Cantoneira de ligação",
            TipoLigacao::Dobradica => "Dobradiça",
        }
    }

    pub fn precisa_de_dois(self) -> bool {
        self != TipoLigacao::PlacaDeBase
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Fixacao {
    #[default]
    Parafusado,
    Soldado,
}

/// Ponta de um trecho de membro.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct PontaRef {
    pub membro: Id,
    #[serde(default)]
    pub trecho: u32,
    #[serde(default)]
    pub fim: bool,
}

impl Default for PontaRef {
    fn default() -> Self {
        PontaRef { membro: Id(0), trecho: 0, fim: false }
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ligacao {
    pub tipo: TipoLigacao,
    pub fixacao: Fixacao,
    /// membro ligado (pilar da base, viga apoiada, lado fixo da dobradiça)
    pub a: PontaRef,
    /// o outro membro (apoio, segunda viga, folha móvel)
    pub b: Option<PontaRef>,
    /// troca o lado da dobradiça
    pub inverter: bool,
    /// nervuras da placa de base
    pub nervuras: bool,
    pub sem_alma: bool,
    pub sem_mesas: bool,
    /// tamanho do parafuso ou do chumbador ("M16")
    pub parafuso: String,
    pub espessura: String,
    /// largura e altura da placa
    pub largura: String,
    pub altura: String,
    /// parafusos na vertical (por coluna) e colunas por lado
    pub linhas: String,
    pub colunas: String,
    /// distância do centro do furo à borda e entre furos
    pub borda: String,
    pub passo: String,
    /// perna do filete
    pub perna: String,
    /// comprimento do chumbador dentro do concreto
    pub embutimento: String,
    /// dobradiça: distância do início do membro fixo até o meio da dobradiça
    pub posicao: String,
    /// dobradiça: modelo do catálogo
    pub modelo: String,
    /// esforços de cálculo (kN e kN·m)
    pub n: String,
    pub v: String,
    pub m: String,
    /// clique no 3D ainda por resolver pelo painel (não é gravado)
    #[serde(skip)]
    pub clique: Option<[f64; 3]>,
    /// o próximo clique escolhe o segundo membro
    #[serde(skip)]
    pub escolher_b: bool,
}

impl Ligacao {
    pub fn nova(tipo: TipoLigacao, a: PontaRef, b: Option<PontaRef>) -> Self {
        Ligacao { tipo, a, b, ..Default::default() }
    }

    pub(crate) fn walk(&mut self, ids: &mut dyn FnMut(&mut Id), exprs: &mut dyn FnMut(&mut String)) {
        ids(&mut self.a.membro);
        if let Some(b) = &mut self.b {
            ids(&mut b.membro);
        }
        for e in [&mut self.espessura, &mut self.largura, &mut self.altura, &mut self.linhas, &mut self.colunas, &mut self.borda, &mut self.passo, &mut self.perna, &mut self.embutimento, &mut self.posicao, &mut self.n, &mut self.v, &mut self.m] {
            exprs(e)
        }
    }
}
