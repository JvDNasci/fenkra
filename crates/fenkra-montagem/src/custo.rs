// SPDX-License-Identifier: LGPL-2.1-or-later
//! Custos (B118): as quantidades de cada peça saem do modelo 3D, e o custo entra na lista de peças.
//!
//! O trabalho pesado é o levantamento ([`levantar`]): abrir e recalcular cada peça única, planificar a
//! chapa, montar a lista de corte. Ele roda fora da interface e só se repete quando a geometria muda.
//! Aplicar os preços ([`custear_montagem`]) é uma conta rápida, refeita a cada mudança do modelo.
//!
//! O custo é calculado uma vez por peça única, com a quantidade dela em toda a montagem: é assim que o
//! preparo se dilui. As linhas da lista repartem esse valor em centavos inteiros
//! ([`fenkra_custos::repartir`]), então a soma é a mesma nos três níveis da lista.

use crate::bom::{bom, flat, key_of, load_sub, BomLevel, BomRow};
use crate::Assembly;
use fenkra_core::trabalho::Controle;
use fenkra_core::{materiais, Document, PartType};
use fenkra_custos::{custear, repartir, CustoItem, ModeloCusto, Quantidades, Situacao, Uso, Valor};
use fenkra_solidos::{planificada, Status, StructItem};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Parte do volume da peça que pode ficar fora da lista de corte sem virar linha própria (cortes e
/// furos feitos depois dos membros mudam um pouco a conta).
const SOBRA: f64 = 0.01;

/// Quantidades de uma peça. Recalcula o documento: chame fora da thread da interface.
pub fn quantidades(doc: &Document) -> Quantidades {
    let mut q = Quantidades { chaves: vec![doc.props.pn.clone(), doc.name.clone()], ..Default::default() };
    q.situacao = match doc.props.part_type {
        PartType::Comprada | PartType::Hardware => Situacao::Comprada,
        PartType::Fantasma => Situacao::Fora,
        _ => Situacao::Fabricada,
    };
    if q.situacao != Situacao::Fabricada {
        return q;
    }
    let doc = match doc.efetivo() {
        Ok(d) => d,
        Err(e) => {
            q.falhas.push(e.to_string());
            return q;
        }
    };
    let doc = doc.as_ref();
    // comando em erro: o corpo existe, mas não é a peça que a pessoa desenhou
    let r = fenkra_solidos::recompute(doc);
    if let Some(e) = &r.param_error {
        q.falhas.push(e.clone());
    }
    for (_, f) in doc.active_features() {
        if let Some(Status::Error(m)) = r.status.get(&f.id) {
            q.falhas.push(format!("{}: {m}", f.name));
        }
    }
    let massa = |volume_mm3: f64, material: &str| volume_mm3 * materiais::densidade(material) * 1e-6;
    let furos = fenkra_solidos::hole_table(doc).len() as u32;
    q.solda_m = fenkra_solidos::weld_beads(doc).iter().map(|c| c.comprimento_soldado()).sum::<f64>() / 1000.;
    if planificada::e_chapa(doc) {
        match planificada::planificar(doc) {
            Ok(p) => {
                q.falhas.extend(p.problemas());
                let material = if p.material.trim().is_empty() { doc.props.material.clone() } else { p.material.clone() };
                let pr = &p.propriedades;
                q.usos.push(Uso { massa_kg: Some(pr.massa.unwrap_or_else(|| massa(pr.volume, &material))), area_m2: Some(pr.area * 1e-6), material, ..Default::default() });
                let (fora, dentro) = p.lacos();
                q.corte_m = p.comprimento_de_corte() / 1000.;
                q.perfuracoes = (fora + dentro) as u32;
                q.furos_no_corte = dentro as u32;
                q.dobras = pr.dobras as u32;
            }
            Err(e) => q.falhas.push(e),
        }
        return q;
    }
    q.furos = furos;
    let corpos = fenkra_solidos::massa::relatorio_massa(doc).corpos;
    let grupos = fenkra_solidos::structural_groups(doc);
    if grupos.is_empty() {
        // um uso por material, na ordem dos corpos
        for c in &corpos {
            match q.usos.iter_mut().find(|u| u.material == c.material) {
                Some(u) => u.massa_kg = u.massa_kg.map(|m| m + c.massa_kg),
                None => q.usos.push(Uso { material: c.material.clone(), massa_kg: Some(c.massa_kg), ..Default::default() }),
            }
        }
        return q;
    }
    let corte = fenkra_solidos::cut_list(doc);
    let mut na_lista = 0.;
    for g in &grupos {
        let n = g.members.len() as f64;
        let volume = g.shape.mass().volume * n;
        na_lista += volume;
        if g.signature.kind == StructItem::Weld {
            // o metal de solda é do processo de solda, não é matéria-prima da peça
            continue;
        }
        let material = if g.signature.material.trim().is_empty() { doc.props.material.clone() } else { g.signature.material.clone() };
        let barra = g.signature.kind == StructItem::Member;
        // comprimento e designação são os da lista de corte, que a pessoa confere na tela
        let comprimento = corte.iter().find(|r| barra && r.item == g.item).map(|r| r.length * r.count as f64 / 1000.);
        q.barras += if barra { g.members.len() as u32 } else { 0 };
        q.usos.push(Uso { perfil: g.name.clone(), massa_kg: Some(massa(volume, &material)), comprimento_m: comprimento, material, ..Default::default() });
    }
    let sobra = corpos.iter().map(|c| c.volume_mm3).sum::<f64>() - na_lista;
    if sobra > SOBRA * na_lista {
        let material = doc.props.material.clone();
        q.usos.push(Uso { massa_kg: Some(massa(sobra, &material)), material, ..Default::default() });
    }
    q
}

/// Uma peça única da montagem com as quantidades já levantadas.
#[derive(Clone, PartialEq, Debug)]
pub struct PecaLevantada {
    /// a chave do item na lista de peças
    pub key: String,
    pub nome: String,
    pub config: String,
    /// quantas entram em uma montagem
    pub qtd: u32,
    pub quantidades: Quantidades,
}

fn ler(path: &Path, cfg: &str) -> Result<Document, String> {
    let t = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let d = Document::from_json(&t).map_err(|e| format!("{}: {e}", path.display()))?.na_pasta(path);
    if cfg.is_empty() {
        Ok(d)
    } else {
        d.com_configuracao(cfg).map_err(|e| e.to_string())
    }
}

/// Subconjuntos que não abrem: as peças deles não estão na lista, e o custo não pode fechar sem elas.
fn subconjuntos_perdidos(a: &Assembly, dir: Option<&Path>, fundo: usize, out: &mut Vec<PathBuf>) {
    for r in bom(a, dir, BomLevel::Topo).into_iter().filter(|r| r.sub) {
        match load_sub(&r.path) {
            Some(s) if fundo < 16 => subconjuntos_perdidos(&s, r.path.parent(), fundo + 1, out),
            _ if !out.contains(&r.path) => out.push(r.path),
            _ => {}
        }
    }
}

/// Levanta as quantidades de cada peça única da montagem. `None` = cancelado.
pub fn levantar(a: &Assembly, dir: Option<&Path>, ctl: Option<&Controle>) -> Option<Vec<PecaLevantada>> {
    let linhas = bom(a, dir, BomLevel::Pecas);
    if let Some(c) = ctl {
        c.definir_total(linhas.len() as u32);
    }
    let mut out = vec![];
    for r in linhas {
        if ctl.is_some_and(|c| c.cancelado()) {
            return None;
        }
        let quantidades = match ler(&r.path, &r.config) {
            Ok(d) => {
                let mut q = quantidades(&d);
                // o nome na montagem também acha o preço de compra
                q.chaves.push(r.name.clone());
                q
            }
            Err(e) => Quantidades { chaves: vec![r.name.clone()], falhas: vec![e], ..Default::default() },
        };
        out.push(PecaLevantada { key: r.key, nome: r.name, config: r.config, qtd: r.qty, quantidades });
        if let Some(c) = ctl {
            c.avancar();
        }
    }
    let mut perdidos = vec![];
    subconjuntos_perdidos(a, dir, 0, &mut perdidos);
    for p in perdidos {
        let nome = p.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let falha = format!("{}: o subconjunto não abre", p.display());
        out.push(PecaLevantada { key: key_of(dir, &p, ""), nome: nome.clone(), config: String::new(), qtd: 1, quantidades: Quantidades { chaves: vec![nome], falhas: vec![falha], ..Default::default() } });
    }
    Some(out)
}

#[derive(Clone, PartialEq, Debug)]
pub struct CustoPeca {
    pub peca: PecaLevantada,
    pub custo: CustoItem,
}

/// Custo de um lote de montagens iguais.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct CustoMontagem {
    pub conjuntos: u32,
    pub pecas: Vec<CustoPeca>,
}

/// Custo de uma linha da lista de peças, para o lote inteiro.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct CustoLinha {
    /// `None` com peça pendente dentro dela, ou quando nada da linha entra na conta
    pub custo: Option<Valor>,
    /// quantas unidades desta linha há no lote
    pub unidades: u64,
    /// peças únicas pendentes
    pub pendentes: Vec<String>,
    /// nada nesta linha entra na conta (peça de referência)
    pub fora: bool,
    pub exemplo: bool,
}

/// Aplica os preços ao levantamento.
pub fn custear_montagem(pecas: &[PecaLevantada], conjuntos: u32, m: &ModeloCusto) -> CustoMontagem {
    let conjuntos = conjuntos.max(1);
    let pecas = pecas.iter().map(|p| CustoPeca { custo: custear(&p.quantidades, p.qtd.saturating_mul(conjuntos), m), peca: p.clone() }).collect();
    CustoMontagem { conjuntos, pecas }
}

impl CustoMontagem {
    fn somar(&self, f: impl Fn(&CustoItem) -> Option<Valor>) -> Valor {
        fenkra_custos::somar(self.pecas.iter().filter_map(|p| f(&p.custo))).unwrap_or_default()
    }
    /// Soma das peças com custo fechado. Com pendência é parcial: confira [`Self::pendentes`].
    pub fn custo(&self) -> Valor {
        self.somar(CustoItem::custo)
    }
    pub fn margem(&self) -> Valor {
        self.somar(CustoItem::margem)
    }
    pub fn preco(&self) -> Valor {
        self.somar(CustoItem::preco)
    }
    pub fn pendentes(&self) -> usize {
        self.pecas.iter().filter(|p| p.custo.pendente()).count()
    }
    pub fn usa_exemplo(&self) -> bool {
        self.pecas.iter().any(|p| p.custo.usa_exemplo())
    }

    /// O custo de cada linha de `rows`, a lista da montagem levantada, em qualquer nível. Na estruturada, as
    /// linhas de dentro repartem o valor do subconjunto delas.
    pub fn por_linha(&self, dir: Option<&Path>, rows: &[BomRow]) -> Vec<CustoLinha> {
        let mut out = vec![CustoLinha::default(); rows.len()];
        let tudo: HashMap<&str, Valor> = self.pecas.iter().map(|p| (p.peca.key.as_str(), p.custo.custo().unwrap_or_default())).collect();
        self.descer(rows, 0..rows.len(), 0, 1, &tudo, dir, &mut out);
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn descer(&self, rows: &[BomRow], faixa: std::ops::Range<usize>, nivel: usize, vezes: u32, bolo: &HashMap<&str, Valor>, topo: Option<&Path>, out: &mut [CustoLinha]) {
        let irmas: Vec<usize> = faixa.clone().filter(|i| rows[*i].depth == nivel).collect();
        // quanto de cada peça única há em cada linha irmã
        let usos: Vec<HashMap<String, u64>> = irmas
            .iter()
            .map(|i| {
                let r = &rows[*i];
                let n = vezes.saturating_mul(r.qty);
                if !r.sub {
                    return HashMap::from([(r.key.clone(), u64::from(n))]);
                }
                let mut f = vec![];
                match load_sub(&r.path) {
                    Some(s) => flat(&s, r.path.parent(), n, 1, &mut f),
                    None => return HashMap::from([(r.key.clone(), 1)]),
                }
                f.iter().map(|(p, q, _, c)| (key_of(topo, p, c), u64::from(*q))).collect()
            })
            .collect();
        let mut fatias: Vec<HashMap<&str, Valor>> = vec![HashMap::new(); irmas.len()];
        for (chave, valor) in bolo {
            let pesos: Vec<u64> = usos.iter().map(|u| u.get(*chave).copied().unwrap_or(0)).collect();
            for (f, v) in fatias.iter_mut().zip(repartir(*valor, &pesos)) {
                f.insert(chave, v);
            }
        }
        for (k, i) in irmas.iter().enumerate() {
            let dentro: Vec<&CustoPeca> = self.pecas.iter().filter(|p| usos[k].contains_key(&p.peca.key)).collect();
            let pendentes: Vec<String> = dentro.iter().filter(|p| p.custo.pendente()).map(|p| p.peca.nome.clone()).collect();
            let fora = dentro.iter().all(|p| p.custo.fora);
            let soma = fenkra_custos::somar(dentro.iter().filter_map(|p| fatias[k].get(p.peca.key.as_str()).copied()));
            out[*i] = CustoLinha { unidades: u64::from(vezes) * u64::from(rows[*i].qty) * u64::from(self.conjuntos), custo: soma.filter(|_| pendentes.is_empty() && !fora), pendentes, fora, exemplo: dentro.iter().any(|p| p.custo.usa_exemplo()) };
            let fim = irmas.get(k + 1).copied().unwrap_or(faixa.end);
            if i + 1 < fim {
                self.descer(rows, i + 1..fim, nivel + 1, vezes.saturating_mul(rows[*i].qty), &fatias[k], topo, out);
            }
        }
    }
}
