// SPDX-License-Identifier: LGPL-2.1-or-later
//! Verificador: o que impede de calcular e o que só merece aviso.

use crate::medidas::Medidas;
use crate::{Carga, Modelo};

/// Impede o cálculo.
#[derive(Clone, Debug, PartialEq)]
pub enum Problema {
    SemFixacao,
    SemCarga,
    SemE,
    PoissonInvalido,
    SemEscoamento,
    SemDensidade,
    /// condição (pelo nome) com a face que não existe mais
    FacePerdida(String),
    /// condição sem nenhuma face
    SemFaces(String),
    /// a carga caiu toda em faces fixas: não chega à peça
    CargaSoNaFixa,
    CargaNula,
}

/// Deixa calcular, mas aparece junto do resultado.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aviso {
    /// menos de dois elementos na espessura: a tensão pode estar longe
    Grosseira { espessura: f64, elemento: f64 },
    /// vão mais estreito que o elemento: as duas paredes podem ficar coladas
    VaoEstreito { vao: f64, elemento: f64 },
    /// elemento maior que o menor raio de furo ou canto por dentro: o pico sai abaixo do real
    RaioPequeno { raio: f64, elemento: f64 },
    /// canto vivo por dentro: a tensão ali cresce sem parar ao refinar, e nenhum tamanho a acerta
    CantoVivo,
}

impl Aviso {
    /// O pico de tensão mostrado pode ser menor que o real: o fator de segurança também não é confiável.
    pub fn pico_incerto(&self) -> bool {
        matches!(self, Aviso::RaioPequeno { .. } | Aviso::CantoVivo)
    }
    /// Elemento sugerido: metade do raio, que na placa com furo da validação deu erro abaixo de 5 %.
    pub fn sugerido(&self) -> Option<f64> {
        if let Aviso::RaioPequeno { raio, .. } = self { Some(raio / 2.) } else { None }
    }
}

pub fn verificar(m: &Modelo) -> Vec<Problema> {
    let mut v = vec![];
    if m.material.e.is_none_or(|e| e <= 0.) {
        v.push(Problema::SemE);
    }
    if !(0.0..0.495).contains(&m.material.nu) {
        v.push(Problema::PoissonInvalido);
    }
    if m.material.escoamento.is_none_or(|e| e <= 0.) {
        v.push(Problema::SemEscoamento);
    }
    if m.fixas.is_empty() {
        v.push(Problema::SemFixacao);
    }
    if m.cargas.is_empty() {
        v.push(Problema::SemCarga);
        return v;
    }
    let nula = |c: &Carga| match c {
        Carga::Forca { vetor, .. } => vetor.iter().all(|x| *x == 0.),
        Carga::Pressao { valor, .. } => *valor == 0.,
        Carga::Volume { aceleracao } => aceleracao.iter().all(|x| *x == 0.),
    };
    if m.cargas.iter().all(nula) {
        v.push(Problema::CargaNula);
    }
    if m.cargas.iter().any(|c| matches!(c, Carga::Volume { .. })) && m.material.densidade <= 0. {
        v.push(Problema::SemDensidade);
    }
    let so_na_fixa = |c: &Carga| match c {
        Carga::Forca { faces, .. } | Carga::Pressao { faces, .. } => faces.iter().all(|f| m.fixas.contains(f)),
        Carga::Volume { .. } => false,
    };
    if !m.fixas.is_empty() && m.cargas.iter().all(so_na_fixa) {
        v.push(Problema::CargaSoNaFixa);
    }
    v
}

pub fn avisos(d: &Medidas, elemento: f64) -> Vec<Aviso> {
    let mut v = vec![];
    if elemento > d.espessura * 0.55 {
        v.push(Aviso::Grosseira { espessura: d.espessura, elemento });
    }
    if let Some(vao) = d.vao.filter(|x| elemento > *x) {
        v.push(Aviso::VaoEstreito { vao, elemento });
    }
    if let Some(raio) = d.raio_concavo.filter(|r| elemento > *r) {
        v.push(Aviso::RaioPequeno { raio, elemento });
    }
    if d.canto_vivo {
        v.push(Aviso::CantoVivo);
    }
    v
}
