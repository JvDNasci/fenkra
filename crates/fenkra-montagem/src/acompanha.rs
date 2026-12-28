// SPDX-License-Identifier: LGPL-2.1-or-later
//! Arrastar uma junta com contato: a peça que se empurra (uma trava, por exemplo) sai do caminho e volta
//! pelo peso. Não há tempo nem força aqui: é a posição de repouso que não atravessa a outra peça.

use crate::dinamica::{Cenario, MalhaContato};
use crate::kin::{aceita_levar, levar_a, Grau, Joint};
use crate::solve::SolveReport;
use crate::*;

/// Quanto uma peça pode entrar na outra sem contar como atravessada, em mm.
const TOL: f64 = 0.05;
/// Pares sugeridos de uma vez: acima disto a conta fica lenta e a pessoa escolhe.
const MAX_PARES: usize = 6;

fn caixa(v: impl Iterator<Item = V3>) -> [V3; 2] {
    v.fold([[f64::MAX; 3], [f64::MIN; 3]], |c, p| [std::array::from_fn(|i| c[0][i].min(p[i])), std::array::from_fn(|i| c[1][i].max(p[i]))])
}

fn cruzam(a: &[V3; 2], b: &[V3; 2], folga: f64) -> bool {
    (0..3).all(|i| a[0][i] <= b[1][i] + folga && b[0][i] <= a[1][i] + folga)
}

fn triangulos(m: &MalhaContato) -> impl Iterator<Item = [V3; 3]> + '_ {
    m.t.iter().filter_map(|t| Some([*m.v.get(t[0] as usize)?, *m.v.get(t[1] as usize)?, *m.v.get(t[2] as usize)?]))
}

/// A aresta `p`–`q` fura o triângulo, passando mais que a tolerância dos dois lados?
fn fura(p: V3, q: V3, t: &[V3; 3]) -> bool {
    let n = unit(cross(sub(t[1], t[0]), sub(t[2], t[0])));
    let (a, b) = (dot(sub(p, t[0]), n), dot(sub(q, t[0]), n));
    if a.abs() < TOL || b.abs() < TOL || (a > 0.) == (b > 0.) {
        return false;
    }
    let k = a / (a - b);
    let x: V3 = std::array::from_fn(|i| p[i] + (q[i] - p[i]) * k);
    (0..3).all(|i| dot(cross(sub(t[(i + 1) % 3], t[i]), sub(x, t[i])), n) >= 0.)
}

/// As superfícies das duas peças se atravessam?
pub fn atravessa(ma: &MalhaContato, pa: &Placement, mb: &MalhaContato, pb: &Placement) -> bool {
    // tudo no sistema de A: só B é levada
    let vb: Vec<V3> = mb.v.iter().map(|p| pa.to_local(pb.point(*p))).collect();
    let mb = MalhaContato { v: vb, t: mb.t.clone() };
    let (ca, cb) = (caixa(ma.v.iter().copied()), caixa(mb.v.iter().copied()));
    if !cruzam(&ca, &cb, 0.) {
        return false;
    }
    let perto = |m: &MalhaContato, c: &[V3; 2]| -> Vec<([V3; 3], [V3; 2])> { triangulos(m).map(|t| (t, caixa(t.into_iter()))).filter(|t| cruzam(&t.1, c, 0.)).collect() };
    let (ta, tb) = (perto(ma, &cb), perto(&mb, &ca));
    ta.iter().any(|(x, cx)| tb.iter().filter(|(_, cy)| cruzam(cx, cy, 0.)).any(|(y, _)| (0..3).any(|i| fura(x[i], x[(i + 1) % 3], y) || fura(y[i], y[(i + 1) % 3], x))))
}

/// Pares que valem a pena no contato: uma peça com batente e outra perto dela, sem junta direta entre as
/// duas. `caixas` traz a caixa de cada peça no sistema dela.
pub fn sugerir_pares(a: &Assembly, caixas: &HashMap<Id, ([f64; 3], [f64; 3])>) -> Vec<(Id, Id)> {
    let juntas: Vec<&Joint> = a.joints.iter().filter(|j| !j.suppressed).collect();
    let posta = |id: Id| -> Option<[V3; 2]> {
        let (lo, hi) = caixas.get(&id)?;
        let p = a.lugar(id)?;
        Some(caixa((0..8).map(|i| p.point(std::array::from_fn(|k| if i >> k & 1 == 1 { hi[k] } else { lo[k] })))))
    };
    let com_batente = |id: Id| a.node(id).is_some_and(|n| !n.fixed) && juntas.iter().any(|j| (j.a.comp == id || j.b.comp == id) && grau_com_batente(j).is_some());
    let ids: Vec<Id> = a.nodes.iter().filter(|n| matches!(n.kind, NodeKind::Part { .. })).map(|n| n.id).collect();
    let mut o = vec![];
    for (i, x) in ids.iter().enumerate() {
        for y in &ids[i + 1..] {
            let ligadas = juntas.iter().any(|j| (j.a.comp == *x && j.b.comp == *y) || (j.a.comp == *y && j.b.comp == *x));
            if ligadas || !(com_batente(*x) || com_batente(*y)) {
                continue;
            }
            if let (Some(p), Some(q)) = (posta(*x), posta(*y)) {
                if cruzam(&p, &q, 2.) {
                    o.push((*x, *y));
                }
            }
        }
    }
    if o.len() > MAX_PARES {
        o.clear();
    }
    o
}

/// O grau de giro ou de curso com os dois limites ligados.
fn grau_com_batente(j: &Joint) -> Option<Grau> {
    [Grau::Giro, Grau::Curso].into_iter().find(|g| {
        let f = j.limites.faixa(*g);
        j.kind.graus().contains(g) && f.min.ligado && f.max.ligado
    })
}

fn livre(a: &Assembly, ce: &Cenario) -> bool {
    ce.contatos.iter().all(|c| match (ce.malhas.get(&c.a), ce.malhas.get(&c.b), a.lugar(c.a), a.lugar(c.b)) {
        (Some(ma), Some(mb), Some(pa), Some(pb)) => !atravessa(ma, &pa, mb, &pb),
        _ => true,
    })
}

fn altura(a: &Assembly, ce: &Cenario, id: Id) -> f64 {
    ce.massas.get(&id).zip(a.lugar(id)).map_or(0., |(m, p)| p.point(m.centro)[2])
}

/// Leva o grau da junta até `v` e põe as peças que se empurram no primeiro lugar livre a partir do
/// repouso delas (o batente mais baixo). Sem lugar livre, elas ficam no repouso.
pub fn levar_com_contato(a: &mut Assembly, id: Id, g: Grau, v: f64, ce: &Cenario) -> SolveReport {
    let mut rep = levar_a(a, id, g, v);
    let Some(i) = a.joints.iter().position(|j| j.id == id) else { return rep };
    let movel = |a: &Assembly, c: Id| ce.contatos.iter().any(|x| x.a == c || x.b == c) && a.node(c).is_some_and(|n| !n.fixed);
    let soltas: Vec<(Id, Grau, Id)> = a
        .joints
        .iter()
        .filter(|j| j.id != id && !j.suppressed)
        .filter_map(|j| {
            let g = grau_com_batente(j).filter(|g| aceita_levar(j, *g))?;
            let c = [j.b.comp, j.a.comp].into_iter().find(|c| movel(a, *c))?;
            Some((j.id, g, c))
        })
        .collect();
    if soltas.is_empty() {
        return rep;
    }
    // a junta arrastada fica presa no valor pedido enquanto a trava procura o lugar dela
    let guardado = (a.joints[i].drive_angle.clone(), a.joints[i].drive_len.clone());
    match g {
        Grau::Giro => a.joints[i].drive_angle = Some(format!("{v}")),
        Grau::Curso => a.joints[i].drive_len = Some(format!("{v}")),
        _ => {}
    }
    for (j, gj, comp) in soltas {
        let Some((lo, hi)) = a.joints.iter().find(|x| x.id == j).map(|x| x.limites.faixa(gj).ou(gj.padrao())) else { continue };
        levar_a(a, j, gj, lo);
        let em_lo = altura(a, ce, comp);
        rep = levar_a(a, j, gj, hi);
        let (repouso, fim) = if altura(a, ce, comp) < em_lo { (hi, lo) } else { (lo, hi) };
        let em = |k: f64| repouso + (fim - repouso) * k;
        let mut testa = |k: f64| {
            rep = levar_a(a, j, gj, em(k));
            livre(a, ce)
        };
        const N: usize = 24;
        let melhor = match (0..=N).map(|n| n as f64 / N as f64).find(|k| testa(*k)) {
            Some(k) if k > 0. => {
                let (mut ruim, mut bom) = (k - 1. / N as f64, k);
                for _ in 0..5 {
                    let m = (ruim + bom) / 2.;
                    if testa(m) {
                        bom = m
                    } else {
                        ruim = m
                    }
                }
                bom
            }
            _ => 0.,
        };
        rep = levar_a(a, j, gj, em(melhor));
    }
    (a.joints[i].drive_angle, a.joints[i].drive_len) = guardado;
    rep
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dinamica::{Contato, Massa};
    use crate::kin::{medir_grau, Faixa, JFrame, JRef, JointKind};

    /// Cunha que corre em Y e a lingueta que gira em volta de Y: a mesma do motor de forças.
    fn rampa() -> (Assembly, Cenario, Id, Id, Id, Id) {
        let mut a = Assembly::new("trava");
        let mut p = |n: &str| a.add_component(n, NodeKind::Part { path: n.into() }, Placement::default(), None);
        let (base, l, c) = (p("base"), p("lingueta"), p("cunha"));
        a.node_mut(base).unwrap().fixed = true;
        let mut junta = |k, x, y, o| {
            let frame = JFrame::from_axis(o, [0., 1., 0.]);
            a.add_joint(k, JRef { comp: x, frame }, JRef { comp: y, frame })
        };
        let jl = junta(JointKind::Revolute, base, l, [0., 0., 3.]);
        let jc = junta(JointKind::Prismatic, base, c, [100., 30., -20.]);
        a.joints.iter_mut().find(|j| j.id == jl).unwrap().limites.angulo = Faixa::nova(-40., 0.);
        let mut ce = Cenario::default();
        ce.massas.insert(l, Massa { kg: 0.2, centro: [50., 0., 3.], inercia: [200., 200., 200., 0., 0., 0.] });
        let v: Vec<V3> = [130., 70.].iter().flat_map(|x| [[*x, 10., -10.], [*x, 50., -10.], [*x, 50., 10.], [*x, 10., -2.]]).collect();
        let t = vec![[0, 1, 2], [0, 2, 3], [4, 6, 5], [4, 7, 6], [0, 5, 1], [0, 4, 5], [1, 6, 2], [1, 5, 6], [2, 7, 3], [2, 6, 7], [3, 4, 0], [3, 7, 4]];
        ce.malhas.insert(c, MalhaContato { v, t });
        let (x, y) = ([-5., -5., 0.], [100., 5., 6.]);
        let v = (0..8).map(|i| std::array::from_fn(|k| if i >> k & 1 == 1 { y[k] } else { x[k] })).collect();
        let q = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        ce.malhas.insert(l, MalhaContato { v, t: q.iter().flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]).collect() });
        ce.contatos = vec![Contato { a: c, b: l, atrito: 0., restituicao: 0. }];
        (a, ce, l, c, jl, jc)
    }

    fn giro(a: &Assembly, j: Id) -> f64 {
        let j = a.joints.iter().find(|x| x.id == j).unwrap();
        medir_grau(j, Grau::Giro, &a.lugar(j.a.comp).unwrap(), &a.lugar(j.b.comp).unwrap())
    }

    #[test]
    fn arrastar_a_cunha_levanta_a_lingueta_e_ela_volta() {
        let (mut a, ce, l, c, jl, jc) = rampa();
        let mut alto = 0f64;
        for v in [0., -20., -30., -40.] {
            assert!(levar_com_contato(&mut a, jc, Grau::Curso, v, &ce).converged);
            assert!(!atravessa(&ce.malhas[&c], &a.lugar(c).unwrap(), &ce.malhas[&l], &a.lugar(l).unwrap()), "em {v}");
            alto = alto.max(-giro(&a, jl));
        }
        // o topo da cunha está 10 mm acima da lingueta deitada, a 70–100 mm do eixo: 6° a 9°
        assert!((5. ..10.).contains(&alto), "levantou {alto}°");
        levar_com_contato(&mut a, jc, Grau::Curso, -80., &ce);
        assert!(giro(&a, jl).abs() < 0.01, "voltou: {}", giro(&a, jl));
        // o comando da junta arrastada não fica gravado
        assert!(a.joints.iter().all(|j| j.drive_len.is_none() && j.drive_angle.is_none()));
    }

    #[test]
    fn sugere_so_o_par_perto_com_batente_e_sem_junta_direta() {
        let (a, ce, l, c, ..) = rampa();
        let mut cx: HashMap<Id, ([f64; 3], [f64; 3])> = ce.malhas.iter().map(|(i, m)| (*i, { let b = caixa(m.v.iter().copied()); (b[0], b[1]) })).collect();
        // longe em Y
        assert!(sugerir_pares(&a, &cx).is_empty());
        cx.insert(c, ([70., 0., -10.], [130., 50., 10.]));
        assert_eq!(sugerir_pares(&a, &cx), vec![(l, c)]);
        // a base tem junta com as duas: não entra
        cx.insert(a.nodes[0].id, ([-500.; 3], [500.; 3]));
        assert_eq!(sugerir_pares(&a, &cx), vec![(l, c)]);
    }
}
