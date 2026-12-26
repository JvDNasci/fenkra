// SPDX-License-Identifier: LGPL-2.1-or-later
//! Graus livres de um componente em palavras (B498): em torno de que eixos ele ainda gira, ao longo de
//! que direções ainda desliza e que restrição tiraria cada movimento.
//!
//! O jacobiano das restrições diz quais velocidades não quebram nenhuma delas: é o núcleo dele. Cada
//! elemento é uma torção, a velocidade da origem do corpo e a velocidade angular juntas. Aqui o
//! núcleo é separado em translações puras e rotações, e as direções são postas nos eixos do mundo
//! sempre que cabem, para o menu dizer "Z" em vez de um vetor qualquer.

use crate::*;

/// Comprimento que põe milímetro e radiano na mesma escala ao comparar torções.
const ALCANCE: f64 = 100.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Movimento {
    Girar,
    Mover,
}

/// Um movimento que ainda sobra.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Grau {
    pub tipo: Movimento,
    /// eixo do giro ou direção do deslize, no mundo
    pub dir: V3,
    /// ponto do eixo do giro; `None` quando a peça também desliza e o eixo pode ser qualquer paralelo
    pub ponto: Option<V3>,
    /// avanço por volta (mm), num parafuso; 0 no giro comum
    pub passo: f64,
    /// só acontece se um vizinho andar junto (o elo do meio de um mecanismo)
    pub com_vizinhos: bool,
}

impl Grau {
    /// Que restrição tira este movimento.
    pub fn falta(&self) -> &'static str {
        match self.tipo {
            _ if self.com_vizinhos => "Anda com as peças vizinhas: prenda uma delas ou comande a junta",
            Movimento::Girar => "Para travar: ângulo ou paralelismo com uma face que não gira junto",
            Movimento::Mover => "Para travar: contato ou distância numa face de frente para esta direção",
        }
    }

    /// "X", "Y" ou "Z" quando a direção é a de um eixo do mundo.
    pub fn eixo(&self) -> Option<&'static str> {
        ["X", "Y", "Z"].into_iter().enumerate().find(|(k, _)| self.dir[*k].abs() > 1. - 1e-6).map(|x| x.1)
    }
}

fn some(a: V3, k: f64, b: V3) -> V3 {
    [0, 1, 2].map(|i| a[i] + k * b[i])
}

/// Base ortonormal de `v` (torções já na mesma escala).
fn ortonormal(v: &[[f64; 6]]) -> Vec<[f64; 6]> {
    let mut out: Vec<[f64; 6]> = vec![];
    for t in v {
        let n0 = t.iter().map(|x| x * x).sum::<f64>().sqrt();
        // ruído das diferenças finitas do jacobiano: não é um movimento
        if n0 < 1e-5 {
            continue;
        }
        let r = sobra(&t.map(|x| x / n0), &out);
        let n = r.iter().map(|x| x * x).sum::<f64>().sqrt();
        if n > 1e-3 {
            out.push(r.map(|x| x / n));
        }
    }
    out
}

/// O que resta de `t` fora do espaço de `base` (ortonormal).
fn sobra(t: &[f64; 6], base: &[[f64; 6]]) -> [f64; 6] {
    let mut r = *t;
    for b in base {
        let k: f64 = r.iter().zip(b).map(|(x, y)| x * y).sum();
        r.iter_mut().zip(b).for_each(|(x, y)| *x -= k * y);
    }
    r
}

/// Direções que geram o mesmo espaço de `base` (ortonormal), começando pelos eixos do mundo que estão
/// nele.
fn alinhadas(base: &[V3]) -> Vec<V3> {
    let fora = |d: V3, b: &[V3]| b.iter().fold(d, |r, e| some(r, -dot(r, *e), *e));
    let mut out: Vec<V3> = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].into_iter().filter(|e| norm(fora(*e, base)) < 1e-3).collect();
    for b in base {
        if out.len() >= base.len() {
            break;
        }
        let r = fora(*b, &out);
        if norm(r) > 1e-3 {
            let r = unit(r);
            // sentido fixo: a maior componente é positiva
            let k = (0..3).max_by(|i, j| r[*i].abs().total_cmp(&r[*j].abs())).unwrap_or(0);
            out.push(if r[k] < 0. { r.map(|x| -x) } else { r });
        }
    }
    out
}

/// Movimentos livres do componente `id`, giros primeiro. `None`: fixo, ou preso a um fixo pela
/// fixação conjunta. Lista vazia: totalmente restringido.
pub fn livres(a: &Assembly, id: Id) -> Option<Vec<Grau>> {
    let t = solve::torcoes(a, id)?;
    let escala = |v: &[f64; 6]| [v[0] / ALCANCE, v[1] / ALCANCE, v[2] / ALCANCE, v[3], v[4], v[5]];
    let mut resto = ortonormal(&t.base.iter().map(escala).collect::<Vec<_>>());
    let sozinho = ortonormal(&t.sozinho.iter().map(escala).collect::<Vec<_>>());
    let w = |x: &[f64; 6]| [x[3], x[4], x[5]];
    // tira do conjunto uma torção por direção de giro; o que fica sem giro é translação pura
    let mut giros: Vec<[f64; 6]> = vec![];
    while let Some((i, n)) = resto.iter().enumerate().map(|(i, x)| (i, norm(w(x)))).max_by(|x, y| x.1.total_cmp(&y.1)) {
        if n < 1e-3 {
            break;
        }
        let g = resto.swap_remove(i).map(|x| x / n);
        for x in resto.iter_mut() {
            let k = dot(w(x), w(&g));
            x.iter_mut().zip(&g).for_each(|(x, y)| *x -= k * y);
        }
        giros.push(g);
    }
    let desliza: Vec<V3> = ortonormal(&resto.iter().map(|x| [x[0], x[1], x[2], 0., 0., 0.]).collect::<Vec<_>>()).iter().map(|x| [x[0], x[1], x[2]]).collect();
    // com os vizinhos parados ainda dá, a menos de um deslize que também é livre?
    let mut parado = sozinho.clone();
    parado.extend(desliza.iter().map(|d| [d[0], d[1], d[2], 0., 0., 0.]));
    let parado = ortonormal(&parado);
    let precisa = |x: [f64; 6], base: &[[f64; 6]]| {
        let n = x.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-12);
        sobra(&x.map(|v| v / n), base).iter().map(|v| v * v).sum::<f64>().sqrt() > 1e-4
    };
    let mut out = vec![];
    for e in alinhadas(&giros.iter().map(w).collect::<Vec<_>>()) {
        let mut x = [0.; 6];
        for g in &giros {
            let k = dot(e, w(g));
            x.iter_mut().zip(g).for_each(|(x, y)| *x += k * y);
        }
        // a parte que já é deslize livre não conta: sobra a velocidade que o giro obriga
        let v = desliza.iter().fold([x[0], x[1], x[2]], |r, d| some(r, -dot(r, *d), *d)).map(|c| c * ALCANCE);
        let avanco = dot(v, e);
        let p = cross(e, v);
        // deslize atravessado ao eixo: o giro vale em volta de qualquer reta paralela
        let preso = desliza.iter().all(|d| dot(*d, e).abs() > 1. - 1e-4);
        out.push(Grau {
            tipo: Movimento::Girar,
            dir: e,
            ponto: preso.then(|| some(t.origem, 1., p)),
            passo: if avanco.abs() > 1e-3 { avanco * std::f64::consts::TAU } else { 0. },
            com_vizinhos: precisa(x, &parado),
        });
    }
    for d in alinhadas(&desliza) {
        out.push(Grau { tipo: Movimento::Mover, dir: d, ponto: None, passo: 0., com_vizinhos: precisa([d[0], d[1], d[2], 0., 0., 0.], &sozinho) });
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kin::{JFrame, JRef, JointKind};

    const Z: V3 = [0., 0., 1.];

    fn par() -> (Assembly, Id, Id) {
        let mut a = Assembly::new("par");
        let f = a.add_component("base", NodeKind::Part { path: "a.fkp".into() }, Placement::default(), None);
        a.node_mut(f).unwrap().fixed = true;
        let m = a.add_component("tampa", NodeKind::Part { path: "b.fkp".into() }, Placement { origin: [100., 0., 0.], ..Default::default() }, None);
        (a, f, m)
    }

    fn r(comp: Id, geom: Geom) -> MateRef {
        MateRef { comp, geom, pick: None, viva: None }
    }

    fn resumo(g: &[Grau]) -> Vec<(Movimento, &'static str)> {
        g.iter().map(|x| (x.tipo, x.eixo().unwrap_or("?"))).collect()
    }

    #[test]
    fn solta_tem_seis_e_fixa_nenhum() {
        let (a, f, m) = par();
        let g = livres(&a, m).unwrap();
        assert_eq!(resumo(&g), [Movimento::Girar, Movimento::Mover].into_iter().flat_map(|t| ["X", "Y", "Z"].map(|e| (t, e))).collect::<Vec<_>>());
        assert!(g.iter().all(|x| !x.com_vizinhos));
        assert!(livres(&a, f).is_none());
    }

    /// Eixo no eixo em (40, 0) e face na face: sobra só o giro em Z, em volta de (40, 0).
    #[test]
    fn uma_rotacao_livre_aparece_sozinha() {
        let (mut a, f, m) = par();
        a.add_mate(MateKind::Coincident { flip: false }, r(f, Geom::Axis { p: [40., 0., 0.], d: Z }), r(m, Geom::Axis { p: [-60., 0., 0.], d: Z }));
        assert_eq!(resumo(&livres(&a, m).unwrap()), vec![(Movimento::Girar, "Z"), (Movimento::Mover, "Z")]);
        a.add_mate(MateKind::Contact, r(f, Geom::Plane { p: [0.; 3], n: Z }), r(m, Geom::Plane { p: [0.; 3], n: [0., 0., -1.] }));
        let g = livres(&a, m).unwrap();
        assert_eq!(resumo(&g), vec![(Movimento::Girar, "Z")]);
        let p = g[0].ponto.expect("eixo com lugar certo");
        assert!((p[0] - 40.).abs() < 1e-3 && p[1].abs() < 1e-3, "{p:?}");
        assert!(g[0].passo == 0. && !g[0].com_vizinhos);
    }

    /// Só a face: dois deslizes no plano e um giro sem eixo definido.
    #[test]
    fn contato_deixa_dois_deslizes_e_um_giro_sem_lugar() {
        let (mut a, f, m) = par();
        a.add_mate(MateKind::Contact, r(f, Geom::Plane { p: [0.; 3], n: Z }), r(m, Geom::Plane { p: [0.; 3], n: [0., 0., -1.] }));
        let g = livres(&a, m).unwrap();
        assert_eq!(resumo(&g), vec![(Movimento::Girar, "Z"), (Movimento::Mover, "X"), (Movimento::Mover, "Y")]);
        assert_eq!(g[0].ponto, None);
    }

    /// Prismática a 45° no plano XY: a direção não é de eixo do mundo e aparece como vetor.
    #[test]
    fn deslize_inclinado_mostra_a_direcao() {
        let (mut a, f, m) = par();
        let d = unit([1., 1., 0.]);
        a.add_joint(JointKind::Prismatic, JRef { comp: f, frame: JFrame::from_axis([0.; 3], d) }, JRef { comp: m, frame: JFrame::from_axis([-100., 0., 0.], d) });
        let g = livres(&a, m).unwrap();
        assert_eq!(g.len(), 1);
        assert_eq!((g[0].tipo, g[0].eixo()), (Movimento::Mover, None));
        assert!(norm(sub(g[0].dir, d)) < 1e-4, "{:?}", g[0].dir);
    }

    /// Dois braços em série: a ponta desloca-se só se o braço de trás andar.
    #[test]
    fn ponta_do_mecanismo_avisa_que_depende_do_vizinho() {
        let (mut a, f, m) = par();
        let ponta = a.add_component("ponta", NodeKind::Part { path: "c.fkp".into() }, Placement { origin: [300., 0., 0.], ..Default::default() }, None);
        a.add_joint(JointKind::Revolute, JRef { comp: f, frame: JFrame::from_axis([0.; 3], Z) }, JRef { comp: m, frame: JFrame::from_axis([-100., 0., 0.], Z) });
        a.add_joint(JointKind::Revolute, JRef { comp: m, frame: JFrame::from_axis([100., 0., 0.], Z) }, JRef { comp: ponta, frame: JFrame::from_axis([-100., 0., 0.], Z) });
        // braço de trás deitado em X: o pino da ponta, em (200, 0), só pode subir ou descer (Y)
        let g = livres(&a, ponta).unwrap();
        assert_eq!(resumo(&g), vec![(Movimento::Girar, "Z"), (Movimento::Mover, "Y")]);
        assert!(!g[0].com_vizinhos, "gira no próprio pino com o braço parado");
        assert!(g[1].com_vizinhos);
    }
}
