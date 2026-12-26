// SPDX-License-Identifier: LGPL-2.1-or-later
//! Instruções de montagem (B124, etapa 1): passos escritos pela pessoa, com as peças de cada um.
//!
//! O passo guarda só o que a pessoa decidiu: quais componentes entram, de que ponto olhar, que explosão
//! mostrar e o texto. O resto é calculado na hora: a lista de peças do passo (com os números de item da
//! lista de peças), o quanto cada peça aparece afastada (a última fase de [`Explosao::fases`]) e os
//! avisos de peça esquecida, repetida ou que saiu da montagem.
//!
//! O componente é citado pelo id do nó, que nunca é reaproveitado. O nome fica guardado junto só para
//! dizer qual peça sumiu.

use crate::bom::{bom, key_of, BomLevel, BomRow};
use crate::display::{Cam, DisplayState, Explosao, LinhaExplosao};
use crate::load::full_path;
use crate::{Assembly, Node, NodeKind, V3};
use fenkra_core::Id;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Uma peça citada num passo.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct PecaPasso {
    pub comp: Id,
    /// nome na última vez em que a peça existia
    #[serde(default)]
    pub nome: String,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct PassoInstrucao {
    pub nome: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub texto: String,
    #[serde(default)]
    pub pecas: Vec<PecaPasso>,
    /// de onde olhar; sem câmera, a página escolhe uma isométrica que enquadra tudo
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<Cam>,
    /// nome da explosão que mostra de onde as peças vêm
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explosao: Option<String>,
    /// por onde as peças saem, para a conferência do caminho (B168)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percurso: Option<crate::sequencia::Percurso>,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Instrucoes {
    /// vazio usa o nome da montagem
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub titulo: String,
    #[serde(default)]
    pub passos: Vec<PassoInstrucao>,
}

impl Instrucoes {
    pub fn vazia(&self) -> bool {
        self.titulo.is_empty() && self.passos.is_empty()
    }

    /// Guarda o nome atual das peças citadas, para o aviso continuar claro depois que uma sair.
    pub(crate) fn lembrar_nomes(&mut self, nos: &[Node]) {
        for p in self.passos.iter_mut().flat_map(|p| p.pecas.iter_mut()) {
            if let Some(n) = nos.iter().find(|n| n.id == p.comp) {
                p.nome.clone_from(&n.name);
            }
        }
    }
}

/// O que não fecha nas instruções. Os passos vêm pela posição na lista.
#[derive(Clone, PartialEq, Debug)]
pub enum AvisoInstrucao {
    /// componentes que não estão em nenhum passo
    ForaDosPassos(Vec<Id>),
    /// o passo cita uma peça que não está mais na montagem
    Sumiu { passo: usize, nome: String },
    /// a mesma peça entra duas vezes
    Repetida { comp: Id, passos: (usize, usize) },
    SemPecas { passo: usize },
    ExplosaoInexistente { passo: usize, nome: String },
}

impl Assembly {
    /// Componentes que se montam: tudo menos grupos de organização e a peça esqueleto.
    pub fn componentes_montaveis(&self) -> Vec<Id> {
        self.nodes.iter().filter(|n| !matches!(n.kind, NodeKind::Group) && self.esqueleto != Some(n.id)).map(|n| n.id).collect()
    }

    /// Põe componentes num passo. Grupo entra pelos componentes dentro dele. Quem já está em outro passo
    /// passa para este: uma peça se monta uma vez só.
    pub fn por_no_passo(&mut self, passo: usize, ids: &[Id]) {
        let montaveis = self.componentes_montaveis();
        let dentro_de = |mut id: Id, alvo: Id| {
            // sobe pelos pais; o limite protege de árvore em ciclo num arquivo estragado
            for _ in 0..64 {
                match self.node(id).and_then(|n| n.parent) {
                    Some(p) if p == alvo => return true,
                    Some(p) => id = p,
                    None => return false,
                }
            }
            false
        };
        let grupo = |id: Id| self.node(id).is_some_and(|n| matches!(n.kind, NodeKind::Group));
        let entram: Vec<PecaPasso> = montaveis.iter().filter(|m| ids.iter().any(|i| i == *m || (grupo(*i) && dentro_de(**m, *i)))).map(|m| PecaPasso { comp: *m, nome: self.name_of(*m) }).collect();
        if passo >= self.instrucoes.passos.len() {
            return;
        }
        for p in &mut self.instrucoes.passos {
            p.pecas.retain(|x| !entram.iter().any(|e| e.comp == x.comp));
        }
        self.instrucoes.passos[passo].pecas.extend(entram);
    }

    /// Peças do passo que ainda existem.
    pub fn pecas_vivas(&self, passo: usize) -> Vec<Id> {
        let mut v: Vec<Id> = vec![];
        for p in self.instrucoes.passos.get(passo).into_iter().flat_map(|p| &p.pecas) {
            if self.node(p.comp).is_some() && !v.contains(&p.comp) {
                v.push(p.comp);
            }
        }
        v
    }

    /// Lista de peças do passo: os mesmos itens e números da lista de peças, com a quantidade do passo.
    /// Subconjunto conta como um item, já montado.
    pub fn lista_do_passo(&self, dir: Option<&Path>, passo: usize) -> Vec<BomRow> {
        self.lista_do_passo_de(&bom(self, dir, BomLevel::Topo), dir, passo)
    }

    /// Igual a [`Self::lista_do_passo`], com a lista de peças da montagem já feita (ela lê o disco).
    pub fn lista_do_passo_de(&self, topo: &[BomRow], dir: Option<&Path>, passo: usize) -> Vec<BomRow> {
        let mut qtd: HashMap<String, u32> = HashMap::new();
        for id in self.pecas_vivas(passo) {
            if let Some(k) = self.chave_na_lista(dir, id) {
                *qtd.entry(k).or_default() += 1;
            }
        }
        topo.iter().filter_map(|r| qtd.get(&r.key).map(|n| BomRow { qty: *n, ..r.clone() })).collect()
    }

    /// Chave do componente na lista de peças.
    pub fn chave_na_lista(&self, dir: Option<&Path>, id: Id) -> Option<String> {
        match &self.node(id)?.kind {
            NodeKind::Part { path } => Some(key_of(dir, &full_path(dir, path), self.config_de(id))),
            NodeKind::SubAssembly { path } => Some(key_of(dir, &full_path(dir, path), "")),
            NodeKind::Group => None,
        }
    }

    pub fn conferir_instrucoes(&self) -> Vec<AvisoInstrucao> {
        let mut out = vec![];
        let mut visto: HashMap<Id, usize> = HashMap::new();
        for (i, p) in self.instrucoes.passos.iter().enumerate() {
            if p.pecas.is_empty() {
                out.push(AvisoInstrucao::SemPecas { passo: i });
            }
            for x in &p.pecas {
                if self.node(x.comp).is_none() {
                    out.push(AvisoInstrucao::Sumiu { passo: i, nome: x.nome.clone() });
                } else if let Some(antes) = visto.insert(x.comp, i) {
                    out.push(AvisoInstrucao::Repetida { comp: x.comp, passos: (antes, i) });
                }
            }
            if let Some(n) = p.explosao.as_ref().filter(|n| !self.explosoes.iter().any(|e| &e.nome == *n)) {
                out.push(AvisoInstrucao::ExplosaoInexistente { passo: i, nome: n.clone() });
            }
        }
        let fora: Vec<Id> = self.componentes_montaveis().into_iter().filter(|c| !visto.contains_key(c)).collect();
        if !fora.is_empty() && !self.instrucoes.passos.is_empty() {
            out.insert(0, AvisoInstrucao::ForaDosPassos(fora));
        }
        out
    }

    fn explosao_do_passo(&self, passo: usize) -> Option<&Explosao> {
        let nome = self.instrucoes.passos.get(passo)?.explosao.as_ref()?;
        self.explosoes.iter().find(|e| &e.nome == nome)
    }

    /// Quanto cada peça do passo aparece afastada do lugar. Só as do passo se afastam: o que já foi
    /// montado fica montado.
    pub fn afastamento_do_passo(&self, passo: usize, centros: &HashMap<Id, V3>) -> Vec<(Id, V3)> {
        let vivas = self.pecas_vivas(passo);
        let fim = self.explosao_do_passo(passo).and_then(|e| e.fases(centros).pop());
        fim.map(|f| f.offsets.into_iter().filter(|(c, _)| vivas.contains(c)).collect()).unwrap_or_default()
    }

    /// Caminho de cada peça do passo até o lugar dela.
    pub fn linhas_do_passo(&self, passo: usize, centros: &HashMap<Id, V3>) -> Vec<LinhaExplosao> {
        let vivas = self.pecas_vivas(passo);
        self.explosao_do_passo(passo).filter(|e| e.linhas).map(|e| e.linhas(centros)).unwrap_or_default().into_iter().filter(|l| vivas.contains(&l.comp)).collect()
    }

    /// O que já está montado antes do passo.
    pub fn montadas_antes(&self, passo: usize) -> Vec<Id> {
        let agora = self.pecas_vivas(passo);
        let mut v: Vec<Id> = vec![];
        for id in (0..passo).flat_map(|i| self.pecas_vivas(i)) {
            if !agora.contains(&id) && !v.contains(&id) {
                v.push(id);
            }
        }
        v
    }

    /// Estado de exibição do passo, para ver no 3D: o que vem depois fica oculto.
    pub fn estado_do_passo(&self, passo: usize, centros: &HashMap<Id, V3>) -> DisplayState {
        let aparecem: HashSet<Id> = self.montadas_antes(passo).into_iter().chain(self.pecas_vivas(passo)).collect();
        let p = self.instrucoes.passos.get(passo);
        DisplayState {
            name: p.map(|p| p.nome.clone()).unwrap_or_default(),
            hidden: self.nodes.iter().filter(|n| !matches!(n.kind, NodeKind::Group) && !aparecem.contains(&n.id)).map(|n| n.id).collect(),
            offsets: self.afastamento_do_passo(passo, centros),
            camera: p.and_then(|p| p.camera),
            linhas: self.linhas_do_passo(passo, centros),
            ..Default::default()
        }
    }

    /// Passos tirados de uma explosão. Ela está na ordem de desmontar, então os passos saem ao contrário;
    /// o primeiro reúne o que a explosão não tira do lugar.
    pub fn passos_da_explosao(&self, e: &Explosao, centros: &HashMap<Id, V3>, base: &str) -> Vec<PassoInstrucao> {
        let peca = |c: &Id| PecaPasso { comp: *c, nome: self.name_of(*c) };
        let mut livres = self.componentes_montaveis();
        let mut out = vec![];
        for f in e.fases(centros) {
            // a peça sai na primeira fase em que anda: é nela que entra ao montar
            let (saem, ficam): (Vec<Id>, Vec<Id>) = livres.iter().partition(|c| f.movidas.contains(c));
            livres = ficam;
            if !saem.is_empty() {
                out.push(PassoInstrucao { nome: e.passos[f.passo].nome.clone(), pecas: saem.iter().map(peca).collect(), explosao: Some(e.nome.clone()), ..Default::default() });
            }
        }
        if !livres.is_empty() {
            out.push(PassoInstrucao { nome: base.into(), pecas: livres.iter().map(peca).collect(), ..Default::default() });
        }
        out.reverse();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{ModoPasso, PassoExplosao};
    use crate::Placement;

    /// Base, duas placas iguais num grupo e uma tampa.
    fn caixa() -> (Assembly, [Id; 5]) {
        let mut a = Assembly::new("Caixa");
        let p = |n: &str| NodeKind::Part { path: format!("{n}.fkp") };
        let base = a.add_component("Base", p("base"), Placement::default(), None);
        let g = a.add_group("Laterais", None);
        let l1 = a.add_component("Lateral 1", p("lateral"), Placement::default(), Some(g));
        let l2 = a.add_component("Lateral 2", p("lateral"), Placement::default(), Some(g));
        let tampa = a.add_component("Tampa", p("tampa"), Placement::default(), None);
        (a, [base, g, l1, l2, tampa])
    }

    fn passo(nome: &str) -> PassoInstrucao {
        PassoInstrucao { nome: nome.into(), ..Default::default() }
    }

    fn explosao(l1: Id, l2: Id, tampa: Id) -> Explosao {
        let mut e = Explosao::nova("E");
        let linear = |nome: &str, comps: Vec<Id>, dir, dist| PassoExplosao { nome: nome.into(), comps, modo: ModoPasso::Linear { dir, dist }, suprimido: false };
        e.passos = vec![linear("Tampa sobe", vec![tampa], [0., 0., 1.], 50.), linear("Laterais abrem", vec![l1, l2], [1., 0., 0.], 30.)];
        e
    }

    fn centros(ids: &[Id]) -> HashMap<Id, V3> {
        ids.iter().map(|i| (*i, [0.; 3])).collect()
    }

    #[test]
    fn lista_por_passo_soma_iguais_e_o_grupo_entra_pelos_filhos() {
        let (mut a, [base, g, l1, l2, tampa]) = caixa();
        a.instrucoes.passos = vec![passo("1"), passo("2"), passo("3")];
        a.por_no_passo(0, &[base]);
        a.por_no_passo(1, &[g]);
        a.por_no_passo(2, &[tampa]);
        assert_eq!(a.pecas_vivas(1), vec![l1, l2]);
        let l = a.lista_do_passo(None, 1);
        assert_eq!(l.iter().map(|r| (r.name.as_str(), r.qty, r.item.as_str())).collect::<Vec<_>>(), vec![("Lateral 1", 2, "2")]);
        assert!(a.conferir_instrucoes().is_empty());
        // mudar de passo tira do anterior
        a.por_no_passo(2, &[l2]);
        assert_eq!((a.pecas_vivas(1), a.pecas_vivas(2)), (vec![l1], vec![tampa, l2]));
        assert_eq!(a.montadas_antes(2), vec![base, l1]);
    }

    #[test]
    fn avisa_da_esquecida_da_que_sumiu_e_da_explosao_que_nao_existe() {
        let (mut a, [base, _, l1, l2, tampa]) = caixa();
        assert!(a.conferir_instrucoes().is_empty(), "sem passos não há o que avisar");
        a.instrucoes.passos = vec![passo("1"), passo("2")];
        a.por_no_passo(0, &[base, l1]);
        assert_eq!(a.conferir_instrucoes(), vec![AvisoInstrucao::ForaDosPassos(vec![l2, tampa]), AvisoInstrucao::SemPecas { passo: 1 }]);
        a.por_no_passo(1, &[l2, tampa]);
        a.node_mut(tampa).unwrap().name = "Tampa nova".into();
        a.delete(tampa);
        a.instrucoes.passos[0].explosao = Some("X".into());
        assert_eq!(a.conferir_instrucoes(), vec![AvisoInstrucao::ExplosaoInexistente { passo: 0, nome: "X".into() }, AvisoInstrucao::Sumiu { passo: 1, nome: "Tampa nova".into() }]);
        assert_eq!(a.lista_do_passo(None, 1).len(), 1, "a que sumiu não entra na lista");
        // o id não volta: uma peça nova não toma o lugar da que saiu
        let nova = a.add_component("Tampa nova", NodeKind::Part { path: "tampa.fkp".into() }, Placement::default(), None);
        assert_ne!(nova, tampa);
        assert!(a.conferir_instrucoes().contains(&AvisoInstrucao::ForaDosPassos(vec![nova])));
    }

    #[test]
    fn peca_repetida_num_arquivo_editado_a_mao_avisa() {
        let (mut a, [base, ..]) = caixa();
        a.instrucoes.passos = vec![passo("1"), passo("2")];
        a.por_no_passo(0, &[base]);
        let p = a.instrucoes.passos[0].pecas.clone();
        a.instrucoes.passos[1].pecas = p;
        assert!(a.conferir_instrucoes().contains(&AvisoInstrucao::Repetida { comp: base, passos: (0, 1) }));
    }

    #[test]
    fn passos_saem_da_explosao_ao_contrario() {
        let (mut a, [base, _, l1, l2, tampa]) = caixa();
        let e = explosao(l1, l2, tampa);
        let c = centros(&[base, l1, l2, tampa]);
        a.instrucoes.passos = a.passos_da_explosao(&e, &c, "Base");
        a.explosoes = vec![e];
        assert_eq!(a.instrucoes.passos.iter().map(|p| p.nome.as_str()).collect::<Vec<_>>(), vec!["Base", "Laterais abrem", "Tampa sobe"]);
        assert_eq!((a.pecas_vivas(0), a.pecas_vivas(1), a.pecas_vivas(2)), (vec![base], vec![l1, l2], vec![tampa]));
        assert!(a.conferir_instrucoes().is_empty());
        // no passo das laterais só elas se afastam, e a tampa ainda não aparece
        let s = a.estado_do_passo(1, &c);
        assert_eq!(s.offsets, vec![(l1, [30., 0., 0.]), (l2, [30., 0., 0.])]);
        assert_eq!(s.hidden, vec![tampa]);
        assert_eq!(s.linhas.len(), 2);
        assert!(a.estado_do_passo(0, &c).offsets.is_empty());
    }

    #[test]
    fn vai_e_volta_no_arquivo_e_o_antigo_abre_igual() {
        let (mut a, [base, ..]) = caixa();
        let antigo = a.to_json();
        assert!(!antigo.contains("instrucoes"), "montagem sem instruções grava o mesmo arquivo de antes");
        assert!(Assembly::from_json(&antigo).unwrap().instrucoes.vazia());
        a.instrucoes.titulo = "Montar".into();
        a.instrucoes.passos = vec![PassoInstrucao { texto: "Apoie <a base>".into(), camera: Some(Cam { target: [1., 2., 3.], yaw: 0.1, pitch: 0.2, dist: 300., ortho: true }), ..passo("1") }];
        a.por_no_passo(0, &[base]);
        assert_eq!(Assembly::from_json(&a.to_json()).unwrap().instrucoes, a.instrucoes);
    }
}
