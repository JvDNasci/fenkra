// SPDX-License-Identifier: LGPL-2.1-or-later
//! Engenharia reversa (B158, ADR 0136): da malha ou da nuvem às formas exatas.
//!
//! 1. [`segmentar`] cresce regiões por normal e curvatura, sobre os triângulos da malha ou os pontos
//!    da nuvem;
//! 2. [`ajustar`] acha o plano, o cilindro, a esfera ou o cone de cada região por mínimos quadrados da
//!    distância exata e mede o desvio;
//! 3. [`criar`] põe o resultado no documento como referência ou superfície comum, com números editáveis.
//!
//! O reconhecimento de `malha_primitivas` (B169) serve a STL limpo, onde o vértice está na superfície.
//! Aqui a entrada é medida: tem ruído, e por isso o ajuste usa todos os pontos e descarta os que fogem.

use crate::geo3d::*;
use crate::malha_primitivas::{ajuste_cilindro, ajuste_cone, ajuste_esfera, ajuste_plano, base, centroide, Amostra, Primitiva};
use fenkra_core::{AxisRef, CurveRef, Document, Id, PointRef, RefKind};
use fenkra_malha::alinhar::resolver;
use fenkra_malha::{nuvem, Bvh, Malha};
use std::collections::{HashMap, VecDeque};

/// Item que não entrou em nenhuma região.
pub const SEM_REGIAO: u32 = u32::MAX;
/// Vizinhos que definem a normal de um ponto da nuvem.
const VIZINHOS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpcoesRegioes {
    /// maior ângulo entre normais vizinhas da mesma região, em graus
    pub angulo: f64,
    /// maior diferença de curvatura para a média da região, em 1/mm; zero usa só a normal
    pub curvatura: f64,
    /// região com menos itens que isto não fica
    pub minimo: usize,
}

impl Default for OpcoesRegioes {
    fn default() -> Self {
        OpcoesRegioes { angulo: 15., curvatura: 0., minimo: 20 }
    }
}

/// Partição da malha (um item por triângulo) ou da nuvem (um item por ponto).
#[derive(Clone, Debug)]
pub struct Regioes {
    pub nuvem: bool,
    /// região de cada item
    pub de: Vec<u32>,
    /// itens de cada região, da maior para a menor
    pub itens: Vec<Vec<u32>>,
    /// normal de cada item, já suavizada
    pub normais: Vec<V3>,
}

impl Regioes {
    pub fn soltos(&self) -> usize {
        self.de.iter().filter(|r| **r == SEM_REGIAO).count()
    }
}

struct Itens {
    p: Vec<V3>,
    n: Vec<V3>,
    peso: Vec<f64>,
    viz: Vec<Vec<u32>>,
}

fn itens_da_malha(m: &Malha, angulo: f64) -> Itens {
    let canto = |t: &[u32; 3]| t.map(|i| m.pos[i as usize]);
    let cheia: Vec<V3> = m.tris.iter().map(canto).map(|[a, b, c]| cross(sub(b, a), sub(c, a))).collect();
    let mut arestas: HashMap<(u32, u32), Vec<u32>> = HashMap::with_capacity(m.tris.len() * 2);
    for (i, t) in m.tris.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            arestas.entry((a.min(b), a.max(b))).or_default().push(i as u32);
        }
    }
    let viz: Vec<Vec<u32>> = m
        .tris
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let mut v: Vec<u32> = (0..3)
                .flat_map(|k| {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    arestas[&(a.min(b), a.max(b))].iter().copied()
                })
                .filter(|j| *j as usize != i)
                .collect();
            v.sort_unstable();
            v.dedup();
            v
        })
        .collect();
    let peso: Vec<f64> = cheia.iter().map(|n| norm(*n) / 2.).collect();
    let mut n: Vec<V3> = cheia.iter().map(|n| unit(*n).unwrap_or([0.; 3])).collect();
    // média com os vizinhos parecidos: tira o ruído e não arredonda a aresta viva
    let limite = (angulo * 1.5).min(80.).to_radians().cos();
    for _ in 0..3 {
        n = (0..n.len())
            .map(|i| {
                let soma = viz[i].iter().map(|j| *j as usize).filter(|j| dot(n[*j], n[i]) >= limite).fold(mul(n[i], peso[i]), |s, j| add(s, mul(n[j], peso[j])));
                unit(soma).unwrap_or(n[i])
            })
            .collect();
    }
    let p = m.tris.iter().map(canto).map(|[a, b, c]| mul(add(add(a, b), c), 1. / 3.)).collect();
    Itens { p, n, peso, viz }
}

/// Curvatura de cada item: quanto a normal gira por milímetro até os vizinhos parecidos.
fn curvaturas(it: &Itens, cos_min: f64) -> Vec<f64> {
    let parecidos = |i: usize| -> Vec<usize> { it.viz[i].iter().map(|j| *j as usize).filter(|j| dot(it.n[i], it.n[*j]) >= cos_min).collect() };
    let media = |v: Vec<f64>| if v.is_empty() { 0. } else { v.iter().sum::<f64>() / v.len() as f64 };
    let mut k: Vec<f64> = (0..it.p.len()).map(|i| media(parecidos(i).iter().map(|&j| dist(it.n[i], it.n[j]) / dist(it.p[i], it.p[j]).max(1e-12)).collect())).collect();
    for _ in 0..2 {
        k = (0..k.len()).map(|i| media(parecidos(i).iter().map(|&j| k[j]).chain([k[i]]).collect())).collect();
    }
    k
}

/// Separa a malha ou a nuvem em regiões lisas.
pub fn segmentar(m: &Malha, o: &OpcoesRegioes) -> Result<Regioes, String> {
    let nuvem_de_pontos = m.tris.is_empty();
    if m.pos.len() < 4 {
        return Err("a malha é pequena demais para separar em regiões".into());
    }
    if !(o.angulo > 0. && o.angulo < 90.) {
        return Err("o ângulo entre normais precisa ficar entre 0 e 90 graus".into());
    }
    let it = if nuvem_de_pontos {
        let viz = nuvem::vizinhanca(&m.pos, VIZINHOS);
        Itens { p: m.pos.clone(), n: nuvem::normais(&m.pos, &viz), peso: vec![1.; m.pos.len()], viz }
    } else {
        itens_da_malha(m, o.angulo)
    };
    let cos_min = o.angulo.to_radians().cos();
    let k = curvaturas(&it, cos_min);
    // na nuvem, a normal perto de uma quina muda aos poucos de uma face para a outra: o ponto que vê
    // essa mudança entra na região, mas não a leva adiante
    let espalha: Vec<bool> = (0..it.p.len()).map(|i| !nuvem_de_pontos || it.viz[i].iter().all(|j| dot(it.n[i], it.n[*j as usize]) >= cos_min)).collect();
    let mut ordem: Vec<usize> = (0..it.p.len()).filter(|i| espalha[*i]).collect();
    ordem.sort_by(|a, b| k[*a].total_cmp(&k[*b]));
    let mut de = vec![SEM_REGIAO; it.p.len()];
    let mut grupos: Vec<Vec<u32>> = vec![];
    for s in ordem {
        if de[s] != SEM_REGIAO {
            continue;
        }
        let r = grupos.len() as u32;
        let (mut g, mut soma) = (vec![s as u32], k[s]);
        de[s] = r;
        let mut fila = VecDeque::from([s]);
        while let Some(i) = fila.pop_front() {
            if !espalha[i] {
                continue;
            }
            for &j in &it.viz[i] {
                let j = j as usize;
                let media = soma / g.len() as f64;
                if de[j] == SEM_REGIAO && dot(it.n[i], it.n[j]) >= cos_min && (o.curvatura <= 0. || (k[j] - media).abs() <= o.curvatura) {
                    de[j] = r;
                    g.push(j as u32);
                    soma += k[j];
                    fila.push_back(j);
                }
            }
        }
        grupos.push(g);
    }
    // região pequena some; na malha, os triângulos dela vão para o vizinho mais parecido
    let grande: Vec<bool> = grupos.iter().map(|g| g.len() >= o.minimo.max(1)).collect();
    let mut resto: Vec<usize> = vec![];
    for (i, r) in de.iter_mut().enumerate() {
        if *r == SEM_REGIAO || !grande[*r as usize] {
            *r = SEM_REGIAO;
            resto.push(i);
        }
    }
    // o triângulo fino medido com ruído tem a normal bem torta: aqui a folga do ângulo é maior
    let cos_resto = (o.angulo * 3.).min(80.).to_radians().cos();
    while !nuvem_de_pontos && !resto.is_empty() {
        let novo: Vec<(usize, u32)> = resto
            .iter()
            .filter_map(|i| {
                let v = it.viz[*i].iter().map(|j| *j as usize).filter(|j| de[*j] != SEM_REGIAO && dot(it.n[*i], it.n[*j]) >= cos_resto);
                v.max_by(|a, b| dot(it.n[*i], it.n[*a]).total_cmp(&dot(it.n[*i], it.n[*b]))).map(|j| (*i, de[j]))
            })
            .collect();
        if novo.is_empty() {
            break;
        }
        novo.iter().for_each(|(i, r)| de[*i] = *r);
        resto.retain(|i| de[*i] == SEM_REGIAO);
    }
    let mut itens: Vec<Vec<u32>> = vec![vec![]; grupos.len()];
    for (i, r) in de.iter().enumerate() {
        if *r != SEM_REGIAO {
            itens[*r as usize].push(i as u32);
        }
    }
    itens.retain(|g| !g.is_empty());
    if itens.is_empty() {
        return Err("nenhuma região passou do tamanho mínimo: diminua o mínimo ou aumente o ângulo".into());
    }
    let tamanho = |g: &[u32]| g.iter().map(|i| it.peso[*i as usize]).sum::<f64>();
    itens.sort_by(|a, b| tamanho(b).total_cmp(&tamanho(a)).then(a[0].cmp(&b[0])));
    for (r, g) in itens.iter().enumerate() {
        g.iter().for_each(|i| de[*i as usize] = r as u32);
    }
    Ok(Regioes { nuvem: nuvem_de_pontos, de, itens, normais: it.n })
}

/// Pontos e normais de uma região: os vértices dos triângulos dela, ou os próprios pontos da nuvem.
pub fn amostra(m: &Malha, r: &Regioes, qual: usize) -> Option<Amostra> {
    let g = r.itens.get(qual)?;
    if r.nuvem {
        return Some(Amostra { pts: g.iter().map(|i| m.pos[*i as usize]).collect(), nrm: g.iter().map(|i| r.normais[*i as usize]).collect() });
    }
    let mut em: HashMap<u32, usize> = HashMap::new();
    let mut a = Amostra { pts: vec![], nrm: vec![] };
    for t in g.iter().map(|i| m.tris[*i as usize]) {
        let [p, q, s] = t.map(|i| m.pos[i as usize]);
        let n = cross(sub(q, p), sub(s, p));
        for v in t {
            let k = *em.entry(v).or_insert_with(|| {
                a.pts.push(m.pos[v as usize]);
                a.nrm.push([0.; 3]);
                a.pts.len() - 1
            });
            a.nrm[k] = add(a.nrm[k], n);
        }
    }
    a.nrm.iter_mut().for_each(|n| *n = unit(*n).unwrap_or([0., 0., 1.]));
    Some(a)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tipo {
    Plano,
    Cilindro,
    Esfera,
    Cone,
}

impl Tipo {
    pub const TODOS: [Tipo; 4] = [Tipo::Plano, Tipo::Cilindro, Tipo::Esfera, Tipo::Cone];

    pub fn nome(self) -> &'static str {
        match self {
            Tipo::Plano => "Plano",
            Tipo::Cilindro => "Cilindro",
            Tipo::Esfera => "Esfera",
            Tipo::Cone => "Cone",
        }
    }
}

/// Forma exata de uma região e o quanto ela erra os pontos.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ajuste {
    pub tipo: Tipo,
    pub forma: Primitiva,
    /// maior distância de um ponto da região à forma, em mm, com os descartados
    pub maximo: f64,
    /// distância quadrática média dos pontos usados, em mm
    pub rms: f64,
    pub pontos: usize,
    /// pontos fora da curva, que não entraram na conta
    pub descartados: usize,
    /// início e fim ao longo do eixo (cilindro, a partir de `o`; cone, a partir do ápice)
    pub faixa: [f64; 2],
    /// quanto da volta a região cobre, em graus; arco curto dá raio pouco confiável
    pub cobertura: f64,
}

impl Ajuste {
    pub fn raio(&self) -> Option<f64> {
        match self.forma {
            Primitiva::Cilindro { r, .. } | Primitiva::Esfera { r, .. } => Some(r),
            _ => None,
        }
    }

    /// Semiângulo do cone, em graus.
    pub fn semiangulo(&self) -> Option<f64> {
        match self.forma {
            Primitiva::Cone { ang, .. } => Some(ang.to_degrees()),
            _ => None,
        }
    }

    pub fn arco_curto(&self) -> bool {
        self.tipo != Tipo::Plano && self.cobertura < 40.
    }
}

/// Derivada da distância nos parâmetros locais: deslocamento, inclinação do eixo e tamanho. Parâmetro
/// que a forma não tem fica zerado.
fn derivada(f: &Primitiva, p: V3, (x, y): (V3, V3)) -> (f64, [f64; 6]) {
    let (d, n) = f.distancia(p);
    let j = match *f {
        Primitiva::Cilindro { o, eixo, .. } => {
            let h = dot(sub(p, o), eixo);
            [-dot(n, x), -dot(n, y), -h * dot(n, x), -h * dot(n, y), -1., 0.]
        }
        Primitiva::Esfera { .. } => [-n[0], -n[1], -n[2], -1., 0., 0.],
        Primitiva::Cone { apice, eixo, ang } => {
            let v = sub(p, apice);
            let h = dot(v, eixo);
            let rad = sub(v, mul(eixo, h));
            let rho = norm(rad);
            let g = mul(rad, 1. / rho.max(1e-12));
            let (s, c) = ang.sin_cos();
            let braco = -(h * c + rho * s);
            [-n[0], -n[1], -n[2], braco * dot(g, x), braco * dot(g, y), -(rho * s + h * c)]
        }
        _ => [0.; 6],
    };
    (d, j)
}

fn mexer(f: &Primitiva, d: &[f64; 6], (x, y): (V3, V3)) -> Option<Primitiva> {
    let inclinar = |e: V3, a: f64, b: f64| unit(add(e, add(mul(x, a), mul(y, b))));
    let r = match *f {
        Primitiva::Cilindro { o, eixo, r } => Primitiva::Cilindro { o: add(o, add(mul(x, d[0]), mul(y, d[1]))), eixo: inclinar(eixo, d[2], d[3])?, r: r + d[4] },
        Primitiva::Esfera { c, r } => Primitiva::Esfera { c: add(c, [d[0], d[1], d[2]]), r: r + d[3] },
        Primitiva::Cone { apice, eixo, ang } => Primitiva::Cone { apice: add(apice, [d[0], d[1], d[2]]), eixo: inclinar(eixo, d[3], d[4])?, ang: ang + d[5] },
        outro => outro,
    };
    let bom = match r {
        Primitiva::Cilindro { r, .. } | Primitiva::Esfera { r, .. } => r > 0. && r.is_finite(),
        Primitiva::Cone { ang, .. } => ang > 1e-3 && ang < std::f64::consts::FRAC_PI_2 - 1e-3,
        _ => true,
    };
    bom.then_some(r)
}

/// Mínimos quadrados da distância exata, com passo amortecido.
fn refinar(f0: Primitiva, pts: &[V3]) -> Primitiva {
    if matches!(f0, Primitiva::Plano { .. }) {
        return f0;
    }
    let custo = |f: &Primitiva| pts.iter().map(|p| f.distancia(*p).0.powi(2)).sum::<f64>();
    let (mut f, mut c, mut lambda) = (f0, custo(&f0), 1e-4);
    for _ in 0..60 {
        let eixos = match f {
            Primitiva::Cilindro { eixo, .. } | Primitiva::Cone { eixo, .. } => base(eixo),
            _ => ([1., 0., 0.], [0., 1., 0.]),
        };
        let (mut a, mut b) = ([[0.; 6]; 6], [0.; 6]);
        for p in pts {
            let (d, j) = derivada(&f, *p, eixos);
            for (i, linha) in a.iter_mut().enumerate() {
                linha.iter_mut().zip(j).for_each(|(v, jk)| *v += j[i] * jk);
                b[i] -= j[i] * d;
            }
        }
        let mut andou = false;
        while lambda < 1e12 {
            let mut al = a;
            for (i, linha) in al.iter_mut().enumerate() {
                linha[i] = if linha[i] == 0. { 1. } else { linha[i] * (1. + lambda) };
            }
            let novo = resolver(al, b).and_then(|x| mexer(&f, &x, eixos)).map(|g| (g, custo(&g)));
            match novo {
                Some((g, cg)) if cg < c => {
                    let ganho = c - cg;
                    (f, c) = (g, cg);
                    lambda = (lambda * 0.1).max(1e-12);
                    andou = ganho > 1e-12 * c;
                    break;
                }
                _ => lambda *= 10.,
            }
        }
        if !andou {
            break;
        }
    }
    f
}

fn mover(f: Primitiva, t: V3) -> Primitiva {
    match f {
        Primitiva::Plano { o, n } => Primitiva::Plano { o: add(o, t), n },
        Primitiva::Cilindro { o, eixo, r } => Primitiva::Cilindro { o: add(o, t), eixo, r },
        Primitiva::Cone { apice, eixo, ang } => Primitiva::Cone { apice: add(apice, t), eixo, ang },
        Primitiva::Esfera { c, r } => Primitiva::Esfera { c: add(c, t), r },
        Primitiva::Toro { c, eixo, maior, menor } => Primitiva::Toro { c: add(c, t), eixo, maior, menor },
    }
}

fn inicial(tipo: Tipo, a: &Amostra) -> Option<Primitiva> {
    match tipo {
        Tipo::Plano => ajuste_plano(a),
        Tipo::Cilindro => ajuste_cilindro(a),
        Tipo::Esfera => ajuste_esfera(a),
        Tipo::Cone => ajuste_cone(a),
    }
}

/// Pontos que entram em cada volta do ajuste. O desvio é medido em todos.
const PONTOS_DO_AJUSTE: usize = 5000;

fn ajustar_tipo(a: &Amostra, tipo: Tipo) -> Option<Ajuste> {
    // perto da origem as somas de quadrados não perdem algarismos
    let c = centroide(&a.pts);
    let pts: Vec<V3> = a.pts.iter().map(|p| sub(*p, c)).collect();
    let tamanho = pts.iter().map(|p| norm(*p)).fold(0., f64::max);
    let mut usa = vec![true; pts.len()];
    let mut forma = None;
    for _ in 0..4 {
        let quantos = usa.iter().filter(|u| **u).count();
        let passo = quantos.div_ceil(PONTOS_DO_AJUSTE).max(1);
        let quais: Vec<usize> = (0..pts.len()).filter(|i| usa[*i]).step_by(passo).collect();
        let am = Amostra { pts: quais.iter().map(|i| pts[*i]).collect(), nrm: quais.iter().map(|i| a.nrm[*i]).collect() };
        let f = refinar(inicial(tipo, &am)?, &am.pts);
        forma = Some(f);
        // descarta quem foge muito da mediana, que não se deixa levar pelos pontos ruins
        let d: Vec<f64> = pts.iter().map(|p| f.distancia(*p).0.abs()).collect();
        let mut o = d.clone();
        o.sort_by(f64::total_cmp);
        let limite = (3.5 * 1.4826 * o[o.len() / 2]).max(1e-9 * tamanho);
        let nova: Vec<bool> = d.iter().map(|x| *x <= limite).collect();
        // muito ponto fora quer dizer que a forma não é esta: fica o ajuste em todos
        if nova.iter().filter(|u| **u).count() * 10 < pts.len() * 8 || nova == usa {
            break;
        }
        usa = nova;
    }
    let f = forma?;
    // raio enorme é um plano mal lido
    if matches!(f, Primitiva::Cilindro { r, .. } | Primitiva::Esfera { r, .. } if r > 100. * tamanho) {
        return None;
    }
    let d: Vec<f64> = pts.iter().map(|p| f.distancia(*p).0.abs()).collect();
    let usados: Vec<f64> = d.iter().zip(&usa).filter(|x| *x.1).map(|x| *x.0).collect();
    let rms = (usados.iter().map(|x| x * x).sum::<f64>() / usados.len().max(1) as f64).sqrt();
    let (mut faixa, mut cobertura) = ([0.; 2], 360.);
    if let Primitiva::Cilindro { o, eixo, .. } | Primitiva::Cone { apice: o, eixo, .. } = f {
        let h: Vec<f64> = pts.iter().map(|p| dot(sub(*p, o), eixo)).collect();
        faixa = [h.iter().copied().fold(f64::MAX, f64::min), h.iter().copied().fold(f64::MIN, f64::max)];
        let (x, y) = base(eixo);
        let mut t: Vec<f64> = pts.iter().map(|p| dot(sub(*p, o), y).atan2(dot(sub(*p, o), x)).to_degrees()).collect();
        t.sort_by(f64::total_cmp);
        let volta = t[0] + 360. - t[t.len() - 1];
        cobertura = 360. - t.windows(2).map(|w| w[1] - w[0]).fold(volta, f64::max);
    } else if let Primitiva::Esfera { c, .. } = f {
        // o vão entre pontos vizinhos também conta como volta aberta no cilindro; na esfera, a calota
        let dir: Vec<V3> = pts.iter().filter_map(|p| unit(sub(*p, c))).collect();
        let meio = unit(centroide(&dir)).unwrap_or([0., 0., 1.]);
        cobertura = 2. * dir.iter().map(|v| dot(*v, meio).clamp(-1., 1.).acos().to_degrees()).fold(0., f64::max);
    }
    Some(Ajuste { tipo, forma: mover(f, c), maximo: d.iter().copied().fold(0., f64::max), rms, pontos: pts.len(), descartados: usa.iter().filter(|u| !**u).count(), faixa, cobertura })
}

/// Ajusta a região. Sem tipo pedido, fica a forma mais simples entre as que erram quase o mesmo:
/// um cilindro de raio enorme sempre erra um pouco menos que o plano, e nem por isso é a resposta.
pub fn ajustar(a: &Amostra, tipo: Option<Tipo>) -> Result<Ajuste, String> {
    if a.pts.len() < 6 {
        return Err("a região tem menos de seis pontos: escolha outra ou aumente o ângulo".into());
    }
    if let Some(t) = tipo {
        return ajustar_tipo(a, t).ok_or_else(|| format!("a região não tem forma de {}: escolha outro tipo", t.nome().to_lowercase()));
    }
    let v: Vec<Ajuste> = Tipo::TODOS.iter().filter_map(|t| ajustar_tipo(a, *t)).collect();
    // sem descarte: a forma errada pode encaixar bem só numa parte dos pontos
    let erro = |x: &Ajuste| x.rms * (1. + 5. * x.descartados as f64 / x.pontos as f64);
    let melhor = v.iter().map(erro).fold(f64::MAX, f64::min);
    let (lo, hi) = a.pts.iter().fold(([f64::MAX; 3], [f64::MIN; 3]), |(l, h), p| ([0, 1, 2].map(|i| l[i].min(p[i])), [0, 1, 2].map(|i| h[i].max(p[i]))));
    let folga = 1e-6 * dist(lo, hi);
    v.into_iter().find(|x| erro(x) <= 1.3 * melhor + folga).ok_or_else(|| "nenhuma forma simples serve nesta região".into())
}

/// O que o ajuste vira no documento.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Saida {
    /// plano, eixo ou centro, para apoiar esboços e furos
    Referencia,
    /// a superfície inteira, com raio e comprimento editáveis
    Superficie,
}

/// Número como expressão do documento.
fn num(v: f64, casas: usize) -> String {
    let t = format!("{v:.casas$}");
    let t = if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.') } else { t.as_str() };
    if t.is_empty() || t == "-0" { "0".into() } else { t.into() }
}

/// Dá nome ao elemento sem repetir um que já existe.
pub(crate) fn nomear(doc: &mut Document, id: Id, nome: &str) {
    let mut novo = nome.to_string();
    let mut n = 2;
    while doc.references.iter().any(|r| r.id != id && r.name == novo) {
        novo = format!("{nome} ({n})");
        n += 1;
    }
    if let Some(r) = doc.references.iter_mut().find(|r| r.id == id) {
        r.name = novo;
    }
}

/// Cria os elementos do ajuste e devolve o principal.
pub fn criar(doc: &mut Document, a: &Ajuste, saida: Saida, nome: &str) -> Result<Id, String> {
    let zero = || "0".to_string();
    let [h0, h1] = a.faixa;
    let kind = match (a.forma, saida) {
        (Primitiva::Plano { o, n }, _) => RefKind::PlaneEquation { a: num(n[0], 9), b: num(n[1], 9), c: num(n[2], 9), d: num(dot(o, n), 6) },
        (Primitiva::Cilindro { o, eixo, r }, Saida::Superficie) => RefKind::SurfCylinder {
            point: PointRef::Fixed(add(o, mul(eixo, h0))),
            dir: AxisRef::Fixed { origin: add(o, mul(eixo, h0)), dir: eixo },
            radius: num(r, 4),
            start: zero(),
            end: num(h1 - h0, 4),
        },
        (Primitiva::Cilindro { o, eixo, .. } | Primitiva::Cone { apice: o, eixo, .. }, Saida::Referencia) => {
            RefKind::AxisLine { axis: AxisRef::Fixed { origin: add(o, mul(eixo, h0)), dir: eixo }, length: num(h1 - h0, 4) }
        }
        (Primitiva::Esfera { c, r }, Saida::Superficie) => RefKind::SurfSphere { center: PointRef::Fixed(c), radius: num(r, 4) },
        (Primitiva::Esfera { c, .. }, Saida::Referencia) => RefKind::PointCoords { x: num(c[0], 6), y: num(c[1], 6), z: num(c[2], 6), frame: None },
        (Primitiva::Cone { apice, eixo, ang }, Saida::Superficie) => {
            // a reta que gira: do começo ao fim da faixa, sem passar do ápice
            let h0 = h0.max(h1 * 1e-3);
            let lado = base(eixo).0;
            let em = |h: f64| PointRef::Fixed(add(apice, add(mul(eixo, h), mul(lado, h * ang.tan()))));
            let l = doc.add_geometry(RefKind::LinePoints { a: em(h0), b: em(h1), start: zero(), end: zero() });
            nomear(doc, l, &format!("{nome}: geratriz"));
            if let Some(r) = doc.references.iter_mut().find(|r| r.id == l) {
                r.visible = false;
            }
            RefKind::SurfRevolve { curve: CurveRef::Ref(l), axis: AxisRef::Fixed { origin: apice, dir: eixo }, angle: "360".into(), angle2: zero(), mais: vec![] }
        }
        (Primitiva::Toro { .. }, _) => return Err("o toro ainda não vira superfície pela engenharia reversa".into()),
    };
    let id = doc.add_geometry(kind);
    nomear(doc, id, nome);
    Ok(id)
}

/// Distância de cada vértice de `m` até a superfície `alvo`, em mm, para o mapa de cores.
pub fn distancias(m: &Malha, alvo: &Malha) -> Result<Vec<f32>, String> {
    if alvo.tris.is_empty() {
        return Err("não há superfície para comparar: crie um sólido ou ajuste uma região".into());
    }
    let b = Bvh::nova(alvo);
    Ok(m.pos.iter().map(|p| b.mais_proximo(*p).map_or(0., |x| x.distancia as f32)).collect())
}

/// Placa de 80 x 60 x 12 com um ressalto cilíndrico de raio 15 e uma calota de raio 12, medida com
/// ruído de até `ruido` mm. É a peça de exemplo das capturas e dos testes.
pub fn malha_de_exemplo(ruido: f64) -> Malha {
    let mut r = nuvem::Ruido::novo(2025);
    let mut m = Malha::default();
    // remendo de grade `nu` x `nv` com a normal para o lado de du x dv
    let mut remendo = |nu: usize, nv: usize, f: &dyn Fn(f64, f64) -> V3| {
        let b = m.pos.len() as u32;
        for j in 0..=nv {
            for i in 0..=nu {
                m.pos.push(f(i as f64 / nu as f64, j as f64 / nv as f64));
            }
        }
        let w = nu as u32 + 1;
        for j in 0..nv as u32 {
            for i in 0..nu as u32 {
                let k = b + j * w + i;
                m.tris.push([k, k + 1, k + w + 1]);
                m.tris.push([k, k + w + 1, k + w]);
            }
        }
    };
    let volta = std::f64::consts::TAU;
    // contorno de 80 x 60 em 96 passos, com ponto nos quatro cantos: 10 passos até o canto, 28 no lado
    // comprido e 10 até o meio do outro lado; a segunda metade é a primeira girada
    let contorno = |t: f64| -> [f64; 2] {
        let s = t * 96.;
        let (s, k) = if s < 48. { (s, 1.) } else { (s - 48., -1.) };
        let p = if s <= 10. {
            [40., 3. * s]
        } else if s <= 38. {
            [40. - (s - 10.) * 80. / 28., 30.]
        } else {
            [-40., 30. - 3. * (s - 38.)]
        };
        [k * p[0], k * p[1]]
    };
    let anel = |t: f64, raio: f64| -> [f64; 2] { [raio * (volta * t).cos(), raio * (volta * t).sin()] };
    // topo da placa: do contorno até o pé do ressalto
    remendo(96, 14, &|u, v| {
        let (a, b) = (contorno(u), anel(u, 15.));
        [a[0] + (b[0] - a[0]) * v, a[1] + (b[1] - a[1]) * v, 12.]
    });
    remendo(96, 10, &|u, v| [anel(u, 15.)[0], anel(u, 15.)[1], 12. + 20. * v]);
    // topo do ressalto até a calota e a calota, com centro no plano do topo
    remendo(96, 3, &|u, v| [anel(u, 15. - 3. * v)[0], anel(u, 15. - 3. * v)[1], 32.]);
    remendo(96, 16, &|u, v| {
        let (s, c) = (v * volta / 4.).sin_cos();
        [anel(u, 12. * c)[0], anel(u, 12. * c)[1], 32. + 12. * s]
    });
    // lados e fundo
    remendo(96, 8, &|u, v| [contorno(u)[0], contorno(u)[1], 12. * v]);
    remendo(96, 12, &|u, v| [contorno(u)[0] * v, contorno(u)[1] * v, 0.]);
    // emendas: pontos a menos de um milésimo viram um só, e só depois entra o ruído
    let mut m = m.soldada_com(1e-3);
    for p in &mut m.pos {
        *p = p.map(|x| x + ruido * r.proximo());
    }
    m
}
