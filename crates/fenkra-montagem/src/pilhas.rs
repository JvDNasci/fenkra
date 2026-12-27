// SPDX-License-Identifier: LGPL-2.1-or-later
//! Pilha de fixadores como objeto recalculável (B98).
//!
//! O preenchimento de furos ([`crate::fixadores`]) insere peças soltas. Aqui cada conjunto de parafuso,
//! arruelas e porca ganha uma [`Pilha`], guardada na montagem, que sabe de qual furo veio e o que a
//! pessoa pediu. [`recalcular`] compara o que os furos dizem agora com o que a pilha fez da última vez:
//!
//! - o furo é achado pelo comando dele e pela posição entre os centros desse comando. Se o comando
//!   tem o mesmo número de centros, o furo mudou de lugar e o fixador vai junto; com menos centros, o
//!   ponto foi apagado e o fixador sai com ele;
//! - com "seguir o furo", o tamanho vem do diâmetro do furo; com "atualizar o comprimento", vem da pega
//!   e da série; com "trocar junto", arruela e porca acompanham o tamanho do parafuso;
//! - o que não cabe não some em silêncio: vira um [`Diagnostico`] de erro na linha da pilha.
//!
//! A troca refaz as peças da pilha. Quem chama guarda um passo de desfazer antes, então mudar o furo
//! de M6 para M8 volta inteiro com um desfazer.
//!
//! Uma pilha **manual** nasce de um ponto clicado numa face, sem furo. O automático não toca nela: só
//! mover o ponto ou editar a linha muda alguma coisa.
//!
//! Uma pilha pode pertencer a um conjunto ([`crate::conjuntos`], B375): é o conjunto que diz o parafuso
//! e as pilhas item a item. Ponto e vetor de conjunto são pilhas manuais com `pega_auto`: a pega vem da
//! reta que atravessa as peças, e o comprimento acompanha. O prendedor fica no 3D atravessando as peças
//! de propósito, porque o furo será feito na hora.

use crate::fixadores::{coletar_furos, colineares, comprimento_da_serie, inserir_pecas, mais_proximo, medir, pilhas_pedidas, reconhecer, um_por_componente, Furo, Medida, OpcoesFixadores, Recusa, RelatorioFixadores, ENGAJAMENTO_PADRAO, GRUPO};
use crate::load::PartCache;
use crate::*;
use fenkra_solidos::biblioteca::Biblioteca;
use serde::{Deserialize, Serialize};
use std::path::Path;

fn sim() -> bool {
    true
}

fn engajamento_padrao() -> f64 {
    ENGAJAMENTO_PADRAO
}

fn rosca_alem_padrao() -> f64 {
    crate::fixadores::ROSCA_ALEM_PORCA_PADRAO
}

fn vao_padrao() -> f64 {
    VAO_PADRAO
}

/// Um item de pilha: arruela ou porca de qualquer família.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ItemPilha {
    pub familia: String,
    /// tamanho próprio; `None` acompanha o parafuso
    #[serde(default)]
    pub tamanho: Option<String>,
}

/// Vão de ar que ainda conta como a mesma pega, em mm: folga de montagem entre duas peças.
pub const VAO_PADRAO: f64 = 1.;

/// De onde a pilha sai, no sistema da peça da âncora.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Ancora {
    pub comp: Id,
    /// comando do furo; `Id(0)` no ponto manual
    pub feature: Id,
    pub indice: usize,
    /// centros do comando na última vez: distingue furo movido de ponto apagado
    pub irmaos: usize,
    pub pos: V3,
    /// sentido para dentro do material
    pub dir: V3,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Pilha {
    pub id: Id,
    pub nome: String,
    pub ancora: Ancora,
    /// ponto dado à mão: o automático não toca
    #[serde(default)]
    pub manual: bool,
    pub familia: String,
    pub tamanho: String,
    pub comprimento: f64,
    pub arruela: bool,
    pub porca: bool,
    pub familia_arruela: String,
    pub familia_porca: String,
    /// tamanho da arruela e da porca, quando não acompanham o parafuso
    #[serde(default)]
    pub tam_acessorios: Option<String>,
    #[serde(default)]
    pub folga: u8,
    #[serde(default = "sim")]
    pub travar_giro: bool,
    /// componentes da pilha, com o parafuso primeiro
    pub pecas: Vec<Id>,
    /// restrições que a própria pilha criou: refazer troca só estas. Vazio em arquivo antigo
    #[serde(default)]
    pub restricoes: Vec<Id>,
    #[serde(default = "sim")]
    pub seguir_furo: bool,
    #[serde(default = "sim")]
    pub atualizar_comprimento: bool,
    #[serde(default = "sim")]
    pub trocar_junto: bool,
    /// múltiplos do diâmetro de rosca engajada em furo roscado
    #[serde(default = "engajamento_padrao")]
    pub engajamento: f64,
    /// passos de rosca que sobram além da porca
    #[serde(default = "rosca_alem_padrao")]
    pub rosca_alem_porca: f64,
    /// espessura presa no ponto manual
    #[serde(default)]
    pub pega_manual: f64,
    /// o que as peças de hoje representam: mudou, refaz
    #[serde(default)]
    pub assinatura: String,
    /// conjunto que manda nesta pilha (B375)
    #[serde(default)]
    pub conjunto: Option<Id>,
    /// pilhas item a item, da cabeça para a peça e da peça para a ponta. Com elas, `arruela` e `porca`
    /// não valem
    #[serde(default)]
    pub superior: Option<Vec<ItemPilha>>,
    #[serde(default)]
    pub inferior: Option<Vec<ItemPilha>>,
    /// ponto ou vetor: a pega sai da reta que cruza as peças, não de `pega_manual`
    #[serde(default)]
    pub pega_auto: bool,
    /// maior vão de ar dentro da pega, em mm
    #[serde(default = "vao_padrao")]
    pub vao: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Nivel {
    Ok,
    Aviso,
    Erro,
}

/// Como está um ponto depois do recálculo.
#[derive(Clone, PartialEq, Debug)]
pub struct Diagnostico {
    pub pilha: Id,
    pub nivel: Nivel,
    pub texto: String,
}

/// O que mudou num recálculo.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Recalculo {
    pub diagnosticos: Vec<Diagnostico>,
    pub refeitas: usize,
    pub removidas: usize,
}

impl Recalculo {
    fn dizer(&mut self, pilha: Id, nivel: Nivel, texto: String) {
        self.diagnosticos.push(Diagnostico { pilha, nivel, texto });
    }

    pub fn de(&self, pilha: Id) -> Option<&Diagnostico> {
        self.diagnosticos.iter().find(|d| d.pilha == pilha)
    }
}

impl Pilha {
    fn opcoes(&self, comps: Vec<Id>) -> OpcoesFixadores {
        OpcoesFixadores {
            familia_parafuso: self.familia.clone(),
            familia_arruela: self.familia_arruela.clone(),
            familia_porca: self.familia_porca.clone(),
            arruela: self.arruela,
            porca: self.porca,
            folga: self.folga,
            componentes: comps,
            travar_giro: self.travar_giro,
            comprimento: (!self.atualizar_comprimento).then_some(self.comprimento),
            tam_acessorios: self.tam_acessorios.clone(),
            engajamento: self.engajamento,
            rosca_alem_porca: self.rosca_alem_porca,
            superior: self.superior.clone(),
            inferior: self.inferior.clone(),
            ..Default::default()
        }
    }

    /// Mesmo parafuso: é o que a tabela pinta da mesma cor.
    pub fn equivalente(&self, o: &Pilha) -> bool {
        self.familia == o.familia && self.tamanho == o.tamanho && (self.comprimento - o.comprimento).abs() < 1e-9
    }

    pub fn rotulo(&self) -> String {
        format!("{}x{}", self.tamanho, crate::fixadores::num(self.comprimento))
    }
}

fn assinatura(a: &Assembly, comp: Id, md: &Medida, p: &Pilha, tamanho: &str) -> String {
    let pl = a.node(comp).map(|n| n.placement).unwrap_or_default();
    let (e, u) = (pl.to_local(md.entrada), unit(pl.inverse().dir(md.u)));
    let r = |x: f64| (x * 100.).round() / 100. + 0.;
    let base = format!("{}|{tamanho}|{}|{}|{:?}|{}|{:?}|{}|{}|{:?}|{:?}", p.familia, r(md.comprimento), !md.inf.is_empty(), md.sup.first().map(|i| r(i.altura)), p.arruela, p.tam_acessorios, p.familia_arruela, p.familia_porca, e.map(r), u.map(r));
    let saida = pl.to_local(md.saida).map(r);
    if p.superior.is_none() && p.inferior.is_none() {
        // sem a face de saída, a chapa que engrossa sem mudar o comprimento deixava a porca dentro dela
        return if md.inf.is_empty() { base } else { format!("{base}|{saida:?}") };
    }
    let lista = |v: &[crate::fixadores::ItemMedido]| v.iter().map(|i| format!("{}:{}", i.familia, i.tamanho)).collect::<Vec<_>>().join(",");
    format!("{base}|{}|{}|{saida:?}|{}|{}", lista(&md.sup), lista(&md.inf), md.c_ent.0, md.c_sai.0)
}

/// Quantos centros tem cada comando de furo, por (componente, comando).
pub(crate) fn contar_irmaos(furos: &[Furo]) -> HashMap<(Id, Id), usize> {
    let mut n = HashMap::new();
    for f in furos {
        *n.entry((f.comp, f.feature)).or_insert(0) += 1;
    }
    n
}

/// Guarda a pilha que o preenchimento acabou de inserir. `irmaos` conta todos os furos lidos, não só os
/// da pilha: sem isso o primeiro recálculo corrigia a âncora e gastava um desfazer (B621).
#[allow(clippy::too_many_arguments)]
pub(crate) fn registrar(a: &mut Assembly, furos: &[Furo], irmaos: &HashMap<(Id, Id), usize>, md: &Medida, tamanho: &str, op: &OpcoesFixadores, pecas: Vec<Id>, rotulo: &str) {
    let f = furos.iter().find(|f| f.comp == md.c_ent).unwrap_or(&furos[0]);
    let irmaos = irmaos.get(&(f.comp, f.feature)).copied().unwrap_or(f.indice + 1);
    let id = a.alloc();
    let mut p = Pilha {
        id,
        nome: rotulo.to_string(),
        ancora: Ancora { comp: f.comp, feature: f.feature, indice: f.indice, irmaos, pos: f.local.0, dir: f.local.1 },
        manual: false,
        familia: op.familia_parafuso.clone(),
        tamanho: tamanho.to_string(),
        comprimento: md.comprimento,
        arruela: op.arruela,
        porca: op.porca,
        familia_arruela: op.familia_arruela.clone(),
        familia_porca: op.familia_porca.clone(),
        tam_acessorios: op.tam_acessorios.clone(),
        folga: op.folga,
        travar_giro: op.travar_giro,
        restricoes: a.mates.iter().filter(|m| pecas.contains(&m.a.comp) || pecas.contains(&m.b.comp)).map(|m| m.id).collect(),
        pecas,
        seguir_furo: true,
        atualizar_comprimento: op.comprimento.is_none(),
        trocar_junto: op.tam_acessorios.is_none(),
        engajamento: op.engajamento,
        rosca_alem_porca: op.rosca_alem_porca,
        pega_manual: 0.,
        assinatura: String::new(),
        conjunto: None,
        superior: op.superior.clone(),
        inferior: op.inferior.clone(),
        pega_auto: false,
        vao: VAO_PADRAO,
    };
    p.assinatura = assinatura(a, f.comp, md, &p, tamanho);
    a.pilhas.push(p);
}

/// Tira as peças da pilha da montagem, com as restrições delas.
fn tirar_pecas(a: &mut Assembly, pecas: &[Id]) {
    a.nodes.retain(|n| !pecas.contains(&n.id));
    a.mates.retain(|m| !pecas.contains(&m.a.comp) && !pecas.contains(&m.b.comp));
}

/// A restrição foi feita pela pilha? Arquivo antigo não guardou a lista: ali vale que a pilha nunca
/// grava o clique, e que ela nunca se prende à origem.
fn da_pilha(p: &Pilha, m: &Mate) -> bool {
    if !p.restricoes.is_empty() {
        return p.restricoes.contains(&m.id);
    }
    m.a.pick.is_none() && m.b.pick.is_none() && m.a.comp != ORIGEM && m.b.comp != ORIGEM
}

/// Quem herda o id de cada peça antiga, na ordem: o parafuso sempre é o primeiro; depois quem usa o
/// mesmo arquivo; e, com o mesmo número de peças, a mesma posição na pilha, que é a troca de tamanho.
/// Peça sem herdeira saiu de verdade, como a arruela desligada.
fn herdeiras(velhas: &[(Id, NodeKind)], novas: &[(Id, NodeKind)]) -> Vec<(Id, Id)> {
    let mut pares: Vec<(Id, Id)> = vec![];
    let livre = |pares: &[(Id, Id)], v: Id, n: Id| !pares.iter().any(|p| p.0 == v || p.1 == n);
    if let (Some(v), Some(n)) = (velhas.first(), novas.first()) {
        pares.push((v.0, n.0));
    }
    for (v, kv) in velhas {
        if let Some((n, _)) = novas.iter().find(|(n, kn)| kn == kv && livre(&pares, *v, *n)) {
            pares.push((*v, *n));
        }
    }
    if velhas.len() == novas.len() {
        for (v, n) in velhas.iter().zip(novas) {
            if livre(&pares, v.0, n.0) {
                pares.push((v.0, n.0));
            }
        }
    }
    pares
}

/// A peça nova passa a ser a antiga: mesmo id e o que a pessoa ajustou nela.
fn herdar(a: &mut Assembly, velho: &Node, novo: Id) {
    if let Some(n) = a.node_mut(novo) {
        n.id = velho.id;
        n.visible = velho.visible;
        n.color = velho.color;
        n.number = velho.number;
        n.mode = velho.mode;
    }
    for m in &mut a.mates {
        for r in [&mut m.a, &mut m.b] {
            if r.comp == novo {
                r.comp = velho.id;
            }
        }
    }
}

/// Apaga a pilha e o que ela pôs na montagem.
pub fn apagar(a: &mut Assembly, id: Id) {
    if let Some(p) = a.pilhas.iter().find(|p| p.id == id).cloned() {
        tirar_pecas(a, &p.pecas);
        a.pilhas.retain(|x| x.id != id);
    }
}

/// Pilha à qual o componente pertence.
pub fn da_peca(a: &Assembly, comp: Id) -> Option<Id> {
    a.pilhas.iter().find(|p| p.pecas.contains(&comp)).map(|p| p.id)
}

fn pasta_dos_fixadores(a: &mut Assembly) -> Id {
    match a.nodes.iter().find(|n| matches!(n.kind, NodeKind::Group) && n.name == GRUPO) {
        Some(n) => n.id,
        None => a.add_group(GRUPO, None),
    }
}

/// O furo da âncora hoje: o mesmo lugar, ou o mesmo índice se o comando não perdeu centro. `None`
/// quando o ponto foi apagado.
fn achar_furo<'a>(an: &Ancora, furos: &'a [Furo]) -> Option<&'a Furo> {
    let irmaos: Vec<&Furo> = furos.iter().filter(|f| f.comp == an.comp && f.feature == an.feature).collect();
    let perto = |f: &&&Furo| (0..3).map(|k| (f.local.0[k] - an.pos[k]).powi(2)).sum::<f64>() < 1e-4;
    irmaos.iter().find(perto).copied().or_else(|| (irmaos.len() >= an.irmaos).then(|| irmaos.iter().find(|f| f.indice == an.indice).copied()).flatten())
}

/// Troca as peças da pilha `p` pelas de `md` e grava a pilha.
fn refazer(a: &mut Assembly, dir: &Path, lib: &Biblioteca, mut p: Pilha, md: &Medida, desig: &str, op: &OpcoesFixadores) -> Result<(), String> {
    let fam = lib.familia(&p.familia).ok_or("família desconhecida")?;
    let t = fam.tamanho(desig).ok_or("tamanho desconhecido")?;
    // o que a pessoa fez nas peças da pilha não é da pilha: fica de fora do refazer
    let velhas: Vec<Node> = p.pecas.iter().filter_map(|c| a.node(*c).cloned()).collect();
    let toca = |m: &Mate| p.pecas.contains(&m.a.comp) || p.pecas.contains(&m.b.comp);
    let manuais: Vec<Mate> = a.mates.iter().filter(|m| toca(m) && !da_pilha(&p, m)).cloned().collect();
    tirar_pecas(a, &p.pecas);
    let pasta = pasta_dos_fixadores(a);
    let mut rel = RelatorioFixadores::default();
    let mut arquivos = HashMap::new();
    let novas = inserir_pecas(a, dir, lib, md, fam, t, op, pasta, &mut arquivos, &mut rel)?;
    // as restrições novas são as que tocam as peças novas, antes de qualquer troca de id
    p.restricoes = a.mates.iter().filter(|m| novas.contains(&m.a.comp) || novas.contains(&m.b.comp)).map(|m| m.id).collect();
    let tipo = |n: &Node| (n.id, n.kind.clone());
    let lista_nova: Vec<(Id, NodeKind)> = novas.iter().filter_map(|c| a.node(*c).map(tipo)).collect();
    let pares = herdeiras(&velhas.iter().map(tipo).collect::<Vec<_>>(), &lista_nova);
    for (v, n) in &pares {
        if let Some(velho) = velhas.iter().find(|x| x.id == *v) {
            herdar(a, velho, *n);
        }
    }
    p.pecas = novas.iter().map(|n| pares.iter().find(|x| x.1 == *n).map_or(*n, |x| x.0)).collect();
    // a restrição manual volta se as peças dela ainda existem; a de peça que saiu vai junto com ela
    let existe = |a: &Assembly, c: Id| c == ORIGEM || a.node(c).is_some();
    let voltam: Vec<Mate> = manuais.into_iter().filter(|m| existe(a, m.a.comp) && existe(a, m.b.comp)).collect();
    a.mates.extend(voltam);
    p.tamanho = desig.to_string();
    p.comprimento = md.comprimento;
    p.nome = p.rotulo();
    p.assinatura = assinatura(a, p.ancora.comp, md, &p, desig);
    if let Some(q) = a.pilhas.iter_mut().find(|q| q.id == p.id) {
        *q = p;
    }
    Ok(())
}

/// Onde a peça está; a origem da montagem é o próprio mundo.
fn lugar_de(a: &Assembly, comp: Id) -> Result<Placement, String> {
    if comp == ORIGEM {
        return Ok(Placement::default());
    }
    Ok(a.node(comp).ok_or("a peça do ponto saiu da montagem")?.placement)
}

/// Trecho de material que a reta cruza, em mm ao longo dela.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Trecho {
    pub comp: Id,
    pub ini: f64,
    pub fim: f64,
}

/// Junta os parâmetros de corte de uma forma em trechos: entrada e saída se alternam. Dois cortes
/// quase iguais são o mesmo ponto (a reta passou numa aresta); um corte sem par fica de fora.
pub(crate) fn trechos_da_forma(comp: Id, cortes: &[f64]) -> Vec<Trecho> {
    let mut t: Vec<f64> = vec![];
    for c in cortes {
        if t.last().is_none_or(|u| c - u > 1e-6) {
            t.push(*c);
        }
    }
    t.chunks(2).filter(|p| p.len() == 2).map(|p| Trecho { comp, ini: p[0], fim: p[1] }).collect()
}

/// Material que a reta (`p`, `u`, no mundo) cruza, em ordem. Fixadores não contam: a pega é das peças.
pub fn trechos_na_reta(a: &Assembly, dir: &Path, cache: &mut PartCache, p: V3, u: V3) -> Vec<Trecho> {
    let hardware: Vec<Id> = a.pilhas.iter().flat_map(|q| q.pecas.iter().copied()).collect();
    let mut v = vec![];
    for n in a.nodes.iter().filter(|n| crate::view::shown(a, n.id) && !hardware.contains(&n.id)) {
        let NodeKind::Part { path } = &n.kind else { continue };
        let Ok(lp) = cache.get(&crate::load::full_path(Some(dir), path), true) else { continue };
        if lp.doc.props.part_type == fenkra_core::PartType::Hardware {
            continue;
        }
        let Some(forma) = lp.shape.as_ref() else { continue };
        let (q, d) = (n.placement.to_local(p), unit(n.placement.dir_to_local(u)));
        if let Ok(c) = forma.ray_hits(q, d) {
            v.extend(trechos_da_forma(n.id, &c));
        }
    }
    v.sort_by(|x, y| x.ini.total_cmp(&y.ini));
    v
}

/// O bloco de material que a pilha prende: trechos seguidos com vão de no máximo `vao`. Vale o bloco
/// que contém o ponto; senão o primeiro à frente dele, e só por último o que ficou para trás.
pub fn bloco_da_pega(trechos: &[Trecho], vao: f64) -> Option<(Trecho, Trecho)> {
    let mut blocos: Vec<(Trecho, Trecho)> = vec![];
    for t in trechos {
        match blocos.last_mut() {
            Some(b) if t.ini - b.1.fim <= vao => {
                if t.fim >= b.1.fim {
                    b.1 = *t;
                }
            }
            _ => blocos.push((*t, *t)),
        }
    }
    let tol = 1e-6;
    let contem = blocos.iter().find(|b| b.0.ini <= tol && b.1.fim >= -tol);
    contem.or_else(|| blocos.iter().find(|b| b.0.ini > 0.)).or(blocos.last()).copied()
}

/// Medida de um ponto ou vetor. Com `cache` e `pega_auto` a pega vem da reta; sem eles, de
/// `pega_manual`, contada do próprio ponto.
fn medida_manual(a: &Assembly, p: &Pilha, lib: &Biblioteca, dir: &Path, cache: Option<&mut PartCache>, avisos: &mut Vec<String>) -> Result<Medida, String> {
    let pl = lugar_de(a, p.ancora.comp)?;
    let (ponto, u) = (pl.point(p.ancora.pos), unit(pl.dir(p.ancora.dir)));
    let acess = p.tam_acessorios.as_deref().unwrap_or(&p.tamanho);
    let (sup, inf) = pilhas_pedidas(lib, &p.opcoes(vec![]), acess, false, &p.nome, avisos);
    let ao_longo = |k: f64| [0, 1, 2].map(|i| ponto[i] + u[i] * k);
    let (mut entrada, mut saida, mut pega) = (ponto, ao_longo(p.pega_manual), p.pega_manual);
    let (mut c_ent, mut c_sai) = (p.ancora.comp, p.ancora.comp);
    if let (true, Some(cache)) = (p.pega_auto, cache) {
        match bloco_da_pega(&trechos_na_reta(a, dir, cache, ponto, u), p.vao) {
            Some((i, f)) => {
                (entrada, saida, pega) = (ao_longo(i.ini), ao_longo(f.fim), f.fim - i.ini);
                (c_ent, c_sai) = (i.comp, f.comp);
            }
            None => avisos.push("a reta não cruza nenhuma peça: a pega fica zero".to_string()),
        }
    }
    let w1: f64 = sup.iter().map(|i| i.altura).sum();
    let w2: f64 = inf.iter().map(|i| i.altura).sum();
    let mut falhas = vec![];
    let fam = lib.familia(&p.familia).ok_or("família desconhecida")?;
    let t = fam.tamanho(&p.tamanho).ok_or_else(|| format!("{} não tem o tamanho {}", fam.norma, p.tamanho))?;
    let serie = fam.comprimentos_de(t);
    let precisa = pega + w1 + w2;
    let comprimento = if p.atualizar_comprimento {
        let folga = crate::fixadores::sobra_na_ponta(fam, t, p.rosca_alem_porca);
        comprimento_da_serie(&serie, precisa + folga, &p.nome, &fam.norma, &p.tamanho, &mut falhas).unwrap_or(p.comprimento)
    } else if p.conjunto.is_some() {
        mais_proximo(&serie, p.comprimento).unwrap_or(p.comprimento)
    } else {
        p.comprimento
    };
    if !inf.is_empty() && comprimento < precisa {
        falhas.push(format!("L{} não alcança a porca (pega + arruelas + porca = {} mm)", crate::fixadores::num(comprimento), crate::fixadores::num((precisa * 10.).round() / 10.)));
    }
    Ok(Medida { entrada, saida, u, c_ent, c_sai, roscada: false, sup, inf, w1, comprimento, falhas })
}

/// Cria uma pilha num ponto clicado, fora dos furos. `pos` e `dir_local` no sistema da peça, com
/// `dir_local` para dentro do material.
#[allow(clippy::too_many_arguments)]
pub fn adicionar_manual(a: &mut Assembly, dir: &Path, lib: &Biblioteca, comp: Id, pos: V3, dir_local: V3, familia: &str, tamanho: &str, comprimento: f64, op: &OpcoesFixadores, pega: f64) -> Result<Id, String> {
    let id = a.alloc();
    let mut p = Pilha {
        id,
        nome: String::new(),
        ancora: Ancora { comp, feature: Id(0), indice: 0, irmaos: 0, pos, dir: unit(dir_local) },
        manual: true,
        familia: familia.to_string(),
        tamanho: tamanho.to_string(),
        comprimento,
        arruela: op.arruela,
        porca: op.porca,
        familia_arruela: op.familia_arruela.clone(),
        familia_porca: op.familia_porca.clone(),
        tam_acessorios: None,
        folga: op.folga,
        travar_giro: op.travar_giro,
        pecas: vec![],
        restricoes: vec![],
        seguir_furo: false,
        atualizar_comprimento: false,
        trocar_junto: true,
        engajamento: op.engajamento,
        rosca_alem_porca: op.rosca_alem_porca,
        pega_manual: pega,
        assinatura: String::new(),
        conjunto: None,
        superior: None,
        inferior: None,
        pega_auto: false,
        vao: VAO_PADRAO,
    };
    p.nome = p.rotulo();
    a.pilhas.push(p.clone());
    let md = medida_manual(a, &p, lib, dir, None, &mut vec![])?;
    let o = p.opcoes(vec![]);
    refazer(a, dir, lib, p, &md, tamanho, &o)?;
    Ok(id)
}

/// Move o ponto de uma pilha manual.
pub fn mover_ponto(a: &mut Assembly, dir: &Path, lib: &Biblioteca, id: Id, pos: V3) -> Result<(), String> {
    let Some(p) = a.pilhas.iter_mut().find(|p| p.id == id && p.manual) else { return Err("só o ponto manual se move à mão".into()) };
    p.ancora.pos = pos;
    let p = p.clone();
    let md = medida_manual(a, &p, lib, dir, None, &mut vec![])?;
    let o = p.opcoes(vec![]);
    let t = p.tamanho.clone();
    refazer(a, dir, lib, p, &md, &t, &o)
}

/// Põe na montagem a pilha de um ponto ou vetor de conjunto. A pilha já vem preenchida, sem peças.
pub(crate) fn criar_livre(a: &mut Assembly, dir: &Path, cache: &mut PartCache, lib: &Biblioteca, p: Pilha) -> Result<Id, String> {
    let (id, t) = (p.id, p.tamanho.clone());
    a.pilhas.push(p.clone());
    let feito = medida_manual(a, &p, lib, dir, Some(cache), &mut vec![]).and_then(|md| {
        let o = p.opcoes(vec![]);
        refazer(a, dir, lib, p, &md, &t, &o)
    });
    if feito.is_err() {
        a.pilhas.retain(|x| x.id != id);
    }
    feito.map(|()| id)
}

/// Põe na montagem a pilha do furo (`comp`, `feature`, `indice`), como o preenchimento faria. Devolve o
/// id dela. `op` traz o parafuso e as pilhas do conjunto.
#[allow(clippy::too_many_arguments)]
pub(crate) fn criar_no_furo(a: &mut Assembly, dir: &Path, cache: &mut PartCache, lib: &Biblioteca, op: &OpcoesFixadores, tamanho: &str, comp: Id, feature: Id, indice: usize) -> Result<Id, String> {
    let fam = lib.familia(&op.familia_parafuso).ok_or_else(|| format!("família desconhecida: {}", op.familia_parafuso))?;
    let t = fam.tamanho(tamanho).ok_or_else(|| format!("{} não tem o tamanho {tamanho}", fam.norma))?;
    let hardware: Vec<Id> = a.pilhas.iter().flat_map(|p| p.pecas.iter().copied()).collect();
    let comps: Vec<Id> = a.nodes.iter().filter(|n| matches!(n.kind, NodeKind::Part { .. }) && !hardware.contains(&n.id)).map(|n| n.id).collect();
    let mut rel = RelatorioFixadores::default();
    let furos = coletar_furos(a, dir, cache, &OpcoesFixadores { componentes: comps, ..op.clone() }, fam, &mut rel);
    let f = furos.iter().find(|f| f.comp == comp && f.feature == feature && f.indice == indice).ok_or("o furo não existe mais")?;
    let mut grupo: Vec<Furo> = furos.iter().filter(|x| colineares(f.boca, f.dir, x.boca, x.dir)).cloned().collect();
    um_por_componente(a, &mut grupo);
    let md = match medir(&grupo, lib, fam, t, tamanho, op, &mut rel.avisos) {
        Ok(m) => m,
        Err(Recusa::Mostrar(m)) => return Err(m),
        Err(Recusa::Calar) => return Err(format!("{} sem série de comprimentos", fam.norma)),
    };
    let pasta = pasta_dos_fixadores(a);
    let pecas = inserir_pecas(a, dir, lib, &md, fam, t, op, pasta, &mut HashMap::new(), &mut rel)?;
    let rotulo = format!("{tamanho}x{}", crate::fixadores::num(md.comprimento));
    registrar(a, &grupo, &contar_irmaos(&furos), &md, tamanho, op, pecas, &rotulo);
    a.pilhas.last().map(|p| p.id).ok_or_else(|| "pilha não registrada".to_string())
}

/// Recalcula uma pilha manual depois de editar a linha dela. O recálculo geral não passa por aqui.
fn refazer_manual(a: &mut Assembly, dir: &Path, cache: &mut PartCache, lib: &Biblioteca, p: Pilha, r: &mut Recalculo) {
    let (id, t) = (p.id, p.tamanho.clone());
    let mut avisos = vec![];
    let md = match medida_manual(a, &p, lib, dir, Some(cache), &mut avisos) {
        Ok(m) => m,
        Err(e) => return r.dizer(id, Nivel::Erro, e),
    };
    let o = p.opcoes(vec![]);
    if assinatura(a, p.ancora.comp, &md, &p, &t) != p.assinatura {
        match refazer(a, dir, lib, p, &md, &t, &o) {
            Ok(()) => r.refeitas += 1,
            Err(e) => return r.dizer(id, Nivel::Erro, e),
        }
    }
    match (md.falhas.first(), avisos.first()) {
        (Some(f), _) => r.dizer(id, Nivel::Erro, f.clone()),
        (None, Some(m)) => r.dizer(id, Nivel::Aviso, m.clone()),
        (None, None) => r.dizer(id, Nivel::Ok, String::new()),
    }
}

/// Acerta as pilhas com os furos de agora. Quem chama guarda o passo de desfazer antes.
pub fn recalcular(a: &mut Assembly, dir: &Path, cache: &mut PartCache, lib: &Biblioteca) -> Recalculo {
    let mut r = Recalculo::default();
    // peça apagada na árvore: a pilha sai junto, e o resto das peças dela também
    for p in a.pilhas.clone() {
        if p.pecas.iter().any(|c| a.node(*c).is_none()) || (a.node(p.ancora.comp).is_none() && p.ancora.comp != ORIGEM) {
            apagar(a, p.id);
            r.removidas += 1;
        }
    }
    let hardware: Vec<Id> = a.pilhas.iter().flat_map(|p| p.pecas.iter().copied()).collect();
    let comps: Vec<Id> = a.nodes.iter().filter(|n| matches!(n.kind, NodeKind::Part { .. }) && !hardware.contains(&n.id)).map(|n| n.id).collect();
    // ler os furos custa um recálculo da peça: uma vez por família e folga
    let mut lidos: HashMap<(String, u8), Vec<Furo>> = HashMap::new();
    for p in a.pilhas.clone() {
        if p.manual {
            refazer_manual(a, dir, cache, lib, p, &mut r);
            continue;
        }
        let id = p.id;
        let Some(fam) = lib.familia(&p.familia) else {
            r.dizer(id, Nivel::Erro, format!("família desconhecida: {}", p.familia));
            continue;
        };
        let furos = lidos.entry((p.familia.clone(), p.folga)).or_insert_with(|| coletar_furos(a, dir, cache, &p.opcoes(comps.clone()), fam, &mut RelatorioFixadores::default()));
        let Some(f) = achar_furo(&p.ancora, furos).cloned() else {
            apagar(a, id);
            r.removidas += 1;
            continue;
        };
        let irmaos = furos.iter().filter(|x| x.comp == f.comp && x.feature == f.feature).count();
        let mut grupo: Vec<Furo> = furos.iter().filter(|x| colineares(f.boca, f.dir, x.boca, x.dir)).cloned().collect();
        um_por_componente(a, &mut grupo);
        let lido = f.tamanho.clone().or_else(|| reconhecer(fam, f.diametro, p.folga).0);
        let desig = match (p.seguir_furo, lido) {
            (true, Some(t)) => t,
            (true, None) => {
                r.dizer(id, Nivel::Erro, format!("furo Ø{} sem tamanho compatível na família {}", crate::fixadores::num(f.diametro), fam.norma));
                continue;
            }
            (false, _) => p.tamanho.clone(),
        };
        let Some(t) = fam.tamanho(&desig) else {
            r.dizer(id, Nivel::Erro, format!("{} não tem o tamanho {desig}", fam.norma));
            continue;
        };
        // com "trocar junto" desligado, a arruela e a porca ficam no tamanho que tinham
        let mut p = p;
        if !p.trocar_junto && desig != p.tamanho && p.tam_acessorios.is_none() {
            p.tam_acessorios = Some(p.tamanho.clone());
        }
        if p.trocar_junto {
            p.tam_acessorios = None;
        }
        let op = p.opcoes(comps.clone());
        let mut avisos = vec![];
        let md = match medir(&grupo, lib, fam, t, &desig, &op, &mut avisos) {
            Ok(m) => m,
            Err(Recusa::Mostrar(m)) => {
                r.dizer(id, Nivel::Erro, m);
                continue;
            }
            Err(Recusa::Calar) => {
                r.dizer(id, Nivel::Erro, format!("{} sem série de comprimentos", fam.norma));
                continue;
            }
        };
        // a âncora segue o furo, mesmo quando as peças não precisam mudar
        let ancora = Ancora { comp: f.comp, feature: f.feature, indice: f.indice, irmaos, pos: f.local.0, dir: f.local.1 };
        let falhas = md.falhas.clone();
        let nova = assinatura(a, p.ancora.comp, &md, &p, &desig);
        p.ancora = ancora;
        if nova != p.assinatura {
            match refazer(a, dir, lib, p.clone(), &md, &desig, &op) {
                Ok(()) => r.refeitas += 1,
                Err(e) => {
                    r.dizer(id, Nivel::Erro, e);
                    continue;
                }
            }
        } else if let Some(q) = a.pilhas.iter_mut().find(|q| q.id == id) {
            q.ancora = p.ancora.clone();
        }
        if let Some(m) = falhas.first() {
            r.dizer(id, Nivel::Erro, m.clone());
        } else if let Some(m) = avisos.first() {
            r.dizer(id, Nivel::Aviso, m.clone());
        } else if !p.seguir_furo && f.tamanho.as_deref().is_some_and(|x| x != desig) {
            r.dizer(id, Nivel::Aviso, format!("o furo pede {}, a pilha segue em {desig}", f.tamanho.clone().unwrap_or_default()));
        } else if p.tam_acessorios.as_deref().is_some_and(|x| x != desig) {
            r.dizer(id, Nivel::Aviso, format!("arruela e porca seguem em {}", p.tam_acessorios.clone().unwrap_or_default()));
        } else {
            r.dizer(id, Nivel::Ok, String::new());
        }
    }
    crate::conjuntos::soltar_alvos_sem_pilha(a);
    r
}

/// Muda as pilhas `ids` com `f` e acerta o resultado. Quem chama guarda o passo de desfazer antes.
pub fn editar(a: &mut Assembly, dir: &Path, cache: &mut PartCache, lib: &Biblioteca, ids: &[Id], f: impl Fn(&mut Pilha)) -> Recalculo {
    for p in a.pilhas.iter_mut().filter(|p| ids.contains(&p.id)) {
        f(p);
    }
    recalcular(a, dir, cache, lib)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixadores::preencher_furos;
    use fenkra_core::{sketch::Curve, BoolOp, Document, Extent, Extrude, FeatureKind, Hole, HoleKind, OriginPlane, PlaneRef, Sketch, SketchData};
    use fenkra_solidos::biblioteca;
    use std::path::PathBuf;

    /// Placa 60 × 60 × `esp` com furos passantes de Ø`d` nos pontos dados.
    fn placa(esp: f64, d: f64, pontos: &[[f64; 2]], rosca: Option<f64>) -> Document {
        let mut doc = Document::new("Placa");
        let mut n = 7_300_000u64;
        let mut al = || {
            n += 1;
            Id(n)
        };
        let mut base = SketchData::default();
        base.add_rect(&mut al, [-30., -30.], [30., 30.], false);
        let sb = doc.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: base }));
        doc.add_feature(FeatureKind::Extrude(Extrude { sketch: sb, op: BoolOp::Add, extent: Extent::Blind(esp.to_string()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
        let topo = doc.add_offset_plane(PlaneRef::Origin(OriginPlane::XY), &esp.to_string());
        let mut c = SketchData::default();
        for q in pontos {
            let p = c.add_point(&mut al, q[0], q[1]);
            c.add_curve(&mut al, Curve::Point { p }, false);
        }
        let sc = doc.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Datum(topo), data: c }));
        let (depth, thread) = match rosca {
            Some(prof) => (Extent::Blind(prof.to_string()), Some("M6".to_string())),
            None => (Extent::ThroughAll, None),
        };
        doc.add_feature(FeatureKind::Hole(Hole { sketch: sc, kind: HoleKind::Simples, diameter: d.to_string(), depth, thread, thread_modeled: false, standard: None, points: vec![], dir: None, reverse: false, tip: None, taper: "0".into(), left_hand: false, extra: Default::default() }));
        doc
    }

    fn pasta(nome: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fenkra_pilha_{nome}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn regravar(d: &Path, nome: &str, doc: &Document, c: &mut PartCache) {
        std::fs::write(d.join(nome), doc.to_json()).unwrap();
        c.forget(&d.join(nome));
    }

    /// Duas placas de `esp` empilhadas, com furos Ø6,6, e o preenchimento rodado.
    fn conjunto(d: &Path, esp: f64, pontos: &[[f64; 2]]) -> (Assembly, PartCache) {
        std::fs::write(d.join("a.fkp"), placa(esp, 6.6, pontos, None).to_json()).unwrap();
        std::fs::write(d.join("b.fkp"), placa(esp, 6.6, pontos, None).to_json()).unwrap();
        let mut a = Assembly::new("t");
        a.add_component("A", NodeKind::Part { path: "a.fkp".into() }, Placement { origin: [0., 0., esp], ..Default::default() }, None);
        a.add_component("B", NodeKind::Part { path: "b.fkp".into() }, Placement::default(), None);
        let mut c = PartCache::default();
        let r = preencher_furos(&mut a, Some(d), &mut c, &OpcoesFixadores::default()).unwrap();
        assert_eq!(r.fixadores, pontos.len(), "{:?}", r.avisos);
        (a, c)
    }

    fn nomes(a: &Assembly, p: &Pilha) -> Vec<String> {
        p.pecas.iter().map(|c| a.name_of(*c)).collect()
    }

    /// Restrição manual, com o clique gravado, entre o parafuso e a placa A.
    fn manual(a: &mut Assembly, parafuso: Id) -> Id {
        let comp = a.nodes.iter().find(|n| n.name == "A").unwrap().id;
        let g = Geom::Plane { p: [0.; 3], n: [1., 0., 0.] };
        a.add_mate(MateKind::Parallel, MateRef { comp, geom: g, pick: Some([1., 0., 0.]), viva: None }, MateRef { comp: parafuso, geom: g, pick: Some([1., 0., 0.]), viva: None })
    }

    #[test]
    fn refazer_guarda_os_ids_e_a_restricao_manual() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let d = pasta("ids");
        let (mut a, mut c) = conjunto(&d, 8., &[[0., 0.]]);
        let p = a.pilhas[0].clone();
        let m = manual(&mut a, p.pecas[0]);
        let j = {
            let f = crate::kin::JFrame::from_axis([0.; 3], [0., 0., 1.]);
            a.add_joint(crate::kin::JointKind::Revolute, crate::kin::JRef { comp: p.pecas[3], frame: f }, crate::kin::JRef { comp: p.pecas[0], frame: f })
        };
        a.node_mut(p.pecas[0]).unwrap().color = Some([1, 2, 3]);
        let auto = a.mates.iter().filter(|x| p.restricoes.contains(&x.id)).count();
        let r = editar(&mut a, &d, &mut c, biblioteca::publica(), &[p.id], |x| {
            x.seguir_furo = false;
            x.tamanho = "M5".into();
        });
        assert_eq!(r.refeitas, 1, "{r:?}");
        let q = a.pilhas[0].clone();
        assert_eq!(q.pecas, p.pecas, "cada peça continua com o id dela");
        assert_eq!(a.node(q.pecas[0]).unwrap().color, Some([1, 2, 3]));
        assert!(a.mates.iter().any(|x| x.id == m), "a restrição manual ficou");
        assert_eq!(a.mates.iter().filter(|x| q.restricoes.contains(&x.id)).count(), auto, "as da pilha foram trocadas, sem acumular");
        assert!(!q.restricoes.contains(&m));
        let junta = a.joints.iter().find(|x| x.id == j).unwrap();
        assert!(a.node(junta.a.comp).is_some() && a.node(junta.b.comp).is_some(), "a junta não fica apontando para o vazio");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn peca_que_sai_leva_so_a_restricao_dela() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let d = pasta("arruela");
        let (mut a, mut c) = conjunto(&d, 8., &[[0., 0.]]);
        let p = a.pilhas[0].clone();
        let no_parafuso = manual(&mut a, p.pecas[0]);
        let na_arruela = manual(&mut a, p.pecas[1]);
        let r = editar(&mut a, &d, &mut c, biblioteca::publica(), &[p.id], |x| x.arruela = false);
        assert_eq!(r.refeitas, 1, "{r:?}");
        let q = a.pilhas[0].clone();
        assert_eq!(q.pecas.len(), 2, "parafuso e porca");
        assert_eq!(q.pecas[0], p.pecas[0]);
        assert_eq!(q.pecas[1], p.pecas[3], "a porca usa o mesmo arquivo e fica com o id dela");
        assert!(a.mates.iter().any(|x| x.id == no_parafuso));
        assert!(!a.mates.iter().any(|x| x.id == na_arruela), "a arruela saiu de verdade");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn arquivo_antigo_sem_a_lista_reconhece_a_restricao_pelo_clique() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let d = pasta("antigo");
        let (mut a, mut c) = conjunto(&d, 8., &[[0., 0.]]);
        let p = a.pilhas[0].clone();
        let m = manual(&mut a, p.pecas[0]);
        a.pilhas[0].restricoes.clear();
        editar(&mut a, &d, &mut c, biblioteca::publica(), &[p.id], |x| {
            x.seguir_furo = false;
            x.tamanho = "M5".into();
        });
        assert!(a.mates.iter().any(|x| x.id == m));
        assert!(!a.pilhas[0].restricoes.is_empty(), "o refazer já deixa a lista gravada");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn preencher_registra_a_pilha_e_recalcular_sem_mudanca_nao_mexe_em_nada() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let d = pasta("parada");
        let (mut a, mut c) = conjunto(&d, 8., &[[0., 0.]]);
        assert_eq!(a.pilhas.len(), 1);
        let p = a.pilhas[0].clone();
        assert_eq!(p.tamanho, "M6");
        assert_eq!(p.pecas.len(), 4, "parafuso, duas arruelas e porca");
        let antes = a.clone();
        let r = recalcular(&mut a, &d, &mut c, biblioteca::publica());
        assert_eq!(r.refeitas, 0);
        assert_eq!(a.nodes, antes.nodes, "as peças continuam as mesmas");
        assert_eq!(r.de(p.id).unwrap().nivel, Nivel::Ok);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn furo_de_m6_para_m8_troca_parafuso_arruela_e_porca_com_um_desfazer() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let d = pasta("m8");
        let (mut a, mut c) = conjunto(&d, 8., &[[0., 0.]]);
        let antes = a.clone();
        assert!(nomes(&a, &a.pilhas[0]).iter().all(|n| n.contains("M6")), "{:?}", nomes(&a, &a.pilhas[0]));
        regravar(&d, "a.fkp", &placa(8., 9., &[[0., 0.]], None), &mut c);
        regravar(&d, "b.fkp", &placa(8., 9., &[[0., 0.]], None), &mut c);
        let r = recalcular(&mut a, &d, &mut c, biblioteca::publica());
        assert_eq!(r.refeitas, 1, "{:?}", r.diagnosticos);
        let p = &a.pilhas[0];
        assert_eq!(p.tamanho, "M8");
        assert_eq!(p.pecas.len(), 4);
        assert!(nomes(&a, p).iter().all(|n| n.contains("M8")), "{:?}", nomes(&a, p));
        assert_eq!(a.nodes.iter().filter(|n| n.name.contains("M6")).count(), 0, "nada de M6 sobrou");
        // o desfazer da montagem é uma cópia do estado: volta tudo de uma vez
        a = antes;
        assert!(nomes(&a, &a.pilhas[0]).iter().all(|n| n.contains("M6")));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn com_trocar_junto_desligado_arruela_e_porca_ficam_e_o_diagnostico_avisa() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let d = pasta("junto");
        let (mut a, mut c) = conjunto(&d, 8., &[[0., 0.]]);
        a.pilhas[0].trocar_junto = false;
        regravar(&d, "a.fkp", &placa(8., 9., &[[0., 0.]], None), &mut c);
        regravar(&d, "b.fkp", &placa(8., 9., &[[0., 0.]], None), &mut c);
        let r = recalcular(&mut a, &d, &mut c, biblioteca::publica());
        let p = &a.pilhas[0];
        let n = nomes(&a, p);
        assert!(n[0].contains("M8") && n[1..].iter().all(|x| x.contains("M6")), "{n:?}");
        assert_eq!(r.de(p.id).unwrap().nivel, Nivel::Aviso);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn sem_seguir_o_furo_o_tamanho_fica_e_o_comprimento_acompanha_a_pilha() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let d = pasta("pega");
        let (mut a, mut c) = conjunto(&d, 8., &[[0., 0.]]);
        let l0 = a.pilhas[0].comprimento;
        regravar(&d, "a.fkp", &placa(30., 6.6, &[[0., 0.]], None), &mut c);
        let id = a.nodes.iter().find(|n| n.name == "A").unwrap().id;
        a.node_mut(id).unwrap().placement.origin = [0., 0., 8.];
        let r = recalcular(&mut a, &d, &mut c, biblioteca::publica());
        assert_eq!(r.refeitas, 1, "{:?}", r.diagnosticos);
        assert!(a.pilhas[0].comprimento > l0 + 15., "a pega cresceu e o parafuso também");
        // com o comprimento travado, não acompanha, e o erro aparece
        a.pilhas[0].atualizar_comprimento = false;
        a.pilhas[0].comprimento = l0;
        a.pilhas[0].assinatura.clear();
        let r = recalcular(&mut a, &d, &mut c, biblioteca::publica());
        assert_eq!(a.pilhas[0].comprimento, l0);
        assert_eq!(r.de(a.pilhas[0].id).unwrap().nivel, Nivel::Erro, "a pega não cabe e isso é visível");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn chapa_que_engrossa_sem_mudar_o_comprimento_leva_a_porca() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let d = pasta("saida");
        let (mut a, mut c) = conjunto(&d, 8., &[[0., 0.]]);
        let l0 = a.pilhas[0].comprimento;
        let porca = a.pilhas[0].pecas[3];
        // arruela de baixo em z = 0 a −1,6; a porca começa ali
        assert!((a.node(porca).unwrap().placement.origin[2] + 1.6).abs() < 1e-6, "{:?}", a.node(porca).unwrap().placement);
        // a chapa de baixo ganha 1 mm para baixo: o parafuso ainda é o mesmo da série
        regravar(&d, "b.fkp", &placa(9., 6.6, &[[0., 0.]], None), &mut c);
        let b = a.nodes.iter().find(|n| n.name == "B").unwrap().id;
        a.node_mut(b).unwrap().placement.origin = [0., 0., -1.];
        let r = recalcular(&mut a, &d, &mut c, biblioteca::publica());
        assert_eq!(a.pilhas[0].comprimento, l0, "o caso só vale com o mesmo comprimento");
        assert_eq!(a.pilhas[0].pecas[3], porca);
        let z = a.node(porca).unwrap().placement.origin[2];
        assert!((z + 2.6).abs() < 1e-6, "a porca ficou em z = {z}, dentro da chapa; {:?}", r.diagnosticos);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn mover_o_ponto_do_furo_move_o_fixador_e_apagar_remove() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let d = pasta("ponto");
        let (mut a, mut c) = conjunto(&d, 8., &[[-15., 0.], [15., 0.]]);
        assert_eq!(a.pilhas.len(), 2);
        let segundo = a.pilhas.iter().find(|p| p.ancora.pos[0] > 0.).unwrap().id;
        let movidos = [[-15., 0.], [15., 12.]];
        regravar(&d, "a.fkp", &placa(8., 6.6, &movidos, None), &mut c);
        regravar(&d, "b.fkp", &placa(8., 6.6, &movidos, None), &mut c);
        let r = recalcular(&mut a, &d, &mut c, biblioteca::publica());
        assert_eq!((r.refeitas, r.removidas), (1, 0), "{:?}", r.diagnosticos);
        let p = a.pilhas.iter().find(|p| p.id == segundo).unwrap();
        let o = a.node(p.pecas[0]).unwrap().placement.origin;
        assert!((o[1] - 12.).abs() < 1e-6, "o parafuso foi com o furo: {o:?}");
        // apaga o ponto: sobra um furo, e o fixador do ponto apagado sai
        let n = a.nodes.len();
        regravar(&d, "a.fkp", &placa(8., 6.6, &[[-15., 0.]], None), &mut c);
        regravar(&d, "b.fkp", &placa(8., 6.6, &[[-15., 0.]], None), &mut c);
        let r = recalcular(&mut a, &d, &mut c, biblioteca::publica());
        assert_eq!(r.removidas, 1);
        assert_eq!(a.pilhas.len(), 1);
        assert_eq!(a.nodes.len(), n - 4);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn apagar_uma_peca_da_pilha_na_arvore_leva_a_pilha_inteira() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let d = pasta("arvore");
        let (mut a, mut c) = conjunto(&d, 8., &[[0., 0.]]);
        let parafuso = a.pilhas[0].pecas[0];
        assert_eq!(da_peca(&a, parafuso), Some(a.pilhas[0].id));
        a.delete(parafuso);
        recalcular(&mut a, &d, &mut c, biblioteca::publica());
        assert!(a.pilhas.is_empty());
        assert_eq!(a.nodes.iter().filter(|n| matches!(n.kind, NodeKind::Part { .. })).count(), 2, "só as placas");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn furo_roscado_abaixo_da_profundidade_e_engajamento_curto_vira_erro() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let d = pasta("rosca");
        std::fs::write(d.join("a.fkp"), placa(20., 5., &[[0., 0.]], Some(12.)).to_json()).unwrap();
        let mut a = Assembly::new("t");
        a.add_component("A", NodeKind::Part { path: "a.fkp".into() }, Placement::default(), None);
        let mut c = PartCache::default();
        let op = OpcoesFixadores { arruela: false, ..Default::default() };
        preencher_furos(&mut a, Some(&d), &mut c, &op).unwrap();
        let p = a.pilhas[0].clone();
        assert!(p.comprimento <= 12., "abaixo da profundidade: {}", p.comprimento);
        let r = recalcular(&mut a, &d, &mut c, biblioteca::publica());
        assert_eq!(r.de(p.id).unwrap().nivel, Nivel::Ok);
        // exigindo 3 × d, os 12 mm não bastam
        a.pilhas[0].engajamento = 3.;
        let r = recalcular(&mut a, &d, &mut c, biblioteca::publica());
        let g = r.de(p.id).unwrap();
        assert_eq!(g.nivel, Nivel::Erro);
        assert!(g.texto.contains("engaja"), "{}", g.texto);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn ponto_manual_nao_e_tocado_pelo_automatico_e_mover_move_o_fixador() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let d = pasta("manual");
        std::fs::write(d.join("a.fkp"), placa(8., 6.6, &[[0., 0.]], None).to_json()).unwrap();
        let mut a = Assembly::new("t");
        let comp = a.add_component("A", NodeKind::Part { path: "a.fkp".into() }, Placement::default(), None);
        let mut c = PartCache::default();
        let lib = biblioteca::publica();
        let op = OpcoesFixadores { arruela: true, porca: false, ..Default::default() };
        let id = adicionar_manual(&mut a, &d, lib, comp, [20., 20., 8.], [0., 0., -1.], "iso4762", "M5", 16., &op, 8.).unwrap();
        let p = a.pilhas.iter().find(|p| p.id == id).unwrap().clone();
        assert!(p.manual);
        assert_eq!(p.pecas.len(), 2);
        let n = a.nodes.clone();
        let r = recalcular(&mut a, &d, &mut c, lib);
        assert_eq!(r.refeitas, 0);
        assert_eq!(a.nodes, n, "o automático não toca no ponto manual");
        mover_ponto(&mut a, &d, lib, id, [-20., 20., 8.]).unwrap();
        let q = a.pilhas.iter().find(|p| p.id == id).unwrap();
        assert!((a.node(q.pecas[0]).unwrap().placement.origin[0] + 20.).abs() < 1e-6);
        apagar(&mut a, id);
        assert_eq!(a.nodes.iter().filter(|n| matches!(n.kind, NodeKind::Part { .. })).count(), 1);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn equivalentes_sao_o_mesmo_parafuso() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let d = pasta("equi");
        let (mut a, mut c) = conjunto(&d, 8., &[[-15., 0.], [15., 0.]]);
        assert!(a.pilhas[0].equivalente(&a.pilhas[1]));
        let id = a.pilhas[1].id;
        let r = editar(&mut a, &d, &mut c, biblioteca::publica(), &[id], |p| {
            p.atualizar_comprimento = false;
            p.comprimento = 40.;
        });
        assert_eq!(r.refeitas, 1, "{:?}", r.diagnosticos);
        assert!(!a.pilhas[0].equivalente(&a.pilhas[1]));
        let _ = std::fs::remove_dir_all(d);
    }
}
