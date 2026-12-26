// SPDX-License-Identifier: LGPL-2.1-or-later
//! Miolo leve (B120, B177): paredes de superfície mínima (giroide, Schwarz-P, diamante) ou vigas (cúbica
//! de corpo centrado, octeto) dentro da peça, com casca externa.
//!
//! O que se calcula é o vazio: onde a distância até a casca passa da espessura e a célula não tem
//! material. A superfície dele sai de uma grade por tetraedros, que fecha sempre, e entra virada para
//! dentro na malha da peça. O lado de fora continua exato e o volume é o da peça menos o do vazio.

use crate::booleana::{booleana, OpMalha};
use crate::{add, dot, mul, normal_area, sub, Andamento, Bvh, Erro, Malha, V3};
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

/// Nós da grade: passar disso gasta memória e minutos.
const TETO_NOS: usize = 6_000_000;
const TETO_VIGAS: usize = 300_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Celula {
    Giroide,
    SchwarzP,
    Diamante,
    CorpoCentrado,
    Octeto,
}

impl Celula {
    /// Miolo de vigas? Só ele sai como treliça no 3MF.
    pub fn de_vigas(self) -> bool {
        matches!(self, Celula::CorpoCentrado | Celula::Octeto)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpcoesMiolo {
    pub celula: Celula,
    /// lado da célula, em mm
    pub tamanho: f64,
    /// parte do miolo que é material, de 0 a 1
    pub fracao: f64,
    /// casca externa em mm; zero deixa a peça aberta
    pub casca: f64,
    /// divisões da grade por célula
    pub resolucao: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Miolo {
    pub malha: Malha,
    /// fração de material medida no miolo pronto
    pub fracao: f64,
    /// parede ou viga mais fina, em mm; na superfície mínima é aproximada
    pub espessura: f64,
    /// volume da peça maciça e da peça leve, em mm³
    pub macico: f64,
    pub leve: f64,
    /// eixos das vigas, para o 3MF
    pub vigas: Vec<[V3; 2]>,
    /// a peça oca sem o miolo, para o 3MF de vigas; `None` sem casca
    pub oca: Option<Malha>,
}

/// Vigas de uma célula de lado 1.
fn segmentos(c: Celula) -> Vec<[V3; 2]> {
    let cantos: Vec<V3> = (0..8).map(|i| [f64::from(i & 1), f64::from(i >> 1 & 1), f64::from(i >> 2 & 1)]).collect();
    match c {
        Celula::CorpoCentrado => cantos.iter().map(|p| [[0.5; 3], *p]).collect(),
        Celula::Octeto => {
            let faces: Vec<V3> = (0..3).flat_map(|e| [0., 1.].map(|v| { let mut p = [0.5; 3]; p[e] = v; p })).collect();
            let perto = |a: V3, b: V3| (dot(sub(a, b), sub(a, b)) - 0.5).abs() < 1e-9;
            let mut v = Vec::new();
            for (i, f) in faces.iter().enumerate() {
                v.extend(cantos.iter().filter(|q| perto(*f, **q)).map(|q| [*f, *q]));
                v.extend(faces[i + 1..].iter().filter(|q| perto(*f, **q)).map(|q| [*f, *q]));
            }
            v
        }
        _ => vec![],
    }
}

/// Função da superfície mínima, com sinal, em coordenadas de célula.
fn superficie_minima(c: Celula, p: V3) -> f64 {
    let ((sx, cx), (sy, cy), (sz, cz)) = ((p[0] * TAU).sin_cos(), (p[1] * TAU).sin_cos(), (p[2] * TAU).sin_cos());
    match c {
        Celula::SchwarzP => cx + cy + cz,
        Celula::Diamante => sx * sy * sz + sx * cy * cz + cx * sy * cz + cx * cy * sz,
        _ => sx * cy + sy * cz + sz * cx,
    }
}

/// Material é onde o valor fica abaixo do nível. Nas vigas é a distância ao eixo mais perto: a célula é
/// espelhada nas suas faces, então a viga mais perto é sempre dela mesma.
fn valor(c: Celula, vigas: &[[V3; 2]], p: V3) -> f64 {
    if !c.de_vigas() {
        return superficie_minima(c, p).abs();
    }
    let q = p.map(|x| x - x.floor());
    let mut melhor = f64::INFINITY;
    for [a, b] in vigas {
        let (d, v) = (sub(*b, *a), sub(q, *a));
        let t = (dot(v, d) / dot(d, d)).clamp(0., 1.);
        let r = sub(v, mul(d, t));
        melhor = melhor.min(dot(r, r));
    }
    melhor.sqrt()
}

/// Nível que dá a fração de material pedida, medido em pontos espalhados numa célula.
pub fn nivel(c: Celula, fracao: f64) -> f64 {
    const N: usize = 64_000;
    // sequência de baixa discrepância: grade regular cairia sempre em cima das vigas inclinadas
    const PASSO: V3 = [0.819_172_513_4, 0.671_043_606_7, 0.549_700_477_9];
    let vigas = segmentos(c);
    let mut v: Vec<f64> = (0..N).map(|i| valor(c, &vigas, PASSO.map(|a| (0.5 + a * i as f64).fract()))).collect();
    let k = ((fracao.clamp(0., 1.) * v.len() as f64) as usize).min(v.len() - 1);
    *v.select_nth_unstable_by(k, f64::total_cmp).1
}

/// Parede ou viga mais fina, em fração do lado da célula. Na superfície mínima vale a conta de primeira
/// ordem: duas vezes o nível dividido pela maior inclinação da função sobre a superfície.
fn espessura(c: Celula, nivel: f64) -> f64 {
    if c.de_vigas() {
        return 2. * nivel;
    }
    const N: usize = 24;
    let h = 1e-4;
    let mut maior = 0f64;
    for i in 0..N * N * N {
        let p = [i % N, i / N % N, i / (N * N)].map(|k| (k as f64 + 0.5) / N as f64);
        if superficie_minima(c, p).abs() > 0.2 {
            continue;
        }
        let g: V3 = [0, 1, 2].map(|e| {
            let (mut a, mut b) = (p, p);
            a[e] -= h;
            b[e] += h;
            (superficie_minima(c, b) - superficie_minima(c, a)) / (2. * h)
        });
        maior = maior.max(dot(g, g).sqrt());
    }
    2. * nivel / maior.max(1e-9)
}

struct Grade {
    o: V3,
    h: f64,
    n: [usize; 3],
}

impl Grade {
    fn em_volta(lo: V3, hi: V3, h: f64) -> Result<Grade, Erro> {
        // a sobra quebrada tira os nós de cima das faces da peça
        let n = [0, 1, 2].map(|i| ((hi[i] - lo[i]) / h + 4.8).ceil() as usize + 1);
        if n.iter().map(|x| *x as f64).product::<f64>() > TETO_NOS as f64 {
            return Err(Erro::Operacao("a célula é pequena demais para o tamanho da peça: aumente a célula ou a casca".into()));
        }
        Ok(Grade { o: lo.map(|x| x - 2.37 * h), h, n })
    }

    fn total(&self) -> usize {
        self.n[0] * self.n[1] * self.n[2]
    }

    fn ponto(&self, i: usize) -> V3 {
        let k = [i % self.n[0], i / self.n[0] % self.n[1], i / (self.n[0] * self.n[1])];
        [0, 1, 2].map(|e| self.o[e] + self.h * k[e] as f64)
    }
}

/// Quanto cada nó está para dentro da peça, menos a casca. Fora da peça é negativo. Longe da casca o
/// valor é só um limite por baixo: ali quem decide é a célula.
fn profundidade(m: &Malha, g: &Grade, casca: f64, andamento: &Andamento) -> Result<Vec<f32>, Erro> {
    let bvh = Bvh::nova(m);
    let mut v = vec![-g.h as f32; g.total()];
    let fatia = g.n[0] * g.n[1];
    let fios = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(1).clamp(1, 8));
    let por_fio = g.n[2].div_ceil(fios);
    std::thread::scope(|s| {
        for (bloco, parte) in v.chunks_mut(por_fio * fatia).enumerate() {
            let bvh = &bvh;
            s.spawn(move || {
                let linhas = parte.len() / g.n[0];
                for (j, linha) in parte.chunks_mut(g.n[0]).enumerate() {
                    if andamento.cancelado() {
                        return;
                    }
                    if bloco == 0 && j % 64 == 0 {
                        andamento.avisar(j as f64 / linhas as f64);
                    }
                    let p0 = g.ponto((bloco * por_fio * g.n[1] + j) * g.n[0]);
                    // desvio mínimo para o raio não correr em cima de uma aresta
                    let raio = [p0[0] - g.h, p0[1] + g.h * 1.13e-4, p0[2] + g.h * 0.71e-4];
                    let mut toques = bvh.raio_todos(raio, [1., 0., 0.]);
                    toques.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-12);
                    if toques.is_empty() {
                        continue;
                    }
                    let (mut k, mut volta, mut livre) = (0, 0i32, 0f64);
                    for (i, saida) in linha.iter_mut().enumerate() {
                        let t = g.h * (i + 1) as f64;
                        while k < toques.len() && toques[k].0 <= t {
                            let [a, b, c] = m.tris[toques[k].1 as usize].map(|q| m.pos[q as usize]);
                            volta += if normal_area(a, b, c)[0] < 0. { 1 } else { -1 };
                            k += 1;
                        }
                        if volta <= 0 {
                            livre = 0.;
                            continue;
                        }
                        livre -= g.h;
                        if livre <= casca + 2. * g.h {
                            let p = [p0[0] + g.h * i as f64, p0[1], p0[2]];
                            livre = bvh.mais_proximo(p).map_or(0., |q| q.distancia);
                        }
                        *saida = (livre - casca) as f32;
                    }
                }
            });
        }
    });
    andamento.conferir()?;
    Ok(v)
}

/// Os seis tetraedros de um cubo em volta da diagonal, com a mesma orientação. Cada canto é uma soma de
/// bits: 1 é X, 2 é Y e 4 é Z. Cubos vizinhos partem a face comum do mesmo jeito, e a malha fecha.
const TETRAEDROS: [[usize; 4]; 6] = [[0, 1, 3, 7], [0, 2, 6, 7], [0, 4, 5, 7], [0, 3, 2, 7], [0, 6, 4, 7], [0, 5, 1, 7]];

/// Casca de onde `f` é positivo, com as normais para fora dele. A borda da grade deve ser negativa.
fn superficie(g: &Grade, f: &[f32], andamento: &Andamento) -> Result<Malha, Erro> {
    let minimo = g.h * 1e-4;
    // valor quase zero vira um pequeno: o ponto nunca cai em cima do nó e nenhum triângulo degenera
    let ler = |i: usize| {
        let v = f64::from(f[i]);
        if v.abs() < minimo { if v > 0. { minimo } else { -minimo } } else { v }
    };
    let passo = |c: usize| (c & 1) + (c >> 1 & 1) * g.n[0] + (c >> 2 & 1) * g.n[0] * g.n[1];
    let mut m = Malha::default();
    let mut nos: HashMap<(usize, usize), u32> = HashMap::new();
    for z in 0..g.n[2] - 1 {
        andamento.conferir()?;
        andamento.avisar(z as f64 / g.n[2] as f64);
        for y in 0..g.n[1] - 1 {
            for x in 0..g.n[0] - 1 {
                let base = x + g.n[0] * (y + g.n[1] * z);
                let cantos: [usize; 8] = std::array::from_fn(|c| base + passo(c));
                let cheios = cantos.iter().filter(|c| f[**c] > 0.).count();
                if cheios == 0 || cheios == 8 {
                    continue;
                }
                for t in TETRAEDROS {
                    let t = t.map(|c| cantos[c]);
                    let dentro = t.map(|i| f[i] > 0.);
                    let mut no = |a: usize, b: usize| {
                        let (a, b) = (t[a].min(t[b]), t[a].max(t[b]));
                        *nos.entry((a, b)).or_insert_with(|| {
                            let (fa, fb) = (ler(a), ler(b));
                            let (pa, pb) = (g.ponto(a), g.ponto(b));
                            m.pos.push(add(pa, mul(sub(pb, pa), fa / (fa - fb))));
                            (m.pos.len() - 1) as u32
                        })
                    };
                    // permutações pares que põem o canto sozinho, ou o par, na frente
                    const UM: [[usize; 4]; 4] = [[0, 1, 2, 3], [1, 0, 3, 2], [2, 3, 0, 1], [3, 2, 1, 0]];
                    const DOIS: [[usize; 4]; 6] = [[0, 1, 2, 3], [0, 2, 3, 1], [0, 3, 1, 2], [1, 2, 0, 3], [1, 3, 2, 0], [2, 3, 0, 1]];
                    match dentro.iter().filter(|d| **d).count() {
                        n @ (1 | 3) => {
                            let Some([a, b, c, d]) = UM.into_iter().find(|p| dentro[p[0]] == (n == 1)) else { continue };
                            let (p, q, r) = (no(a, b), no(a, c), no(a, d));
                            m.tris.push(if n == 1 { [p, q, r] } else { [p, r, q] });
                        }
                        2 => {
                            let Some([a, b, c, d]) = DOIS.into_iter().find(|p| dentro[p[0]] && dentro[p[1]]) else { continue };
                            let (ac, ad, bd, bc) = (no(a, c), no(a, d), no(b, d), no(b, c));
                            m.tris.push([ac, ad, bd]);
                            m.tris.push([ac, bd, bc]);
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    Ok(m)
}

fn virada(mut m: Malha) -> Malha {
    m.tris.iter_mut().for_each(|t| t.swap(1, 2));
    m
}

/// Eixos das vigas que passam por dentro da peça, sem repetir a viga da célula vizinha.
fn vigas_na_peca(m: &Malha, o: &OpcoesMiolo) -> Result<Vec<[V3; 2]>, Erro> {
    let Some((lo, hi)) = m.caixa() else { return Ok(vec![]) };
    let n = [0, 1, 2].map(|i| ((hi[i] - lo[i]) / o.tamanho).ceil().max(1.) as usize);
    let uma = segmentos(o.celula);
    if n[0] * n[1] * n[2] * uma.len() > TETO_VIGAS {
        return Err(Erro::Operacao("a célula é pequena demais para o tamanho da peça: aumente a célula ou a casca".into()));
    }
    let bvh = Bvh::nova(m);
    let mut vistas: HashSet<[i64; 6]> = HashSet::new();
    let mut v = Vec::new();
    for i in 0..n[0] * n[1] * n[2] {
        let c = [i % n[0], i / n[0] % n[1], i / (n[0] * n[1])].map(|x| x as f64);
        for [a, b] in &uma {
            let (a, b) = (add(c, *a), add(c, *b));
            // as pontas caem em múltiplos de meia célula
            let k = |p: V3| p.map(|x| (x * 2.).round() as i64);
            let (ka, kb) = (k(a).min(k(b)), k(a).max(k(b)));
            if !vistas.insert([ka[0], ka[1], ka[2], kb[0], kb[1], kb[2]]) {
                continue;
            }
            let (a, b) = (add(lo, mul(a, o.tamanho)), add(lo, mul(b, o.tamanho)));
            if (0..5).any(|t| bvh.contem(add(a, mul(sub(b, a), 0.1 + 0.2 * f64::from(t))))) {
                v.push([a, b]);
            }
        }
    }
    Ok(v)
}

/// Troca o macico por casca e miolo. `m` deve estar fechada.
pub fn preencher(m: &Malha, o: &OpcoesMiolo, andamento: &Andamento) -> Result<Miolo, Erro> {
    let pedir = |t: &str| Erro::Operacao(t.into());
    if !(0.02..=0.95).contains(&o.fracao) {
        return Err(pedir("a parte cheia do miolo deve ficar entre 2 e 95 %"));
    }
    if o.tamanho < 0.5 || o.casca < 0. {
        return Err(pedir("a célula deve ter pelo menos 0,5 mm e a casca não pode ser negativa"));
    }
    let m = m.soldada();
    if !m.fechada() || m.volume() <= 0. {
        return Err(pedir("o miolo precisa de uma malha fechada: repare a malha antes"));
    }
    let (lo, hi) = m.caixa().unwrap_or_default();
    let divisao = o.tamanho / o.resolucao.clamp(6, 40) as f64;
    // a casca precisa de pelo menos um passo de grade
    let h = if o.casca > 0. { divisao.min(o.casca) } else { divisao };
    let g = Grade::em_volta(lo, hi, h)?;
    let t = nivel(o.celula, o.fracao);
    let uma = segmentos(o.celula);
    // leva o valor da célula para perto de milímetros, a unidade da profundidade
    let escala = if o.celula.de_vigas() { o.tamanho } else { o.tamanho / TAU };
    let material = |p: V3| (t - valor(o.celula, &uma, mul(sub(p, lo), 1. / o.tamanho))) * escala;
    let macico = m.volume();
    let espessura = espessura(o.celula, t) * o.tamanho;
    let vigas = if o.celula.de_vigas() { vigas_na_peca(&m, o)? } else { vec![] };
    if o.casca <= 0. {
        andamento.etapa("Montando o miolo");
        let f: Vec<f32> = (0..g.total())
            .map(|i| {
                let p = g.ponto(i);
                let borda = (0..3).map(|e| (p[e] - lo[e]).min(hi[e] - p[e]) + h).fold(f64::INFINITY, f64::min);
                material(p).min(borda) as f32
            })
            .collect();
        let bloco = superficie(&g, &f, andamento)?;
        andamento.etapa("Recortando o miolo na peça");
        let malha = booleana(&m, &bloco, OpMalha::Intersectar)?;
        andamento.conferir()?;
        let leve = malha.volume();
        return Ok(Miolo { malha, fracao: leve / macico, espessura, macico, leve, vigas, oca: None });
    }
    andamento.etapa("Medindo a casca");
    let mut f = profundidade(&m, &g, o.casca, andamento)?;
    let dentro = superficie(&g, &f, andamento)?;
    let oco = dentro.volume();
    if oco <= 0. {
        return Err(pedir("a casca ocupa a peça toda: diminua a casca"));
    }
    let oca = o.celula.de_vigas().then(|| crate::juntar([&m, &virada(dentro)]));
    andamento.etapa("Montando o miolo");
    for (i, v) in f.iter_mut().enumerate().filter(|(_, v)| **v > 0.) {
        *v = v.min(-material(g.ponto(i)) as f32);
    }
    let vazio = superficie(&g, &f, andamento)?;
    let tirado = vazio.volume();
    if vazio.tris.is_empty() {
        return Err(pedir("não sobrou vazio no miolo: aumente a célula ou diminua a parte cheia"));
    }
    let mut malha = crate::juntar([&m, &virada(vazio)]);
    malha.nome = m.nome;
    malha.material = m.material;
    Ok(Miolo { malha, fracao: 1. - tirado / oco, espessura, macico, leve: macico - tirado, vigas, oca })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::teste::*;

    fn rodar(m: &Malha, o: OpcoesMiolo) -> Miolo {
        let r = preencher(m, &o, &Andamento::default()).unwrap();
        let d = r.malha.soldada().diagnostico();
        assert!(d.arestas_livres == 0 && d.arestas_invertidas == 0 && d.arestas_nao_manifold == 0, "{o:?}: {d:?}");
        r
    }

    const G: OpcoesMiolo = OpcoesMiolo { celula: Celula::Giroide, tamanho: 10., fracao: 0.3, casca: 0., resolucao: 16 };

    #[test]
    fn casca_da_grade_fecha_e_tem_o_volume_da_esfera() {
        // esfera de raio 10 com passo 0,5: 4/3·π·1000 = 4188,8
        let g = Grade::em_volta([-10.; 3], [10.; 3], 0.5).unwrap();
        let f: Vec<f32> = (0..g.total()).map(|i| { let p = g.ponto(i); (10. - dot(p, p).sqrt()) as f32 }).collect();
        let m = superficie(&g, &f, &Andamento::default()).unwrap();
        assert!(m.diagnostico().estanque(), "{:?}", m.diagnostico());
        assert!((m.volume() - 4188.8).abs() < 25., "{}", m.volume());
    }

    /// Cubo de 40 com 4 células inteiras por lado e 30 % de material: 0,3 · 64000 = 19200 mm³.
    #[test]
    fn as_tres_superficies_dao_a_fracao_pedida() {
        for celula in [Celula::Giroide, Celula::SchwarzP, Celula::Diamante] {
            let r = rodar(&caixa([40.; 3]), OpcoesMiolo { celula, ..G });
            assert!((r.leve - 19200.).abs() < 600., "{celula:?}: {}", r.leve);
            assert!(r.espessura > 0.4 && r.espessura < 5., "{celula:?}: {}", r.espessura);
        }
    }

    /// Casca de 2 num cubo de 40: o miolo é um cubo de 36, com 46656 mm³.
    #[test]
    fn com_casca_o_lado_de_fora_nao_muda_e_o_volume_fecha() {
        let c = caixa([40.; 3]);
        let r = rodar(&c, OpcoesMiolo { casca: 2., ..G });
        assert!((r.malha.caixa().unwrap().1[0] - 40.).abs() < 1e-12);
        assert!((r.malha.volume() - r.leve).abs() < 1e-6);
        let miolo = (r.macico - r.leve) / (1. - r.fracao);
        assert!((miolo - 46656.).abs() < 470., "{miolo}");
        assert!((r.fracao - 0.3).abs() < 0.04, "{}", r.fracao);
    }

    /// Vigas finas: a fração é perto do comprimento vezes a área. Corpo centrado tem 4·√3 de comprimento
    /// por célula e octeto 24·√½ (12 nas faces, divididas com a vizinha, e 12 no octaedro). O encontro das
    /// vigas conta uma vez só, então a fração real fica um pouco abaixo da conta.
    #[test]
    fn vigas_tem_o_raio_da_conta() {
        for (c, comprimento) in [(Celula::CorpoCentrado, 4. * 3f64.sqrt()), (Celula::Octeto, 24. * 0.5f64.sqrt())] {
            let r = nivel(c, 0.05);
            let conta = comprimento * std::f64::consts::PI * r * r;
            assert!(conta > 0.049 && conta < 0.05 * 1.35, "{c:?}: {r} {conta}");
        }
        assert_eq!((segmentos(Celula::CorpoCentrado).len(), segmentos(Celula::Octeto).len()), (8, 36));
    }

    #[test]
    fn trelica_no_cubo_guarda_vigas_e_peca_oca() {
        let r = rodar(&caixa([20.; 3]), OpcoesMiolo { celula: Celula::CorpoCentrado, fracao: 0.2, casca: 1., ..G });
        // 8 células de 8 meias diagonais, nenhuma repetida
        assert_eq!(r.vigas.len(), 64);
        // casca de 1 num cubo de 20: 8000 - 18³ = 2168
        assert!((r.oca.unwrap().volume() - 2168.).abs() < 120.);
        assert!((r.fracao - 0.2).abs() < 0.04, "{}", r.fracao);
    }

    #[test]
    fn pedido_impossivel_diz_o_que_mudar() {
        let c = caixa([10.; 3]);
        let erro = |o: OpcoesMiolo| preencher(&c, &o, &Andamento::default()).unwrap_err().to_string();
        assert!(erro(OpcoesMiolo { casca: 6., ..G }).contains("diminua a casca"));
        assert!(erro(OpcoesMiolo { fracao: 0., ..G }).contains("95"));
        assert!(erro(OpcoesMiolo { tamanho: 0.6, resolucao: 40, ..G }).contains("aumente"));
        let mut aberta = c.clone();
        aberta.tris.pop();
        assert!(preencher(&aberta, &G, &Andamento::default()).is_err());
    }
}
