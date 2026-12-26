// SPDX-License-Identifier: LGPL-2.1-or-later
//! Nome e cor das faces que um padrão ou um espelho cria.
//!
//! O padrão copia a forma da ferramenta e a une (ou corta) no corpo. O dono das faces novas é o
//! padrão, e até aqui elas ficavam sem papel: não dava para citá-las numa restrição de montagem nem
//! saber de qual comando veio cada uma, e a cor do comando original se perdia na cópia.
//!
//! O papel de uma face copiada guarda a posição da cópia e a face de origem. A posição é a do padrão
//! (i, j), não a ordem: pular uma instância ou aumentar a quantidade não troca o nome das outras.
//! Face que já não tinha papel na origem continua sem: um nome inventado escolheria a face errada.

use crate::refs::{nome_papel, Tradutor};
use fenkra_core::{Appearance, Document, FeatureKind, Id};
use std::collections::HashMap;

/// Primeiro papel das faces copiadas. Os 30 bits de baixo são: 11 da cópia e 19 da face de origem.
pub const PAPEL_COPIA: i32 = 1 << 30;

const BITS_FACE: i32 = 19;
/// Ligado: os outros 18 bits são o comando de origem na lista (2), a etapa dele (2) e o papel (14).
/// Desligado: são um resumo de (dono, etapa, papel), para o que não cabe por extenso.
const POR_EXTENSO: i32 = 1 << 18;
const MASCARA: i32 = POR_EXTENSO - 1;
/// Etapas de um mesmo comando que o papel distingue por extenso (o estampo soma e depois corta).
const ETAPAS: usize = 4;

/// Número da cópia pela posição (i, j) no padrão. `None` acima do que cabe no papel.
pub(crate) fn numero((i, j): (u32, u32)) -> Option<i32> {
    if j == 0 {
        return (i < 1024).then_some(i as i32);
    }
    // duas direções: numeração por diagonais, que não depende da quantidade de nenhuma delas
    let s = u64::from(i) + u64::from(j);
    let n = s * (s + 1) / 2 + u64::from(j);
    (n < 1024).then_some(1024 + n as i32)
}

fn resumo(dono: Id, etapa: usize, papel: i32) -> i32 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in dono.0.to_le_bytes().into_iter().chain((etapa as u32).to_le_bytes()).chain(papel.to_le_bytes()) {
        h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    ((h ^ (h >> 18) ^ (h >> 36)) & MASCARA as u64) as i32
}

/// Papel, no padrão, da face que copia a face de papel `papel` do comando `dono`. `fonte` é a posição
/// dele na lista do padrão (`None` quando a cópia é do corpo inteiro). -1 = sem papel.
pub(crate) fn papel(copia: Option<i32>, fonte: Option<usize>, etapa: usize, dono: Id, papel: i32) -> i32 {
    let Some(n) = copia.filter(|_| papel >= 0) else { return -1 };
    let face = match fonte {
        Some(f) if f < 4 && etapa < ETAPAS && papel < (1 << 14) => POR_EXTENSO | ((f as i32) << 16) | ((etapa as i32) << 14) | papel,
        _ => resumo(dono, etapa, papel),
    };
    PAPEL_COPIA | (n << BITS_FACE) | face
}

/// Face de origem lida do papel.
enum Origem {
    PorExtenso { fonte: usize, papel: i32 },
    Resumo(i32),
}

fn ler(papel: i32) -> Option<(i32, Origem)> {
    if papel < PAPEL_COPIA {
        return None;
    }
    let r = papel - PAPEL_COPIA;
    let face = r & ((1 << BITS_FACE) - 1);
    let origem = if face & POR_EXTENSO != 0 {
        Origem::PorExtenso { fonte: ((face >> 16) & 3) as usize, papel: face & ((1 << 14) - 1) }
    } else {
        Origem::Resumo(face & MASCARA)
    };
    Some((r >> BITS_FACE, origem))
}

/// "cópia 2, tampa final"; sem o papel por extenso, "cópia 2, face copiada".
pub(crate) fn nome(papel: i32, tr: Tradutor) -> Option<String> {
    let (n, o) = ler(papel)?;
    let parte = match o {
        Origem::PorExtenso { papel, .. } => nome_papel(papel, tr),
        Origem::Resumo(_) => tr("face copiada"),
    };
    // duas direções: o número sai da diagonal, então a mensagem não finge uma ordem
    Some(if n < 1024 { format!("{} {}, {parte}", tr("cópia"), n + 1) } else { format!("{}, {parte}", tr("cópia")) })
}

/// Aparência que cada face copiada herda do comando original. `donos` e `papeis` são os das faces do
/// corpo. Vazio quando não há o que herdar: nenhum padrão sem cor própria, ou nenhum comando colorido.
/// A cor do próprio padrão, quando ele tem uma, vence e não passa por aqui.
pub fn aparencias(doc: &Document, donos: &[Id], papeis: &[i32]) -> Vec<Option<Appearance>> {
    let ha_copia = doc.features.iter().any(|f| f.appearance.is_none() && fontes(&f.kind).is_some());
    if !ha_copia || doc.features.iter().all(|f| f.appearance.is_none()) {
        return vec![];
    }
    let mut resumos: HashMap<i32, (Id, i32)> = HashMap::new();
    for (d, p) in donos.iter().zip(papeis).filter(|(_, p)| **p >= 0) {
        for etapa in 0..ETAPAS {
            resumos.entry(resumo(*d, etapa, *p)).or_insert((*d, *p));
        }
    }
    let da_copia = |dono: &Id, papel: i32| -> Option<Appearance> {
        let f = doc.feature(*dono)?;
        (f.appearance.is_none() && fontes(&f.kind).is_some()).then(|| herdada(doc, *dono, papel, &resumos, 0)).flatten()
    };
    donos.iter().enumerate().map(|(i, d)| da_copia(d, papeis.get(i).copied().unwrap_or(-1))).collect()
}

fn fontes(k: &FeatureKind) -> Option<&[Id]> {
    match k {
        FeatureKind::Pattern(p) => Some(&p.sources),
        FeatureKind::Mirror(m) => Some(&m.sources),
        _ => None,
    }
}

/// Segue a cópia até um comando com cor (um padrão pode copiar outro padrão).
fn herdada(doc: &Document, dono: Id, papel: i32, resumos: &HashMap<i32, (Id, i32)>, fundo: u32) -> Option<Appearance> {
    let f = doc.feature(dono)?;
    if f.appearance.is_some() || fundo > 8 {
        return f.appearance;
    }
    let lista = fontes(&f.kind)?;
    let (de, papel) = match (ler(papel).map(|x| x.1), lista) {
        (Some(Origem::PorExtenso { fonte, papel }), _) => (*lista.get(fonte)?, papel),
        (Some(Origem::Resumo(r)), _) if resumos.contains_key(&r) => resumos[&r],
        // sem papel, só um comando copiado: é dele
        (_, [um]) => (*um, -1),
        _ => return None,
    };
    herdada(doc, de, papel, resumos, fundo + 1)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn papel_da_copia_guarda_a_posicao_e_a_face() {
        let id = |s: &str| s.to_string();
        let p = papel(numero((2, 0)), Some(1), 0, Id(7), 1);
        assert_eq!(nome(p, &id).as_deref(), Some("cópia 3, tampa final"));
        assert!(matches!(ler(p), Some((2, Origem::PorExtenso { fonte: 1, papel: 1 }))));
        // cópia do corpo inteiro e cópia de cópia: resumo, diferente por dono e por papel
        let a = papel(Some(0), None, 0, Id(7), 1);
        let b = papel(Some(0), None, 0, Id(8), 1);
        assert!(a >= PAPEL_COPIA && a != b && a != papel(Some(0), None, 0, Id(7), 0));
        assert!(papel(Some(1), Some(0), 0, Id(9), p) >= PAPEL_COPIA);
        // o que não tinha papel continua sem
        assert_eq!(papel(Some(0), Some(0), 0, Id(7), -1), -1);
        assert_eq!(ler(fenkra_core::PAPEL_SUPERFICIE + 3).map(|x| x.0), None);
    }

    #[test]
    fn numero_nao_depende_da_quantidade_e_nao_repete() {
        let mut v: Vec<i32> = (0..20).flat_map(|i| (0..20).filter_map(move |j| numero((i, j)))).collect();
        assert_eq!(v.len(), 400);
        v.sort_unstable();
        v.dedup();
        assert_eq!(v.len(), 400);
        assert_eq!(numero((5000, 0)), None);
    }
}
