// SPDX-License-Identifier: LGPL-2.1-or-later
//! Condução de calor em regime parado e a tensão que ela causa (B194, ADR 0133).
//!
//! A temperatura é resolvida na mesma grade do cálculo estático, com uma incógnita por nó. A tensão vem
//! depois, em sequência: a dilatação de cada ponto vira força nos nós e o motor estático resolve o resto.
//! Unidades: mm, W, °C; condutividade em W/(m·K) e convecção em W/(m²·K), como nas tabelas.

use super::comum::{self, Escalar, PorTamanho};
use super::{elemento_da_peca, ligar, na_superficie, partes_presas, pontos_da_celula, pontos_da_peca, Apoio, Montado};
use crate::elemento::{derivadas, forma, lame};
use crate::grade::{Grade, V3};
use crate::sistema::{em_paralelo, resolver, Matriz};
use crate::{Controle, ErroSim, Interno, MalhaFechada, Modelo, Resultado};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

/// Rigidez da temperatura imposta, em múltiplos da condutividade sobre o lado do elemento.
const PRESO: f64 = 1e4;

#[derive(Clone, Debug, PartialEq)]
pub enum Termica {
    /// temperatura imposta (°C)
    Temperatura { faces: Vec<u32>, valor: f64 },
    /// calor total que entra, espalhado pela área (W); negativo sai
    Calor { faces: Vec<u32>, watts: f64 },
    /// troca com um fluido: coeficiente em W/(m²·K) e temperatura dele em °C
    Conveccao { faces: Vec<u32>, h: f64, ambiente: f64 },
}

impl Termica {
    fn faces(&self) -> &[u32] {
        match self {
            Termica::Temperatura { faces, .. } | Termica::Calor { faces, .. } | Termica::Conveccao { faces, .. } => faces,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ModeloTermico {
    pub malha: MalhaFechada,
    /// W/(m·K)
    pub condutividade: f64,
    /// face sem condição nenhuma não troca calor
    pub condicoes: Vec<Termica>,
    /// lado máximo do elemento (mm)
    pub tamanho: f64,
}

#[derive(Clone, Debug, Default)]
pub struct ResultadoTermico {
    pub pos: Vec<[f32; 3]>,
    pub nrm: Vec<[f32; 3]>,
    pub tri: Vec<[u32; 3]>,
    /// °C em cada ponto da superfície
    pub temp: Vec<f32>,
    pub min: f64,
    pub max: f64,
    pub onde_min: [f64; 3],
    pub onde_max: [f64; 3],
    /// calor que entra na peça por cada condição (W), na ordem delas
    pub calor: Vec<f64>,
    /// o que entra menos o que sai, sobre o maior deles
    pub desequilibrio: f64,
    pub nos: usize,
    pub elementos: usize,
    pub lado_max: f64,
    pub segundos: f64,
}

/// De onde vem a temperatura da conta de tensão.
#[derive(Clone, Debug, PartialEq)]
pub enum Campo {
    /// a peça inteira nesta temperatura (°C)
    Uniforme(f64),
    /// o que a condução der, com esta condutividade em W/(m·K)
    Conduzido { condutividade: f64, condicoes: Vec<Termica> },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dilatacao {
    /// 1/K
    pub coeficiente: f64,
    /// temperatura em que a peça não tem tensão (°C)
    pub referencia: f64,
}

/// Temperatura da peça em regime parado.
pub fn conduzir(m: &ModeloTermico, ctl: &Controle) -> Result<ResultadoTermico, ErroSim> {
    let inicio = Instant::now();
    if m.tamanho <= 0. {
        return Err(ErroSim::Incompleto("tamanho do elemento".into()));
    }
    let malha = comum::orientada(&m.malha)?;
    let g = Grade::nova(&malha, m.tamanho)?;
    ctl.progresso(0.1);
    let mt = ligar(&g)?;
    let c = resolver_calor(&g, &mt, &malha, m.condutividade, &m.condicoes, ctl)?;
    let mut r = superficie(&g, &mt, &malha, &c);
    r.segundos = inicio.elapsed().as_secs_f64();
    ctl.progresso(1.);
    Ok(r)
}

/// Tensão e deslocamento causados pela temperatura, com as fixações, os apoios e as cargas do modelo (que
/// podem faltar). Devolve também a temperatura, quando ela vem da condução.
///
/// Só a tensão de von Mises sai daqui, e ela não muda com a parcela igual em todas as direções que a
/// dilatação livre desconta: por isso o ajuste de tensão do motor estático serve sem mudança.
pub fn tensao_termica(m: &Modelo, apoios: &[Apoio], campo: &Campo, d: Dilatacao, ctl: &Controle) -> Result<(Option<ResultadoTermico>, Resultado), ErroSim> {
    let Some(e) = m.material.e.filter(|e| *e > 0.) else { return Err(ErroSim::Incompleto("módulo de elasticidade".into())) };
    if d.coeficiente <= 0. {
        return Err(ErroSim::Incompleto("coeficiente de dilatação".into()));
    }
    let (lambda, mu) = lame(e, m.material.nu);
    let beta = (3. * lambda + 2. * mu) * d.coeficiente;
    let mut termico = None;
    let mut dilatar = |g: &Grade, mt: &Montado, malha: &MalhaFechada| -> Result<HashMap<u32, [V3; 20]>, ErroSim> {
        let acima: Vec<V3> = match campo {
            Campo::Uniforme(t) => vec![[t - d.referencia, 0., 0.]; mt.pos_livres.len()],
            Campo::Conduzido { condutividade, condicoes } => {
                let c = resolver_calor(g, mt, malha, *condutividade, condicoes, ctl)?;
                termico = Some(superficie(g, mt, malha, &c));
                c.t.iter().map(|t| [t - d.referencia, 0., 0.]).collect()
            }
        };
        let ids: Vec<u32> = (0..mt.elems.len() as u32).collect();
        let forcas = em_paralelo(&ids, |i| {
            let el = &mt.elems[*i as usize];
            let (t, dim) = (el.local(&acima), g.dim(el.celula));
            let mut f = [[0.; 3]; 20];
            for (x, w) in pontos_da_celula(g, el.celula) {
                let (n, dn) = (forma(x), derivadas(x));
                let dt: f64 = n.iter().zip(&t).map(|(n, t)| n * t[0]).sum();
                for (fa, da) in f.iter_mut().zip(&dn) {
                    for k in 0..3 {
                        fa[k] += beta * dt * w * da[k] * 2. / dim[k];
                    }
                }
            }
            f
        });
        Ok(ids.into_iter().zip(forcas).collect())
    };
    let r = Interno.com_extra(m, apoios, Some(&mut dilatar), ctl)?;
    Ok((termico, r))
}

/// Temperatura nos nós livres e o calor que entra por condição.
struct Calor {
    t: Vec<f64>,
    entra: Vec<f64>,
}

fn resolver_calor(g: &Grade, mt: &Montado, malha: &MalhaFechada, condutividade: f64, condicoes: &[Termica], ctl: &Controle) -> Result<Calor, ErroSim> {
    if condutividade <= 0. {
        return Err(ErroSim::Incompleto("condutividade térmica".into()));
    }
    let k = condutividade * 1e-3; // W/(m·K) → W/(mm·K)
    if condicoes.iter().any(|c| matches!(c, Termica::Conveccao { h, .. } if *h <= 0.)) {
        return Err(ErroSim::Incompleto("coeficiente de convecção".into()));
    }
    // a conta anda em diferenças para a primeira temperatura conhecida: com tudo igual, ela dá zero exato
    let Some(zero) = condicoes.iter().find_map(|c| match c {
        Termica::Temperatura { valor, .. } => Some(*valor),
        Termica::Conveccao { ambiente, .. } => Some(*ambiente),
        Termica::Calor { .. } => None,
    }) else {
        return Err(ErroSim::Incompleto("uma temperatura imposta ou convecção".into()));
    };
    let areas: Vec<f64> = condicoes.iter().map(|c| malha.area(c.faces())).collect();
    if areas.iter().any(|a| *a <= 0.) {
        return Err(ErroSim::Incompleto("face em cada condição de calor".into()));
    }

    // ---- superfície: troca (coeficiente, temperatura do outro lado) e calor imposto
    let mut fe: HashMap<u32, [f64; 20]> = HashMap::new();
    let mut troca: HashMap<u32, Vec<(V3, f64, f64, usize)>> = HashMap::new();
    for p in &g.pecas {
        let face = malha.face[p.tri as usize];
        for (i, c) in condicoes.iter().enumerate().filter(|(_, c)| c.faces().contains(&face)) {
            let Some(el) = elemento_da_peca(g, mt, p.celula) else { return Err(ErroSim::ElementoGrande) };
            let celula = mt.elems[el as usize].celula;
            for (x, _, w) in pontos_da_peca(g, malha, p) {
                let n = forma(g.ref_de(celula, x));
                let (coef, fonte) = match c {
                    Termica::Temperatura { valor, .. } => (PRESO * k / comum::lado(g, celula), Some(valor - zero)),
                    Termica::Conveccao { h, ambiente, .. } => (h * 1e-6, Some(ambiente - zero)),
                    Termica::Calor { watts, .. } => (watts / areas[i], None),
                };
                let f = fe.entry(el).or_insert([0.; 20]);
                for (fa, na) in f.iter_mut().zip(n) {
                    *fa += coef * w * na * fonte.unwrap_or(1.);
                }
                if let Some(t) = fonte {
                    troca.entry(el).or_default().push((x, coef * w, t, i));
                }
            }
        }
    }
    let ligados: HashSet<u32> = troca.keys().copied().collect();
    if !partes_presas(mt, &ligados) {
        return Err(ErroSim::Incompleto("uma temperatura imposta ou convecção em cada parte da peça".into()));
    }

    // ---- montagem: o bloco 3 × 3 leva a mesma equação nas três posições, e só a primeira tem carga
    let mut a = Matriz::nova(mt.pos_livres.len(), mt.elems.iter().map(|e| e.nos.clone()));
    let mut b = vec![[0.; 3]; mt.pos_livres.len()];
    for (el, f) in &fe {
        let el = &mt.elems[*el as usize];
        for (i, fa) in f.iter().enumerate() {
            for (j, n) in el.nos.iter().enumerate() {
                b[*n as usize][0] += el.peso(i, j) * fa;
            }
        }
    }
    let do_elemento = |c: usize| conducao(g.dim(c), &pontos_da_celula(g, c), k);
    let cheias = PorTamanho::nova(g, mt.elems.iter().map(|e| e.celula), do_elemento);
    let ordem: Vec<u32> = (0..mt.elems.len() as u32).collect();
    for ids in ordem.chunks(1024) {
        if ctl.cancelado() {
            return Err(ErroSim::Cancelado);
        }
        let feitos = em_paralelo(ids, |i| {
            let el = &mt.elems[*i as usize];
            let mut m = cheias.da(g, el.celula).copied().unwrap_or_else(|| do_elemento(el.celula));
            for (x, w, _, _) in troca.get(i).into_iter().flatten() {
                let n = forma(g.ref_de(el.celula, *x));
                for p in 0..20 {
                    for q in 0..20 {
                        m[p * 20 + q] += w * n[p] * n[q];
                    }
                }
            }
            comum::reduzir_escalar(el, &m)
        });
        for (i, m) in ids.iter().zip(feitos) {
            let nos = &mt.elems[*i as usize].nos;
            for (p, np) in nos.iter().enumerate() {
                for (q, nq) in nos.iter().enumerate() {
                    let v = m[p * nos.len() + q];
                    a.somar(*np, *nq, &[v, 0., 0., 0., v, 0., 0., 0., v]);
                }
            }
        }
    }
    let s = resolver(&a, &b, &mt.pos_livres, 1e-10, ctl)?;

    // ---- calor por condição
    let mut entra: Vec<f64> = condicoes.iter().map(|c| if let Termica::Calor { watts, .. } = c { *watts } else { 0. }).collect();
    for (el, pts) in &troca {
        let el = &mt.elems[*el as usize];
        let u = el.local(&s.x);
        for (x, w, fora, i) in pts {
            let t: f64 = forma(g.ref_de(el.celula, *x)).iter().zip(&u).map(|(n, u)| n * u[0]).sum();
            entra[*i] += w * (fora - t);
        }
    }
    Ok(Calor { t: s.x.iter().map(|v| v[0] + zero).collect(), entra })
}

/// `k ∫ ∇N_a · ∇N_b`.
fn conducao(dim: V3, pontos: &[(V3, f64)], k: f64) -> Escalar {
    let mut m = [0.; 400];
    for (x, w) in pontos {
        let d = derivadas(*x).map(|v| [v[0] * 2. / dim[0], v[1] * 2. / dim[1], v[2] * 2. / dim[2]]);
        for a in 0..20 {
            for b in 0..20 {
                m[a * 20 + b] += k * w * (d[a][0] * d[b][0] + d[a][1] * d[b][1] + d[a][2] * d[b][2]);
            }
        }
    }
    m
}

/// Temperatura na superfície cortada pela grade.
fn superficie(g: &Grade, mt: &Montado, malha: &MalhaFechada, c: &Calor) -> ResultadoTermico {
    let (lado_max, _) = g.lados();
    let mut s = Resultado { lado_max, ..Default::default() };
    // a temperatura viaja como deslocamento no primeiro eixo da grade
    let x: Vec<V3> = c.t.iter().map(|t| [*t, 0., 0.]).collect();
    let vazio = Modelo { malha: MalhaFechada::default(), material: Default::default(), fixas: vec![], cargas: vec![], tamanho: 0. };
    na_superficie(g, malha, mt, &x, &vazio, (0., 0.), &mut s);
    let temp: Vec<f32> = s.desloc.iter().map(|d| g.rot.ida(d.map(f64::from))[0] as f32).collect();
    let mut r = ResultadoTermico { nos: mt.pos_livres.len(), elementos: mt.elems.len(), lado_max, min: f64::MAX, max: f64::MIN, calor: c.entra.clone(), ..Default::default() };
    for (p, t) in s.pos.iter().zip(&temp) {
        let t = f64::from(*t);
        if t < r.min {
            (r.min, r.onde_min) = (t, p.map(f64::from));
        }
        if t > r.max {
            (r.max, r.onde_max) = (t, p.map(f64::from));
        }
    }
    let maior = c.entra.iter().fold(0f64, |a, v| a.max(v.abs()));
    r.desequilibrio = if maior > 0. { c.entra.iter().sum::<f64>().abs() / maior } else { 0. };
    (r.pos, r.nrm, r.tri, r.temp) = (s.pos, s.nrm, s.tri, temp);
    r
}
