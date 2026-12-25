// SPDX-License-Identifier: LGPL-2.1-or-later
//! B573: o que o clique promete e o que acontece quando ele não dá certo.
//!
//! - O glifo do snap (ponta, origem, meio, sobre a curva) vale em qualquer clique de qualquer forma.
//!   Antes cada ferramenta tratava alguns dos seus cliques, e os outros só acertavam a posição: o canto
//!   do retângulo clicado no meio de uma linha soltava-se dela na primeira cota.
//! - A forma que não existe (três pontos na mesma reta, retângulo sem altura) diz o motivo.
//! - Mover para onde as restrições não deixam é recusado, em vez de deixar o esboço em conflito.

use super::*;

pub(super) const NAO_MOVE: &str = "as restrições não deixam mover a seleção para aí";

/// Prende a forma nova ao que cada clique acertou: o ponto dela que nasceu ali se junta ao existente ou
/// guarda o apoio do snap. Sem ponto novo no lugar, o existente fica sobre a curva que passa por ele.
pub(super) fn cliques(sk: &mut SketchData, al: &mut impl FnMut() -> Id, pontos_antes: &HashSet<Id>, novas: &[Id], cl: &[Snap]) {
    for s in cl {
        let existente = s.point.is_some() || s.origin;
        if !existente && !s.vincula {
            continue;
        }
        let tol = 1e-6 * (1. + s.uv[0].abs().max(s.uv[1].abs()));
        // o ponto fixo que nasceu agora é a origem, não um canto da forma
        let novo = sk.points.iter().find(|p| !p.fixed && !pontos_antes.contains(&p.id) && d2([p.x, p.y], s.uv) < tol).map(|p| p.id);
        if !existente {
            if let Some(n) = novo {
                crate::sketch_snap::vincula(sk, al, n, s.tipo, s.apoio);
            }
            continue;
        }
        if let Some(n) = novo {
            let alvo = point_for(sk, al, *s);
            if alvo != n {
                sk.juntar(al, n, alvo);
            }
            continue;
        }
        let Some(curva) = passa_por(sk, novas, s.uv, tol) else { continue };
        let alvo = point_for(sk, al, *s);
        let da_forma = novas.iter().filter_map(|c| sk.curve(*c)).any(|c| SketchData::curve_points(&c.geom).contains(&alvo));
        let kind = Kind::PointOnCurve(alvo, curva);
        if !da_forma && !sk.constraints.iter().any(|k| k.kind == kind) {
            sk.add_constraint(al, kind);
        }
    }
}

/// Curva nova que passa por `q`; o círculo e o arco vêm antes da linha.
fn passa_por(sk: &SketchData, novas: &[Id], q: [f64; 2], tol: f64) -> Option<Id> {
    let passa = |c: &Id| {
        crate::sketch_relimita::traco(sk, *c).is_some_and(|t| {
            let u = t.param(q);
            u <= 1. + 1e-9 && d2(t.em(u.clamp(0., 1.)), q) < tol
        })
    };
    // a linha de construção (diagonal, eixo do rasgo) é apoio da forma, não o contorno dela
    let serve = |c: &Id| is_round(sk, *c) || sk.curve(*c).is_some_and(|x| !x.construction);
    let mut v: Vec<Id> = novas.iter().copied().filter(|c| serve(c) && passa(c)).collect();
    v.sort_by_key(|c| !is_round(sk, *c));
    v.first().copied()
}

/// Por que a forma não nasceu com esses cliques.
pub(super) fn motivo(tool: Tool) -> &'static str {
    match tool {
        Tool::Rect | Tool::RectCenter => "o retângulo ficou sem largura ou sem altura: clique mais longe, nas duas direções",
        Tool::Rect3 | Tool::Parallelogram => "a altura ficou zero: clique fora da reta do primeiro lado",
        Tool::Circle3 | Tool::Arc3 => "os três pontos estão na mesma reta: por eles não passa um círculo",
        Tool::CircleTan3 => "não há círculo tangente a esses três elementos: clique em três linhas, círculos ou arcos diferentes",
        Tool::Ellipse => "a elipse ficou sem um dos eixos: clique mais longe do centro",
        _ => "a forma ficou sem tamanho: clique mais longe do ponto anterior",
    }
}

/// Resolve depois de mover: primeiro com os pontos parados no lugar pedido; se as restrições não deixam,
/// com eles escorregando. Sem solução, ou se nada saiu do lugar, o desenho volta e a pessoa sabe.
pub(super) fn resolve_movido(sk: &mut SketchData, antes: &SketchData, vars: &HashMap<String, f64>, pins: &[Id], d: [f64; 2], estava_bem: bool) -> Result<SolveReport, &'static str> {
    let mexeu = |g: &SketchData| pins.iter().any(|p| d2(g.pos(*p), antes.pos(*p)) > 1e-6);
    if d[0].hypot(d[1]) < 1e-9 {
        return Ok(sk.solve(vars, &[]));
    }
    for presos in [pins, &[]] {
        let mut g = sk.clone();
        let rep = g.solve(vars, presos);
        if (rep.converged || !estava_bem) && mexeu(&g) {
            *sk = g;
            return Ok(rep);
        }
    }
    *sk = antes.clone();
    Err(NAO_MOVE)
}

/// Pontos no mesmo lugar que não são o mesmo ponto nem estão ligados: parecem unidos e não estão.
pub(super) fn sobrepostos(sk: &SketchData) -> Vec<[f64; 2]> {
    let ligados: HashSet<(Id, Id)> = sk.constraints.iter().filter_map(|c| if let Kind::Coincident(a, b) = c.kind { Some([(a, b), (b, a)]) } else { None }).flatten().collect();
    let mut ordem: Vec<&fenkra_core::sketch::SkPoint> = sk.points.iter().collect();
    ordem.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut v = vec![];
    for (i, a) in ordem.iter().enumerate() {
        for b in ordem[i + 1..].iter().take_while(|b| b.x - a.x < 1e-6) {
            if (a.y - b.y).abs() < 1e-6 && !(a.fixed && b.fixed) && !ligados.contains(&(a.id, b.id)) {
                v.push([a.x, a.y]);
            }
        }
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    fn ids() -> impl FnMut() -> Id {
        let mut n = 1000u64;
        move || {
            n += 1;
            Id(n)
        }
    }

    fn livre(uv: [f64; 2]) -> Snap {
        Snap::livre(uv)
    }
    fn no_ponto(sk: &SketchData, p: Id) -> Snap {
        Snap { point: Some(p), tipo: TipoSnap::Ponta, vincula: true, ..Snap::livre(sk.pos(p)) }
    }
    fn sobre(uv: [f64; 2], tipo: TipoSnap, c: Id) -> Snap {
        Snap { tipo, apoio: [Some(c), None], vincula: true, ..Snap::livre(uv) }
    }
    fn opcoes(construction: bool) -> Build {
        Build { construction, auto_dims: false, sides: 6, circunscrito: false }
    }
    fn linha(sk: &mut SketchData, al: &mut impl FnMut() -> Id, a: [f64; 2], b: [f64; 2]) -> Id {
        let (p, q) = (sk.add_point(al, a[0], a[1]), sk.add_point(al, b[0], b[1]));
        sk.add_curve(al, Curve::Line { a: p, b: q }, false)
    }
    fn tem(sk: &SketchData, f: impl Fn(&Kind) -> bool) -> bool {
        sk.constraints.iter().any(|c| f(&c.kind))
    }

    /// Cada clique de cada forma, sobre a mesma linha: o ponto que nasce ali fica preso a ela.
    #[test]
    fn todo_clique_guarda_o_apoio_do_snap() {
        // a base é y = 0 de -100 a 100; cada caso diz a ferramenta, os cliques e qual deles cai na base
        let casos: [(Tool, Vec<[f64; 2]>, usize); 9] = [
            (Tool::Rect, vec![[10., 0.], [40., 20.]], 0),
            (Tool::Rect, vec![[10., 20.], [40., 0.]], 1),
            (Tool::RectCenter, vec![[20., 15.], [40., 0.]], 1),
            (Tool::Rect3, vec![[10., 0.], [40., 5.], [35., 30.]], 0),
            (Tool::Parallelogram, vec![[10., 20.], [40., 20.], [50., 0.]], 2),
            (Tool::Slot, vec![[10., 0.], [40., 30.], [40., 40.]], 0),
            (Tool::Slot, vec![[10., 30.], [40., 0.], [50., 10.]], 1),
            (Tool::Polygon, vec![[10., 0.], [30., 15.]], 0),
            (Tool::Ellipse, vec![[10., 0.], [30., 10.], [10., 12.]], 0),
        ];
        for (tool, c, k) in casos {
            let (mut sk, mut al) = (SketchData::default(), ids());
            let base = linha(&mut sk, &mut al, [-100., 0.], [100., 0.]);
            let cl: Vec<Snap> = c.iter().enumerate().map(|(i, q)| if i == k { sobre(*q, TipoSnap::SobreCurva, base) } else { livre(*q) }).collect();
            assert_eq!(build_shape(&mut sk, &mut al, tool, &cl, &opcoes(false)), None);
            assert!(tem(&sk, |x| matches!(x, Kind::PointOnCurve(p, l) if *l == base && d2(sk.pos(*p), c[k]) < 1e-9)), "{tool:?}, clique {k}");
            let r = sk.solve(&HashMap::new(), &[]);
            assert!(r.converged && r.redundant == 0, "{tool:?}: {r:?}");
        }
    }

    #[test]
    fn canto_no_meio_de_uma_linha_fica_no_meio() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let base = linha(&mut sk, &mut al, [0., 0.], [40., 0.]);
        build_shape(&mut sk, &mut al, Tool::Rect, &[livre([0., 30.]), sobre([20., 0.], TipoSnap::Meio, base)], &opcoes(false));
        assert!(tem(&sk, |k| matches!(k, Kind::Midpoint(_, l) if *l == base)));
    }

    #[test]
    fn clique_em_ponto_existente_junta_ou_poe_sobre_a_curva() {
        // segundo canto do retângulo por centro, centros do rasgo e vértice do polígono
        for (tool, outros, k) in [(Tool::RectCenter, vec![[0., 0.]], 1), (Tool::Slot, vec![[0., 0.], [40., 40.]], 1), (Tool::Polygon, vec![[0., 0.]], 1)] {
            let (mut sk, mut al) = (SketchData::default(), ids());
            let p = sk.add_point(&mut al, 40., 30.);
            let mut cl: Vec<Snap> = outros.iter().map(|q: &[f64; 2]| livre(*q)).collect();
            cl.insert(k, no_ponto(&sk, p));
            build_shape(&mut sk, &mut al, tool, &cl, &opcoes(false));
            assert!(sk.curves.iter().any(|c| SketchData::curve_points(&c.geom).contains(&p)), "{tool:?}");
            assert_eq!(sk.points.iter().filter(|q| d2([q.x, q.y], [40., 30.]) < 1e-9).count(), 1, "{tool:?}: um ponto só");
        }
        // o círculo que passa por um ponto continua passando: raio 50 vira 100 se o ponto vai a (60, 80)
        let (mut sk, mut al) = (SketchData::default(), ids());
        let p = sk.add_point(&mut al, 40., 30.);
        let cl = [livre([0., 0.]), no_ponto(&sk, p)];
        build_shape(&mut sk, &mut al, Tool::Circle, &cl, &opcoes(false));
        let Some((c, Curve::Circle { c: ctr, .. })) = sk.curves.last().map(|c| (c.id, c.geom.clone())) else { panic!() };
        assert!(tem(&sk, |k| *k == Kind::PointOnCurve(p, c)));
        let q = sk.point_mut(p).unwrap();
        (q.x, q.y) = (60., 80.);
        assert!(sk.solve(&HashMap::new(), &[p, ctr]).converged);
        assert!((sk.radius_of(c).unwrap() - 100.).abs() < 1e-6);
    }

    #[test]
    fn fim_do_arco_no_ponto_existente_e_o_proprio_ponto() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let p = sk.add_point(&mut al, 0., 10.);
        let cl = [livre([0., 0.]), livre([10., 0.]), no_ponto(&sk, p)];
        build_shape(&mut sk, &mut al, Tool::ArcCenter, &cl, &opcoes(false));
        assert!(sk.curves.iter().any(|c| matches!(c.geom, Curve::Arc { e, .. } if e == p)));
        assert_eq!(sk.points.len(), 3);
    }

    #[test]
    fn forma_impossivel_diz_o_motivo_e_nao_deixa_resto() {
        for (tool, c) in [
            (Tool::Rect, vec![[0., 0.], [30., 0.]]),
            (Tool::RectCenter, vec![[0., 0.], [0., 9.]]),
            (Tool::Rect3, vec![[0., 0.], [30., 0.], [50., 0.]]),
            (Tool::Parallelogram, vec![[0., 0.], [30., 0.], [50., 0.]]),
            (Tool::Circle, vec![[5., 5.], [5., 5.]]),
            (Tool::Circle3, vec![[0., 0.], [10., 0.], [20., 0.]]),
            (Tool::Arc3, vec![[0., 0.], [10., 0.], [20., 0.]]),
            (Tool::ArcCenter, vec![[0., 0.], [10., 0.], [20., 0.]]),
            (Tool::CircleTan3, vec![[0., 0.], [10., 0.], [20., 0.]]),
            (Tool::Ellipse, vec![[0., 0.], [10., 0.], [5., 0.]]),
            (Tool::Slot, vec![[0., 0.], [0., 0.], [0., 5.]]),
            (Tool::Polygon, vec![[3., 3.], [3., 3.]]),
        ] {
            let mut sk = SketchData::default();
            let cl: Vec<Snap> = c.iter().map(|q| livre(*q)).collect();
            let m = build_shape(&mut sk, &mut ids(), tool, &cl, &opcoes(false)).unwrap_or_else(|| panic!("{tool:?} não avisou"));
            assert!(crate::i18n::tem_traducao(m), "sem tradução: {m}");
            assert_eq!(sk, SketchData::default(), "{tool:?} deixou ponto solto");
        }
    }

    #[test]
    fn rasgo_e_poligono_respeitam_a_construcao() {
        for (tool, c) in [(Tool::Slot, vec![[0., 0.], [30., 0.], [30., 5.]]), (Tool::Polygon, vec![[0., 0.], [10., 0.]])] {
            let mut sk = SketchData::default();
            let cl: Vec<Snap> = c.iter().map(|q| livre(*q)).collect();
            build_shape(&mut sk, &mut ids(), tool, &cl, &opcoes(true));
            assert!(!sk.curves.is_empty() && sk.curves.iter().all(|c| c.construction), "{tool:?}");
        }
    }

    #[test]
    fn mover_o_que_esta_preso_e_recusado_e_nada_muda() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        // linha de 40 na horizontal, presa por uma ponta: só pode ficar onde está
        let l = linha(&mut sk, &mut al, [0., 0.], [40., 0.]);
        let Some((a, _)) = line_ends(&sk, l) else { panic!() };
        sk.add_constraint(&mut al, Kind::Fixed(a));
        sk.add_constraint(&mut al, Kind::Horizontal(l));
        sk.add_constraint(&mut al, Kind::Length(l, "40".into()));
        let vars = HashMap::new();
        assert!(sk.solve(&vars, &[]).converged);
        let antes = sk.clone();
        let d = [0., 15.];
        let pins = shift_curves(&mut sk, &mut al, &[l], d, false);
        assert_eq!(resolve_movido(&mut sk, &antes, &vars, &pins, d, true), Err(NAO_MOVE));
        assert_eq!(sk, antes);
        // sem a ponta presa ela vai inteira
        sk.constraints.retain(|c| !matches!(c.kind, Kind::Fixed(_)));
        let antes = sk.clone();
        let pins = shift_curves(&mut sk, &mut al, &[l], d, false);
        assert!(resolve_movido(&mut sk, &antes, &vars, &pins, d, true).is_ok());
        assert_eq!(sk.pos(a), [0., 15.]);
        assert!(crate::i18n::tem_traducao(NAO_MOVE));
    }

    #[test]
    fn ponto_sobreposto_so_conta_se_nao_estiver_ligado() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let (a, b) = (sk.add_point(&mut al, 5., 5.), sk.add_point(&mut al, 5., 5.));
        sk.add_point(&mut al, 5., 9.);
        assert_eq!(sobrepostos(&sk), vec![[5., 5.]]);
        sk.add_constraint(&mut al, Kind::Coincident(a, b));
        assert!(sobrepostos(&sk).is_empty());
    }
}
