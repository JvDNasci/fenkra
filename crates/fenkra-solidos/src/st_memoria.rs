// SPDX-License-Identifier: LGPL-2.1-or-later
//! Estrutura sem recalcular a peça (B631): os sólidos dos membros e os cordões que cada comando
//! produziu ficam no `Cache` do cálculo e semeiam a memória de `lembrar_estrutura`.
//!
//! Antes, cada consulta (`weld_beads`, `structural_members`, o estado dos comandos) refazia a peça
//! inteira. Aqui, com o cache registrando, não refaz nenhuma; sem registro, refaz uma só.

use crate::st_solda::{CordaoCalculado, WELD_LOG};
use crate::{final_shape_com_avisos, lembrar_estrutura, Cache, Lembranca, MemberSolid, MemoriaDaEstrutura, Status, StructItem, DOCS_LEMBRADOS, LEMBRANCA, MEMBER_LOG};
use fenkra_core::{Document, Feature, FeatureKind, Id};

/// O que um comando pôs na estrutura.
#[derive(Clone, Default)]
pub(crate) struct Produzido {
    pub membros: Vec<MemberSolid>,
    pub cordoes: Vec<CordaoCalculado>,
}

/// Junta o que um comando produziu: o trecho que volta (furado por uma ligação) substitui o anterior.
fn juntar(lista: &mut Vec<MemberSolid>, novos: &[MemberSolid]) {
    for m in novos {
        let antigo = (m.kind == StructItem::Member).then(|| lista.iter_mut().find(|x| x.kind == m.kind && x.feature == m.feature && x.index == m.index)).flatten();
        match antigo {
            Some(x) => *x = m.clone(),
            None => lista.push(m.clone()),
        }
    }
}

/// Coleta aberta em volta de um comando.
pub(crate) struct Captura {
    membros_antes: Option<Vec<MemberSolid>>,
    cordoes_antes: Option<Vec<CordaoCalculado>>,
    /// volume de cada item posto de antemão, para saber o que o comando mudou
    prefixo: Vec<i64>,
}

/// Abre a coleta do comando `f`. A ligação fura trechos de comandos anteriores, então eles entram
/// na coleta antes (`anteriores`).
pub(crate) fn abrir(f: &Feature, anteriores: impl FnOnce() -> Vec<Produzido>) -> Captura {
    let mut lista = vec![];
    if matches!(f.kind, FeatureKind::StructLigacao(_)) {
        anteriores().iter().for_each(|p| juntar(&mut lista, &p.membros));
    }
    let prefixo = lista.iter().map(|m: &MemberSolid| m.signature.volume).collect();
    Captura {
        membros_antes: MEMBER_LOG.with(|l| l.borrow_mut().replace(lista)),
        cordoes_antes: WELD_LOG.with(|l| l.borrow_mut().replace(vec![])),
        prefixo,
    }
}

/// Fecha a coleta e devolve só o que é do comando: o que ele criou e o que ele mudou.
pub(crate) fn fechar(c: Captura) -> Produzido {
    let lista = MEMBER_LOG.with(|l| std::mem::replace(&mut *l.borrow_mut(), c.membros_antes)).unwrap_or_default();
    let cordoes = WELD_LOG.with(|l| std::mem::replace(&mut *l.borrow_mut(), c.cordoes_antes)).unwrap_or_default();
    let membros = lista.into_iter().enumerate().filter(|(i, m)| c.prefixo.get(*i).is_none_or(|v| *v != m.signature.volume)).map(|x| x.1).collect();
    Produzido { membros, cordoes }
}

/// Guarda na memória aberta as três respostas de um documento.
fn lembrar(doc: &Document, membros: Vec<MemberSolid>, cordoes: Vec<CordaoCalculado>, avisos: Vec<(Id, String)>) {
    LEMBRANCA.with(|l| {
        if let Some(l) = l.borrow_mut().as_mut() {
            let l: &mut Lembranca = l;
            if l.avisos.len() == DOCS_LEMBRADOS {
                l.avisos.remove(0);
            }
            l.membros.retain(|x| &x.0 != doc);
            l.cordoes.retain(|x| &x.0 != doc);
            l.avisos.retain(|x| &x.0 != doc);
            l.membros.push((doc.clone(), membros));
            l.cordoes.push((doc.clone(), cordoes));
            l.avisos.push((doc.clone(), avisos));
        }
    });
}

/// Os erros e avisos dos comandos de `doc`, com os membros e cordões guardados na memória aberta.
/// Se ainda não há nada guardado, um único cálculo da peça preenche as três coisas.
pub(crate) fn aquecer_estrutura(doc: &Document) -> Vec<(Id, String)> {
    if let Some(a) = LEMBRANCA.with(|l| l.borrow().as_ref().and_then(|l| l.avisos.iter().find(|x| &x.0 == doc).map(|x| x.1.clone()))) {
        return a;
    }
    let antes_m = MEMBER_LOG.with(|l| l.borrow_mut().replace(vec![]));
    let antes_w = WELD_LOG.with(|l| l.borrow_mut().replace(vec![]));
    let avisos = final_shape_com_avisos(doc).1;
    let membros = MEMBER_LOG.with(|l| std::mem::replace(&mut *l.borrow_mut(), antes_m)).unwrap_or_default();
    let cordoes = WELD_LOG.with(|l| std::mem::replace(&mut *l.borrow_mut(), antes_w)).unwrap_or_default();
    lembrar(doc, membros, cordoes, avisos.clone());
    avisos
}

impl Cache {
    /// Abre a memória da estrutura já preenchida com o que este cache calculou para `doc`. `doc` pode
    /// diferir do calculado só em dados que não mudam a geometria (caso do pórtico). Se algum comando
    /// ativo não está registrado, devolve a memória vazia: quem consultar calcula como antes.
    pub fn semear_estrutura(&self, doc: &Document) -> MemoriaDaEstrutura {
        let memoria = lembrar_estrutura();
        let (mut membros, mut cordoes, mut avisos) = (vec![], vec![], vec![]);
        for (_, f) in doc.active_features() {
            let Some((p, status)) = self.feats.get(&f.id).and_then(|e| Some((e.estrutura.as_ref()?, &e.status))) else { return memoria };
            juntar(&mut membros, &p.membros);
            cordoes.extend(p.cordoes.iter().cloned());
            if matches!(status, Status::Error(_) | Status::Warning(_)) {
                avisos.extend(status.message().map(|m| (f.id, m.to_string())));
            }
        }
        lembrar(doc, membros, cordoes, avisos);
        memoria
    }

    /// Caixa envolvente da ferramenta de um corte já calculado; `None` quando o comando não deixa.
    pub fn caixa_da_ferramenta(&self, id: Id) -> Option<([f64; 3], [f64; 3])> {
        self.feats.get(&id)?.tool.as_ref()?.0.bbox()
    }
}
