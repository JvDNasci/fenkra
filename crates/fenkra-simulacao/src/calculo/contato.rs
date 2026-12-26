// SPDX-License-Identifier: LGPL-2.1-or-later
//! Contato com base rígida, sem atrito (B160): faces que só encostam. A base empurra a face para dentro
//! da peça, nunca a puxa; onde a peça quer sair, ela solta.
//!
//! Cada ponto de integração da face tem uma mola na direção da normal, ligada ou desligada. A conta se
//! repete até nenhuma mola ligada puxar e nenhum ponto solto entrar na base. Deslocamento pequeno: a
//! normal e a área são as da peça sem carga, e a folga inicial é zero.
//!
//! Trocar o estado das molas a cada volta, sozinho, não basta por dois motivos:
//! - pontos vizinhos podem ligar e desligar uns aos outros sem fim. A energia da peça com molas que só
//!   empurram é convexa, então cada volta anda só até onde a energia para de cair ([`passo_otimo`]);
//! - com a base dura, a beira do contato anda um elemento por volta, e uma peça comprida precisaria de
//!   uma volta por elemento que solta. A conta começa com a base macia, que acha a beira de longe, e
//!   endurece por etapas ([`DUREZA`]).

use super::*;

/// Dureza da base em cada etapa, em partes da mola de fixação. A última dá 10·E sobre o lado do elemento:
/// a base cede o mesmo que um décimo de elemento do material da peça.
const DUREZA: [f64; 5] = [1e-8, 3e-7, 1e-5, 3e-4, 1e-2];
/// Voltas nas etapas macias: servem só de partida para a seguinte.
const VOLTAS_MACIAS: usize = 6;
/// Voltas na última etapa antes de desistir.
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
        let mut dureza = 0.;
        let quieto = calado(s.ctl);
        let carga: f64 = s.b.iter().map(|f| norma(*f)).sum();
        // posição de agora; vazia até a primeira solução, com todas as molas ligadas
        let mut agora: Vec<V3> = vec![];
        for (etapa, nova) in DUREZA.into_iter().enumerate() {
            // as molas ligadas passam para a dureza da etapa
            for (el, ps) in &lista {
                let ligadas: Vec<(&Ponto, f64)> = ps.iter().filter(|p| p.ligado).map(|p| (p, nova - dureza)).collect();
                somar_molas(s, *el, &ligadas);
            }
            dureza = nova;
            let ultima = etapa + 1 == DUREZA.len();
            for volta in 1..=if ultima { RODADAS } else { VOLTAS_MACIAS } {
                rodadas += 1;
                s.ctl.progresso(0.3 + 0.65 * (etapa as f32 + volta as f32 / (RODADAS + 1) as f32) / DUREZA.len() as f32);
                let sol = resolver(s.a, s.b, &s.mt.pos_livres, 1e-9, &quieto)?;
                // força errada: mola que puxa ou ponto solto que entrou na base
                let entra = entradas(s, &lista, &sol.x, dureza);
                let errada: f64 = entra.iter().zip(lista.iter().flat_map(|l| &l.1)).filter(|((g, _), p)| (*g > 0.) != p.ligado).map(|((g, k), _)| k * g.abs()).sum();
                let certa = errada <= 1e-4 * carga;
                if certa && ultima {
                    let (mut area, mut dentro) = (0f64, 0f64);
                    let mut entra = entra.into_iter();
                    for (el, ps) in &lista {
                        for (p, (g, k)) in ps.iter().zip(entra.by_ref()) {
                            area += p.w;
                            if p.ligado {
                                dentro += p.w;
                                forca = [0, 1, 2].map(|i| forca[i] - k * g * p.n[i]);
                                // entra na soma das reações como as outras molas
                                s.mola.entry(*el).or_default().push((p.x, p.n.map(|a| p.n.map(|b| a * b)), p.w * dureza));
                            }
                        }
                    }
                    forca = s.g.rot.volta(forca);
                    encostada = dentro / area.max(1e-300);
                    return Ok(sol);
                }
                if agora.is_empty() {
                    agora = sol.x;
                } else {
                    let t = passo_otimo(s, &lista, &agora, &sol.x, dureza);
                    for (x, y) in agora.iter_mut().zip(&sol.x) {
                        *x = [0, 1, 2].map(|k| x[k] + t * (y[k] - x[k]));
                    }
                }
                // na posição nova, só empurra quem entra na base
                let mut entra = entradas(s, &lista, &agora, dureza).into_iter();
                for (el, ps) in &mut lista {
                    let mut mudou = vec![];
                    for (p, (g, _)) in ps.iter_mut().zip(entra.by_ref()) {
                        if (g > 0.) != p.ligado {
                            p.ligado = !p.ligado;
                            mudou.push((&*p, if p.ligado { dureza } else { -dureza }));
                        }
                    }
                    if !mudou.is_empty() {
                        somar_molas(s, *el, &mudou);
                    }
                }
                if certa {
                    break;
                }
            }
        }
        Err(ErroSim::NaoConvergiu { passos: rodadas, residuo: 1. })
    })?;
    Ok(Contato { resultado, forca, encostada, rodadas })
}

/// De cada ponto, na ordem da lista: quanto entra na base com os deslocamentos `x` (mm) e a rigidez da
/// mola dele (N/mm).
fn entradas(s: &Sistema, lista: &[(u32, Vec<Ponto>)], x: &[V3], dureza: f64) -> Vec<(f64, f64)> {
    let mut v = vec![];
    for (el, ps) in lista {
        let e = &s.mt.elems[*el as usize];
        let (u, beta) = (e.local(x), dureza * rigidez_da_mola(s.g, s.e, e.celula));
        v.extend(ps.iter().map(|p| (entrada(s.g, e, &u, p), beta * p.w)));
    }
    v
}

/// Parte do caminho de `de` até `ate`, entre 0 e 1, em que a energia é a menor. `ate` resolve o sistema
/// com as molas ligadas de agora. A derivada da energia no caminho só cresce: a bisseção acha o zero.
fn passo_otimo(s: &Sistema, lista: &[(u32, Vec<Ponto>)], de: &[V3], ate: &[V3], dureza: f64) -> f64 {
    let d: Vec<V3> = de.iter().zip(ate).map(|(a, b)| sub(*b, *a)).collect();
    let mut ad = vec![[0.; 3]; d.len()];
    s.a.vezes(&d, &mut ad);
    let dad = crate::sistema::escalar(&d, &ad);
    // de cada mola: entrada em `de`, quanto ela muda até `ate` e rigidez
    let (antes, muda) = (entradas(s, lista, de, dureza), entradas(s, lista, &d, dureza));
    let molas: Vec<(f64, f64, f64)> = antes.iter().zip(&muda).map(|((g, k), (dg, _))| (*g, *dg, *k)).collect();
    // derivada a + b·t da peça sozinha: a matriz de agora menos as molas ligadas
    let (mut a, mut b) = (-dad, dad);
    for ((g, dg, k), _) in molas.iter().zip(lista.iter().flat_map(|l| &l.1)).filter(|(_, p)| p.ligado) {
        a -= k * g * dg;
        b -= k * dg * dg;
    }
    let derivada = |t: f64| a + b * t + molas.iter().map(|(g, dg, k)| k * (g + t * dg).max(0.) * dg).sum::<f64>();
    let (mut lo, mut hi) = (0., 1.);
    if derivada(hi) <= 0. {
        return hi;
    }
    for _ in 0..50 {
        let t = (lo + hi) / 2.;
        if derivada(t) > 0. {
            hi = t;
        } else {
            lo = t;
        }
    }
    (lo + hi) / 2.
}

/// Quanto o ponto entra na base (mm); negativo = afastado.
fn entrada(g: &Grade, e: &Elem, u: &[V3; 20], p: &Ponto) -> f64 {
    forma(g.ref_de(e.celula, p.x)).iter().zip(u).map(|(n, ua)| n * dot(p.n, *ua)).sum()
}

/// Soma à matriz as molas dos pontos, cada uma com a dureza que ganha (positiva) ou perde (negativa).
fn somar_molas(s: &mut Sistema, el: u32, pontos: &[(&Ponto, f64)]) {
    let e = &s.mt.elems[el as usize];
    let beta = rigidez_da_mola(s.g, s.e, e.celula);
    let mut k = vec![0.; 3600];
    for (p, dureza) in pontos {
        let n = forma(s.g.ref_de(e.celula, p.x));
        for a in 0..20 {
            for b in 0..20 {
                let v = dureza * beta * p.w * n[a] * n[b];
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
