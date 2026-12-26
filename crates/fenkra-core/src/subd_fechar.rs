// SPDX-License-Identifier: LGPL-2.1-or-later
//! Fechar bordas da gaiola (B521): cada contorno aberto ganha uma face, e a forma passa a ser sólida.

use crate::subd::Gaiola;
use std::collections::{BTreeMap, HashSet};

impl Gaiola {
    /// Contornos abertos, cada um no sentido da face que o fecha.
    pub fn contornos_abertos(&self) -> Result<Vec<Vec<u32>>, String> {
        let lados: Vec<(u32, u32)> = self.faces.iter().flat_map(|f| (0..f.nos.len()).map(|k| (f.nos[k], f.nos[(k + 1) % f.nos.len()]))).collect();
        let todos: HashSet<(u32, u32)> = lados.iter().copied().collect();
        // a face que fecha percorre a borda ao contrário da vizinha
        let mut prox: BTreeMap<u32, u32> = BTreeMap::new();
        for (a, b) in lados.iter().filter(|(a, b)| !todos.contains(&(*b, *a))) {
            if prox.insert(*b, *a).is_some() {
                return Err("duas bordas se encontram no mesmo nó: separe-as antes de fechar".into());
            }
        }
        let mut out = vec![];
        while let Some((&ini, _)) = prox.iter().next() {
            let (mut laco, mut v) = (vec![], ini);
            while let Some(p) = prox.remove(&v) {
                laco.push(v);
                v = p;
            }
            out.push(laco);
        }
        Ok(out)
    }

    /// Põe uma face em cada contorno aberto. Devolve as faces novas. Com simetria, o contorno que está
    /// todo no plano já é fechado pelo reflexo; o que só encosta nele não tem face que sirva aos dois lados.
    pub fn fechar_bordas(&mut self) -> Result<Vec<u32>, String> {
        let mut fechar = vec![];
        for c in self.contornos_abertos()? {
            let no_plano = if self.simetria.is_some() { c.iter().filter(|n| self.no_preso_ao_plano(**n).is_some()).count() } else { 0 };
            if no_plano == c.len() {
                continue;
            }
            if no_plano > 0 {
                return Err("a borda cruza o plano de simetria: desligue a Simetria e feche a forma inteira".into());
            }
            if c.len() < 3 {
                return Err("a borda tem menos de três nós".into());
            }
            fechar.push(c);
        }
        if fechar.is_empty() {
            return Err("a gaiola não tem borda aberta".into());
        }
        Ok(fechar.into_iter().map(|c| self.nova_face(c)).collect())
    }
}

#[cfg(test)]
mod testes {
    use crate::subd::Gaiola;

    #[test]
    fn tubo_sem_tampas_fecha_nas_duas_pontas() {
        // caixa 2 × 2 × 2 sem as 4 faces de cima e as 4 de baixo: dois contornos de 8 nós
        let mut g = Gaiola::caixa([0.; 3], [10.; 3], [2, 2, 2]);
        let topo: Vec<u32> = g.faces.iter().filter(|f| f.nos.iter().all(|n| g.pos(*n).unwrap()[2].abs() > 4.9)).map(|f| f.id).collect();
        assert_eq!(topo.len(), 8);
        g.faces.retain(|f| !topo.contains(&f.id));
        g.limpar();
        assert!(g.tem_borda());
        let novas = g.fechar_bordas().unwrap();
        assert_eq!(novas.len(), 2);
        assert!(novas.iter().all(|f| g.face(*f).unwrap().nos.len() == 8));
        assert!(!g.tem_borda());
        // orientação certa: a topologia recusa aresta repetida no mesmo sentido
        g.topologia().unwrap();
        // a face de cima aponta para cima
        let cima = novas.iter().find(|f| g.pos(g.face(**f).unwrap().nos[0]).unwrap()[2] > 0.).unwrap();
        assert!(g.normal_face(*cima).unwrap()[2] > 0.9);
        assert!(g.fechar_bordas().is_err(), "não sobra borda");
    }
}
