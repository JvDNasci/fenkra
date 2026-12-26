// SPDX-License-Identifier: LGPL-2.1-or-later
//! B614: cota entre pontos escolhidos pelo objeto (furo, chumbador, eixo ou ponta de perfil, canto de
//! placa, ponto de esboço) e não por coordenada solta. A cota guarda o identificador; a posição é
//! procurada no modelo a cada desenho, então acompanha a peça e avisa quando o ponto some.
//!
//! Identificadores: `eixo:Pilar A`, `inicio:Viga#2`, `fim:Viga#2`, `furo:Furos#3` (também nos furos da
//! placa de extremidade), `chumbador:Base#1`, `canto:Placa#1`, `ponto:Esboço 1#12`.
//!
//! Na montagem o mesmo identificador leva o componente antes do objeto: `furo:Placa A/Furos#1`; em
//! subconjunto, o caminho inteiro (`eixo:Conjunto/Coluna/Pilar A`).

use crate::source::{Model, Models};
use crate::{arranjo, geometria, layout, Dim, DimKind, Drawing, Source, V2, V3};
use fenkra_core::{Document, FeatureKind, Id};
use fenkra_montagem::load::{full_path, PartCache};
use fenkra_montagem::view::shown;
use fenkra_montagem::{Assembly, NodeKind, Placement};
use fenkra_solidos::StructItem;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Que ponto do objeto.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Parte {
    /// centro de furo (recurso de furo ou placa de extremidade)
    Furo,
    /// centro de chumbador de uma placa de base
    Chumbador,
    /// ponto do eixo no meio do perfil (ou centro da placa)
    Eixo,
    Inicio,
    Fim,
    Canto,
    /// ponto de um esboço (vértice do perfil)
    Esboco,
}

impl Parte {
    const TODAS: [(Parte, &'static str); 7] = [
        (Parte::Furo, "furo"),
        (Parte::Chumbador, "chumbador"),
        (Parte::Eixo, "eixo"),
        (Parte::Inicio, "inicio"),
        (Parte::Fim, "fim"),
        (Parte::Canto, "canto"),
        (Parte::Esboco, "ponto"),
    ];

    pub fn nome(self) -> &'static str {
        Self::TODAS.iter().find(|x| x.0 == self).map_or("ponto", |x| x.1)
    }
}

/// O ponto escolhido, como a cota o guarda.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct RefPonto {
    pub parte: Parte,
    pub feature: Id,
    /// número do ponto no objeto, a partir de 1 (no esboço, o id do ponto)
    pub n: u64,
    /// quantos pontos o objeto tinha na escolha: se mudar, o número já não garante o mesmo ponto
    #[serde(default)]
    pub total: usize,
    /// na montagem, os ids dos componentes do topo até a peça (0 = sobra; em vista de peça, tudo 0)
    #[serde(default)]
    pub comp: Componentes,
}

/// Caminho de um componente: até quatro níveis de subconjunto.
pub type Componentes = [u64; 4];

/// Pontos de uma peça, calculados uma vez por carga.
#[derive(Default)]
pub struct Indice {
    pontos: HashMap<(Parte, Id), Vec<(u64, V3)>>,
    nomes: Vec<(Id, String)>,
    /// montagem: os pontos são os das peças, cada um no lugar do componente
    componentes: Vec<Componente>,
}

struct Componente {
    chave: Componentes,
    nome: String,
    lugar: Placement,
    peca: Arc<Indice>,
}

type Lidas = HashMap<(PathBuf, String), Arc<Indice>>;

impl Indice {
    pub fn novo(doc: &Document) -> Indice {
        let mut ix = Indice { nomes: doc.features.iter().map(|f| (f.id, f.name.clone())).collect(), ..Default::default() };
        ix.estrutura(doc);
        for h in fenkra_solidos::hole_table(doc) {
            let l = ix.pontos.entry((Parte::Furo, h.feature)).or_default();
            l.push((l.len() as u64 + 1, h.pos));
        }
        for (_, f) in doc.active_features() {
            if matches!(f.kind, FeatureKind::StructLigacao(_)) {
                for q in fenkra_solidos::ligacoes::chumbadores(doc, f.id).unwrap_or_default() {
                    let l = ix.pontos.entry((Parte::Chumbador, f.id)).or_default();
                    l.push((l.len() as u64 + 1, q));
                }
            }
        }
        ix.esbocos(doc);
        ix
    }

    /// Índice de uma montagem. Fica de fora o componente escondido, o que não é peça do programa e
    /// o subconjunto posto em posição flexível.
    fn montagem(parts: &mut PartCache, a: &Assembly, dir: Option<&Path>, ocultos: &[u64]) -> Indice {
        let mut ix = Indice::default();
        ix.entrar(parts, a, dir, ocultos, ([0; 4], 0, String::new(), Placement::default()), &mut Lidas::new());
        ix
    }

    fn entrar(&mut self, parts: &mut PartCache, a: &Assembly, dir: Option<&Path>, ocultos: &[u64], acima: (Componentes, usize, String, Placement), lidas: &mut Lidas) {
        let (chave, nivel, prefixo, base) = acima;
        for n in &a.nodes {
            if nivel >= chave.len() || !shown(a, n.id) || (nivel == 0 && ocultos.contains(&n.id.0)) {
                continue;
            }
            let mut chave = chave;
            chave[nivel] = n.id.0;
            let nome = format!("{prefixo}{}", n.name);
            let lugar = base.then(&n.placement);
            match &n.kind {
                NodeKind::Group => {}
                NodeKind::Part { path } => {
                    let arquivo = full_path(dir, path);
                    let config = a.config_de(n.id).to_string();
                    let onde = (arquivo.clone(), config.clone());
                    let peca = match lidas.get(&onde) {
                        Some(x) => x.clone(),
                        None => {
                            let Ok(doc) = parts.documento(&arquivo) else { continue };
                            let peca = if config.is_empty() {
                                Indice::novo(doc)
                            } else {
                                let Ok(doc) = doc.com_configuracao(&config) else { continue };
                                Indice::novo(&doc)
                            };
                            lidas.entry(onde).or_insert(Arc::new(peca)).clone()
                        }
                    };
                    self.componentes.push(Componente { chave, nome, lugar, peca });
                }
                NodeKind::SubAssembly { path } => {
                    if !a.flex_de(n.id).is_empty() {
                        continue;
                    }
                    let arquivo = full_path(dir, path);
                    let Some(sub) = std::fs::read_to_string(&arquivo).ok().and_then(|t| Assembly::from_json(&t).ok()) else { continue };
                    self.entrar(parts, &sub, arquivo.parent(), ocultos, (chave, nivel + 1, format!("{nome}/"), lugar), lidas);
                }
            }
        }
    }

    fn estrutura(&mut self, doc: &Document) {
        let mut itens = fenkra_solidos::structural_members(doc);
        itens.sort_by_key(|x| (x.feature, x.index));
        let vars = doc.eval_params().unwrap_or_default();
        for it in &itens {
            if !matches!(it.kind, StructItem::Member | StructItem::Plate) {
                continue;
            }
            let Some((lo, hi)) = it.shape.bbox() else { continue };
            let mundo = |x: f64, y: f64, z: f64| {
                let p = it.frame.point(x, y);
                [0, 1, 2].map(|i| p[i] + z * it.frame.normal[i])
            };
            let c = [0, 1, 2].map(|i| (lo[i] + hi[i]) / 2.);
            let somar = |ix: &mut Indice, parte: Parte, q: V3| {
                let l = ix.pontos.entry((parte, it.feature)).or_default();
                l.push((l.len() as u64 + 1, q));
            };
            if it.kind == StructItem::Member {
                somar(self, Parte::Eixo, mundo(c[0], c[1], c[2]));
                somar(self, Parte::Inicio, mundo(c[0], c[1], lo[2]));
                somar(self, Parte::Fim, mundo(c[0], c[1], hi[2]));
                continue;
            }
            somar(self, Parte::Eixo, mundo(c[0], c[1], lo[2]));
            for (x, y) in [(lo[0], lo[1]), (hi[0], lo[1]), (hi[0], hi[1]), (lo[0], hi[1])] {
                somar(self, Parte::Canto, mundo(x, y, lo[2]));
            }
            // os furos da placa de extremidade, na mesma ordem em que ela os abre
            let Some(FeatureKind::StructPlate(pl)) = doc.feature(it.feature).map(|f| &f.kind) else { continue };
            let Some(furos) = &pl.holes else { continue };
            let Ok(borda) = fenkra_solidos::profile::ev(&furos.edge, &vars, "distância do furo à borda") else { continue };
            let (px, py) = ((hi[0] - lo[0]) / 2. - borda, (hi[1] - lo[1]) / 2. - borda);
            for (sx, sy) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
                somar(self, Parte::Furo, mundo(c[0] + sx * px, c[1] + sy * py, lo[2]));
            }
        }
    }

    fn esbocos(&mut self, doc: &Document) {
        if !doc.active_features().any(|(_, f)| matches!(f.kind, FeatureKind::Sketch(_))) {
            return;
        }
        let vars = doc.eval_params().unwrap_or_default();
        let r = fenkra_solidos::recompute(doc);
        for viz in &r.sketches {
            let Some(FeatureKind::Sketch(sk)) = doc.feature(viz.feature).map(|f| &f.kind) else { continue };
            let Ok(es) = fenkra_solidos::profile::eval_sketch(&sk.data, &vars) else { continue };
            let mut l: Vec<(u64, V3)> = es.pts.iter().map(|(id, q)| (id.0, viz.frame.point(q[0], q[1]))).collect();
            l.sort_by_key(|x| x.0);
            self.pontos.insert((Parte::Esboco, viz.feature), l);
        }
    }

    fn nome(&self, id: Id) -> String {
        self.nomes.iter().find(|x| x.0 == id).map_or_else(|| "?".into(), |x| x.1.clone())
    }

    /// Identificadores da peça, com a posição em mm.
    pub fn listar(&self) -> Vec<(String, V3)> {
        if !self.componentes.is_empty() {
            let mut out = vec![];
            for c in &self.componentes {
                for (id, q) in c.peca.listar() {
                    let Some((parte, resto)) = id.split_once(':') else { continue };
                    out.push((format!("{parte}:{}/{resto}", c.nome), c.lugar.point(q)));
                }
            }
            return out;
        }
        let mut chaves: Vec<&(Parte, Id)> = self.pontos.keys().collect();
        chaves.sort_by_key(|k| (k.1, k.0.nome()));
        chaves.iter().flat_map(|k| self.pontos[*k].iter().map(move |(n, q)| (format!("{}:{}#{n}", k.0.nome(), self.nome(k.1)), *q))).collect()
    }

    /// Lê um identificador escrito (`parte:nome#n`; sem `#n` quando o objeto só tem um).
    pub fn ler(&self, texto: &str) -> Result<RefPonto, String> {
        let formato = || format!("ponto '{texto}': use parte:objeto#número, com parte furo, chumbador, eixo, inicio, fim, canto ou ponto");
        let (parte, resto) = texto.split_once(':').ok_or_else(formato)?;
        let parte = Parte::TODAS.iter().find(|x| x.1 == parte.trim()).map(|x| x.0).ok_or_else(formato)?;
        if !self.componentes.is_empty() {
            // o nome mais comprido que casa: um subconjunto e uma peça dele começam igual
            let achado = self.componentes.iter().filter_map(|c| Some((c, resto.trim().strip_prefix(c.nome.as_str())?.strip_prefix('/')?))).max_by_key(|x| x.0.nome.len());
            let Some((c, objeto)) = achado else {
                let nomes: Vec<&str> = self.componentes.iter().map(|c| c.nome.as_str()).collect();
                return Err(format!("ponto '{texto}': na montagem use parte:componente/objeto#número; os componentes são: {}", nomes.join(", ")));
            };
            let r = c.peca.ler(&format!("{}:{objeto}", parte.nome())).map_err(|e| format!("componente '{}': {e}", c.nome))?;
            return Ok(RefPonto { comp: c.chave, ..r });
        }
        let (nome, n) = match resto.rsplit_once('#').and_then(|(a, b)| Some((a, b.trim().parse::<u64>().ok()?))) {
            Some((a, b)) => (a.trim(), Some(b)),
            None => (resto.trim(), None),
        };
        let mut ids = self.nomes.iter().filter(|x| x.1 == nome).map(|x| x.0);
        let feature = ids.next().ok_or_else(|| format!("ponto '{texto}': a peça não tem objeto chamado '{nome}'"))?;
        if ids.next().is_some() {
            return Err(format!("ponto '{texto}': há dois objetos chamados '{nome}'; renomeie um deles"));
        }
        let lista = self.pontos.get(&(parte, feature)).ok_or_else(|| format!("ponto '{texto}': '{nome}' não tem {}", parte.nome()))?;
        let n = match n {
            Some(n) => n,
            None if lista.len() == 1 => lista[0].0,
            None => return Err(format!("ponto '{texto}': '{nome}' tem {} pontos desse tipo; escolha com #número", lista.len())),
        };
        let r = RefPonto { parte, feature, n, total: if parte == Parte::Esboco { 0 } else { lista.len() }, comp: [0; 4] };
        self.ponto(&r)?;
        Ok(r)
    }

    /// Onde o ponto está agora, no modelo.
    pub fn ponto(&self, r: &RefPonto) -> Result<V3, String> {
        if r.comp != [0; 4] || !self.componentes.is_empty() {
            let Some(c) = self.componentes.iter().find(|c| c.chave == r.comp) else {
                return Err("o ponto da cota sumiu: o componente não está mais visível na montagem".into());
            };
            let q = c.peca.ponto(&RefPonto { comp: [0; 4], ..*r }).map_err(|e| format!("componente '{}': {e}", c.nome))?;
            return Ok(c.lugar.point(q));
        }
        let nome = self.nome(r.feature);
        let Some(lista) = self.pontos.get(&(r.parte, r.feature)) else {
            return Err(format!("o ponto da cota sumiu: '{nome}' não existe mais ou está desativado"));
        };
        if r.total > 0 && r.total != lista.len() {
            return Err(format!("a quantidade de {} em '{nome}' mudou (eram {}, agora {}): escolha o ponto de novo", r.parte.nome(), r.total, lista.len()));
        }
        lista.iter().find(|x| x.0 == r.n).map(|x| x.1).ok_or_else(|| format!("o ponto da cota sumiu: '{nome}' não tem mais {} {}", r.parte.nome(), r.n))
    }
}

/// Índice da origem de uma vista.
pub fn indice(m: &mut Models, fonte: &Source) -> Result<Arc<Indice>, String> {
    let l = m.load(fonte);
    if let Some(ix) = l.pontos.get() {
        return Ok(ix.clone());
    }
    let a = match &l.model {
        Model::Part(doc) => return Ok(l.pontos.get_or_init(|| Arc::new(Indice::novo(doc))).clone()),
        Model::Asm(a) => (**a).clone(),
    };
    // o estado de exibição muda o lugar dos componentes na vista: os pontos vão junto
    let a = a.display_states.iter().find(|s| s.name == fonte.display_state).map_or_else(|| a.clone(), |st| a.with_state(st));
    let arquivo = m.full(&fonte.path);
    let ix = Arc::new(Indice::montagem(&mut m.parts, &a, arquivo.parent(), &fonte.hidden));
    Ok(m.load(fonte).pontos.get_or_init(|| ix).clone())
}

/// A cota com as âncoras de agora. Sem identificadores, ela mesma. Se um ponto sumiu, fica onde
/// estava, com "?" no texto, e volta o motivo.
pub fn viva<'a>(dm: &'a Dim, fonte: &Source, m: &mut Models) -> (Cow<'a, Dim>, Option<String>) {
    if let Some(recurso) = dm.furo {
        let mut c = dm.clone();
        let erro = match m.chamada_do_recurso(fonte, recurso) {
            Some(texto) => {
                c.text = if dm.text.is_empty() { texto } else { dm.text.replace("<>", &texto) };
                None
            }
            None => {
                c.text = "<> (?)".into();
                Some("a chamada de furo perdeu o recurso: ele foi apagado ou desativado".into())
            }
        };
        return (Cow::Owned(c), erro);
    }
    if dm.alvos.is_empty() {
        return (Cow::Borrowed(dm), None);
    }
    let ancoras: Result<Vec<V3>, String> = indice(m, fonte).and_then(|ix| dm.alvos.iter().map(|r| ix.ponto(r)).collect());
    let mut c = dm.clone();
    match ancoras {
        Ok(a) => {
            c.anchors = a;
            (Cow::Owned(c), None)
        }
        Err(e) => {
            c.text = "<> (?)".into();
            (Cow::Owned(c), Some(e))
        }
    }
}

/// Linha de cota já usada, para as cotas em sequência ficarem na mesma linha.
pub(crate) struct Trilha {
    vista: Id,
    tipo: DimKind,
    linha: f64,
    faixas: Vec<(f64, f64)>,
}

/// Põe a cota entre dois pontos numa vista, com a linha do lado de fora de tudo o que a vista já tem.
pub(crate) fn cotar(d: &mut Drawing, m: &mut Models, vista: Id, tipo: DimKind, a: RefPonto, b: RefPonto, trilhas: &mut Vec<Trilha>) -> Result<(), String> {
    let v = d.view(vista).cloned().ok_or("a vista da cota não existe")?;
    let p = m.proj(d, vista);
    let ax = p.axes.ok_or("a vista da cota não tem projeção")?;
    let ix = indice(m, &v.source)?;
    let (pa, pb) = (ix.ponto(&a)?, ix.ponto(&b)?);
    let q = |x: V3| layout::to_sheet(&v, &p, ax.project(x));
    let (qa, qb) = (q(pa), q(pb));
    let (dx, dy) = ((qb[0] - qa[0]).abs(), (qb[1] - qa[1]).abs());
    let tamanho = match tipo {
        DimKind::Horizontal => dx,
        DimKind::Vertical => dy,
        DimKind::Aligned => dx.hypot(dy),
        _ => return Err("cota entre pontos é horizontal, vertical ou alinhada".into()),
    };
    if tamanho < 0.01 {
        return Err(format!("os dois pontos coincidem nessa direção na vista {}: escolha outra vista ou outro tipo de cota", v.name));
    }
    let (mut lo, mut hi) = layout::view_rect(&v, &p);
    let itens = geometria::itens_sem_tabelas(d, v.sheet, m);
    if let Some((a, b)) = arranjo::caixa_da_vista(d, m, vista, &itens) {
        lo = [lo[0].min(a[0]), lo[1].min(a[1])];
        hi = [hi[0].max(b[0]), hi[1].max(b[1])];
    }
    // o afastamento é medido como o desenho da cota o usa (`layout`): a partir do ponto mais afastado
    let offset = match tipo {
        DimKind::Horizontal | DimKind::Vertical => {
            let k = usize::from(tipo == DimKind::Vertical);
            let faixa = (qa[k].min(qb[k]), qa[k].max(qb[k]));
            // horizontal: acima; vertical: à esquerda
            let serve = |t: &Trilha| {
                t.vista == vista && t.tipo == tipo && t.faixas.iter().all(|f| faixa.1 <= f.0 + 0.01 || faixa.0 >= f.1 - 0.01) && if k == 0 { t.linha >= qa[1].max(qb[1]) + 6. } else { t.linha <= qa[0].min(qb[0]) - 6. }
            };
            let linha = match trilhas.iter_mut().find(|t| serve(t)) {
                Some(t) => {
                    t.faixas.push(faixa);
                    t.linha
                }
                None => {
                    let linha = if k == 0 { hi[1] + 8. } else { lo[0] - 8. };
                    trilhas.push(Trilha { vista, tipo, linha, faixas: vec![faixa] });
                    linha
                }
            };
            if k == 0 {
                linha - qa[1].max(qb[1])
            } else {
                qa[0].min(qb[0]) - linha
            }
        }
        _ => {
            let l = dx.hypot(dy);
            let n = [-(qb[1] - qa[1]) / l, (qb[0] - qa[0]) / l];
            let ao = |x: V2| x[0] * n[0] + x[1] * n[1];
            let fora = [[lo[0], lo[1]], [hi[0], lo[1]], [hi[0], hi[1]], [lo[0], hi[1]]].into_iter().map(ao).fold(f64::MIN, f64::max);
            (fora - ao(qa).max(ao(qb))).max(0.) + 8.
        }
    };
    let id = d.alloc();
    d.dims.push(Dim { id, view: vista, kind: tipo, anchors: vec![pa, pb], offset, loose: true, alvos: vec![a, b], ..Default::default() });
    Ok(())
}
