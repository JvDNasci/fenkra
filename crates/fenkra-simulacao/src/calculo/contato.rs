// SPDX-License-Identifier: LGPL-2.1-or-later
//! Contato com base rígida, sem atrito (B160): faces que só encostam. A base empurra a face para dentro
//! da peça, nunca a puxa; onde a peça quer sair, ela solta.
//!
//! Cada ponto de integração da face tem uma mola na direção da normal, ligada ou desligada. A conta se
//! repete até nenhuma mola ligada puxar e nenhum ponto solto entrar na base. Deslocamento pequeno: a
//! normal e a área são as da peça sem carga, e a folga inicial é zero.

use super::*;

/// Trocas de estado das molas antes de desistir.
const RODADAS: usize = 40;

#[derive(Clone, Debug)]
pub struct Contato {
    pub resultado: Resultado,
    /// o que a base faz na peça, somado (N)
    pub forca: [f64; 3],
    /// fração da área das faces que continua encostada
    pub encostada: f64,
    pub rodadas: usize,
}

struct Ponto {
    x: V3,
    n: V3,
    w: f64,
    ligado: bool,
}

pub fn resolver_contato(m: &Modelo, apoios: &[Apoio], encostos: &[u32], ctl: &Controle) -> Result<Contato, ErroSim> {
    let (mut forca, mut encostada, mut rodadas) = ([0.; 3], 0., 0);
    let resultado = Interno.com_passo(m, apoios, None, ctl, &mut |s| {
        let mut por_el: HashMap<u32, Vec<Ponto>> = HashMap::new();
        for p in &s.g.pecas {
            let face = s.malha.face[p.tri as usize];
            if !encostos.contains(&face) || s.m.fixas.contains(&face) {
                continue;
            }
            let Some(el) = elemento_da_peca(s.g, s.mt, p.celula) else { return Err(ErroSim::ElementoGrande) };
            por_el.entry(el).or_default().extend(pontos_da_peca(s.g, s.malha, p).into_iter().map(|(x, n, w)| Ponto { x, n, w, ligado: true }));
        }
        if por_el.is_empty() {
            return Err(ErroSim::Incompleto("face de encosto com área".into()));
        }
        // ordem fixa: a mesma peça dá sempre a mesma conta
        let mut lista: Vec<(u32, Vec<Ponto>)> = por_el.into_iter().collect();
        lista.sort_by_key(|x| x.0);
        for (el, ps) in &lista {
            let todos: Vec<(&Ponto, f64)> = ps.iter().map(|p| (p, 1.)).collect();
            somar_molas(s, *el, &todos);
        }
        let quieto = calado(s.ctl);
        let carga: f64 = s.b.iter().map(|f| norma(*f)).sum();
        for rodada in 1..=RODADAS {
            s.ctl.progresso(0.3 + 0.65 * rodada as f32 / RODADAS as f32);
            let sol = resolver(s.a, s.b, &s.mt.pos_livres, 1e-9, &quieto)?;
            // força errada: mola que puxa ou ponto solto que entrou na base
            let mut errada = 0f64;
            let mut trocas: Vec<(usize, Vec<usize>)> = vec![];
            for (il, (el, ps)) in lista.iter().enumerate() {
                let e = &s.mt.elems[*el as usize];
                let (u, beta) = (e.local(&sol.x), rigidez_da_mola(s.g, s.e, e.celula));
                let mut t = vec![];
                for (ip, p) in ps.iter().enumerate() {
                    let entra = entrada(s.g, e, &u, p);
                    if (entra > 0.) != p.ligado {
                        errada += beta * p.w * entra.abs();
                        t.push(ip);
                    }
                }
                if !t.is_empty() {
                    trocas.push((il, t));
                }
            }
            if errada <= 1e-4 * carga {
                let (mut area, mut dentro) = (0f64, 0f64);
                for (el, ps) in &lista {
                    let e = &s.mt.elems[*el as usize];
                    let (u, beta) = (e.local(&sol.x), rigidez_da_mola(s.g, s.e, e.celula));
                    for p in ps {
                        area += p.w;
                        if p.ligado {
                            dentro += p.w;
                            let f = beta * p.w * entrada(s.g, e, &u, p);
                            forca = [0, 1, 2].map(|k| forca[k] - f * p.n[k]);
                            // entra na soma das reações como as outras molas
                            s.mola.entry(*el).or_default().push((p.x, p.n.map(|a| p.n.map(|b| a * b)), p.w));
                        }
                    }
                }
                forca = s.g.rot.volta(forca);
                encostada = dentro / area.max(1e-300);
                rodadas = rodada;
                return Ok(sol);
            }
            for (il, t) in trocas {
                let (el, ps) = &mut lista[il];
                for i in &t {
                    ps[*i].ligado = !ps[*i].ligado;
                }
                let mudou: Vec<(&Ponto, f64)> = t.iter().map(|i| (&ps[*i], if ps[*i].ligado { 1. } else { -1. })).collect();
                somar_molas(s, *el, &mudou);
            }
        }
        Err(ErroSim::NaoConvergiu { passos: RODADAS, residuo: 1. })
    })?;
    Ok(Contato { resultado, forca, encostada, rodadas })
}

/// Quanto o ponto entra na base (mm); negativo = afastado.
fn entrada(g: &Grade, e: &Elem, u: &[V3; 20], p: &Ponto) -> f64 {
    forma(g.ref_de(e.celula, p.x)).iter().zip(u).map(|(n, ua)| n * dot(p.n, *ua)).sum()
}

/// Liga (peso 1) ou desliga (peso −1) as molas dos pontos na matriz.
fn somar_molas(s: &mut Sistema, el: u32, pontos: &[(&Ponto, f64)]) {
    let e = &s.mt.elems[el as usize];
    let beta = rigidez_da_mola(s.g, s.e, e.celula);
    let mut k = vec![0.; 3600];
    for (p, sinal) in pontos {
        let n = forma(s.g.ref_de(e.celula, p.x));
        for a in 0..20 {
            for b in 0..20 {
                let v = sinal * beta * p.w * n[a] * n[b];
                for r in 0..3 {
                    for c in 0..3 {
                        k[(a * 3 + r) * 60 + b * 3 + c] += v * p.n[r] * p.n[c];
                    }
                }
            }
        }
    }
    somar_elemento(s.a, e, &reduzir(e, &k), 1.);
}
