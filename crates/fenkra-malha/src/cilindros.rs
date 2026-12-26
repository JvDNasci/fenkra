// SPDX-License-Identifier: LGPL-2.1-or-later
//! Furos e pinos redondos reconhecidos na malha (B164, B166). Serve para corpo B-rep e para malha lida
//! de arquivo, porque só olha triângulos.
//!
//! Uma parede redonda é um grupo de triângulos ligados por dobras pequenas. As normais dele são todas
//! perpendiculares a uma direção, o eixo, e os vértices caem numa circunferência que dá a volta inteira.
//! Parede emendada em arredondamento, sem quina, não separa e fica de fora.

use crate::diagnostico::arestas;
use crate::{add, cross, dot, mul, norma, normal_area, sub, unit, Bvh, Malha, V3};

/// Maior dobra entre dois triângulos da mesma parede, em graus. Um sextavado (60°) fica de fora.
pub const DOBRA: f64 = 35.;

#[derive(Clone, Debug, PartialEq)]
pub struct Cilindro {
    /// meio do eixo
    pub centro: V3,
    pub eixo: V3,
    pub raio: f64,
    /// meio comprimento ao longo do eixo
    pub meio: f64,
    /// parede que olha para o eixo: é furo; senão é pino
    pub furo: bool,
    /// a ponta de trás e a da frente do eixo saem no ar?
    pub aberto: [bool; 2],
    pub tris: Vec<u32>,
}

impl Cilindro {
    pub fn diametro(&self) -> f64 {
        2. * self.raio
    }

    /// O mesmo furo, dado por um ponto do eixo e a direção?
    pub fn no_eixo(&self, p: V3, d: V3) -> bool {
        let v = sub(p, self.centro);
        let fora = sub(v, mul(self.eixo, dot(v, self.eixo)));
        dot(self.eixo, unit(d)).abs() > 0.9999 && norma(fora) < 0.05 + self.raio * 0.02
    }
}

/// Dois vetores que completam o eixo numa base direita: `u` x `v` = `eixo`.
pub fn base_do_eixo(eixo: V3) -> (V3, V3) {
    let e = if eixo[2].abs() < 0.9 { [0., 0., 1.] } else { [1., 0., 0.] };
    let u = unit(cross(e, eixo));
    (u, cross(eixo, u))
}

/// Centro e raio da circunferência que melhor passa pelos pontos (mínimos quadrados algébricos).
fn circunferencia(p: &[[f64; 2]]) -> Option<([f64; 2], f64)> {
    let n = p.len() as f64;
    let m = p.iter().fold([0.; 2], |a, q| [a[0] + q[0] / n, a[1] + q[1] / n]);
    let (mut uu, mut vv, mut uv, mut a, mut b, mut s2) = (0., 0., 0., 0., 0., 0.);
    for q in p {
        let (u, v) = (q[0] - m[0], q[1] - m[1]);
        let r2 = u * u + v * v;
        uu += u * u;
        vv += v * v;
        uv += u * v;
        a += u * r2 / 2.;
        b += v * r2 / 2.;
        s2 += r2;
    }
    let det = uu * vv - uv * uv;
    if det <= 1e-12 * (uu + vv).powi(2) {
        return None;
    }
    let (cu, cv) = ((a * vv - b * uv) / det, (b * uu - a * uv) / det);
    Some(([m[0] + cu, m[1] + cv], (cu * cu + cv * cv + s2 / n).sqrt()))
}

/// Paredes redondas de volta inteira. A malha deve estar soldada e fechada.
pub fn cilindros(m: &Malha) -> Vec<Cilindro> {
    let normais: Vec<V3> = m.tris.iter().map(|t| { let [a, b, c] = t.map(|i| m.pos[i as usize]); unit(normal_area(a, b, c)) }).collect();
    let limite = DOBRA.to_radians().cos();
    let mut viz: Vec<Vec<u32>> = vec![Vec::new(); m.tris.len()];
    for faces in arestas(m).values() {
        if let [(f, _), (g, _)] = faces[..] {
            if dot(normais[f as usize], normais[g as usize]) > limite {
                viz[f as usize].push(g);
                viz[g as usize].push(f);
            }
        }
    }
    let mut visto = vec![false; m.tris.len()];
    let mut saida = Vec::new();
    let mut bvh: Option<Bvh> = None;
    for i in 0..m.tris.len() {
        if visto[i] {
            continue;
        }
        visto[i] = true;
        let mut grupo = vec![i as u32];
        let mut k = 0;
        while k < grupo.len() {
            for &g in &viz[grupo[k] as usize] {
                if !std::mem::replace(&mut visto[g as usize], true) {
                    grupo.push(g);
                }
            }
            k += 1;
        }
        if grupo.len() < 16 {
            continue;
        }
        if let Some(mut c) = ajustar(m, &normais, grupo) {
            let b = bvh.get_or_insert_with(|| Bvh::nova(m));
            let passo = c.meio + 1e-3 + c.raio * 0.01;
            c.aberto = [-1., 1.].map(|s| !b.contem(add(c.centro, mul(c.eixo, s * passo))));
            saida.push(c);
        }
    }
    saida
}

fn ajustar(m: &Malha, normais: &[V3], tris: Vec<u32>) -> Option<Cilindro> {
    let n0 = normais[tris[0] as usize];
    let eixo = tris.iter().map(|f| cross(n0, normais[*f as usize])).max_by(|a, b| norma(*a).total_cmp(&norma(*b)))?;
    if norma(eixo) < 0.5 {
        return None;
    }
    let eixo = unit(eixo);
    if tris.iter().any(|f| dot(normais[*f as usize], eixo).abs() > 0.02) {
        return None;
    }
    let (u, v) = base_do_eixo(eixo);
    let mut nos: Vec<u32> = tris.iter().flat_map(|f| m.tris[*f as usize]).collect();
    nos.sort_unstable();
    nos.dedup();
    let plano: Vec<[f64; 2]> = nos.iter().map(|i| { let p = m.pos[*i as usize]; [dot(p, u), dot(p, v)] }).collect();
    let (c, raio) = circunferencia(&plano)?;
    if plano.iter().any(|p| ((p[0] - c[0]).hypot(p[1] - c[1]) - raio).abs() > 0.01 * raio + 1e-4) {
        return None;
    }
    // volta inteira: nenhum vão entre vértices vizinhos passa de duas dobras
    let mut ang: Vec<f64> = plano.iter().map(|p| (p[1] - c[1]).atan2(p[0] - c[0])).collect();
    ang.sort_by(f64::total_cmp);
    let volta = ang[0] + std::f64::consts::TAU - ang[ang.len() - 1];
    let vao = ang.windows(2).map(|w| w[1] - w[0]).fold(volta, f64::max);
    if vao > 2. * DOBRA.to_radians() {
        return None;
    }
    // para o eixo é furo, para fora é pino; parede com os dois sentidos não é uma nem outra
    let para_fora = tris.iter().filter(|f| {
        let t = m.tris[**f as usize].map(|i| m.pos[i as usize]);
        let g = mul(add(add(t[0], t[1]), t[2]), 1. / 3.);
        let n = normais[**f as usize];
        (dot(g, u) - c[0]) * dot(n, u) + (dot(g, v) - c[1]) * dot(n, v) > 0.
    }).count();
    if para_fora != 0 && para_fora != tris.len() {
        return None;
    }
    let (lo, hi) = nos.iter().map(|i| dot(m.pos[*i as usize], eixo)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), t| (a.min(t), b.max(t)));
    let centro = add(add(mul(u, c[0]), mul(v, c[1])), mul(eixo, (lo + hi) / 2.));
    Some(Cilindro { centro, eixo, raio, meio: (hi - lo) / 2., furo: para_fora == 0, aberto: [false; 2], tris })
}

/// Prisma fechado: o polígono (anti-horário em `u`, `v`, convexo) levado de `t0` a `t1` ao longo de
/// `u` x `v`, a partir do ponto `c`.
pub fn prisma(poligono: &[[f64; 2]], c: V3, u: V3, v: V3, t0: f64, t1: f64) -> Malha {
    let eixo = cross(u, v);
    let n = poligono.len() as u32;
    let mut m = Malha::default();
    for t in [t0, t1] {
        for p in poligono {
            m.pos.push(add(add(c, mul(eixo, t)), add(mul(u, p[0]), mul(v, p[1]))));
        }
    }
    for i in 0..n {
        let j = (i + 1) % n;
        m.tris.push([i, j, n + j]);
        m.tris.push([i, n + j, n + i]);
    }
    for i in 1..n - 1 {
        m.tris.push([0, i + 1, i]);
        m.tris.push([n, n + i, n + i + 1]);
    }
    m
}

/// Circunferência em `lados` pontos, no sentido anti-horário.
pub fn poligono(raio: f64, lados: usize) -> Vec<[f64; 2]> {
    (0..lados).map(|i| { let a = std::f64::consts::TAU * i as f64 / lados as f64; [raio * a.cos(), raio * a.sin()] }).collect()
}

/// Área de um polígono regular inscrito na circunferência: a que a malha tem de verdade.
pub fn area_do_poligono(raio: f64, lados: usize) -> f64 {
    let n = lados as f64;
    n / 2. * raio * raio * (std::f64::consts::TAU / n).sin()
}

#[cfg(test)]
pub(crate) mod testes {
    use super::*;
    use crate::booleana::{booleana, OpMalha};
    use crate::teste::caixa;

    /// Placa `l` com um furo de `d` de diâmetro ao longo de `eixo`, pelo ponto `c`, passando da peça.
    pub fn placa_furada(l: V3, c: V3, eixo: V3, d: f64) -> Malha {
        let (u, v) = base_do_eixo(eixo);
        booleana(&caixa(l), &prisma(&poligono(d / 2., 48), c, u, v, -200., 200.), OpMalha::Subtrair).unwrap()
    }

    #[test]
    fn prisma_fecha_para_fora_e_tem_o_volume_da_conta() {
        let (u, v) = base_do_eixo([0., 0., 1.]);
        let p = prisma(&poligono(5., 48), [1., 2., 3.], u, v, 0., 10.);
        assert!(p.diagnostico().estanque());
        assert!((p.volume() - 10. * area_do_poligono(5., 48)).abs() < 1e-9, "{}", p.volume());
    }

    #[test]
    fn furo_passante_e_pino_saem_com_diametro_e_sentido() {
        let m = placa_furada([40., 30., 10.], [20., 15., 5.], [0., 0., 1.], 8.);
        let c = cilindros(&m);
        assert_eq!(c.len(), 1, "{c:?}");
        assert!(c[0].furo && c[0].aberto == [true, true]);
        assert!((c[0].diametro() - 8.).abs() < 1e-6 && (c[0].meio - 5.).abs() < 1e-6);
        assert!(c[0].no_eixo([20., 15., 99.], [0., 0., -1.]) && !c[0].no_eixo([21., 15., 0.], [0., 0., 1.]));

        let (u, v) = base_do_eixo([1., 0., 0.]);
        let pino = prisma(&poligono(3., 32), [0.; 3], u, v, 0., 20.);
        let c = cilindros(&pino);
        assert_eq!(c.len(), 1);
        assert!(!c[0].furo && (c[0].raio - 3.).abs() < 1e-6 && (c[0].centro[0] - 10.).abs() < 1e-6);
    }

    #[test]
    fn furo_cego_tem_uma_ponta_so_e_caixa_nao_tem_furo() {
        let (u, v) = base_do_eixo([0., 0., 1.]);
        let m = booleana(&caixa([20., 20., 20.]), &prisma(&poligono(2., 32), [10., 10., 0.], u, v, 8., 30.), OpMalha::Subtrair).unwrap();
        let c = cilindros(&m);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].aberto.iter().filter(|a| **a).count(), 1);
        assert!(cilindros(&caixa([10., 10., 10.])).is_empty());
    }
}
