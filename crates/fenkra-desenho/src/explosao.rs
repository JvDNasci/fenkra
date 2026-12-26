// SPDX-License-Identifier: LGPL-2.1-or-later
//! Explosão própria da vista (B498, ADR 0132): a folha abre a montagem sem que o 3D saia do lugar.
//!
//! A vista já escolhe um estado de exibição da montagem pelo nome. A explosão do desenho ocupa esse
//! mesmo campo da fonte, escrita por extenso: quem lê a fonte (cache, thread de projeção, balões,
//! cópia da vista) enxerga a mudança sem um caminho separado, e nada é gravado no arquivo da
//! montagem.

use crate::source::Models;
use crate::Source;
use fenkra_montagem::display::{centros_dos_corpos, DisplayState, Explosao, ModoPasso, PassoExplosao};
use fenkra_montagem::load::PartCache;
use fenkra_montagem::view::compose;
use fenkra_montagem::{Assembly, NodeKind, V3};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Começo do campo `Source::display_state` quando ele guarda uma explosão, e não um nome.
const MARCA: &str = "desenho:";

/// Explosão guardada na vista.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ExplosaoDaVista {
    /// estado de exibição da montagem de onde vêm as peças ocultas e as cores ("" = como está)
    #[serde(default)]
    pub base: String,
    pub explosao: Explosao,
}

/// Lê a explosão escrita no estado de uma fonte. `None`: é um nome de estado comum.
pub fn ler(estado: &str) -> Option<ExplosaoDaVista> {
    serde_json::from_str(estado.strip_prefix(MARCA)?).ok()
}

impl Source {
    /// Explosão própria desta fonte.
    pub fn explosao(&self) -> Option<ExplosaoDaVista> {
        ler(&self.display_state)
    }

    /// Troca a explosão, mantendo o estado de base. `None` volta à montagem como o estado a mostra.
    pub fn explodir(&mut self, e: Option<Explosao>) {
        let base = self.explosao().map_or_else(|| self.display_state.clone(), |x| x.base);
        self.display_state = match e {
            // números finitos e nomes: a escrita não falha
            Some(explosao) => format!("{MARCA}{}", serde_json::to_string(&ExplosaoDaVista { base, explosao }).unwrap_or_default()),
            None => base,
        };
    }
}

/// Explosão de partida: todas as peças soltas em fila ao longo de `dir`, a última a `dist` mm.
pub fn em_fila(a: &Assembly, nome: &str, passo: &str, dir: V3, dist: f64) -> Explosao {
    let comps = a.nodes.iter().filter(|n| !n.fixed && !matches!(n.kind, NodeKind::Group)).map(|n| n.id).collect();
    let mut e = Explosao::nova(nome);
    e.passos.push(PassoExplosao { nome: passo.into(), comps, modo: ModoPasso::Espacado { dir, dist }, suprimido: false });
    e
}

/// O estado com que a montagem entra na vista: o salvo com esse nome, refeito com as peças de agora se
/// veio de uma explosão, ou o da explosão própria da vista. `None` = a montagem como está.
pub fn estado_da_montagem(a: &Assembly, dir: Option<&Path>, estado: &str, pecas: &mut PartCache) -> Option<DisplayState> {
    let propria = ler(estado);
    let nome = propria.as_ref().map_or(estado, |p| p.base.as_str());
    let salvo = a.display_states.iter().find(|s| s.name == nome);
    let Some(p) = &propria else {
        let st = salvo?;
        if st.explosao.is_none() {
            return Some(st.clone());
        }
        // a peça pode ter mudado depois que a montagem foi salva: as linhas saem das malhas de agora
        let mut copia = a.clone();
        let centros = centros(&copia.with_state(st), dir, pecas, |id| st.offset(id));
        copia.refazer_estados(&centros);
        return copia.display_states.into_iter().find(|s| s.name == nome).or_else(|| Some(st.clone()));
    };
    let base = DisplayState { offsets: vec![], linhas: vec![], ..salvo.cloned().unwrap_or_else(|| a.snapshot_state("")) };
    let centros = centros(&a.with_state(&base), dir, pecas, |_| [0.; 3]);
    Some(p.explosao.no_estado(&base, &centros))
}

fn centros(a: &Assembly, dir: Option<&Path>, pecas: &mut PartCache, fora: impl Fn(fenkra_core::Id) -> V3) -> std::collections::HashMap<fenkra_core::Id, V3> {
    let (_, r) = compose(a, dir, pecas, &mut vec![]);
    centros_dos_corpos(r.bodies.iter().map(|b| (b.collector, &b.mesh.positions[..])), fora)
}

impl Models {
    /// A montagem como a vista a mostra: peças nas posições da explosão e as escondidas ocultas. É dela
    /// que saem as pontas dos balões.
    pub fn montagem_da_vista(&mut self, src: &Source) -> Result<Assembly, String> {
        let full = self.full(&src.path);
        let a = std::fs::read_to_string(&full).map_err(|e| e.to_string()).and_then(|t| Assembly::from_json(&t))?;
        // cache próprio e curto: o do desenho pode estar sem malhas
        let estado = estado_da_montagem(&a, full.parent(), &src.display_state, &mut PartCache::default());
        let mut a = estado.map_or_else(|| a.clone(), |st| a.with_state(&st));
        for n in a.nodes.iter_mut().filter(|n| src.hidden.contains(&n.id.0)) {
            n.visible = false;
        }
        Ok(a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Dir, Drawing, Format, ViewKind};
    use fenkra_montagem::Placement;

    fn fonte(estado: &str) -> Source {
        Source { path: "m.fka".into(), display_state: estado.into(), hidden: vec![] }
    }

    #[test]
    fn explosao_vai_e_volta_no_campo_da_fonte() {
        let mut s = fonte("Só a base");
        assert!(s.explosao().is_none());
        let mut a = Assembly::new("m");
        for k in 0..3 {
            a.add_component(&format!("P{k}"), NodeKind::Part { path: "p.fkp".into() }, Placement::default(), None);
        }
        let e = em_fila(&a, "E", "Passo 1", [0., 0., 1.], 80.);
        assert_eq!(e.passos[0].comps.len(), 2, "a primeira peça nasce fixa e fica no lugar");
        s.explodir(Some(e.clone()));
        let lida = s.explosao().unwrap();
        assert_eq!((lida.base.as_str(), &lida.explosao), ("Só a base", &e));
        // trocar a explosão mantém a base; tirar devolve o nome do estado
        let mut outra = e.clone();
        outra.linhas = false;
        s.explodir(Some(outra.clone()));
        assert_eq!(s.explosao().map(|x| (x.base, x.explosao)), Some(("Só a base".into(), outra)));
        let volta: Source = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(volta, s);
        s.explodir(None);
        assert_eq!(s, fonte("Só a base"));
    }

    /// Duas placas de 120 mm em X, a segunda 200 mm à direita. A vista normal tem 200 + largura; com a
    /// segunda andando mais 80 em X, a explodida fica 80 mm mais larga, e o arquivo da montagem não muda.
    #[test]
    fn so_a_vista_explode_e_a_montagem_fica_montada() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let dir = std::env::temp_dir().join(format!("fenkra_explosao_da_vista_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("placa.fkp"), fenkra_solidos::example_document().to_json()).unwrap();
        let mut a = Assembly::new("m");
        a.add_component("A", NodeKind::Part { path: "placa.fkp".into() }, Placement::default(), None);
        let b = a.add_component("B", NodeKind::Part { path: "placa.fkp".into() }, Placement { origin: [200., 0., 0.], ..Default::default() }, None);
        let arquivo = dir.join("m.fka");
        std::fs::write(&arquivo, a.to_json()).unwrap();
        let antes = std::fs::read(&arquivo).unwrap();

        let mut d = Drawing::new("t", Format::A3);
        let s = d.sheets[0].id;
        let montada = d.add_view(s, fonte(""), ViewKind::Standard(Dir::Topo), [100., 100.], 1.);
        let aberta = d.add_view(s, fonte(""), ViewKind::Standard(Dir::Topo), [100., 250.], 1.);
        let mut m = Models::new(Some(dir.clone()));
        let largura = |p: crate::source::Proj| {
            assert!(p.error.is_none(), "{:?}", p.error);
            p.hi[0] - p.lo[0]
        };
        let l0 = largura(m.proj(&d, aberta));
        let v = d.views.iter_mut().find(|v| v.id == aberta).unwrap();
        v.source.explodir(Some(em_fila(&a, "E", "Passo 1", [1., 0., 0.], 80.)));
        let src = v.source.clone();
        let p = m.proj(&d, aberta);
        assert_eq!(p.lines.iter().filter(|l| l.1 == 7).count(), 1, "a linha da peça que saiu do lugar");
        assert!((largura(p) - l0 - 80.).abs() < 1e-3);
        assert!((largura(m.proj(&d, montada)) - l0).abs() < 1e-9, "a outra vista não muda");
        // a ponta do balão acompanha
        let vista = m.montagem_da_vista(&src).unwrap();
        assert!((vista.node(b).unwrap().placement.origin[0] - 280.).abs() < 1e-9);
        assert_eq!(std::fs::read(&arquivo).unwrap(), antes, "nada foi gravado na montagem");
        let _ = std::fs::remove_dir_all(dir);
    }
}
