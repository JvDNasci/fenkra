// SPDX-License-Identifier: LGPL-2.1-or-later
//! O que a tela desenha: fibras de cada camada, cisalhamento por pedaço e o corte pela semente.

use crate::acomoda::girar;
use crate::zonas::Entrada;
use crate::{add, cross, dot, mistura, mul, norma, sub, Familia, Resumo, V3};
use std::collections::HashMap;

/// Trecho de fibra no molde, com a normal para poder afastar.
#[derive(Clone, Copy, Debug)]
pub struct Traco {
    pub a: V3,
    pub b: V3,
    pub n: V3,
}

/// Uma camada pronta para desenhar.
#[derive(Clone, Debug, Default)]
pub struct Vista {
    pub tracos: Vec<Traco>,
    /// pedaço de `Resumo::pecas` e o cisalhamento nele, em graus
    pub pecas: Vec<(u32, f32)>,
}

/// Trecho do molde cortado pelo plano que passa na semente ao longo do 0°.
#[derive(Clone, Copy, Debug)]
pub struct Corte {
    pub a: V3,
    pub b: V3,
    pub na: V3,
    pub nb: V3,
    pub zona: usize,
}

/// Direção em graus que uma camada tem na semente, contando o giro do laminado.
pub fn direcao_na_semente(e: &Entrada, r: &Resumo, graus: f64) -> Option<(V3, V3)> {
    let (_, n) = crate::acomoda::Superficie::nova(&e.molde).perto(r.semente)?;
    Some((girar(e.eixo, n, graus + e.giro)?, n))
}

/// Fibras de todas as camadas da lista, uma a cada `espaco` mm na mesa. Tecido leva também a trama; núcleo
/// não tem fibra.
pub fn vistas(e: &Entrada, r: &Resumo, espaco: f64, parar: &dyn Fn() -> bool) -> Vec<Vista> {
    // camadas de mesma rede dividem as posições na mesa
    type Mesa = Vec<Option<(Vec<[f64; 2]>, f32)>>;
    let mut mesas: Vec<(*const crate::Rede, Mesa)> = vec![];
    let mut v = vec![];
    for (c, x) in e.camadas.iter().zip(&r.camadas) {
        let mut vista = Vista::default();
        let passa = |m: u64| c.contorno.is_none_or(|k| m >> k & 1 == 1);
        let Some(rede) = &x.rede else {
            vista.pecas = r.pecas.iter().enumerate().filter(|(_, p)| passa(p.mascara)).map(|(i, _)| (i as u32, 0.)).collect();
            v.push(vista);
            continue;
        };
        let chave = std::sync::Arc::as_ptr(rede);
        let k = mesas.iter().position(|m| m.0 == chave).unwrap_or_else(|| {
            mesas.push((chave, vec![None; r.pecas.len()]));
            mesas.len() - 1
        });
        let familia = e.materiais[c.material].familia;
        for (i, p) in r.pecas.iter().enumerate().filter(|(_, p)| passa(p.mascara)) {
            if i % 4096 == 0 && parar() {
                return v;
            }
            if mesas[k].1[i].is_none() {
                let mut cis = 0f64;
                let uv = p.pts.iter().filter_map(|q| rede.em(*q)).map(|l| {
                    cis = cis.max(l.cisalhamento);
                    l.plano
                });
                let uv: Vec<_> = uv.collect();
                mesas[k].1[i] = Some((uv, cis as f32));
            }
            let Some((uv, cis)) = &mesas[k].1[i] else { continue };
            vista.pecas.push((i as u32, *cis));
            if uv.len() != p.pts.len() {
                continue;
            }
            let n = e.molde.normal(p.tri as usize, p.meio());
            let eixos: &[(usize, f64)] = match familia {
                Familia::Unidirecional => &[(1, 1.)],
                Familia::Tecido => &[(1, 1.), (0, 1.)],
                Familia::Nucleo => &[],
            };
            for (eixo, vezes) in eixos {
                riscar(&p.pts, uv, *eixo, espaco * vezes, |a, b| vista.tracos.push(Traco { a, b, n }));
            }
        }
        v.push(vista);
    }
    v
}

/// Linhas de `eixo` constante, de `s` em `s`, dentro de um pedaço convexo.
fn riscar(p: &[V3], uv: &[[f64; 2]], eixo: usize, s: f64, mut saida: impl FnMut(V3, V3)) {
    let (lo, hi) = uv.iter().fold((f64::MAX, f64::MIN), |(l, h), q| (l.min(q[eixo]), h.max(q[eixo])));
    // pedaço que a rede dobrou não tem linha que preste
    if s <= 0. || (hi - lo) / s > 1000. {
        return;
    }
    // a linha que passa bem no lado de dois pedaços entra num só: os dois precisam ler o mesmo número
    let t: Vec<f64> = uv.iter().map(|q| (q[eixo] / s * 1e6).round() / 1e6).collect();
    let (lo, hi) = t.iter().fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
    let mut k = lo.floor() + 1.;
    while k <= hi {
        let (alvo, mut pts) = (k, [[0.; 3]; 2]);
        let mut n = 0;
        for i in 0..p.len() {
            let j = (i + 1) % p.len();
            let (a, b) = (t[i], t[j]);
            if (a < alvo) != (b < alvo) && n < 2 {
                pts[n] = mistura(p[i], p[j], (alvo - a) / (b - a));
                n += 1;
            }
        }
        if n == 2 && norma(sub(pts[1], pts[0])) > 0. {
            saida(pts[0], pts[1]);
        }
        k += 1.;
    }
}

/// O molde cortado pelo plano da semente. Sem direção de 0°, não há corte.
pub fn corte(e: &Entrada, r: &Resumo) -> Vec<Corte> {
    let Some((d, n)) = direcao_na_semente(e, r, 0.) else { return vec![] };
    let lado = cross(n, d);
    // o plano pode passar bem no lado de dois pedaços: arredondar faz um só ficar com ele
    let grao = 1e-7 * e.molde.diagonal;
    let mut zonas: HashMap<u64, usize> = HashMap::new();
    let mut v = vec![];
    for p in &r.pecas {
        let h: Vec<f64> = p.pts.iter().map(|q| (dot(sub(*q, r.semente), lado) / grao).round()).collect();
        let mut pts = vec![];
        for i in 0..h.len() {
            let j = (i + 1) % h.len();
            if (h[i] < 0.) != (h[j] < 0.) {
                pts.push(mistura(p.pts[i], p.pts[j], h[i] / (h[i] - h[j])));
            }
        }
        if let [mut a, mut b] = pts[..] {
            if norma(sub(b, a)) < grao {
                continue;
            }
            if dot(sub(b, a), d) < 0. {
                std::mem::swap(&mut a, &mut b);
            }
            let zona = *zonas.entry(p.mascara).or_insert_with(|| r.zona_de(e, p.mascara).unwrap_or(0));
            let t = p.tri as usize;
            v.push(Corte { a, b, na: e.molde.normal(t, a), nb: e.molde.normal(t, b), zona });
        }
    }
    v
}

/// Ponto afastado do molde pela normal.
pub fn afastar(p: V3, n: V3, d: f64) -> V3 {
    add(p, mul(n, d))
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::molde::testes::{no_xy, plano, retangulo};
    use crate::zonas::Camada;
    use crate::{material, Simetria};

    fn entrada(angulo: f64) -> (Entrada, Resumo) {
        let c = |angulo, contorno| Camada { nome: String::new(), material: 0, angulo, contorno };
        let e = Entrada {
            molde: plano(100., 60.),
            eixo: [1., 0., 0.],
            materiais: vec![material::de_fabrica(0), material::de_fabrica(1), material::de_fabrica(4)],
            contornos: vec![no_xy(vec![retangulo(10., 10., 50., 50.)])],
            camadas: vec![c(angulo, None), c(angulo, Some(0))],
            simetria: Simetria::Nenhuma,
            ..Default::default()
        };
        let r = e.calcular(&|| false).unwrap();
        (e, r)
    }
    fn total(v: &Vista) -> f64 {
        v.tracos.iter().map(|t| norma(sub(t.b, t.a))).sum()
    }

    /// Placa 100×60 com a semente em (50, 30) e uma fibra a cada 7 mm: a 0° cabem as de −28 a 28, ou 9 de
    /// 100 mm = 900; no reforço 40×40 entram as de y entre 10 e 50 (−14, −7, 0, 7, 14), 5 de 40 = 200. A 90°, de x em
    /// −49 a 49 são 15 de 60 = 900.
    #[test]
    fn fibras_paralelas_e_cortadas_no_contorno() {
        let (e, r) = entrada(0.);
        let v = vistas(&e, &r, 7., &|| false);
        assert!((total(&v[0]) - 900.).abs() < 1e-3, "{}", total(&v[0]));
        assert!((total(&v[1]) - 200.).abs() < 1e-3, "{}", total(&v[1]));
        assert!(v[0].tracos.iter().all(|t| (t.a[1] - t.b[1]).abs() < 1e-4 && t.n[2] > 0.99));
        let (e, r) = entrada(90.);
        let v = vistas(&e, &r, 7., &|| false);
        assert!((total(&v[0]) - 900.).abs() < 1e-3, "{}", total(&v[0]));
        assert!(v[0].tracos.iter().all(|t| (t.a[0] - t.b[0]).abs() < 1e-4));
    }

    #[test]
    fn tecido_tem_trama_e_nucleo_nao_tem_fibra() {
        let (mut e, _) = entrada(0.);
        e.camadas[0].material = 1;
        e.camadas[1].material = 2;
        let r = e.calcular(&|| false).unwrap();
        let v = vistas(&e, &r, 7., &|| false);
        assert!((total(&v[0]) - 1800.).abs() < 1e-3, "{}", total(&v[0]));
        assert!(v[1].tracos.is_empty() && !v[1].pecas.is_empty());
    }

    /// O corte passa em y = 30: 100 mm ao todo, 40 deles no reforço.
    #[test]
    fn corte_pela_semente_separa_as_zonas() {
        let (e, r) = entrada(0.);
        let c = corte(&e, &r);
        let soma = |z: Option<usize>| c.iter().filter(|x| z.is_none_or(|z| z == x.zona)).map(|x| norma(sub(x.b, x.a))).sum::<f64>();
        let reforco = r.zonas.iter().position(|z| z.camadas.len() == 2);
        assert!((soma(None) - 100.).abs() < 1e-6 && (soma(reforco) - 40.).abs() < 1e-6, "{} {}", soma(None), soma(reforco));
    }
}
