// SPDX-License-Identifier: LGPL-2.1-or-later
//! Força em cada prendedor da montagem (B678), a partir das peças e dos parafusos ou rebites que estão nela.
//!
//! O caminho é um só: lê os prendedores de verdade ([`ler`]), troca o conjunto por uma junta rígida entre as
//! peças que ele une ([`forcas`]) e deixa a dinâmica dizer o que passa por ela, no repouso, em cada quadro do
//! movimento e nas pancadas. [`repartir`] divide a força e o momento entre os prendedores pelas posições
//! reais, e `prendedores_conta` compara com o que cada um aguenta.
//!
//! O que não fecha pelo equilíbrio não ganha número calado: quando a carga tem outro caminho além do
//! conjunto, a divisão depende da rigidez das peças, e o caso sai com o motivo.

use crate::dinamica::{self, Batida, Cenario, ForcaPonto, Instante, Origem};
use crate::kin::{JFrame, JRef, JointKind};
use crate::load::{full_path, PartCache};
use crate::pilhas::{bloco_da_pega, trechos_da_forma, ItemPilha, Trecho};
use crate::*;
use fenkra_solidos::biblioteca::{Biblioteca, Familia, TipoFixador};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// De que grupo de prendedores se fala.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Grupo {
    Conjunto(Id),
    Fileira(Id),
    /// pilha solta, fora de conjunto
    Pilha(Id),
}

/// Uma peça atravessada pelo prendedor.
#[derive(Clone, Debug, PartialEq)]
pub struct Chapa {
    pub comp: Id,
    /// começo e fim do material, em mm a partir de onde a cabeça assenta
    pub ini: f64,
    pub fim: f64,
}

impl Chapa {
    pub fn espessura(&self) -> f64 {
        self.fim - self.ini
    }
}

#[derive(Clone, Debug)]
pub struct Prendedor {
    /// pilha, ou o rebite da fileira
    pub id: Id,
    pub nome: String,
    pub grupo: Grupo,
    /// onde a cabeça assenta e o sentido para a ponta, no mundo
    pub p: V3,
    pub u: V3,
    pub familia: String,
    pub norma: String,
    pub tamanho: String,
    pub d: f64,
    pub passo: Option<f64>,
    pub comprimento: f64,
    /// até aqui (mm a partir de `p`) o corpo é liso com certeza
    pub liso: f64,
    pub classe: Option<String>,
    pub rebite: bool,
    /// diâmetro da cabeça escareada
    pub escareada: Option<f64>,
    /// norma e classe da porca; `None` = rosca na própria peça
    pub porca: Option<(String, Option<String>)>,
    pub folga: u8,
    pub chapas: Vec<Chapa>,
}

/// Peça lida para medir: a forma e a esfera em volta dela, para não cruzar retas com o que está longe.
struct Peca {
    pl: Placement,
    forma: fenkra_kernel::Shape,
    centro: V3,
    raio: f64,
    material: String,
}

/// Peças da montagem que não são fixadores, com as medidas tiradas delas.
#[derive(Default)]
pub struct Pecas(HashMap<Id, Peca>);

/// Material no caminho da força, do furo em diante.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Livre {
    /// raio medido do furo; `None` = a peça não tem o furo desenhado
    pub furo: Option<f64>,
    /// da parede do furo até a borda ou o furo vizinho; sem furo, conta do centro
    pub livre: f64,
}

fn ao_longo(p: V3, u: V3, k: f64) -> V3 {
    [0, 1, 2].map(|i| p[i] + u[i] * k)
}

impl Pecas {
    fn carregar(a: &Assembly, dir: &Path, cache: &mut PartCache, hardware: &HashSet<Id>) -> Pecas {
        let mut v = HashMap::new();
        for n in a.nodes.iter().filter(|n| !hardware.contains(&n.id)) {
            let NodeKind::Part { path } = &n.kind else { continue };
            let Ok(lp) = cache.get_config(&full_path(Some(dir), path), true, a.config_de(n.id)) else { continue };
            if lp.doc.props.part_type == fenkra_core::PartType::Hardware {
                continue;
            }
            let Some(forma) = lp.shape.clone() else { continue };
            let Some((lo, hi)) = forma.bbox() else { continue };
            let material = lp.doc.collectors.iter().find(|c| c.visible).map_or_else(|| lp.doc.props.material.clone(), |c| fenkra_core::materiais::material_do_corpo(&lp.doc, c.id));
            let centro = n.placement.point([0, 1, 2].map(|i| (lo[i] + hi[i]) / 2.));
            v.insert(n.id, Peca { pl: n.placement, forma, centro, raio: norm(sub(hi, lo)) / 2. + 1., material });
        }
        Pecas(v)
    }

    pub fn material(&self, c: Id) -> &str {
        self.0.get(&c).map_or("", |p| &p.material)
    }

    /// Onde a reta cruza a peça, em mm a partir de `p`.
    fn cortes(&self, c: Id, p: V3, u: V3) -> Vec<f64> {
        let Some(x) = self.0.get(&c) else { return vec![] };
        let d = sub(x.centro, p);
        if norm(sub(d, ao_longo([0.; 3], u, dot(d, u)))) > x.raio {
            return vec![];
        }
        x.forma.ray_hits(x.pl.to_local(p), unit(x.pl.dir_to_local(u))).unwrap_or_default()
    }

    /// Peças presas no eixo (`p`, `u`), medidas em oito retas em volta do furo. Vale a sequência de peças que
    /// mais se repete, com a mediana das medidas: um chanfro ou um furo vizinho não engana todas.
    fn presas(&self, p: V3, u: V3, d: f64, vao: f64) -> Vec<Chapa> {
        let unidas = |v: &[Chapa]| v.iter().any(|c| c.comp != v[0].comp);
        let (perto, _) = self.em_volta(p, u, 0.75 * d, vao);
        if unidas(&perto) {
            return perto;
        }
        // parafuso fino num furo largo: as retas caem no vazio. Mais longe, só vale o que cerca o eixo
        [1., 1.35, 1.8, 2.4, 3.2].iter().map(|k| self.em_volta(p, u, k * d, vao)).find(|(v, n)| *n >= 6 && unidas(v)).map_or(perto, |x| x.0)
    }

    /// As peças a `raio` do eixo e em quantas das oito retas elas se repetem.
    fn em_volta(&self, p: V3, u: V3, raio: f64, vao: f64) -> (Vec<Chapa>, usize) {
        let x = any_perp(u);
        let y = cross(u, x);
        let mut retas: Vec<Vec<Trecho>> = vec![];
        for k in 0..8 {
            let (s, c) = (k as f64 * std::f64::consts::FRAC_PI_4 + 0.2).sin_cos();
            let q = [0, 1, 2].map(|i| p[i] + raio * (x[i] * c + y[i] * s));
            let mut t: Vec<Trecho> = self.0.keys().flat_map(|c| trechos_da_forma(*c, &self.cortes(*c, q, u))).collect();
            t.sort_by(|a, b| a.ini.total_cmp(&b.ini));
            let Some((i, f)) = bloco_da_pega(&t, vao) else { continue };
            retas.push(t.into_iter().filter(|t| t.ini >= i.ini - 1e-9 && t.fim <= f.fim + 1e-9).collect());
        }
        let nomes = |r: &[Trecho]| r.iter().map(|t| t.comp).collect::<Vec<_>>();
        let Some(modelo) = retas.iter().map(|r| nomes(r)).max_by_key(|n| retas.iter().filter(|r| nomes(r) == *n).count()) else { return (vec![], 0) };
        let iguais: Vec<&Vec<Trecho>> = retas.iter().filter(|r| nomes(r) == modelo).collect();
        let mediana = |mut v: Vec<f64>| {
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        };
        let chapas = (0..modelo.len()).map(|i| Chapa { comp: modelo[i], ini: mediana(iguais.iter().map(|r| r[i].ini).collect()), fim: mediana(iguais.iter().map(|r| r[i].fim).collect()) }).collect();
        (chapas, iguais.len())
    }

    /// Cortes à frente do centro `o` do furo, sem repetidos. Quantidade ímpar: `o` está dentro do material.
    fn frente(&self, c: Id, o: V3, u: V3) -> Vec<f64> {
        let mut v: Vec<f64> = vec![];
        for x in self.cortes(c, o, u).into_iter().filter(|x| *x > 1e-6) {
            if v.last().is_none_or(|y| x - y > 1e-6) {
                v.push(x);
            }
        }
        v
    }

    /// Material de `c` na direção `u` a partir do centro `o`. Três retas, para a borda inclinada e o furo um
    /// pouco fora do caminho também contarem.
    pub fn livre(&self, c: Id, o: V3, u: V3, eixo: V3, d: f64) -> Option<Livre> {
        let meio = self.frente(c, o, u);
        let furo = if meio.len() % 2 == 0 { Some(*meio.first()?) } else { None };
        let mut livre = match furo {
            Some(r) => meio.get(1)? - r,
            None => *meio.first()?,
        };
        let lado = cross(eixo, u);
        for k in [-0.45, 0.45] {
            let v = self.frente(c, ao_longo(o, lado, k * d), u);
            let fim = if v.len() % 2 == 0 { v.get(1) } else { v.first() };
            if let Some(f) = fim {
                livre = livre.min(f - furo.unwrap_or(0.));
            }
        }
        Some(Livre { furo, livre: livre.max(0.) })
    }

    /// Largura de chapa que cabe a este furo, atravessada à força: até a borda, ou até a metade do caminho do
    /// furo vizinho, dos dois lados.
    pub fn largura(&self, c: Id, o: V3, u: V3, eixo: V3, d: f64) -> f64 {
        let lado = cross(eixo, u);
        [lado, vezes(lado, -1.)]
            .iter()
            .map(|l| {
                let v = self.frente(c, o, *l);
                let v = if v.len() % 2 == 0 { v.get(1..).unwrap_or(&[]) } else { &v[..] };
                match v {
                    [fim, outro, ..] if outro - fim < 1.6 * d => (fim + outro) / 4.,
                    [fim, ..] => *fim,
                    [] => 0.,
                }
            })
            .sum()
    }
}

pub(crate) fn vezes(a: V3, k: f64) -> V3 {
    a.map(|x| x * k)
}

pub(crate) fn soma(a: V3, b: V3) -> V3 {
    [0, 1, 2].map(|i| a[i] + b[i])
}

/// O que a leitura achou: os prendedores do pedido, os outros que unem as mesmas peças e os que unem outras.
pub struct Uniao {
    pub pecas: Pecas,
    /// os do pedido vêm primeiro
    pub prendedores: Vec<Prendedor>,
    /// quantos são do pedido
    pub pedidos: usize,
    /// peças unidas por outros prendedores da montagem
    outras: Vec<Vec<Id>>,
    hardware: HashSet<Id>,
    pub avisos: Vec<String>,
}

/// Margem, em passos, entre o fim teórico da rosca e o corpo que conta como liso: escolha a favor da
/// segurança, porque a saída da rosca não é seca.
const SAIDA_DA_ROSCA: f64 = 5.;

fn do_catalogo(lib: &Biblioteca, familia: &str, tamanho: &str) -> Result<(Familia, f64, Option<f64>, Option<f64>), String> {
    let fam = lib.familia(familia).ok_or_else(|| format!("família desconhecida: {familia}"))?;
    let t = fam.tamanho(tamanho).ok_or_else(|| format!("{} não tem o tamanho {tamanho}", fam.norma))?;
    let d = t.diametro_nominal().ok_or_else(|| format!("{} {tamanho} sem diâmetro na biblioteca", fam.norma))?;
    Ok((fam.clone(), d, t.valor("P"), t.valor("b")))
}

#[allow(clippy::too_many_arguments)]
fn montar_prendedor(lib: &Biblioteca, id: Id, nome: String, grupo: Grupo, p: V3, u: V3, familia: &str, tamanho: &str, comprimento: f64, sup: &[ItemPilha], inf: &[ItemPilha], acess: &str, folga: u8, classe: Option<String>, mut chapas: Vec<Chapa>) -> Result<Prendedor, String> {
    let (fam, d, passo, rosca) = do_catalogo(lib, familia, tamanho)?;
    // a cabeça assenta no começo do bloco, que pode não ser o ponto escolhido
    let z = chapas.first().map_or(0., |c| c.ini);
    chapas.iter_mut().for_each(|c| (c.ini, c.fim) = (c.ini - z, c.fim - z));
    let w: f64 = sup.iter().filter_map(|i| crate::fixadores::medir_item(lib, i, acess).ok()).map(|i| i.altura).sum();
    let porca = inf.iter().filter_map(|i| lib.familia(&i.familia)).find(|f| f.tipo == TipoFixador::Porca).map(|f| (f.norma.clone(), f.classe.clone()));
    // na rosca da peça o parafuso acaba no meio do material
    if let (None, false, Some(c)) = (&porca, fam.tipo == TipoFixador::Rebite, chapas.last_mut()) {
        c.fim = c.fim.min(comprimento - w).max(c.ini);
    }
    let rebite = fam.tipo == TipoFixador::Rebite;
    let escareada = if rebite && fam.gerador.contains("escaread") { fam.tamanho(tamanho).and_then(|t| t.valor("dk")) } else { None };
    Ok(Prendedor {
        id,
        nome,
        grupo,
        p: ao_longo(p, u, z),
        u,
        norma: fam.norma.clone(),
        familia: fam.id.clone(),
        tamanho: tamanho.to_string(),
        d,
        passo,
        comprimento,
        liso: rosca.map_or(0., |b| comprimento - b - SAIDA_DA_ROSCA * passo.unwrap_or(0.) - w),
        classe: classe.or(fam.classe.clone()),
        rebite,
        escareada,
        porca,
        folga,
        chapas,
    })
}

/// Lê os prendedores do grupo como estão na montagem, e o que eles prendem, medido nas peças.
pub fn ler(a: &Assembly, dir: &Path, cache: &mut PartCache, lib: &Biblioteca, grupo: Grupo, classe: Option<&str>) -> Result<Uniao, String> {
    let hardware: HashSet<Id> = a.pilhas.iter().flat_map(|p| p.pecas.iter().copied()).chain(a.fileiras.iter().flat_map(|f| f.pecas.iter().map(|i| i.id))).collect();
    let pecas = Pecas::carregar(a, dir, cache, &hardware);
    let mut avisos = vec![];
    let mut todos = vec![];
    for q in &a.pilhas {
        let conj = q.conjunto.and_then(|c| a.conjuntos.iter().find(|x| x.id == c));
        let g = conj.map_or(Grupo::Pilha(q.id), |c| Grupo::Conjunto(c.id));
        let Some(pl) = a.lugar(q.ancora.comp) else { continue };
        let (p, u) = (pl.point(q.ancora.pos), unit(pl.dir(q.ancora.dir)));
        let item = |liga: bool, f: &str| if liga { vec![ItemPilha { familia: f.to_string(), tamanho: None }] } else { vec![] };
        let sup = q.superior.clone().unwrap_or_else(|| item(q.arruela, &q.familia_arruela));
        // em furo roscado a pilha de baixo é pedida, mas não entra na montagem
        let inf = if q.pecas.len() <= 1 + sup.len() { vec![] } else { q.inferior.clone().unwrap_or_else(|| item(q.porca, &q.familia_porca)) };
        let classe = classe.filter(|_| g == grupo).map(str::to_string).or(conj.and_then(|c| c.classe.clone()));
        let d = lib.familia(&q.familia).and_then(|f| f.tamanho(&q.tamanho)).and_then(|t| t.diametro_nominal()).unwrap_or(6.);
        let r = montar_prendedor(lib, q.id, q.nome.clone(), g, p, u, &q.familia, &q.tamanho, q.comprimento, &sup, &inf, q.tam_acessorios.as_deref().unwrap_or(&q.tamanho), q.folga, classe, pecas.presas(p, u, d, q.vao));
        match r {
            Ok(x) => todos.push(x),
            Err(e) if g == grupo => return Err(format!("{}: {e}", q.nome)),
            Err(_) => {}
        }
    }
    for f in &a.fileiras {
        let Some(pl) = a.lugar(f.comp) else { continue };
        for x in &f.pontos {
            let chapas = x.trechos.iter().map(|t| Chapa { comp: t.comp, ini: t.ini, fim: t.fim }).collect();
            let id = f.pecas.iter().find(|i| i.linha == x.linha && i.pos == x.pos && i.item == 0).map_or(f.id, |i| i.id);
            let nome = format!("{} {}.{}", f.nome, x.linha + 1, x.pos + 1);
            let g = Grupo::Fileira(f.id);
            let r = montar_prendedor(lib, id, nome, g, pl.point(x.p), unit(pl.dir(x.dir)), &x.familia, &x.tamanho, x.comprimento, &f.superior, &f.inferior, &x.tamanho, f.folga, classe.filter(|_| g == grupo).map(str::to_string), chapas);
            match r {
                Ok(x) => todos.push(x),
                Err(e) if g == grupo => return Err(format!("{}: {e}", f.nome)),
                Err(_) => {}
            }
        }
    }
    let (mut meus, resto): (Vec<_>, Vec<_>) = todos.into_iter().partition(|p| p.grupo == grupo);
    if meus.is_empty() {
        return Err("o conjunto não tem prendedor na montagem".into());
    }
    let pedidos = meus.len();
    let unidas: HashSet<Id> = meus.iter().flat_map(|p| p.chapas.iter().map(|c| c.comp)).collect();
    let mut outras = vec![];
    for p in resto {
        let v: HashSet<Id> = p.chapas.iter().map(|c| c.comp).collect();
        if v.intersection(&unidas).count() >= 2 {
            meus.push(p);
        } else if v.len() >= 2 {
            let mut v: Vec<Id> = v.into_iter().collect();
            v.sort();
            if !outras.contains(&v) {
                outras.push(v);
            }
        }
    }
    if meus.len() > pedidos {
        avisos.push(format!("{} prendedores de outros comandos unem as mesmas peças e dividem a carga", meus.len() - pedidos));
    }
    Ok(Uniao { pecas, prendedores: meus, pedidos, outras, hardware, avisos })
}

/// Carga informada: força (N) num ponto do mundo e momento (N·m).
#[derive(Clone, Debug)]
pub struct Carga {
    pub comp: Id,
    pub ponto: V3,
    pub forca: V3,
    pub momento: V3,
}

/// O que analisar.
#[derive(Clone, Debug, Default)]
pub struct Pedido {
    pub cargas: Vec<Carga>,
    /// só as cargas informadas, sem peso nem equilíbrio do resto da montagem
    pub so_carga: bool,
    /// gravidade, forças, contatos e atritos; as massas entram aqui se vierem vazias
    pub cenario: Cenario,
    /// duração (s) e quadros do movimento, com os comandos das juntas
    pub movimento: Option<(f64, usize)>,
}

/// Peças que andam juntas de um lado do conjunto.
#[derive(Clone, Debug)]
pub struct Corpo {
    pub comps: Vec<Id>,
    /// centro dos prendedores no plano em que esta peça encosta na outra, no mundo
    pub g: V3,
}

/// O que o conjunto faz em cada corpo, menos o primeiro, que é o apoio: força (N) e momento em torno de
/// `Corpo::g` (N·mm), na posição em que a montagem está desenhada.
#[derive(Clone, Debug)]
pub struct Caso {
    pub nome: String,
    pub t: f64,
    pub esforcos: Vec<(V3, V3)>,
}

#[derive(Clone, Debug, Default)]
pub struct Forcas {
    pub corpos: Vec<Corpo>,
    pub casos: Vec<Caso>,
    /// por que o número não vale como verificação
    pub motivos: Vec<String>,
    pub avisos: Vec<String>,
}

/// Peças ligadas entre si, por lista de ligações.
fn grupos(ids: &[Id], pares: &[(Id, Id)]) -> Vec<Vec<Id>> {
    let mut v: Vec<Vec<Id>> = ids.iter().map(|i| vec![*i]).collect();
    for (a, b) in pares {
        let (Some(i), Some(j)) = (v.iter().position(|g| g.contains(a)), v.iter().position(|g| g.contains(b))) else { continue };
        if i != j {
            let x = v.remove(i.max(j));
            v[i.min(j)].extend(x);
        }
    }
    v
}

/// Centro dos prendedores que passam pelo corpo, na altura em que ele encosta nos outros.
fn centro(un: &Uniao, comps: &[Id]) -> V3 {
    let (mut o, mut peso) = ([0.; 3], 0.);
    for p in &un.prendedores {
        let dele = |c: &Chapa| comps.contains(&c.comp);
        let zs: Vec<f64> = p.chapas.windows(2).filter(|w| dele(&w[0]) != dele(&w[1])).map(|w| (w[0].fim + w[1].ini) / 2.).collect();
        if zs.is_empty() {
            continue;
        }
        let k = p.d * p.d;
        o = soma(o, vezes(ao_longo(p.p, p.u, zs.iter().sum::<f64>() / zs.len() as f64), k));
        peso += k;
    }
    if peso > 0. { vezes(o, 1. / peso) } else { o }
}

/// Junta rígida entre duas peças, com o centro em `o`.
fn prender(a: &mut Assembly, x: Id, y: Id, o: V3, z: V3) -> Id {
    let q = any_perp(z);
    let f = |c: Id| {
        let pl = a.lugar(c).unwrap_or_default();
        JRef { comp: c, frame: JFrame { o: pl.to_local(o), z: unit(pl.dir_to_local(z)), x: unit(pl.dir_to_local(q)) } }
    };
    let (x, y) = (f(x), f(y));
    a.add_joint(JointKind::Rigid, x, y)
}

/// Força que passa pelo conjunto em cada caso pedido.
pub fn forcas(a: &Assembly, dir: &Path, cache: &mut PartCache, un: &Uniao, pedido: &Pedido) -> Result<Forcas, String> {
    let mut out = Forcas::default();
    let mut unidas: Vec<Id> = vec![];
    for c in un.prendedores.iter().flat_map(|p| &p.chapas) {
        if !unidas.contains(&c.comp) {
            unidas.push(c.comp);
        }
    }
    if unidas.len() < 2 {
        return Err("os prendedores atravessam uma peça só: não há união para verificar".into());
    }
    let nome = |c: Id| a.name_of(c);
    if let Some(j) = a.joints.iter().find(|j| !j.suppressed && j.kind != JointKind::Rigid && unidas.contains(&j.a.comp) && unidas.contains(&j.b.comp)) {
        out.motivos.push(format!("as peças unidas também têm a junta {}: se o prendedor é o eixo dela, ele trabalha como pino e não como união", j.name));
    }

    // a montagem da conta: sem os prendedores, e com uma junta rígida no lugar de cada união
    let mut m = a.clone();
    let foi = |c: &Id| un.hardware.contains(c);
    m.nodes.retain(|n| !foi(&n.id));
    let juntas_de = |x: Id, y: Id| (unidas.contains(&x) && unidas.contains(&y)) || un.outras.iter().any(|o| o.contains(&x) && o.contains(&y));
    m.mates.retain(|r| !r.suppressed && !foi(&r.a.comp) && !foi(&r.b.comp) && !juntas_de(r.a.comp, r.b.comp));
    m.joints.retain(|j| !j.suppressed && !foi(&j.a.comp) && !foi(&j.b.comp) && !juntas_de(j.a.comp, j.b.comp));
    m.rigid.iter_mut().for_each(|g| g.comps.retain(|c| !foi(c)));
    m.rigid.retain(|g| !g.comps.iter().all(|c| unidas.contains(c)));
    (m.pilhas, m.conjuntos, m.fileiras) = (vec![], vec![], vec![]);

    let mut pares: Vec<(Id, Id)> = vec![];
    for g in &m.rigid {
        pares.extend(g.comps.windows(2).map(|w| (w[0], w[1])));
    }
    let blocos = grupos(&m.nodes.iter().filter(|n| !matches!(n.kind, NodeKind::Group)).map(|n| n.id).collect::<Vec<_>>(), &pares);
    let mut corpos: Vec<Vec<Id>> = vec![];
    for b in &blocos {
        let v: Vec<Id> = b.iter().copied().filter(|c| unidas.contains(c)).collect();
        if !v.is_empty() {
            corpos.push(v);
        }
    }
    if corpos.len() < 2 {
        return Err("as peças unidas estão na mesma fixação conjunta com outras: tire-as dela para a força passar pelos prendedores".into());
    }

    // o apoio é o corpo que continua preso ao chão sem o conjunto
    let mut ligas = pares.clone();
    ligas.extend(m.mates.iter().map(|r| (r.a.comp, r.b.comp)));
    ligas.extend(m.joints.iter().map(|j| (j.a.comp, j.b.comp)));
    ligas.extend(un.outras.iter().flat_map(|o| o.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>()));
    let presos: Vec<Id> = m.nodes.iter().filter(|n| n.fixed).map(|n| n.id).chain([ORIGEM]).collect();
    ligas.extend(presos.windows(2).map(|w| (w[0], w[1])));
    let mut todos: Vec<Id> = m.nodes.iter().filter(|n| !matches!(n.kind, NodeKind::Group)).map(|n| n.id).collect();
    todos.push(ORIGEM);
    let ilhas = grupos(&todos, &ligas);
    let no_chao = |c: &[Id]| ilhas.iter().any(|i| i.contains(&ORIGEM) && c.iter().any(|x| i.contains(x)));
    let fixo = |c: &[Id], m: &Assembly| blocos.iter().filter(|b| c.iter().any(|x| b.contains(x))).flatten().any(|x| m.node(*x).is_some_and(|n| n.fixed));
    let peso = |c: &[Id]| c.iter().filter_map(|x| un.pecas.0.get(x)).map(|p| p.raio).sum::<f64>();
    let com_carga = |c: &[Id]| pedido.so_carga && pedido.cargas.iter().any(|k| c.contains(&k.comp));
    corpos.sort_by(|x, y| (com_carga(x), !fixo(x, &m), !no_chao(x)).cmp(&(com_carga(y), !fixo(y, &m), !no_chao(y))).then(peso(y).total_cmp(&peso(x))));
    let base = corpos[0][0];
    out.corpos = corpos.into_iter().map(|comps| Corpo { g: centro(un, &comps), comps }).collect();
    let eixo = un.prendedores[0].u;
    if un.prendedores.iter().any(|p| dot(p.u, eixo).abs() < 0.9998) {
        out.motivos.push("os prendedores não são paralelos: a divisão da carga entre eles não é calculada".into());
    }
    let na_base = |p: &Prendedor| p.chapas.iter().any(|c| out.corpos[0].comps.contains(&c.comp));
    if let Some(p) = un.prendedores.iter().find(|p| !na_base(p)) {
        out.motivos.push(format!("{} não passa por {}, que é o apoio: separe em conjuntos por par de peças", p.nome, nome(base)));
    }

    if pedido.so_carga {
        let mut esforcos = vec![];
        for k in &out.corpos[1..] {
            let (mut f, mut mo) = ([0.; 3], [0.; 3]);
            for c in pedido.cargas.iter().filter(|c| k.comps.contains(&c.comp)) {
                f = sub(f, c.forca);
                mo = sub(mo, soma(cross(sub(c.ponto, k.g), c.forca), vezes(c.momento, 1e3)));
            }
            esforcos.push((f, mo));
        }
        if pedido.cargas.iter().any(|c| out.corpos[0].comps.contains(&c.comp)) {
            out.motivos.push(format!("há carga em {}, que é o apoio, e ela não passa pelo conjunto", nome(base)));
        }
        if pedido.cargas.iter().any(|c| !unidas.contains(&c.comp)) {
            return Err("com `so_carga`, a carga é numa das peças que o conjunto une".into());
        }
        out.casos.push(Caso { nome: "carga informada".into(), t: 0., esforcos });
        return Ok(out);
    }

    if out.corpos[1..].iter().filter(|k| fixo(&k.comps, &m)).count() > 0 {
        return Err("mais de uma das peças unidas está fixa na montagem: solte as que o conjunto segura, ou informe a carga com `so_carga`".into());
    }

    let mut ce = pedido.cenario.clone();
    // só entra na conta o que está ligado ao conjunto: peça solta em outro canto cairia e pararia tudo
    ligas.extend(unidas.windows(2).map(|w| (w[0], w[1])));
    ligas.extend(ce.contatos.iter().map(|c| (c.a, c.b)));
    let ilha = grupos(&todos, &ligas).into_iter().find(|i| i.contains(&base)).unwrap_or_default();
    m.nodes.retain(|n| ilha.contains(&n.id) || matches!(n.kind, NodeKind::Group));
    let fica = |c: Id| c == ORIGEM || ilha.contains(&c);
    m.mates.retain(|r| fica(r.a.comp) && fica(r.b.comp));
    m.joints.retain(|j| fica(j.a.comp) && fica(j.b.comp));
    m.couplings.retain(|c| m.joints.iter().any(|j| j.id == c.a) && m.joints.iter().any(|j| j.id == c.b));
    m.rigid.retain(|g| g.comps.iter().all(|c| fica(*c)));
    if !ilha.contains(&ORIGEM) {
        if let Some(n) = m.node_mut(base) {
            n.fixed = true;
        }
        out.avisos.push(format!("nada segura estas peças na montagem: {} entrou como apoio fixo", nome(base)));
    }
    ce.contatos.retain(|c| fica(c.a) && fica(c.b));
    ce.forcas.retain(|f| fica(f.comp));
    ce.esforcos.retain(|e| m.joints.iter().any(|j| j.id == e.junta));
    ce.atritos.retain(|e| m.joints.iter().any(|j| j.id == e.junta));
    ce.inicio.retain(|e| m.joints.iter().any(|j| j.id == e.0));
    for c in &pedido.cargas {
        let Some(pl) = m.lugar(c.comp).filter(|_| fica(c.comp)) else { return Err(format!("a carga em {} não chega ao conjunto", nome(c.comp))) };
        let mut por = |p: V3, f: V3| ce.forcas.push(ForcaPonto { comp: c.comp, ponto: pl.to_local(p), forca: f.map(|x| format!("{x:.9}")) });
        if norm(c.forca) > 0. {
            por(c.ponto, c.forca);
        }
        // momento puro: duas forças opostas a 200 mm uma da outra
        let mo = norm(c.momento);
        if mo > 0. {
            let e = any_perp(unit(c.momento));
            let f = vezes(cross(c.momento, e), 1e3 / 200.);
            por(ao_longo(c.ponto, e, 100.), f);
            por(ao_longo(c.ponto, e, -100.), vezes(f, -1.));
        }
    }
    let juntas: Vec<(Id, Id)> = out.corpos[1..].iter().map(|k| (prender(&mut m, base, k.comps[0], k.g, eixo), k.comps[0])).collect();
    for o in un.outras.iter().filter(|o| o.iter().all(|c| fica(*c))) {
        for c in &o[1..] {
            let p = m.lugar(*c).unwrap_or_default().origin;
            prender(&mut m, o[0], *c, p, [0., 0., 1.]);
        }
    }
    if ce.massas.is_empty() {
        dinamica::carregar(&m, Some(dir), cache, &mut ce)?;
    }

    // as reações de um instante, trazidas para a posição do desenho
    let ler = |pecas: &HashMap<Id, dinamica::NaPeca>, lugares: &HashMap<Id, Placement>, k: f64| -> Option<Vec<(V3, V3)>> {
        juntas
            .iter()
            .map(|(j, c)| {
                let x = pecas.get(c)?.puxoes.iter().find(|x| x.origem == Origem::Junta(*j))?;
                let (agora, antes) = (lugares.get(c)?, m.lugar(*c)?);
                let volta = |v: V3| antes.dir(agora.dir_to_local(v));
                Some((vezes(volta(x.forca), k), vezes(volta(x.momento), k * 1e3)))
            })
            .collect()
    };
    let travas = dinamica::travas(&m, &ce)?;
    let ids: Vec<Id> = juntas.iter().map(|j| j.0).collect();
    let unica = dinamica::reacao_unica(&m, &ce, if pedido.movimento.is_some() { &[] } else { &travas }, &ids)?;
    for (k, _) in out.corpos[1..].iter().zip(&unica).filter(|x| !x.1) {
        out.motivos.push(format!("a carga de {} também chega ao apoio por outro caminho: a parte de cada um depende da rigidez das peças. Tire a restrição que sobra, ou informe a carga com `so_carga`", k.comps.iter().map(|c| nome(*c)).collect::<Vec<_>>().join(", ")));
    }
    let i: Instante = dinamica::equilibrio(&m, &ce, &travas)?;
    if let Some(e) = ler(&i.pecas, &i.lugares, 1.) {
        out.casos.push(Caso { nome: "parado".into(), t: 0., esforcos: e });
    }
    if let Some((duracao, quadros)) = pedido.movimento {
        let r = dinamica::simular(&m, &ce, duracao, quadros, |_| true)?;
        let choques: Vec<(String, &Batida, Vec<Id>)> = ce
            .contatos
            .iter()
            .zip(&r.batidas)
            .filter_map(|(c, b)| Some((format!("batida entre {} e {}", nome(c.a), nome(c.b)), b.as_ref()?, vec![c.a, c.b])))
            .chain(r.fins.iter().filter_map(|(j, b)| m.joints.iter().find(|x| x.id == *j).map(|x| (format!("fim de curso de {}", x.name), b, vec![x.a.comp, x.b.comp]))))
            .filter(|x| x.1.energia > 1e-4)
            .collect();
        for i in &r.instantes {
            // num choque a força do passo é só proporção: ele entra adiante, com a energia dele
            if i.choque || choques.iter().any(|(_, b, _)| (b.t - i.t).abs() < 2.5 * ce.passo) {
                continue;
            }
            if let Some(e) = ler(&i.pecas, &i.lugares, 1.) {
                out.casos.push(Caso { nome: "movimento".into(), t: i.t, esforcos: e });
            }
        }
        for (n, b, comps) in choques {
            let k = comps.iter().filter(|c| m.node(**c).is_some_and(|x| !x.fixed)).map(|c| escala(&m, &ce, un, *c, b)).collect::<Result<Vec<_>, _>>();
            match (k, ler(&b.pecas, &b.lugares, 1.)) {
                (Ok(k), Some(e)) if !k.is_empty() => {
                    let k = k.into_iter().fold(0., f64::max);
                    out.casos.push(Caso { nome: n, t: b.t, esforcos: e.into_iter().map(|(f, mo)| (vezes(f, k), vezes(mo, k))).collect() });
                }
                (Err(e), _) => out.motivos.push(format!("{n}: a força da pancada não foi calculada ({e})")),
                _ => {}
            }
        }
    }
    Ok(out)
}

/// Quanto a força do passo cresce numa pancada: a peça atingida guarda, deformando, a energia que o choque
/// tirou. É a mesma conta da tensão no mecanismo; com duas peças atingidas vale a mais dura.
fn escala(m: &Assembly, ce: &Cenario, un: &Uniao, c: Id, b: &Batida) -> Result<f64, String> {
    use crate::tensao;
    let p = un.pecas.0.get(&c).ok_or("sem o sólido da peça atingida")?;
    let tensao::Peca { malha, material } = tensao::peca(&p.forma, &p.material)?;
    let (Some(pl), Some(x)) = (b.lugares.get(&c), b.pecas.get(&c)) else { return Err("a peça atingida saiu da conta".into()) };
    let mut lado = tensao::tamanho(&malha, 4000.);
    loop {
        match tensao::calcular(tensao::montar(m, c, ce.gravidade, pl, x, &malha, material, lado, 1.)?, &Default::default()) {
            Ok(r) => return Ok(tensao::escala_da_batida(b, r.resultado.energia)),
            Err(e) if e.starts_with("malha grande demais") && lado < 200. => lado *= 1.3,
            Err(e) => return Err(e),
        }
    }
}

/// Força em cada prendedor (na ordem de `pontos`) para a força `f` e o momento `m` (N·mm) em torno do centro
/// deles. `pontos` traz a posição e a área relativa; `u` é o eixo comum.
///
/// Método elástico, com os prendedores iguais em rigidez por área: a força se divide pela área, a torção cresce
/// com a distância ao centro (Σr²) e o momento que abre a união vira tração de um lado e aperto do outro
/// (Σy²). O segundo valor é o momento que o arranjo não consegue segurar, como o que gira em torno de uma
/// fila única.
pub fn repartir(pontos: &[(V3, f64)], u: V3, f: V3, m: V3) -> (Vec<V3>, f64) {
    let w: f64 = pontos.iter().map(|p| p.1).sum();
    let mut g = [0.; 3];
    for (p, k) in pontos {
        g = soma(g, vezes(*p, k / w));
    }
    let r: Vec<V3> = pontos.iter().map(|(p, _)| { let d = sub(*p, g); sub(d, vezes(u, dot(d, u))) }).collect();
    let (x, y) = { let x = any_perp(u); (x, cross(u, x)) };
    let (mut a, mut b, mut c) = (0., 0., 0.);
    for (r, (_, k)) in r.iter().zip(pontos) {
        let (px, py) = (dot(*r, x), dot(*r, y));
        a += k * px * px;
        b += k * px * py;
        c += k * py * py;
    }
    let j = a + c;
    // abaixo disto é erro de medida, não braço
    let minimo = w * 0.05 * 0.05;
    let mut sobra: f64 = 0.;
    let mt = dot(m, u);
    let giro = if j > minimo { mt / j } else { sobra = mt.abs(); 0. };
    let v = cross(u, m);
    let meio = 0.5 * (a - c);
    let raiz = meio.hypot(b);
    let ang = 0.5 * b.atan2(meio);
    let mut grad = [0.; 3];
    for (l, t) in [((a + c) / 2. + raiz, ang), ((a + c) / 2. - raiz, ang + std::f64::consts::FRAC_PI_2)] {
        let e = soma(vezes(x, t.cos()), vezes(y, t.sin()));
        let k = dot(v, e);
        if l > minimo {
            grad = soma(grad, vezes(e, k / l));
        } else {
            sobra = sobra.hypot(k);
        }
    }
    let fs = r.iter().zip(pontos).map(|(r, (_, k))| soma(vezes(f, k / w), soma(vezes(cross(u, *r), giro * k), vezes(u, k * dot(grad, *r))))).collect();
    (fs, sobra)
}

/// Força que cada prendedor faz em cada chapa dele, na ordem de `Prendedor::chapas`.
pub struct NasChapas {
    pub forcas: Vec<Vec<V3>>,
    /// momento que os prendedores não seguram, por corpo, e o que se tolera pela sobreposição das chapas (N·mm)
    pub sobras: Vec<(f64, f64)>,
}

/// Leva o caso para cada chapa. Num corpo com duas chapas no mesmo prendedor (garfo) a carga se divide pela
/// espessura.
pub fn nas_chapas(un: &Uniao, fo: &Forcas, caso: &Caso) -> NasChapas {
    let mut out = NasChapas { forcas: un.prendedores.iter().map(|p| vec![[0.; 3]; p.chapas.len()]).collect(), sobras: vec![] };
    let u = un.prendedores[0].u;
    let espalhar = |v: &mut Vec<V3>, p: &Prendedor, comps: &[Id], f: V3| {
        let t: f64 = p.chapas.iter().filter(|c| comps.contains(&c.comp)).map(|c| c.espessura()).sum();
        for (v, c) in v.iter_mut().zip(&p.chapas).filter(|x| comps.contains(&x.1.comp)) {
            *v = soma(*v, vezes(f, c.espessura() / t.max(1e-9)));
        }
    };
    for (k, (f, m)) in fo.corpos[1..].iter().zip(&caso.esforcos) {
        let quais: Vec<usize> = (0..un.prendedores.len()).filter(|i| un.prendedores[*i].chapas.iter().any(|c| k.comps.contains(&c.comp))).collect();
        let pontos: Vec<(V3, f64)> = quais.iter().map(|i| (un.prendedores[*i].p, un.prendedores[*i].d.powi(2))).collect();
        let (fs, sobra) = repartir(&pontos, u, *f, *m);
        let pega = quais.iter().filter_map(|i| un.prendedores[*i].chapas.last()).map(|c| c.fim).fold(0., f64::max);
        out.sobras.push((sobra, norm(sub(*f, vezes(u, dot(*f, u)))) * pega));
        for (i, f) in quais.into_iter().zip(fs) {
            let p = &un.prendedores[i];
            espalhar(&mut out.forcas[i], p, &k.comps, f);
            espalhar(&mut out.forcas[i], p, &fo.corpos[0].comps, vezes(f, -1.));
        }
    }
    out
}

#[cfg(test)]
#[path = "prendedores_tests.rs"]
mod tests;
