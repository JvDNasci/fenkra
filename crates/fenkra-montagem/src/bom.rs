// SPDX-License-Identifier: LGPL-2.1-or-later
//! Lista de peças por nível (só este nível, todas as peças, estruturada), com números de item
//! guardados na montagem: um item mantém o número entre revisões, mesmo que saia e volte, e os
//! novos recebem o próximo número livre.

use crate::load::full_path;
use crate::{Assembly, NodeKind};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Nível da lista.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum BomLevel {
    /// só os componentes diretos desta montagem (subconjuntos como um item)
    #[default]
    Topo,
    /// todas as peças de todos os níveis, somadas
    Pecas,
    /// árvore: subconjuntos com os itens deles logo abaixo (2, 2.1, 2.2…)
    Estruturada,
}

impl BomLevel {
    pub const ALL: [BomLevel; 3] = [BomLevel::Topo, BomLevel::Pecas, BomLevel::Estruturada];
    pub fn label(self) -> &'static str {
        match self {
            BomLevel::Topo => "Primeiro nível",
            BomLevel::Pecas => "Só peças (todos os níveis)",
            BomLevel::Estruturada => "Estruturada",
        }
    }
}

/// Número de item fixo de um componente (chave = caminho relativo à pasta da montagem).
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ItemNo {
    pub key: String,
    pub no: u32,
}

#[derive(Clone, PartialEq, Debug)]
pub struct BomRow {
    /// "3" ou, na estruturada, "3.2"
    pub item: String,
    pub depth: usize,
    pub key: String,
    pub path: PathBuf,
    pub sub: bool,
    pub qty: u32,
    pub name: String,
    /// B102: configuração da tabela de projeto que o componente usa ("" = a ativa da própria peça)
    pub config: String,
    /// B102: PN da peça nessa configuração (o da coluna PN da linha, ou o da peça)
    pub pn: String,
    /// B102: motivo quando a configuração pedida não existe na peça: aparece no lugar do PN
    pub erro: Option<String>,
}

/// Chave estável de um arquivo: relativo à pasta da montagem de cima, com "/". A configuração
/// (B102) entra na chave com `#`: a mesma peça em duas configurações é dois itens da lista.
pub(crate) fn key_of(top: Option<&Path>, p: &Path, cfg: &str) -> String {
    let r = top.and_then(|d| p.strip_prefix(d).ok()).unwrap_or(p);
    let base = r.to_string_lossy().replace('\\', "/");
    if cfg.is_empty() {
        base
    } else {
        format!("{base}#{cfg}")
    }
}

/// PN e erro de uma peça numa configuração: abre o arquivo, aplica a linha da tabela e lê o PN dela.
/// Configuração que a peça não tem devolve o motivo, nunca o PN de outra linha.
fn pn_da_peca(path: &Path, cfg: &str) -> (String, Option<String>) {
    let Some(doc) = std::fs::read_to_string(path).ok().and_then(|t| fenkra_core::Document::from_json(&t).ok()) else { return (String::new(), None) };
    if cfg.is_empty() {
        return (doc.props.pn.clone(), None);
    }
    match doc.com_configuracao(cfg) {
        Ok(d) => (d.props.pn.clone(), None),
        Err(e) => (String::new(), Some(e.to_string())),
    }
}

pub(crate) fn load_sub(p: &Path) -> Option<Assembly> {
    std::fs::read_to_string(p).ok().and_then(|t| Assembly::from_json(&t).ok())
}

/// Os nós na ordem que numera: a de criação ou, com `itens_pela_arvore`, a que se lê na árvore, em que
/// os componentes de um grupo vêm logo abaixo dele.
fn na_ordem(a: &Assembly) -> Vec<&crate::Node> {
    if !a.itens_pela_arvore {
        return a.nodes.iter().collect();
    }
    fn descer<'a>(a: &'a Assembly, pai: Option<fenkra_core::Id>, nivel: usize, out: &mut Vec<&'a crate::Node>) {
        for n in a.nodes.iter().filter(|n| n.parent == pai) {
            out.push(n);
            if nivel < 32 {
                descer(a, Some(n.id), nivel + 1, out);
            }
        }
    }
    let mut out = vec![];
    descer(a, None, 0, &mut out);
    // pai que sumiu: o componente continua na lista, no fim
    let vistos: std::collections::HashSet<fenkra_core::Id> = out.iter().map(|n| n.id).collect();
    out.extend(a.nodes.iter().filter(|n| !vistos.contains(&n.id)));
    out
}

/// Componentes diretos: (arquivo, é subconjunto, quantidade, nome, configuração), na ordem da árvore.
fn direct(a: &Assembly, dir: Option<&Path>) -> Vec<(PathBuf, bool, u32, String, String)> {
    componentes(a, dir, true)
}

/// Como `direct`; com `so_da_lista` ficam de fora os marcados como fora da lista de peças.
fn componentes(a: &Assembly, dir: Option<&Path>, so_da_lista: bool) -> Vec<(PathBuf, bool, u32, String, String)> {
    let mut out: Vec<(PathBuf, bool, u32, String, String)> = vec![];
    for n in na_ordem(a).into_iter().filter(|n| a.esqueleto != Some(n.id) && !(so_da_lista && n.fora_da_lista)) {
        let (p, sub) = match &n.kind {
            NodeKind::Part { path } => (path, false),
            NodeKind::SubAssembly { path } => (path, true),
            NodeKind::Group => continue,
        };
        let fp = full_path(dir, p);
        let cfg = if sub { String::new() } else { a.config_de(n.id).to_string() };
        match out.iter_mut().find(|r| r.0 == fp && r.4 == cfg) {
            Some(r) => r.2 += 1,
            None => out.push((fp, sub, 1, n.name.clone(), cfg)),
        }
    }
    out
}

/// Peças de todos os níveis, somadas: (arquivo, quantidade, nome, configuração).
pub(crate) fn flat(a: &Assembly, dir: Option<&Path>, mult: u32, depth: usize, out: &mut Vec<(PathBuf, u32, String, String)>) {
    if depth > 16 {
        return;
    }
    for (fp, sub, q, name, cfg) in direct(a, dir) {
        if sub {
            if let Some(s) = load_sub(&fp) {
                flat(&s, fp.parent(), mult * q, depth + 1, out);
            }
        } else {
            match out.iter_mut().find(|r| r.0 == fp && r.3 == cfg) {
                Some(r) => r.1 += mult * q,
                None => out.push((fp, mult * q, name, cfg)),
            }
        }
    }
}

impl Assembly {
    /// Chaves de todos os itens, na ordem em que recebem número: componentes diretos, depois as peças
    /// dos subconjuntos.
    fn chaves(&self, dir: Option<&Path>) -> Vec<String> {
        let mut keys: Vec<String> = direct(self, dir).into_iter().map(|r| key_of(dir, &r.0, &r.4)).collect();
        let mut f = vec![];
        flat(self, dir, 1, 0, &mut f);
        keys.extend(f.into_iter().map(|r| key_of(dir, &r.0, &r.3)));
        keys
    }

    /// Número fixo do item, se já tiver.
    pub fn item_of(&self, key: &str) -> Option<u32> {
        self.items.iter().find(|i| i.key == key).map(|i| i.no)
    }

    /// Numera os componentes que ainda não têm número (diretos primeiro, depois as peças dos
    /// subconjuntos). Os já numerados mantêm o número; números de itens que saíram não voltam
    /// a ser usados. Pela ordem da árvore não há o que guardar: os números saem dela.
    pub fn assign_items(&mut self, dir: Option<&Path>) {
        if self.itens_pela_arvore {
            return;
        }
        for k in self.chaves(dir) {
            if self.item_of(&k).is_none() {
                let no = self.items.iter().map(|i| i.no).max().unwrap_or(0) + 1;
                self.items.push(ItemNo { key: k, no });
            }
        }
    }
}

/// Número de cada chave: o guardado, ou (para quem ainda não tem) o próximo livre, na ordem. Pela
/// árvore, a posição entre todos os itens: o mesmo número na lista de cima e na só de peças.
pub(crate) fn numbering(a: &Assembly, dir: Option<&Path>, keys: &[String]) -> Vec<u32> {
    if a.itens_pela_arvore {
        let mut todas: Vec<String> = vec![];
        for k in a.chaves(dir) {
            if !todas.contains(&k) {
                todas.push(k);
            }
        }
        return keys.iter().map(|k| todas.iter().position(|t| t == k).map_or(0, |i| i as u32 + 1)).collect();
    }
    let mut next = a.items.iter().map(|i| i.no).max().unwrap_or(0);
    let mut extra: Vec<(String, u32)> = vec![];
    keys.iter()
        .map(|k| match a.item_of(k).or_else(|| extra.iter().find(|e| e.0 == *k).map(|e| e.1)) {
            Some(n) => n,
            None => {
                next += 1;
                extra.push((k.clone(), next));
                next
            }
        })
        .collect()
}

/// Uma linha da lista, com o PN da configuração já lido do arquivo.
#[allow(clippy::too_many_arguments)]
fn linha(item: String, depth: usize, key: String, path: PathBuf, sub: bool, qty: u32, name: String, config: String) -> BomRow {
    let (pn, erro) = if sub { (String::new(), None) } else { pn_da_peca(&path, &config) };
    BomRow { item, depth, key, path, sub, qty, name, config, pn, erro }
}

/// Lista de peças no nível pedido, ordenada pelo número do item.
pub fn bom(a: &Assembly, dir: Option<&Path>, level: BomLevel) -> Vec<BomRow> {
    match level {
        BomLevel::Topo => {
            let d = direct(a, dir);
            let keys: Vec<String> = d.iter().map(|r| key_of(dir, &r.0, &r.4)).collect();
            let nos = numbering(a, dir, &keys);
            let mut rows: Vec<BomRow> = d
                .into_iter()
                .zip(keys)
                .zip(nos)
                .map(|(((path, sub, qty, name, config), key), no)| linha(no.to_string(), 0, key, path, sub, qty, name, config))
                .collect();
            rows.sort_by_key(|r| r.item.parse::<u32>().unwrap_or(u32::MAX));
            rows
        }
        BomLevel::Pecas => {
            let mut f = vec![];
            flat(a, dir, 1, 0, &mut f);
            let keys: Vec<String> = f.iter().map(|r| key_of(dir, &r.0, &r.3)).collect();
            let nos = numbering(a, dir, &keys);
            let mut rows: Vec<BomRow> = f
                .into_iter()
                .zip(keys)
                .zip(nos)
                .map(|(((path, qty, name, config), key), no)| linha(no.to_string(), 0, key, path, false, qty, name, config))
                .collect();
            rows.sort_by_key(|r| r.item.parse::<u32>().unwrap_or(u32::MAX));
            rows
        }
        BomLevel::Estruturada => {
            let mut out = vec![];
            structured(a, dir, dir, "", 0, &mut out);
            out
        }
    }
}

/// Arquivos marcados como comprados (`true`) ou fabricados (`false`), em todos os níveis.
pub fn fornecimento(a: &Assembly, dir: Option<&Path>) -> std::collections::HashMap<PathBuf, bool> {
    fn descer(a: &Assembly, dir: Option<&Path>, fundo: usize, out: &mut std::collections::HashMap<PathBuf, bool>) {
        if fundo > 16 {
            return;
        }
        for n in &a.nodes {
            let (path, sub) = match &n.kind {
                NodeKind::Part { path } => (path, false),
                NodeKind::SubAssembly { path } => (path, true),
                NodeKind::Group => continue,
            };
            let arquivo = full_path(dir, path);
            if let Some(c) = n.comprado {
                out.entry(arquivo.clone()).or_insert(c);
            }
            if sub {
                if let Some(s) = load_sub(&arquivo) {
                    descer(&s, arquivo.parent(), fundo + 1, out);
                }
            }
        }
    }
    let mut out = Default::default();
    descer(a, dir, 0, &mut out);
    out
}

/// B92: massa de uma unidade do item da lista, em kg, lida do modelo (volume de cada corpo vezes a
/// densidade do material dele, ver `fenkra_solidos::massa`). Subconjunto soma as peças dele vezes a
/// quantidade. `None` quando o arquivo não abre ou não tem sólido.
pub fn massa_do_item(row: &BomRow) -> Option<f64> {
    massa_do_arquivo(&row.path, row.sub, 0, &row.config)
}

fn massa_do_arquivo(path: &Path, sub: bool, depth: usize, cfg: &str) -> Option<f64> {
    if depth > 16 {
        return None;
    }
    if !sub {
        let doc = fenkra_core::Document::from_json(&std::fs::read_to_string(path).ok()?).ok()?;
        // B102: a massa é a da configuração do componente, não a da peça-base
        let doc = if cfg.is_empty() { doc } else { doc.com_configuracao(cfg).ok()? };
        let m = fenkra_solidos::massa::massa_do_modelo_kg(&doc);
        return (m > 0.).then_some(m);
    }
    let asm = load_sub(path)?;
    let mut total = 0.;
    for (fp, is_sub, qty, _, c) in componentes(&asm, path.parent(), false) {
        total += massa_do_arquivo(&fp, is_sub, depth + 1, &c).unwrap_or(0.) * qty as f64;
    }
    (total > 0.).then_some(total)
}

fn structured(a: &Assembly, dir: Option<&Path>, top: Option<&Path>, prefix: &str, depth: usize, out: &mut Vec<BomRow>) {
    if depth > 16 {
        return;
    }
    // cada nível usa a numeração da própria montagem (o subconjunto numera os itens dele)
    let mut rows = bom(a, dir, BomLevel::Topo);
    for r in rows.iter_mut() {
        r.item = format!("{prefix}{}", r.item);
        r.depth = depth;
        r.key = key_of(top, &r.path, &r.config);
    }
    for r in rows {
        let (sub, path, item) = (r.sub, r.path.clone(), r.item.clone());
        out.push(r);
        if sub {
            if let Some(s) = load_sub(&path) {
                structured(&s, path.parent(), top, &format!("{item}."), depth + 1, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Node;

    fn part(a: &mut Assembly, path: &str) {
        let id = a.alloc();
        a.nodes.push(Node { id, name: path.into(), number: 0, kind: NodeKind::Part { path: path.into() }, doc_uid: String::new(), parent: None, placement: Default::default(), fixed: false, visible: true, mode: Default::default(), color: None, simplificada: false, fora_da_lista: false, comprado: None });
    }

    #[test]
    fn massa_do_item_vem_do_modelo_e_do_material_da_peca() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let dir = std::env::temp_dir().join("fenkra_bom_massa");
        let _ = std::fs::create_dir_all(&dir);
        let mut doc = fenkra_solidos::example_document();
        doc.props.material = "Alumínio 6061".into();
        let arq = dir.join("peca.fkp");
        std::fs::write(&arq, doc.to_json()).unwrap();
        let vol: f64 = fenkra_solidos::recompute(&doc).bodies.iter().map(|b| b.mass.volume).sum();
        let row = BomRow { item: "1".into(), depth: 0, key: "peca.fkp".into(), path: arq.clone(), sub: false, qty: 1, name: "peca".into(), config: String::new(), pn: String::new(), erro: None };
        let m = massa_do_item(&row).expect("massa");
        // não é mais o aço fixo de 7,85: vale a densidade do alumínio da tabela
        assert!((m - vol * 2.7e-6).abs() < 1e-6 * vol.max(1.), "massa {m} volume {vol}");
        assert!(massa_do_item(&BomRow { path: dir.join("nao_existe.fkp"), ..row }).is_none());
    }

    #[test]
    fn numeros_de_item_ficam_entre_revisoes() {
        let mut a = Assembly::new("m");
        part(&mut a, "a.fkp");
        part(&mut a, "b.fkp");
        part(&mut a, "a.fkp");
        a.assign_items(None);
        let r = bom(&a, None, BomLevel::Topo);
        assert_eq!(r.iter().map(|x| (x.item.as_str(), x.qty)).collect::<Vec<_>>(), vec![("1", 2), ("2", 1)]);
        // revisão: a peça "a" sai, entra "c" — "b" continua 2 e "c" recebe 3 (o 1 não é reaproveitado)
        a.nodes.retain(|n| !matches!(&n.kind, NodeKind::Part { path } if path == "a.fkp"));
        part(&mut a, "c.fkp");
        let r = bom(&a, None, BomLevel::Topo);
        assert_eq!(r.iter().map(|x| (x.key.as_str(), x.item.as_str())).collect::<Vec<_>>(), vec![("b.fkp", "2"), ("c.fkp", "3")]);
        // a peça antiga volta com o número dela
        part(&mut a, "a.fkp");
        a.assign_items(None);
        let r = bom(&a, None, BomLevel::Topo);
        assert_eq!(r.first().map(|x| (x.key.as_str(), x.item.as_str())), Some(("a.fkp", "1")));
    }

    /// B498: pela árvore, subir a peça "c" para o topo muda os números; voltar aos fixos os recupera.
    #[test]
    fn pela_ordem_da_arvore_reordenar_muda_os_numeros() {
        let mut a = Assembly::new("m");
        for p in ["a.fkp", "b.fkp", "c.fkp"] {
            part(&mut a, p);
        }
        a.assign_items(None);
        let lista = |a: &Assembly, l| bom(a, None, l).into_iter().map(|x| (x.key, x.item)).collect::<Vec<_>>();
        let par = |v: [(&str, &str); 3]| v.map(|(k, i)| (k.to_string(), i.to_string())).to_vec();
        let (id_a, id_c) = (a.nodes[0].id, a.nodes[2].id);
        a.reorder(id_c, Some(id_a));
        assert_eq!(lista(&a, BomLevel::Topo), par([("a.fkp", "1"), ("b.fkp", "2"), ("c.fkp", "3")]), "números fixos não mudam");
        a.itens_pela_arvore = true;
        let novo = par([("c.fkp", "1"), ("a.fkp", "2"), ("b.fkp", "3")]);
        assert_eq!(lista(&a, BomLevel::Topo), novo);
        assert_eq!(lista(&a, BomLevel::Pecas), novo, "o mesmo número nas duas listas");
        // um grupo no alto leva a peça "b" para cima, embora ela seja a última da lista de nós
        let g = a.add_component("g", NodeKind::Group, Default::default(), None);
        a.reorder(g, Some(id_c));
        if let Some(n) = a.nodes.iter_mut().find(|n| n.name == "b.fkp") {
            n.parent = Some(g);
        }
        assert_eq!(lista(&a, BomLevel::Topo), par([("b.fkp", "1"), ("c.fkp", "2"), ("a.fkp", "3")]));
        let b = Assembly::from_json(&a.to_json()).unwrap();
        assert!(b.itens_pela_arvore);
        a.itens_pela_arvore = false;
        assert_eq!(lista(&a, BomLevel::Topo), par([("a.fkp", "1"), ("b.fkp", "2"), ("c.fkp", "3")]));
    }
}
