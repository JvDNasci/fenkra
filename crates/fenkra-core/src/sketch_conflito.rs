// SPDX-License-Identifier: LGPL-2.1-or-later
//! B617: qual restrição sobra quando uma nova não cabe.
//!
//! Uma restrição sobra quando a linha dela no Jacobiano é combinação das linhas das outras: o que ela
//! diz já está dito. As que entram nessa combinação são as candidatas a sair no lugar da nova, e só elas.
//! O status do solver aponta quem falhou, que é outra coisa: a falha se espalha por vizinhas que nada
//! têm com o conflito. Por isso a conta é feita no estado de antes da restrição nova, em que as outras
//! se cumprem, e cada candidata é confirmada tirando-a e resolvendo de novo.

use crate::sketch::{rref, Eq, SketchData};
use crate::Id;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

type Vars = HashMap<String, f64>;

/// Quantas candidatas o cartão chega a mostrar; mais que isso não ajuda a escolher.
const MAX: usize = 6;
/// Confirmar pede uma solução por candidata: em sketch grande, para no prazo.
const PRAZO: Duration = Duration::from_millis(400);

impl SketchData {
    /// A restrição `nova` sobra ou conflita com o que já existe?
    pub fn nao_cabe(&self, nova: Id, vars: &Vars) -> bool {
        let mut sem = self.clone();
        sem.constraints.retain(|c| c.id != nova);
        let antes = sem.solve(vars, &[]);
        let depois = self.clone().solve(vars, &[]);
        (antes.converged && !depois.converged) || depois.redundant > antes.redundant
    }

    /// Restrições que podem sair no lugar de `nova`: sem qualquer uma delas, a nova cabe. Vazio quando
    /// não há conflito, ou quando nenhuma troca simples resolve.
    pub fn quem_sobra(&self, nova: Id, vars: &Vars) -> Vec<Id> {
        let limite = Instant::now() + PRAZO;
        let mut base = self.clone();
        base.constraints.retain(|c| c.id != nova);
        let antes = base.solve(vars, &[]);
        if !self.nao_cabe(nova, vars) {
            return vec![];
        }
        let candidatas = self.na_mesma_conta(&base, nova, vars).unwrap_or_default();
        let falharam: Vec<Id> = self.clone().solve(vars, &[]).failing;
        let mut out = vec![];
        // primeiro as da combinação; valor impossível (triângulo que não fecha) só aparece nas que falham
        for c in candidatas.iter().chain(falharam.iter().filter(|c| !candidatas.contains(c))).copied() {
            if c == nova || !self.constraints.iter().any(|k| k.id == c) {
                continue;
            }
            if out.len() >= MAX || Instant::now() >= limite {
                break;
            }
            let mut g = self.clone();
            g.constraints.retain(|k| k.id != c);
            let r = g.solve(vars, &[]);
            if r.converged && r.redundant <= antes.redundant {
                out.push(c);
            }
        }
        out
    }

    /// Restrições cujas linhas, somadas, dão a da nova. `base` é o sketch resolvido sem ela.
    fn na_mesma_conta(&self, base: &SketchData, nova: Id, vars: &Vars) -> Option<Vec<Id>> {
        let mut com = base.clone();
        com.constraints.push(self.constraints.iter().find(|c| c.id == nova)?.clone());
        let vals = com.values(vars, &mut vec![]);
        let der = com.derivados(vars, &mut vec![]);
        let mut fixed: HashSet<Id> = com.fixed_ids();
        fixed.retain(|p| !der.pontos.contains_key(p));
        let (mut sys, x) = com.monta(&vals, &fixed, der);
        // a nova por último: a coluna dela sai escrita nas outras
        sys.eqs.sort_by_key(|(id, _)| *id == nova);
        let mut dono: Vec<(Id, bool)> = vec![];
        for (id, e) in &sys.eqs {
            let mut r = vec![];
            sys.residual(&x, e, &mut r);
            dono.extend(r.iter().map(|_| (*id, matches!(e, Eq::K(..)))));
        }
        let m = dono.len();
        let j = sys.jacobian(&x, m, None)?;
        let t: Vec<Vec<f64>> = (0..x.len()).map(|c| (0..m).map(|r| j[r][c]).collect()).collect();
        let (piv, red) = rref(t, m, 1e-7);
        let mut out = vec![];
        for f in (0..m).filter(|f| dono[*f].0 == nova && !piv.contains(f)) {
            for (row, &pc) in piv.iter().enumerate() {
                let (id, e_restricao) = dono[pc];
                if e_restricao && id != nova && red[row][f].abs() > 1e-7 && !out.contains(&id) {
                    out.push(id);
                }
            }
        }
        // a mais recente primeiro: é a que a pessoa acabou de pôr e melhor reconhece
        out.sort_by_key(|id| std::cmp::Reverse(id.0));
        Some(out)
    }
}

#[cfg(test)]
#[path = "sketch_conflito_testes.rs"]
mod testes;
