// SPDX-License-Identifier: LGPL-2.1-or-later
//! B627/B636: a envoltória da plataforma (piso, permanente, guarda-corpo, degraus e horizontal), a mesma
//! para a linha de comando, o MCP e a tela. Cada um só monta o `Caso` e apresenta o resultado.

use crate::st_portico::{grupos_sem_apoio, modelo_das_barras, Portico, Resultado, Sistema};
use crate::st_verifica_aco as va;
use crate::st_verifica_ligacao::{verificar_ligacoes_caso, LigacaoVerificada};
use crate::st_verifica_solda as vs;
use crate::structural::kind_label;
use fenkra_core::{Document, FeatureKind, Id};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Erro devolvido quando quem pediu a conta desistiu dela.
pub const CANCELADO: &str = "cancelado";

/// Campos de carga, com os nomes do pedido da linha de comando e na ordem da tela.
pub const CAMPOS_DAS_CARGAS: [&str; 9] = ["carga_piso", "permanente", "guarda_horizontal", "guarda_vertical", "guarda_pontual_horizontal", "guarda_pontual_vertical", "degrau_carga", "degrau_pontual", "plataforma_horizontal"];
/// Listas de membros, com os nomes do pedido.
pub const CAMPOS_DOS_MEMBROS: [&str; 5] = ["piso", "escada", "guarda", "travessao_superior", "degraus"];
/// Coeficientes que a tela deixa editar.
pub const CAMPOS_DOS_COEFICIENTES: [&str; 3] = ["gama_g", "gama_q", "flecha_limite"];

const GRAVADA: &str = "Pórtico · envoltória";

/// O que a pessoa preencheu, guardado nas propriedades personalizadas da peça (como os apoios do
/// pórtico). Vazio não grava nada: a peça sem esses dados salva como antes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gravada {
    /// cargas e coeficientes como foram digitados, pelo nome do campo
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub valores: BTreeMap<String, String>,
    /// membros escolhidos (`Id` do comando), pelo nome do campo
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub membros: BTreeMap<String, Vec<u64>>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub deixar_soltas: bool,
}

impl Gravada {
    pub fn ler(doc: &Document) -> Option<Gravada> {
        let t = &doc.props.custom.iter().find(|(k, _)| k == GRAVADA)?.1;
        serde_json::from_str(t).ok()
    }

    pub fn gravar(&self, doc: &mut Document) {
        doc.props.custom.retain(|(k, _)| k != GRAVADA);
        if *self != Gravada::default() {
            if let Ok(t) = serde_json::to_string(self) {
                doc.props.custom.push((GRAVADA.to_string(), t));
            }
        }
    }
}

/// Um caso de carga resolvido, já majorado: nome, pórtico, (comando, linha) das barras e resultado.
pub type CasoResolvido = (String, Portico, Vec<(Id, usize)>, Resultado);

type V3 = [f64; 3];

fn soma(a: V3, b: V3, k: f64) -> V3 {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}
fn sub(a: V3, b: V3) -> V3 {
    soma(a, b, -1.)
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norma(a: V3) -> f64 {
    dot(a, a).sqrt()
}

pub const ARTICULADO: [bool; 6] = [true, true, true, false, false, false];

impl Default for Caso {
    /// Sem carga variável nenhuma: aço fy 250 MPa, K 1, gamas 1,25 e 1,5 e flecha L/350.
    fn default() -> Self {
        Caso { fy: 250., k: 1., gg: 1.25, gq: 1.5, limite: 350., carga: 0., permanente: 0., piso: vec![], fora: vec![], apoios: vec![], escada: vec![], guarda: vec![], trav: vec![], degraus: vec![], gh: 0., gv: 0., gph: 0., gpv: 0., dq: 0., dp: 0., plataforma: 0., deixar_soltas: false }
    }
}

/// Caso de carga da envoltória: o que se pede à análise. Valor 0 quer dizer não aplicar.
#[derive(Clone, Debug, PartialEq)]
pub struct Caso {
    pub fy: f64,
    pub k: f64,
    pub gg: f64,
    pub gq: f64,
    pub limite: f64,
    /// sobrecarga e permanente do piso, kN/m² (= 0,001 N/mm²)
    pub carga: f64,
    pub permanente: f64,
    pub piso: Vec<Id>,
    pub fora: Vec<Id>,
    /// ponto e graus presos; vazio = os pés de pilar e de escada
    pub apoios: Vec<(V3, [bool; 6])>,
    /// comandos da escada e do guarda-corpo: ligam-se ao resto onde encostam
    pub escada: Vec<Id>,
    pub guarda: Vec<Id>,
    pub trav: Vec<Id>,
    pub degraus: Vec<Id>,
    /// carga no travessão superior: distribuída (kN/m = N/mm) e concentrada (N)
    pub gh: f64,
    pub gv: f64,
    pub gph: f64,
    pub gpv: f64,
    /// carga em cada degrau (kN/m) e concentrada num degrau por vez (N)
    pub dq: f64,
    pub dp: f64,
    /// força horizontal total na plataforma (N)
    pub plataforma: f64,
    pub deixar_soltas: bool,
}

/// O modelo pronto para receber as combinações: a peça só é recalculada aqui, uma vez.
#[derive(Clone)]
pub struct Montagem {
    pub p: Portico,
    /// (comando, linha) das primeiras barras; as demais são ligações por encosto
    pub origem: Vec<(Id, usize)>,
    pub trib: HashMap<(Id, usize), f64>,
    pub como_apoiou: &'static str,
    pub adotados: Vec<(usize, String)>,
    pub deixadas: Vec<String>,
}

pub fn nome_da_linha(doc: &Document, o: (Id, usize)) -> String {
    format!("{} (linha {})", doc.name_of(o.0), o.1 + 1)
}

impl Montagem {
    /// Pontas dos comandos pedidos que não se ligam a nada nem se apoiam.
    pub fn pontas_soltas(&self, doc: &Document, pedidos: &[Id]) -> Vec<(String, usize)> {
        let mut soltas: BTreeMap<String, usize> = BTreeMap::new();
        for (b, o) in self.p.barras.iter().zip(&self.origem) {
            for no in [b.i, b.j] {
                if pedidos.contains(&o.0) && !self.p.nos[no].apoio.iter().any(|a| *a) && self.p.barras.iter().filter(|x| x.i == no || x.j == no).count() == 1 {
                    *soltas.entry(doc.name_of(o.0)).or_default() += 1;
                }
            }
        }
        soltas.into_iter().collect()
    }
}

/// Cargas de uma combinação: nos nós e distribuída nas barras.
#[derive(Clone)]
pub struct Cargas {
    pub nos: Vec<[f64; 6]>,
    pub q: Vec<V3>,
}

#[derive(Clone)]
pub struct LinhaRes {
    pub comando: Id,
    pub linha: usize,
    pub perfil: String,
    pub vao: f64,
    pub n: f64,
    pub m: f64,
    pub v: f64,
    pub util: f64,
    pub flecha: f64,
    pub situacao: &'static str,
    pub avisos: Vec<String>,
    /// combinação que manda
    pub combinacao: String,
    /// o maior entre a resistência e a flecha (1 = no limite)
    pub pior: f64,
}

pub struct Saida {
    pub linhas: Vec<LinhaRes>,
    pub reacoes: Vec<Reacao>,
    /// resumo de cada combinação, com o equilíbrio (soma das cargas e das reações)
    pub combinacoes: Vec<Resumo>,
}

/// Reação num apoio: na primeira combinação e a maior (em módulo) entre todas.
pub struct Reacao {
    pub no: V3,
    pub caracteristica: V3,
    pub majorada: V3,
    pub maior: V3,
}

/// Uma combinação resolvida.
pub struct Resumo {
    pub nome: String,
    pub carga: V3,
    pub reacao: V3,
    pub m_max: f64,
    pub utilizacao_max: f64,
}

impl Caso {
    /// Largura de influência de cada linha de piso (mm): meia distância até as vizinhas paralelas.
    pub fn influencia(&self, doc: &Document) -> HashMap<(Id, usize), f64> {
        let linhas: Vec<(Id, crate::st_frames::MemberFrame)> = self.piso.iter().flat_map(|id| crate::st_frames::member_frames(doc, *id).into_iter().map(move |f| (*id, f))).collect();
        linhas
            .iter()
            .map(|(id, f)| {
                let lado = [-f.z[1], f.z[0], 0.];
                let pos = |g: &crate::st_frames::MemberFrame| dot(g.start, lado);
                let eu = pos(f);
                let paralelas = linhas.iter().filter(|(_, g)| dot(g.z, f.z).abs() > 0.999);
                let (mut antes, mut depois) = (0f64, 0f64);
                for (_, g) in paralelas {
                    let d = pos(g) - eu;
                    if d < -1. && (antes == 0. || -d < antes) {
                        antes = -d;
                    }
                    if d > 1. && (depois == 0. || d < depois) {
                        depois = d;
                    }
                }
                ((*id, f.line), (antes + depois) / 2.)
            })
            .collect()
    }

    /// Comandos que se ligam ao resto por encosto.
    pub fn pedidos(&self) -> Vec<Id> {
        [&self.escada, &self.guarda, &self.trav, &self.degraus].into_iter().flatten().copied().collect()
    }

    /// Modelo de barras com apoios, ligações e o que fica de fora.
    pub fn montar(&self, doc: &Document) -> Result<Montagem, String> {
        let mut sem = doc.clone();
        for f in &mut sem.features {
            if self.fora.contains(&f.id) {
                f.suppressed = true;
            }
        }
        // nós no meio de quem recebe carga concentrada: é a pior posição entre dois apoios
        let mut meios: Vec<Id> = vec![];
        if self.gph > 0. || self.gpv > 0. {
            meios.extend(&self.trav);
        }
        if self.dp > 0. {
            meios.extend(&self.degraus);
        }
        let guarda: Vec<Id> = self.guarda.iter().chain(&self.trav).copied().collect();
        let mb = modelo_das_barras(&sem, &self.pedidos(), &meios, &guarda)?;
        let (mut p, mut origem) = (mb.portico, mb.origem);
        let mut usado = vec![false; p.nos.len()];
        for b in &p.barras {
            (usado[b.i], usado[b.j]) = (true, true);
        }
        let mut adotados: Vec<(usize, String)> = vec![];
        let como_apoiou = if !self.apoios.is_empty() {
            for (k, n) in p.nos.iter_mut().enumerate() {
                if let Some((_, g)) = self.apoios.iter().find(|(a, _)| norma(sub(*a, n.p)) < 1.) {
                    n.apoio = *g;
                    adotados.push((k, "dado no pedido".into()));
                }
            }
            "os apoios dados no pedido"
        } else if !mb.pes.is_empty() {
            for (no, id, motivo) in &mb.pes {
                p.nos[*no].apoio = ARTICULADO;
                adotados.push((*no, format!("{motivo}: {}", doc.name_of(*id))));
            }
            "automático: placa de base, pé de pilar e pé de escada, articulados"
        } else {
            let chao = p.nos.iter().zip(&usado).filter(|x| *x.1).map(|x| x.0.p[2]).fold(f64::MAX, f64::min);
            for (k, n) in p.nos.iter_mut().enumerate() {
                if usado[k] && n.p[2] < chao + 1. {
                    n.apoio = ARTICULADO;
                    adotados.push((k, "nó mais baixo".into()));
                }
            }
            "automático: não há pé de pilar nem de escada, então os nós mais baixos, articulados"
        };
        // pontas articuladas guardadas na peça e emendas só pela alma (B631)
        crate::st_portico_doc::articular(&sem, &mut p, &origem);
        let trib = self.influencia(&sem);
        let mut deixadas: Vec<String> = vec![];
        if self.deixar_soltas {
            let carregada = |o: &(Id, usize)| {
                (trib.get(o).is_some_and(|l| *l > 0.) && (self.carga > 0. || self.permanente > 0.))
                    || (self.plataforma > 0. && self.piso.contains(&o.0))
                    || self.trav.contains(&o.0)
                    || self.degraus.contains(&o.0)
            };
            let mut tirar = vec![false; p.barras.len()];
            for g in grupos_sem_apoio(&p) {
                if g.iter().any(|&b| origem.get(b).is_some_and(|o| carregada(o))) {
                    continue;
                }
                for b in g {
                    tirar[b] = true;
                    if let Some(o) = origem.get(b) {
                        let nome = nome_da_linha(doc, *o);
                        if !deixadas.contains(&nome) {
                            deixadas.push(nome);
                        }
                    }
                }
            }
            let mut k = 0;
            origem.retain(|_| {
                k += 1;
                !tirar[k - 1]
            });
            let mut k = 0;
            p.barras.retain(|_| {
                k += 1;
                !tirar[k - 1]
            });
            adotados.retain(|(no, _)| p.barras.iter().any(|b| b.i == *no || b.j == *no));
        }
        Ok(Montagem { p, origem, trib, como_apoiou, adotados, deixadas })
    }

    /// As combinações: a primeira é permanente + sobrecarga; cada uma das outras soma a ela uma carga
    /// horizontal ou concentrada. Cada uma sai majorada e sem majorar.
    pub fn combinacoes(&self, doc: &Document, m: &Montagem) -> Vec<(String, Cargas, Cargas)> {
        let p = &m.p;
        let mut elu = Cargas { nos: vec![[0.; 6]; p.nos.len()], q: vec![[0.; 3]; p.barras.len()] };
        let mut els = elu.clone();
        for (k, (b, o)) in p.barras.iter().zip(&m.origem).enumerate() {
            let material = match doc.feature(o.0).map(|f| &f.kind) {
                Some(FeatureKind::StructMember(x)) if !x.material.trim().is_empty() => x.material.clone(),
                _ => doc.props.material.clone(),
            };
            let proprio = b.secao.area * fenkra_core::materiais::densidade(&material) * 1e-6 * crate::st_portico_doc::G;
            let l = m.trib.get(o).copied().unwrap_or(0.);
            let permanente = proprio + self.permanente * 1e-3 * l;
            let variavel = self.carga * 1e-3 * l + if self.degraus.contains(&o.0) { self.dq } else { 0. };
            elu.q[k] = [0., 0., -(self.gg * permanente + self.gq * variavel)];
            els.q[k] = [0., 0., -(permanente + variavel)];
        }
        // soma à primeira uma carga variável: distribuída (barra, q) e nos nós (nó, força)
        let com = |nome: String, dist: &[(usize, V3)], pontos: &[(usize, V3)]| {
            let (mut a, mut b) = (elu.clone(), els.clone());
            for (c, fator) in [(&mut a, self.gq), (&mut b, 1.)] {
                for &(k, v) in dist {
                    c.q[k] = soma(c.q[k], v, fator);
                }
                for &(no, v) in pontos {
                    for d in 0..3 {
                        c.nos[no][d] += fator * v[d];
                    }
                }
            }
            (nome, a, b)
        };
        let mut out = vec![("permanente + sobrecarga".to_string(), elu.clone(), els.clone())];
        // linhas de um grupo de comandos, com as barras de cada uma na ordem
        let linhas_de = |ids: &[Id]| {
            let mut v: Vec<((Id, usize), Vec<usize>)> = vec![];
            for (k, o) in m.origem.iter().enumerate().filter(|x| ids.contains(&x.1 .0)) {
                match v.iter_mut().find(|x| x.0 == *o) {
                    Some(x) => x.1.push(k),
                    None => v.push((*o, vec![k])),
                }
            }
            v
        };
        let meio_de = |barras: &[usize]| soma(soma([0.; 3], p.nos[p.barras[barras[0]].i].p, 0.5), p.nos[p.barras[barras[barras.len() - 1]].j].p, 0.5);
        let trilhos = linhas_de(&self.trav);
        let centro = trilhos.iter().fold([0.; 3], |c, l| soma(c, meio_de(&l.1), 1. / trilhos.len() as f64));
        for (o, barras) in &trilhos {
            let d = sub(p.nos[p.barras[barras[barras.len() - 1]].j].p, p.nos[p.barras[barras[0]].i].p);
            let l = d[0].hypot(d[1]);
            if l < 1e-6 {
                continue;
            }
            let mut n = [d[1] / l, -d[0] / l, 0.];
            // "para fora" é o lado oposto ao meio de todos os travessões
            let lado = dot(sub(meio_de(barras), centro), n);
            let rotulos = if lado.abs() > 1. {
                if lado < 0. {
                    n = [-n[0], -n[1], 0.];
                }
                ["para fora".to_string(), "para dentro".to_string()]
            } else {
                let dir = format!("({:.2}; {:.2})", n[0], n[1]);
                [format!("no sentido {dir}"), format!("no sentido contrário a {dir}")]
            };
            for (s, rotulo) in [1., -1.].into_iter().zip(rotulos) {
                if self.gh > 0. || self.gv > 0. {
                    let q = [s * self.gh * n[0], s * self.gh * n[1], -self.gv];
                    out.push(com(format!("guarda-corpo distribuída {rotulo}: {}", nome_da_linha(doc, *o)), &barras.iter().map(|b| (*b, q)).collect::<Vec<_>>(), &[]));
                }
                if self.gph > 0. || self.gpv > 0. {
                    let mut nos: Vec<usize> = barras.iter().flat_map(|b| [p.barras[*b].i, p.barras[*b].j]).collect();
                    nos.sort_unstable();
                    nos.dedup();
                    for no in nos {
                        let f = [s * self.gph * n[0], s * self.gph * n[1], -self.gpv];
                        let q = p.nos[no].p;
                        out.push(com(format!("guarda-corpo concentrada {rotulo} em ({:.0}, {:.0}, {:.0}): {}", q[0], q[1], q[2], nome_da_linha(doc, *o)), &[], &[(no, f)]));
                    }
                }
            }
        }
        if self.dp > 0. {
            for (o, barras) in linhas_de(&self.degraus) {
                let meio = meio_de(&barras);
                let no = barras.iter().flat_map(|b| [p.barras[*b].i, p.barras[*b].j]).min_by(|a, b| norma(sub(p.nos[*a].p, meio)).total_cmp(&norma(sub(p.nos[*b].p, meio))));
                if let Some(no) = no {
                    out.push(com(format!("degrau com carga concentrada: {}", nome_da_linha(doc, o)), &[], &[(no, [0., 0., -self.dp])]));
                }
            }
        }
        if self.plataforma > 0. {
            let piso: Vec<usize> = linhas_de(&self.piso).into_iter().flat_map(|x| x.1).collect();
            let total: f64 = piso.iter().map(|k| norma(sub(p.nos[p.barras[*k].j].p, p.nos[p.barras[*k].i].p))).sum();
            if total > 0. {
                let w = self.plataforma / total;
                for (nome, v) in [("+X", [w, 0., 0.]), ("-X", [-w, 0., 0.]), ("+Y", [0., w, 0.]), ("-Y", [0., -w, 0.])] {
                    out.push(com(format!("horizontal na plataforma {nome}"), &piso.iter().map(|k| (*k, v)).collect::<Vec<_>>(), &[]));
                }
            }
        }
        out
    }

    /// Resolve todas as combinações com a matriz fatorada uma vez e devolve a envoltória por barra.
    pub fn calcular(&self, mont: &Montagem, doc: &Document) -> Result<Saida, String> {
        self.calcular_com(mont, doc, &|| false)
    }

    /// `calcular`, parando entre uma combinação e outra quando `parar` responde que sim.
    pub fn calcular_com(&self, mont: &Montagem, doc: &Document, parar: &dyn Fn() -> bool) -> Result<Saida, String> {
        let (p, origem) = (&mont.p, &mont.origem);
        let nome_da_barra = |b: usize| origem.get(b).map(|o| nome_da_linha(doc, *o)).unwrap_or_else(|| "ligação por encosto".into());
        let sistema = Sistema::montar(p).map_err(|f| f.texto(p, nome_da_barra))?;
        // seção de aço de cada barra; a que não se verifica leva uma de enchimento e o motivo
        let mut secoes = vec![];
        let mut sem_verificar: Vec<Option<String>> = vec![];
        for o in origem {
            match crate::st_portico_doc::secoes_aco(doc, &[*o], self.fy) {
                Ok(v) => {
                    secoes.extend(v);
                    sem_verificar.push(None);
                }
                Err(m) => {
                    secoes.push(va::tubo_redondo(10., 1., crate::st_portico::E_ACO, self.fy));
                    sem_verificar.push(Some(m));
                }
            }
        }
        // linhas unidas por emenda são uma viga só: a flecha é medida de apoio a apoio, senão o
        // que a emenda desce some na corda de cada metade
        let mut junto: HashMap<(u64, usize), (u64, usize)> = HashMap::new();
        for (a, b, _) in crate::st_portico_doc::emendas(doc) {
            let raiz = |j: &HashMap<(u64, usize), (u64, usize)>, mut k: (u64, usize)| {
                while let Some(&x) = j.get(&k) {
                    k = x;
                }
                k
            };
            let (ra, rb) = (raiz(&junto, (a.0 .0 .0, a.0 .1)), raiz(&junto, (b.0 .0 .0, b.0 .1)));
            if ra != rb {
                junto.insert(ra.max(rb), ra.min(rb));
            }
        }
        let mut por_linha: BTreeMap<(u64, usize), Vec<usize>> = BTreeMap::new();
        for (i, o) in origem.iter().enumerate() {
            let mut k = (o.0 .0, o.1);
            while let Some(&x) = junto.get(&k) {
                k = x;
            }
            por_linha.entry(k).or_default().push(i);
        }
        let mut envoltoria: Vec<LinhaRes> = vec![];
        let mut pior_de: Vec<f64> = vec![];
        let mut resumo = vec![];
        let mut reacoes: Vec<(usize, V3, V3, V3)> = vec![];
        for (nome, c_elu, c_els) in self.combinacoes(doc, mont) {
            if parar() {
                return Err(CANCELADO.into());
            }
            let ru: Resultado = sistema.resolver(&c_elu.nos, &c_elu.q)?;
            let rs: Resultado = sistema.resolver(&c_els.nos, &c_els.q)?;
            let mut elu = p.clone();
            for (b, q) in elu.barras.iter_mut().zip(&c_elu.q) {
                b.q = *q;
            }
            let ver = va::verificar(&elu, &ru, &secoes, self.fy, self.k);
            // deslocamento transversal global no ponto x de cada barra, na combinação sem majoração
            let desloc = |i: usize, e: &crate::st_portico::Esforcos| -> V3 {
                let ex = rs.barras[i].eixos;
                soma(soma([0.; 3], ex[1], e.v), ex[2], e.w)
            };
            let (mut m_max, mut util_max) = (0f64, 0f64);
            for (li, (&(id, linha), barras)) in por_linha.iter().enumerate() {
                let id = Id(id);
                let primeira = barras[0];
                let vao: f64 = barras.iter().map(|i| rs.barras[*i].comprimento).sum();
                let horizontal = rs.barras[primeira].eixos[0][2].abs() < 0.3;
                let mut flecha = 0f64;
                if horizontal {
                    // cada ponto do diagrama na sua posição ao longo da viga; a corda liga os dois extremos
                    let u = rs.barras[primeira].eixos[0];
                    let mut pontos: Vec<(f64, V3)> = vec![];
                    for &i in barras {
                        let origem_da_barra = p.nos[p.barras[i].i].p;
                        let x = rs.barras[i].eixos[0];
                        for e in &rs.barras[i].diagrama {
                            // o deslocamento da barra é o dos nós mais o da linha elástica
                            pontos.push((dot(soma(origem_da_barra, x, e.x), u), desloc(i, e)));
                        }
                    }
                    pontos.sort_by(|a, b| a.0.total_cmp(&b.0));
                    if let (Some(&(s0, ini)), Some(&(s1, fim))) = (pontos.first(), pontos.last()) {
                        for &(x, d) in &pontos {
                            let t = if s1 > s0 { (x - s0) / (s1 - s0) } else { 0. };
                            flecha = flecha.max(norma(sub(d, soma(ini, sub(fim, ini), t))));
                        }
                    }
                }
                let motivo = barras.iter().find_map(|i| sem_verificar[*i].clone());
                let da_linha = |f: &dyn Fn(&va::Verificacao) -> f64| barras.iter().filter_map(|i| ver.iter().find(|v| v.barra == *i)).map(f).fold(0., f64::max);
                let esforco = |f: &dyn Fn(&crate::st_portico::Esforcos) -> f64| barras.iter().map(|i| ru.barras[*i].maximo(f)).fold(0., f64::max);
                let (n, mf, v, util) = match motivo {
                    None => (da_linha(&|v| v.n_sd), da_linha(&|v| v.my_sd.max(v.mz_sd)), da_linha(&|v| v.v_sd), da_linha(&|v| v.utilizacao)),
                    Some(_) => (esforco(&|e| e.n), esforco(&|e| e.my).max(esforco(&|e| e.mz)), esforco(&|e| e.vy).max(esforco(&|e| e.vz)), 0.),
                };
                let uso_flecha = if horizontal && vao > 0. { flecha / (vao / self.limite) } else { 0. };
                let pior = util.max(uso_flecha);
                (m_max, util_max) = (m_max.max(mf), util_max.max(util));
                let mut avisos: Vec<String> = match &motivo {
                    Some(t) => vec![format!("resistência não verificada: {t}")],
                    None => barras.iter().flat_map(|i| ver.iter().filter(move |v| v.barra == *i).flat_map(|v| v.avisos.clone())).collect(),
                };
                avisos.dedup();
                if li == envoltoria.len() {
                    let perfil = match doc.feature(id).map(|f| &f.kind) {
                        Some(FeatureKind::StructMember(x)) if !x.designation.is_empty() => format!("{} {}", x.family, x.designation),
                        Some(FeatureKind::StructMember(x)) => kind_label(x.kind).to_string(),
                        _ => String::new(),
                    };
                    envoltoria.push(LinhaRes { comando: id, linha, perfil, vao, n, m: mf, v, util, flecha, situacao: "atende", avisos, combinacao: nome.clone(), pior });
                    pior_de.push(pior);
                } else {
                    let e = &mut envoltoria[li];
                    (e.n, e.m, e.v) = (e.n.max(n), e.m.max(mf), e.v.max(v));
                    (e.util, e.flecha) = (e.util.max(util), e.flecha.max(flecha));
                    for a in avisos {
                        if !e.avisos.contains(&a) {
                            e.avisos.push(a);
                        }
                    }
                    if pior > pior_de[li] {
                        pior_de[li] = pior;
                        e.combinacao = nome.clone();
                    }
                }
                let pior = pior_de[li];
                envoltoria[li].pior = pior;
                envoltoria[li].situacao = if pior > 1. { "não atende" } else if motivo.is_some() { "não verificada" } else if pior > 0.9 { "no limite" } else { "atende" };
            }
            let mut carga = [0.; 3];
            for (b, q) in p.barras.iter().zip(&c_elu.q) {
                carga = soma(carga, *q, norma(sub(p.nos[b.j].p, p.nos[b.i].p)));
            }
            for f in &c_elu.nos {
                carga = soma(carga, [f[0], f[1], f[2]], 1.);
            }
            let soma_reacoes = ru.reacoes.iter().fold([0.; 3], |a, x| soma(a, [x[0], x[1], x[2]], 1.));
            resumo.push(Resumo { nome, carga, reacao: soma_reacoes, m_max, utilizacao_max: util_max });
            let tres = |r: [f64; 6]| [r[0], r[1], r[2]];
            let apoiados = p.nos.iter().enumerate().filter(|(k, n)| n.apoio.iter().any(|a| *a) && p.barras.iter().any(|b| b.i == *k || b.j == *k));
            for (i, (k, _)) in apoiados.enumerate() {
                let maior = tres(ru.reacoes[k]).map(f64::abs);
                if i == reacoes.len() {
                    reacoes.push((k, tres(rs.reacoes[k]), tres(ru.reacoes[k]), maior));
                } else {
                    reacoes[i].3 = [0, 1, 2].map(|d| reacoes[i].3[d].max(maior[d]));
                }
            }
        }
        let reacoes = reacoes.into_iter().map(|(k, rs, ru, maior)| Reacao { no: p.nos[k].p, caracteristica: rs, majorada: ru, maior }).collect();
        Ok(Saida { linhas: envoltoria, reacoes, combinacoes: resumo })
    }
}

/// Os membros de piso, travessão superior e degraus que receberam carga, por nome, e o aviso de quem não parece travessão.
pub fn carregados(doc: &Document, caso: &Caso) -> ([Vec<String>; 3], Vec<String>) {
    let nomes = |v: &[Id]| v.iter().map(|id| doc.name_of(*id)).collect::<Vec<_>>();
    let estranhos: Vec<String> = nomes(&caso.trav).into_iter().filter(|n| {
        let n = n.to_lowercase();
        !n.contains("travess") && !n.contains("corrim")
    }).collect();
    let mut avisos = vec![];
    if !estranhos.is_empty() {
        avisos.push(format!("`travessao_superior` deu a carga do guarda-corpo também a quem não parece travessão: {}. O nome casa pelo começo: escreva o nome inteiro do travessão", estranhos.join(", ")));
    }
    ([nomes(&caso.piso), nomes(&caso.trav), nomes(&caso.degraus)], avisos)
}

impl Caso {
    /// Todas as combinações resolvidas (majoradas), para as verificações de solda e de ligação.
    pub fn casos(&self, doc: &Document, mont: &Montagem, parar: &dyn Fn() -> bool) -> Result<Vec<CasoResolvido>, String> {
        let nome = |b: usize| mont.origem.get(b).map(|o| nome_da_linha(doc, *o)).unwrap_or_else(|| "ligação por encosto".into());
        let sistema = Sistema::montar(&mont.p).map_err(|f| f.texto(&mont.p, nome))?;
        let mut casos = vec![];
        for (n, elu, _) in self.combinacoes(doc, mont) {
            if parar() {
                return Err(CANCELADO.into());
            }
            let r = sistema.resolver(&elu.nos, &elu.q)?;
            let mut p = mont.p.clone();
            p.barras.iter_mut().zip(&elu.q).for_each(|(b, q)| b.q = *q);
            p.nos.iter_mut().zip(&elu.nos).for_each(|(no, f)| no.carga = *f);
            casos.push((n, p, mont.origem.clone(), r));
        }
        Ok(casos)
    }
}

/// O resultado novo é pior que o guardado? Reprovada ganha; depois o que ficou sem verificar; depois o
/// maior aproveitamento.
fn pior(novo: &vs::Estado, a: Option<f64>, velho: &vs::Estado, b: Option<f64>) -> bool {
    let grau = |e: &vs::Estado| match e {
        vs::Estado::Verificada => 0,
        vs::Estado::NaoVerificada(_) => 1,
        vs::Estado::Reprovada => 2,
    };
    (grau(novo), a.unwrap_or(0.)) > (grau(velho), b.unwrap_or(0.))
}

/// Soldas e ligações na envoltória: por cordão e por ligação, a combinação pior. O segundo item é o nome
/// da combinação que manda em cada cordão.
pub fn verificar_envoltoria(doc: &Document, casos: &[CasoResolvido], op: &vs::Opcoes, chapas: &[Id], parar: &dyn Fn() -> bool) -> Result<(Vec<vs::SoldaVerificada>, Vec<String>, Vec<LigacaoVerificada>), String> {
    let (mut v, mut de): (Vec<vs::SoldaVerificada>, Vec<String>) = (vec![], vec![]);
    let mut lig: Vec<LigacaoVerificada> = vec![];
    for (nome, p, origem, r) in casos {
        if parar() {
            return Err(CANCELADO.into());
        }
        let novo = vs::verificar_com_chapas(doc, p, origem, r, op, chapas);
        if v.is_empty() {
            de = vec![nome.clone(); novo.len()];
            v = novo;
        } else {
            for (i, n) in novo.into_iter().enumerate().take(v.len()) {
                if pior(&n.estado, n.aproveitamento, &v[i].estado, v[i].aproveitamento) {
                    v[i] = n;
                    de[i] = nome.clone();
                }
            }
        }
        let novo = verificar_ligacoes_caso(doc, p, origem, r);
        if lig.is_empty() {
            lig = novo;
        } else {
            for (i, n) in novo.into_iter().enumerate().take(lig.len()) {
                if pior(&n.estado, n.aproveitamento, &lig[i].estado, lig[i].aproveitamento) {
                    lig[i] = n;
                }
            }
        }
    }
    Ok((v, de, lig))
}

/// O nome é de travessão superior (ou corrimão)?
fn parece_travessao(n: &str) -> bool {
    // "travessa" é a peça da estrutura da plataforma, não o travessão do guarda-corpo
    ["travessão", "travessao", "travessões", "travessoes", "corrim"].iter().any(|x| n.contains(x))
}

/// Por que o membro de nome `nome` não recebe a carga do travessão superior; `None` = recebe. Nome que
/// não diz o que a peça é passa, e `carregados` avisa.
pub fn recusa_no_travessao(nome: &str) -> Option<&'static str> {
    let n = nome.to_lowercase();
    const OUTRAS: [&str; 10] = ["travessas", "rodap", "montante", "tampa", "degrau", "descanso", "longarina", "pilar", "viga", "intermedi"];
    OUTRAS.iter().any(|x| n.contains(x)).then_some("só o travessão superior recebe a carga do guarda-corpo: rodapé, montante, tampa e travessão intermediário ficam de fora")
}

/// Membros sugeridos pelos nomes que o assistente de escada e guarda-corpo dá.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sugestao {
    pub piso: Vec<Id>,
    pub escada: Vec<Id>,
    pub guarda: Vec<Id>,
    pub trav: Vec<Id>,
    pub degraus: Vec<Id>,
}

pub fn sugestao(doc: &Document) -> Sugestao {
    let mut s = Sugestao::default();
    for f in doc.features.iter().filter(|f| !f.suppressed && matches!(f.kind, FeatureKind::StructMember(_))) {
        let n = f.name.to_lowercase();
        let guarda = n.contains("guarda-corpo") || n.contains("guard rail") || n.starts_with("montante") || parece_travessao(&n);
        if guarda {
            s.guarda.push(f.id);
        } else if n.starts_with("escada") || n.starts_with("stair") {
            s.escada.push(f.id);
        }
        if parece_travessao(&n) && recusa_no_travessao(&n).is_none() {
            s.trav.push(f.id);
        }
        if n.contains("degrau") {
            s.degraus.push(f.id);
        }
        if n.contains("piso") && !guarda && !n.starts_with("escada") {
            s.piso.push(f.id);
        }
    }
    s
}
