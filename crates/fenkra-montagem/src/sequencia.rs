// SPDX-License-Identifier: LGPL-2.1-or-later
//! Sequência de montagem com conferência (B168, ADR 0143): as peças de um passo das instruções saem em
//! linha reta sem bater no que já está montado? E a ferramenta chega no parafuso?
//!
//! - **Caminho.** As peças do passo saem juntas, na direção do [`Percurso`]. A cada poucos milímetros o
//!   volume comum com cada peça já montada é medido. Montar é desmontar ao contrário: a conta vale para
//!   os dois sentidos.
//! - **Aperto.** Soquete e chave da biblioteca, da medida entre faces do fixador, são postos no lugar e
//!   testados contra as malhas. A chave precisa de um arco livre do tamanho do giro mínimo dela.
//!
//! O que a conta simplifica, e a tela repete: é amostragem; o parafuso sai reto, sem girar; peças do
//! mesmo passo não são conferidas entre si; quem já se atravessa montado só é acusado se piorar.

use crate::fixadores::{colineares, designacao_de_arquivo};
use crate::load::{full_path, PartCache};
use crate::varrido::Arquivos;
use crate::*;
use fenkra_core::ferramental::{Chave, Ferramental, Soquete};
use fenkra_core::trabalho::Controle;
use fenkra_solidos::biblioteca::{self, Familia, Tamanho};
use fenkra_solidos::chapa_dobra_3d::prisma_z;
use fenkra_solidos::fenkra_malha::booleana::{booleana, OpMalha};
use fenkra_solidos::fenkra_malha::{Bvh, Malha};
use fenkra_solidos::geo3d::any_perp;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Volume comum que ainda conta como contato (mm³): a malha das peças é facetada.
pub const CONTATO: f64 = 1.;
/// Posições de um caminho: mais que isto é passo pequeno demais para o comprimento.
const TETO: f64 = 5000.;
/// Entre duas posições do cabo da chave (graus).
pub const PASSO_CABO: usize = 15;
/// Distância entre a ferramenta e o apoio do fixador (mm).
const ALIVIO: f64 = 0.2;
/// Diferença aceita entre a abertura da ferramenta e a do fixador (mm).
const TOL_ABERTURA: f64 = 0.05;

/// Por onde as peças do passo saem: direção no mundo e quanto andam (mm).
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Percurso {
    pub dir: V3,
    pub dist: f64,
}

/// Uma peça com a malha no lugar de montada.
#[derive(Clone, Debug)]
pub struct Peca {
    pub id: Id,
    pub nome: String,
    pub malha: Malha,
    /// um ponto de cada casca, para saber se ela está dentro de outra
    pub sementes: Vec<V3>,
    /// sai neste passo
    pub movel: bool,
}

/// Fixador do passo que leva aperto.
#[derive(Clone, Debug, PartialEq)]
pub struct Fixador {
    pub id: Id,
    pub nome: String,
    /// plano de apoio, no eixo
    pub apoio: V3,
    /// para que lado a ferramenta entra (unitário)
    pub fora: V3,
    /// topo da cabeça ou da porca, medido do apoio
    pub topo: f64,
    /// medida entre faces
    pub s: f64,
    /// a ferramenta entra na cabeça
    pub interno: bool,
}

/// Tudo que a conferência precisa. Não guarda forma do kernel, então atravessa threads.
#[derive(Clone, Debug, Default)]
pub struct Cena {
    pub pecas: Vec<Peca>,
    pub fixadores: Vec<Fixador>,
    /// eixo de cada fixador da montagem: o parafuso não é obstáculo da própria porca
    pub eixos: Vec<(Id, V3, V3)>,
    /// peças do passo, ou já montadas, que não têm malha para conferir
    pub sem_malha: Vec<String>,
}

/// Uma peça que sai contra uma que fica.
#[derive(Clone, Debug, PartialEq)]
pub struct Par {
    pub movel: Id,
    pub fixa: Id,
    pub nomes: [String; 2],
    /// volume comum com tudo montado (mm³)
    pub montado: f64,
    /// distância já andada na primeira batida e o volume comum ali
    pub choque: Option<(f64, f64)>,
    /// a conta não fechou neste par
    pub erro: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Percorrido {
    pub pares: usize,
    pub posicoes: usize,
    /// só os pares com algo a dizer: batida, mistura já montada ou erro
    pub achados: Vec<Par>,
}

impl Percorrido {
    pub fn livre(&self) -> bool {
        self.achados.iter().all(|p| p.choque.is_none() && p.erro.is_none())
    }
}

/// Uma ferramenta posta no fixador.
#[derive(Clone, Debug)]
pub struct Tentativa {
    pub nome: String,
    pub sugestao: bool,
    pub cabe: bool,
    /// arco livre do cabo da chave (graus); o soquete não precisa
    pub giro: Option<f64>,
    pub bate: Vec<String>,
    /// na posição mostrada, no mundo
    pub malhas: Vec<Malha>,
}

#[derive(Clone, Debug)]
pub struct Aperto {
    pub fixador: Fixador,
    /// vazio = a biblioteca não tem ferramenta desta medida
    pub tentativas: Vec<Tentativa>,
}

/// Família e tamanho de um fixador da biblioteca, pelo nome do arquivo da peça.
fn da_biblioteca(caminho: &str) -> Option<(&'static Familia, &'static Tamanho)> {
    let c = caminho.replace('\\', "/");
    let nome = c.rsplit_once("fixadores/")?.1.strip_suffix(".fkp")?;
    let nome = nome.split("_copia").next()?;
    biblioteca::familias().iter().find_map(|f| {
        let resto = nome.strip_prefix(f.id.as_str())?.strip_prefix('_')?;
        let t = f.tamanhos.iter().find(|t| {
            let d = designacao_de_arquivo(&t.designacao);
            resto == d || resto.strip_prefix(d.as_str()).and_then(|r| r.strip_prefix('x')).is_some_and(|l| l.parse::<f64>().is_ok())
        })?;
        Some((f, t))
    })
}

/// Extensão da malha ao longo de `d`, a partir de `o`.
fn extensao(m: &Malha, o: V3, d: V3) -> (f64, f64) {
    m.pos.iter().map(|p| dot(sub(*p, o), d)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)))
}

fn fixador(a: &Assembly, id: Id, malha: &Malha) -> Option<Fixador> {
    let n = a.node(id)?;
    let NodeKind::Part { path } = &n.kind else { return None };
    let (f, t) = da_biblioteca(path)?;
    let s = t.valor("s")?;
    let l = a.lugar(id)?;
    let z = l.dir([0., 0., 1.]);
    let monta = |fora: V3, apoio: f64, interno: bool| {
        let apoio = [0, 1, 2].map(|i| l.origin[i] + fora[i] * apoio);
        Fixador { id, nome: n.name.clone(), apoio, fora, topo: extensao(malha, apoio, fora).1, s, interno }
    };
    match f.gerador.as_str() {
        // cabeça para +Z, apoio na origem
        "parafuso_sextavado" => Some(monta(z, 0., false)),
        "parafuso_allen" | "parafuso_escareado" => Some(monta(z, 0., true)),
        // Z da porca olha para a peça
        "porca" => {
            let fora = z.map(|x| -x);
            Some(monta(fora, extensao(malha, l.origin, fora).0, false))
        }
        _ => None,
    }
}

/// Malhas do passo e do que já está montado. Usa o kernel: roda na thread de quem tem o cache.
pub fn preparar(a: &Assembly, dir: Option<&Path>, cache: &mut PartCache, passo: usize, precisao: f64) -> Result<Cena, String> {
    let (moveis, antes) = (a.pecas_vivas(passo), a.montadas_antes(passo));
    if moveis.is_empty() {
        return Err("o passo não tem peça para montar".into());
    }
    let mut c = Cena::default();
    for x in crate::varrido::corpos(a, dir, cache, precisao)? {
        let movel = moveis.contains(&x.lado.comp);
        if movel || antes.contains(&x.lado.comp) {
            c.pecas.push(Peca { id: x.lado.comp, nome: x.lado.nome, malha: x.malha, sementes: x.sementes, movel });
        }
    }
    c.sem_malha = moveis.iter().chain(&antes).filter(|i| !c.pecas.iter().any(|p| p.id == **i)).map(|i| a.name_of(*i)).collect();
    if !c.pecas.iter().any(|p| p.movel) {
        return Err("as peças do passo estão ocultas ou não têm sólido".into());
    }
    c.fixadores = c.pecas.iter().filter(|p| p.movel).filter_map(|p| fixador(a, p.id, &p.malha)).collect();
    c.eixos = a
        .nodes
        .iter()
        .filter(|n| matches!(&n.kind, NodeKind::Part { path } if da_biblioteca(path).is_some()))
        .filter_map(|n| a.lugar(n.id).map(|l| (n.id, l.origin, l.dir([0., 0., 1.]))))
        .collect();
    Ok(c)
}

/// Retrato do que decide a conferência do passo: que peças, onde estão, se aparecem e o arquivo de cada uma.
pub fn assinatura(a: &Assembly, dir: Option<&Path>, passo: usize, arq: &mut Arquivos) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    for (movel, ids) in [(true, a.pecas_vivas(passo)), (false, a.montadas_antes(passo))] {
        for id in ids {
            let Some(n) = a.node(id) else { continue };
            (movel, id, format!("{:?}{}", a.lugar(id), n.visible)).hash(&mut h);
            if let NodeKind::Part { path } | NodeKind::SubAssembly { path } = &n.kind {
                (path, arq.retrato(&full_path(dir, path))).hash(&mut h);
            }
        }
    }
    h.finish()
}

fn comum(a: &Malha, ba: &Bvh, sementes: &[V3], b: &Peca, bb: &Bvh) -> Result<f64, String> {
    if ba.cruzamentos(bb).is_empty() && !sementes.iter().any(|p| bb.contem(*p)) && !b.sementes.iter().any(|p| ba.contem(*p)) {
        return Ok(0.);
    }
    booleana(a, &b.malha, OpMalha::Intersectar).map(|m| m.volume().abs()).map_err(|e| e.to_string())
}

fn anda(p: V3, d: V3, s: f64) -> V3 {
    [0, 1, 2].map(|i| p[i] + d[i] * s)
}

/// Leva as peças do passo pelo caminho. `Ok(None)` quando cancelado.
pub fn conferir_percurso(c: &Cena, p: &Percurso, passo: f64, ctl: &Controle) -> Result<Option<Percorrido>, String> {
    let l = norm(p.dir);
    if !(l > 1e-9 && l.is_finite()) {
        return Err("a direção de saída é zero: preencha X, Y ou Z".into());
    }
    if !(p.dist > 0. && p.dist.is_finite() && passo > 0. && passo.is_finite()) {
        return Err("a distância e o passo precisam ser maiores que zero".into());
    }
    if p.dist / passo > TETO {
        return Err("passo pequeno demais para esta distância: aumente o passo".into());
    }
    let d = p.dir.map(|x| x / l);
    let n = (p.dist / passo).ceil() as usize;
    let fixas: Vec<(&Peca, Bvh, (V3, V3))> = c.pecas.iter().filter(|x| !x.movel).filter_map(|x| Some((x, Bvh::nova(&x.malha), x.malha.caixa()?))).collect();
    let moveis: Vec<&Peca> = c.pecas.iter().filter(|x| x.movel).collect();
    ctl.definir_total((moveis.len() * (n + 1)) as u32);
    let mut out = Percorrido { pares: moveis.len() * fixas.len(), posicoes: n + 1, achados: vec![] };
    for m in moveis {
        let Some((lo, hi)) = m.malha.caixa() else { continue };
        let mut pares: Vec<Par> = fixas.iter().map(|(f, _, _)| Par { movel: m.id, fixa: f.id, nomes: [m.nome.clone(), f.nome.clone()], montado: 0., choque: None, erro: None }).collect();
        for k in 0..=n {
            if ctl.cancelado() {
                return Ok(None);
            }
            ctl.avancar();
            let s = p.dist * k as f64 / n as f64;
            let (lo, hi) = (anda(lo, d, s), anda(hi, d, s));
            let perto: Vec<usize> = (0..fixas.len()).filter(|i| pares[*i].choque.is_none() && pares[*i].erro.is_none() && (0..3).all(|e| lo[e] <= fixas[*i].2 .1[e] && fixas[*i].2 .0[e] <= hi[e])).collect();
            if perto.is_empty() {
                continue;
            }
            let mut malha = m.malha.clone();
            for q in &mut malha.pos {
                *q = anda(*q, d, s);
            }
            let arvore = Bvh::nova(&malha);
            let sementes: Vec<V3> = m.sementes.iter().map(|q| anda(*q, d, s)).collect();
            for i in perto {
                match comum(&malha, &arvore, &sementes, fixas[i].0, &fixas[i].1) {
                    Ok(v) if k == 0 => pares[i].montado = if v > CONTATO { v } else { 0. },
                    Ok(v) if v > pares[i].montado + CONTATO => pares[i].choque = Some((s, v)),
                    Ok(_) => {}
                    Err(e) => pares[i].erro = Some(e),
                }
            }
        }
        out.achados.extend(pares.into_iter().filter(|x| x.montado > 0. || x.choque.is_some() || x.erro.is_some()));
    }
    Ok(Some(out))
}

/// Testa os seis sentidos dos eixos e devolve os que saem sem bater.
pub fn direcoes_livres(c: &Cena, dist: f64, passo: f64, ctl: &Controle) -> Result<Option<Vec<V3>>, String> {
    let mut v = vec![];
    for e in 0..3 {
        for s in [1., -1.] {
            let mut dir = [0.; 3];
            dir[e] = s;
            match conferir_percurso(c, &Percurso { dir, dist }, passo, ctl)? {
                None => return Ok(None),
                Some(r) if r.livre() => v.push(dir),
                Some(_) => {}
            }
        }
    }
    Ok(Some(v))
}

/// Prisma de `z0` a `z1` no eixo do fixador, girado de `ang` graus em volta dele.
fn no_eixo(f: &Fixador, poly: &[[f64; 2]], z0: f64, z1: f64, ang: f64) -> Malha {
    let x = any_perp(f.fora);
    let y = cross(f.fora, x);
    let (c, s) = (ang.to_radians().cos(), ang.to_radians().sin());
    let mut m = prisma_z(poly, z1 - z0);
    for p in &mut m.pos {
        let (u, v, w) = (p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2] + (z0 + z1) / 2.);
        *p = [0, 1, 2].map(|i| f.apoio[i] + x[i] * u + y[i] * v + f.fora[i] * w);
    }
    m
}

/// Polígono de 24 lados por fora do círculo: a ferramenta não encolhe.
fn disco(diametro: f64) -> Vec<[f64; 2]> {
    let passo = std::f64::consts::TAU / 24.;
    let r = diametro / 2. / (passo / 2.).cos();
    (0..24).map(|i| [r * (passo * i as f64).cos(), r * (passo * i as f64).sin()]).collect()
}

struct Obstaculos<'a>(Vec<(&'a Peca, Bvh)>);

impl Obstaculos<'_> {
    fn bate(&self, f: &Malha, fora: &[Id], nomes: &mut Vec<String>) -> bool {
        let b = Bvh::nova(f);
        let mut bateu = false;
        for (p, x) in self.0.iter().filter(|(p, _)| !fora.contains(&p.id)) {
            if !b.cruzamentos(x).is_empty() || f.pos.first().is_some_and(|q| x.contem(*q)) || p.sementes.iter().any(|q| b.contem(*q)) {
                bateu = true;
                if !nomes.contains(&p.nome) {
                    nomes.push(p.nome.clone());
                }
            }
        }
        bateu
    }
}

fn soquete(o: &Obstaculos, f: &Fixador, s: &Soquete, fora: &[Id]) -> Tentativa {
    let z = ALIVIO + if s.interno { f.topo } else { 0. };
    let malhas = vec![no_eixo(f, &disco(s.diametro), z, z + s.comprimento, 0.), no_eixo(f, &disco(s.extensao_diametro), z + s.comprimento, z + s.comprimento + s.extensao_comprimento.max(ALIVIO), 0.)];
    let mut bate = vec![];
    let mut cabe = true;
    for m in &malhas {
        cabe &= !o.bate(m, fora, &mut bate);
    }
    Tentativa { nome: s.nome.clone(), sugestao: s.sugestao, cabe, giro: None, bate, malhas }
}

/// Maior arco seguido de posições livres: (primeira, quantas).
fn arco(livres: &[bool]) -> (usize, usize) {
    let n = livres.len();
    (0..n).map(|i| (i, (0..n).take_while(|k| livres[(i + k) % n]).count())).fold((0, 0), |a, b| if b.1 > a.1 { b } else { a })
}

fn chave(o: &Obstaculos, f: &Fixador, c: &Chave, fora: &[Id]) -> Tentativa {
    let (z0, z1) = (ALIVIO, ALIVIO + c.espessura);
    let l = c.cabo_largura / 2.;
    let cabo = [[0., -l], [c.comprimento, -l], [c.comprimento, l], [0., l]];
    let cabeca = no_eixo(f, &disco(c.cabeca_diametro), z0, z1, 0.);
    let mut bate = vec![];
    let cabeca_livre = !o.bate(&cabeca, fora, &mut bate);
    let n = 360 / PASSO_CABO;
    let angulo = |i: usize| (i * PASSO_CABO) as f64;
    let livres: Vec<bool> = (0..n).map(|i| !o.bate(&no_eixo(f, &cabo, z0, z1, angulo(i)), fora, &mut bate)).collect();
    let (de, quantas) = arco(&livres);
    let giro = if quantas == n { 360. } else { angulo(quantas.saturating_sub(1)) };
    let mostra = no_eixo(f, &cabo, z0, z1, angulo(de) + giro / 2.);
    let cabe = cabeca_livre && quantas > 0 && giro >= c.giro_minimo;
    Tentativa { nome: c.nome.clone(), sugestao: c.sugestao, cabe, giro: Some(giro), bate, malhas: vec![cabeca, mostra] }
}

/// Testa as ferramentas da biblioteca em cada fixador do passo. `None` quando cancelado.
pub fn conferir_aperto(c: &Cena, bib: &Ferramental, ctl: &Controle) -> Option<Vec<Aperto>> {
    let o = Obstaculos(c.pecas.iter().map(|p| (p, Bvh::nova(&p.malha))).collect());
    ctl.definir_total(c.fixadores.len() as u32);
    let mut v = vec![];
    for f in &c.fixadores {
        let mut fora = vec![f.id];
        fora.extend(c.eixos.iter().filter(|e| colineares(f.apoio, f.fora, e.1, e.2)).map(|e| e.0));
        let serve = |a: f64| (a - f.s).abs() <= TOL_ABERTURA;
        let mut tentativas = vec![];
        for s in bib.soquetes.iter().filter(|s| serve(s.abertura) && s.interno == f.interno) {
            if ctl.cancelado() {
                return None;
            }
            tentativas.push(soquete(&o, f, s, &fora));
        }
        for k in bib.chaves.iter().filter(|k| serve(k.abertura) && !f.interno) {
            if ctl.cancelado() {
                return None;
            }
            tentativas.push(chave(&o, f, k, &fora));
        }
        v.push(Aperto { fixador: f.clone(), tentativas });
        ctl.avancar();
    }
    Some(v)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn bloco(id: u64, de: V3, ate: V3, movel: bool) -> Peca {
        let mut malha = prisma_z(&[[de[0], de[1]], [ate[0], de[1]], [ate[0], ate[1]], [de[0], ate[1]]], ate[2] - de[2]);
        for p in &mut malha.pos {
            p[2] += (de[2] + ate[2]) / 2.;
        }
        Peca { id: Id(id), nome: format!("p{id}"), sementes: vec![malha.pos[0]], malha, movel }
    }

    /// Bloco de 10 apoiado numa base, com uma tampa 30 mm acima dele.
    fn cena() -> Cena {
        Cena { pecas: vec![bloco(1, [0., 0., 0.], [10., 10., 10.], true), bloco(2, [-50., -50., -10.], [50., 50., 0.], false), bloco(3, [-50., -50., 40.], [50., 50., 50.], false)], ..Default::default() }
    }

    fn rodar(c: &Cena, dir: V3, dist: f64) -> Percorrido {
        conferir_percurso(c, &Percurso { dir, dist }, 2., &Controle::novo()).unwrap().unwrap()
    }

    #[test]
    fn caminho_livre_para_o_lado_e_batida_para_cima() {
        let c = cena();
        assert_eq!(rodar(&c, [1., 0., 0.], 100.), Percorrido { pares: 2, posicoes: 51, achados: vec![] });
        // o topo do bloco sai de 10 e a tampa está em 40: a primeira posição que entra é 32
        let r = rodar(&c, [0., 0., 5.], 60.);
        assert_eq!(r.achados.len(), 1, "{r:?}");
        let (s, v) = r.achados[0].choque.unwrap();
        assert!(r.achados[0].fixa == Id(3) && (s - 32.).abs() < 1e-9 && (v - 200.).abs() < 1e-3, "{r:?}");
        assert!(!r.livre());
    }

    #[test]
    fn direcoes_livres_sao_os_quatro_lados() {
        let v = direcoes_livres(&cena(), 60., 2., &Controle::novo()).unwrap().unwrap();
        assert_eq!(v, vec![[1., 0., 0.], [-1., 0., 0.], [0., 1., 0.], [0., -1., 0.]]);
    }

    #[test]
    fn par_que_ja_se_atravessa_aparece_e_so_acusa_se_piorar() {
        // pino de 10 enterrado 5 mm num furo que não existe
        let c = Cena { pecas: vec![bloco(1, [0., 0., -5.], [10., 10., 10.], true), bloco(2, [-50., -50., -20.], [50., 50., 0.], false)], ..Default::default() };
        let sobe = rodar(&c, [0., 0., 1.], 40.);
        assert!((sobe.achados[0].montado - 500.).abs() < 1e-3 && sobe.livre(), "{sobe:?}");
        assert!(!rodar(&c, [0., 0., -1.], 10.).livre());
    }

    #[test]
    fn percurso_ruim_diz_o_que_corrigir_e_cancelar_nao_devolve() {
        let c = cena();
        let r = |dir, dist, passo| conferir_percurso(&c, &Percurso { dir, dist }, passo, &Controle::novo());
        assert!(r([0.; 3], 10., 1.).unwrap_err().contains("direção"));
        assert!(r([1., 0., 0.], 0., 1.).unwrap_err().contains("maiores que zero"));
        assert!(r([1., 0., 0.], 1e6, 1.).unwrap_err().contains("aumente o passo"));
        let ctl = Controle::novo();
        ctl.cancelar();
        assert_eq!(conferir_percurso(&c, &Percurso { dir: [1., 0., 0.], dist: 10. }, 1., &ctl).unwrap(), None);
    }

    fn bib() -> Ferramental {
        Ferramental {
            soquetes: vec![Soquete { nome: "S10".into(), abertura: 10., interno: false, diametro: 16., comprimento: 30., extensao_diametro: 10., extensao_comprimento: 80., sugestao: false }],
            chaves: vec![Chave { nome: "C10".into(), abertura: 10., cabeca_diametro: 22., espessura: 6., cabo_largura: 8., comprimento: 120., giro_minimo: 30., sugestao: false }],
            ..Default::default()
        }
    }

    /// Parafuso sextavado de 10 em pé numa base, com mais obstáculos.
    fn aperto(mais: Vec<Peca>) -> Vec<Tentativa> {
        let f = Fixador { id: Id(1), nome: "M6".into(), apoio: [0.; 3], fora: [0., 0., 1.], topo: 4., s: 10., interno: false };
        let mut pecas = vec![bloco(1, [-5., -5., 0.], [5., 5., 4.], true), bloco(2, [-300., -300., -10.], [300., 300., 0.], false)];
        pecas.extend(mais);
        conferir_aperto(&Cena { pecas, fixadores: vec![f], ..Default::default() }, &bib(), &Controle::novo()).unwrap().remove(0).tentativas
    }

    #[test]
    fn parafuso_com_espaco_aceita_soquete_e_chave() {
        let t = aperto(vec![]);
        assert!(t.len() == 2 && t.iter().all(|x| x.cabe && x.bate.is_empty()), "{t:?}");
        assert_eq!(t[1].giro, Some(360.));
    }

    #[test]
    fn teto_baixo_tira_o_soquete_e_parede_em_volta_tira_a_chave() {
        let t = aperto(vec![bloco(3, [-300., -300., 20.], [300., 300., 30.], false)]);
        assert!(!t[0].cabe && t[0].bate == ["p3"] && t[1].cabe, "{t:?}");
        // quatro paredes a 20 mm do eixo: o soquete entra, o cabo de 120 não
        let p = |i, de, ate| bloco(i, de, ate, false);
        let t = aperto(vec![p(3, [20., -30., 0.], [30., 30., 100.]), p(4, [-30., -30., 0.], [-20., 30., 100.]), p(5, [-20., 20., 0.], [20., 30., 100.]), p(6, [-20., -30., 0.], [20., -20., 100.])]);
        assert!(t[0].cabe && !t[1].cabe && t[1].giro == Some(0.), "{t:?}");
    }

    #[test]
    fn arco_livre_da_a_volta_no_zero() {
        assert_eq!(arco(&[true, true, false, true]), (3, 3));
        assert_eq!(arco(&[false, false]), (0, 0));
        assert_eq!(arco(&[true, true]), (0, 2));
    }

    #[test]
    fn percurso_vai_e_volta_no_arquivo_e_passo_antigo_abre() {
        let p = instrucoes::PassoInstrucao { nome: "1".into(), percurso: Some(Percurso { dir: [0., 0., 1.], dist: 80. }), ..Default::default() };
        let t = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<instrucoes::PassoInstrucao>(&t).unwrap(), p);
        assert_eq!(serde_json::from_str::<instrucoes::PassoInstrucao>(r#"{"nome":"velho"}"#).unwrap().percurso, None);
    }

    #[test]
    fn acha_a_familia_pelo_arquivo() {
        let (f, t) = da_biblioteca("fixadores/iso4762_M6x20.fkp").unwrap();
        assert!(f.id == "iso4762" && t.designacao == "M6");
        assert!(da_biblioteca("fixadores\\iso4762_M6x20_copia2.fkp").is_some());
        assert!(da_biblioteca("placa.fkp").is_none());
    }
}
