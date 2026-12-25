// SPDX-License-Identifier: LGPL-2.1-or-later
//! B578: o domínio do sketch visto pelo documento.
//!
//! Um comando guarda o id do domínio no mesmo campo em que guardaria o do sketch. Aqui fica a ponte:
//! quem é o dono, quem depende dele e o que acontece com ele ao apagar, renomear ou duplicar.

use crate::sketch_dominio::Dominio;
use crate::{Document, FeatureKind, Id, SketchData};

impl Document {
    /// Geometria do sketch `id`.
    pub fn dados_do_sketch(&self, id: Id) -> Option<&SketchData> {
        match self.feature(id).map(|f| &f.kind) {
            Some(FeatureKind::Sketch(s)) => Some(&s.data),
            _ => None,
        }
    }
    pub fn dados_do_sketch_mut(&mut self, id: Id) -> Option<&mut SketchData> {
        match self.feature_mut(id).map(|f| &mut f.kind) {
            Some(FeatureKind::Sketch(s)) => Some(&mut s.data),
            _ => None,
        }
    }

    /// Domínio e o sketch que o tem.
    pub fn dominio(&self, id: Id) -> Option<(Id, &Dominio)> {
        self.features.iter().find_map(|f| match &f.kind {
            FeatureKind::Sketch(s) => Some((f.id, s.data.dominio(id)?)),
            _ => None,
        })
    }

    /// Sketch dono quando `id` é um domínio; o próprio `id` nos outros casos.
    pub fn sketch_dono(&self, id: Id) -> Id {
        self.dominio(id).map_or(id, |(s, _)| s)
    }

    /// Como [`Self::refs_of`], e o sketch dono de cada domínio citado também conta: o comando depende
    /// dos dois.
    pub fn refs_com_donos(&self, kind: &FeatureKind) -> Vec<Id> {
        let mut v = Self::refs_of(kind);
        for x in v.clone() {
            // só procura o dono do que não é comando nem referência
            if self.feature(x).is_none() && self.reference(x).is_none() {
                if let Some((s, _)) = self.dominio(x) {
                    if !v.contains(&s) {
                        v.push(s);
                    }
                }
            }
        }
        v
    }

    /// Sketch que tem o domínio, a curva ou a restrição `id`.
    pub fn sketch_do_item(&self, id: Id) -> Option<Id> {
        self.features.iter().find_map(|f| match &f.kind {
            FeatureKind::Sketch(s) => (s.data.dominio(id).is_some() || s.data.curve(id).is_some() || s.data.constraints.iter().any(|c| c.id == id)).then_some(f.id),
            _ => None,
        })
    }

    /// Curva (ou domínio) de um sketch com o nome dela: "Sketch.1 · Linha.2".
    pub fn nome_no_sketch(&self, sketch: Id, item: Id) -> String {
        let n = self.dados_do_sketch(sketch).map_or(String::new(), |s| s.dominio(item).map_or_else(|| s.nome_curva(item), |d| d.nome.clone()));
        if n.is_empty() {
            format!("{} · ⚠ #{}", self.name_of(sketch), item.0)
        } else {
            format!("{} · {n}", self.name_of(sketch))
        }
    }

    /// Agrupa curvas do sketch num domínio novo.
    pub fn add_dominio(&mut self, sketch: Id, curvas: &[Id]) -> Option<Id> {
        let id = self.alloc();
        self.dados_do_sketch_mut(sketch)?.add_dominio(&mut || id, curvas)
    }

    /// Mostra ou esconde o domínio no 3D. Devolve se ele existe.
    pub fn dominio_visivel(&mut self, id: Id, visivel: bool) -> bool {
        let Some((s, _)) = self.dominio(id) else { return false };
        if let Some(d) = self.dados_do_sketch_mut(s).and_then(|s| s.dominio_mut(id)) {
            d.oculto = !visivel;
        }
        true
    }

    /// Curva que não se desenha com o sketch fechado: está só em domínios ocultos.
    pub fn curva_em_dominio_oculto(&self, sketch: Id, curva: Id) -> bool {
        self.dados_do_sketch(sketch).is_some_and(|s| {
            let mut dela = s.dominios.iter().filter(|d| d.curvas.contains(&curva)).peekable();
            dela.peek().is_some() && dela.all(|d| d.oculto)
        })
    }

    /// Ids novos para os domínios de um sketch duplicado: dois sketches não podem responder pelo mesmo.
    pub(crate) fn renova_dominios(&mut self, sketch: Id) {
        let n = self.dados_do_sketch(sketch).map_or(0, |s| s.dominios.len());
        let novos: Vec<Id> = (0..n).map(|_| self.alloc()).collect();
        if let Some(s) = self.dados_do_sketch_mut(sketch) {
            for (d, id) in s.dominios.iter_mut().zip(novos) {
                d.id = id;
            }
        }
    }

    /// Grava nos sketches as cópias dos padrões com a quantidade de agora. O recompute faz a mesma conta
    /// sem gravar; aqui as cópias novas ganham ids definitivos, que comandos e cotas podem citar.
    pub fn sincronizar_padroes(&mut self, vars: &std::collections::HashMap<String, f64>) -> bool {
        let com: Vec<Id> = self.features.iter().filter(|f| matches!(&f.kind, FeatureKind::Sketch(s) if !s.data.padroes.is_empty())).map(|f| f.id).collect();
        let mut mudou = false;
        for id in com {
            let Some(mut d) = self.dados_do_sketch(id).cloned() else { continue };
            // erro de quantidade aparece no recompute, com o nome do sketch
            if d.sincronizar_padroes(&mut || self.alloc(), vars).unwrap_or(false) {
                if let Some(s) = self.dados_do_sketch_mut(id) {
                    *s = d;
                }
                mudou = true;
            }
        }
        mudou
    }
}
