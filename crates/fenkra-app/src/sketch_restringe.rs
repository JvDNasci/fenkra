// SPDX-License-Identifier: LGPL-2.1-or-later
//! B573: da seleção às restrições.
//!
//! Uma função só decide o que cada restrição faz com o que está selecionado, e a mesma serve ao clique,
//! à barra, ao menu rápido e à prévia. Paralela, Igual e Concêntrica valem para quantos elementos houver:
//! a primeira escolhida manda (o eixo, se estiver junto) e as outras a seguem. O que já existe não se
//! repete, porque restrição em dobro não prende nada e deixa o esboço "Redundante".

use crate::sketch_ui::{is_line, is_round, CKind, Ent};
use fenkra_core::sketch::{Curve, Kind, SketchData};
use fenkra_core::Id;

/// Todas já estão no esboço.
pub const JA_EXISTE: &str = "essa restrição já existe nesses elementos";

/// A mesma relação, com os elementos em qualquer ordem.
fn mesma(a: &Kind, b: &Kind) -> bool {
    if a == b {
        return true;
    }
    match (a, b) {
        (Kind::Coincident(a, b), Kind::Coincident(c, d))
        | (Kind::Parallel(a, b), Kind::Parallel(c, d))
        | (Kind::Colinear(a, b), Kind::Colinear(c, d))
        | (Kind::Perpendicular(a, b), Kind::Perpendicular(c, d))
        | (Kind::Equal(a, b), Kind::Equal(c, d))
        | (Kind::Tangent(a, b), Kind::Tangent(c, d))
        | (Kind::Concentric(a, b), Kind::Concentric(c, d))
        | (Kind::HorizontalPts(a, b), Kind::HorizontalPts(c, d))
        | (Kind::VerticalPts(a, b), Kind::VerticalPts(c, d)) => (a, b) == (d, c),
        (Kind::Symmetric(a, b, l), Kind::Symmetric(c, d, m)) => (a, b, l) == (d, c, m),
        _ => false,
    }
}

/// Acrescenta as que faltam. Se todas já existiam, diz isso.
fn acrescenta(sk: &mut SketchData, al: &mut impl FnMut() -> Id, novas: Vec<Kind>) -> Result<(), &'static str> {
    let mut entrou = false;
    for k in novas {
        if !sk.constraints.iter().any(|c| mesma(&c.kind, &k)) {
            sk.add_constraint(al, k);
            entrou = true;
        }
    }
    if entrou {
        Ok(())
    } else {
        Err(JA_EXISTE)
    }
}

/// A primeira manda nas outras; com um eixo na seleção, é ele. Eixo com eixo não se restringe.
fn em_cadeia(sk: &SketchData, ids: &[Id], k: fn(Id, Id) -> Kind) -> Vec<Kind> {
    let Some(guia) = ids.iter().copied().find(|c| sk.e_eixo(*c)).or(ids.first().copied()) else { return vec![] };
    ids.iter().copied().filter(|c| *c != guia && !sk.e_eixo(*c)).map(|c| k(guia, c)).collect()
}

fn e_elipse(sk: &SketchData, c: Id) -> bool {
    matches!(sk.curve(c).map(|x| &x.geom), Some(Curve::Ellipse { .. }))
}

/// Aplica uma restrição à seleção. Devolve `Err` com a explicação quando a seleção não serve.
pub fn aplicar(sk: &mut SketchData, al: &mut impl FnMut() -> Id, k: CKind, sel: &[Ent]) -> Result<(), &'static str> {
    if k == CKind::Coincident {
        return coincidir(sk, al, sel);
    }
    let novas = quais(sk, k, sel)?;
    acrescenta(sk, al, novas)
}

fn separa(sel: &[Ent]) -> (Vec<Id>, Vec<Id>) {
    let pts = sel.iter().filter_map(|e| if let Ent::Pt(p) = e { Some(*p) } else { None }).collect();
    let cvs = sel.iter().filter_map(|e| if let Ent::Cv(c) = e { Some(*c) } else { None }).collect();
    (pts, cvs)
}

/// Pontos viram um só; ponto e curva, o ponto fica na curva.
fn coincidir(sk: &mut SketchData, al: &mut impl FnMut() -> Id, sel: &[Ent]) -> Result<(), &'static str> {
    const PEDE: &str = "selecione dois pontos, ou um ponto e uma curva";
    let (mut pts, mut cvs) = separa(sel);
    // o ponto isolado é uma curva de um ponto só: vale como o ponto
    cvs.retain(|c| match sk.curve(*c).map(|x| &x.geom) {
        Some(Curve::Point { p }) => {
            if !pts.contains(p) {
                pts.push(*p);
            }
            false
        }
        _ => true,
    });
    match (pts.len(), cvs.len()) {
        (2.., 0) => {
            let fixo = |sk: &SketchData, p: Id| sk.point(p).is_some_and(|x| x.fixed);
            if pts.iter().filter(|p| fixo(sk, **p)).count() > 1 {
                return Err("os dois pontos são fixos e não podem se juntar");
            }
            let fica = pts.iter().copied().find(|p| fixo(sk, *p)).unwrap_or(pts[0]);
            for p in pts.into_iter().filter(|p| *p != fica) {
                // as duas pontas da mesma linha: juntar apagaria a linha
                if sk.curves.iter().any(|c| matches!(c.geom, Curve::Line { a, b } if (a, b) == (p, fica) || (b, a) == (p, fica))) {
                    return Err("são as duas pontas da mesma linha: juntar apagaria a linha");
                }
                sk.juntar(al, p, fica);
            }
            Ok(())
        }
        (1.., 1) => {
            let c = cvs[0];
            let da_curva = sk.curve(c).map(|x| SketchData::curve_points(&x.geom)).unwrap_or_default();
            let novas: Vec<Kind> = pts.iter().filter(|p| !da_curva.contains(p)).map(|p| Kind::PointOnCurve(*p, c)).collect();
            if novas.is_empty() {
                return Err("esse ponto já é da própria curva");
            }
            acrescenta(sk, al, novas)
        }
        _ => Err(PEDE),
    }
}

fn quais(sk: &SketchData, k: CKind, sel: &[Ent]) -> Result<Vec<Kind>, &'static str> {
    let (pts, cvs) = separa(sel);
    let lines: Vec<Id> = cvs.iter().copied().filter(|c| is_line(sk, *c)).collect();
    let rounds: Vec<Id> = cvs.iter().copied().filter(|c| is_round(sk, *c)).collect();
    let elipses: Vec<Id> = cvs.iter().copied().filter(|c| e_elipse(sk, *c)).collect();
    let proprias: Vec<Id> = lines.iter().copied().filter(|l| !sk.e_eixo(*l)).collect();
    match k {
        CKind::Coincident => Err("selecione dois pontos, ou um ponto e uma curva"),
        CKind::Horizontal | CKind::Vertical => {
            // B437: com um eixo junto, a restrição vale para o resto; ponto e eixo, alinhado à origem
            let h = k == CKind::Horizontal;
            let tem_eixo = lines.len() > proprias.len();
            let alinha = |a: Id, b: Id| if h { Kind::HorizontalPts(a, b) } else { Kind::VerticalPts(a, b) };
            if tem_eixo && proprias.is_empty() && pts.len() == 1 {
                if let Some(o) = sk.eixos.map(|e| e.origem).filter(|o| *o != pts[0]) {
                    return Ok(vec![alinha(pts[0], o)]);
                }
            }
            if tem_eixo && proprias.is_empty() && pts.len() < 2 {
                return Err("os eixos já são fixos: selecione também a geometria");
            }
            if !proprias.is_empty() {
                Ok(proprias.into_iter().map(|l| if h { Kind::Horizontal(l) } else { Kind::Vertical(l) }).collect())
            } else if pts.len() >= 2 {
                Ok(pts[1..].iter().map(|p| alinha(pts[0], *p)).collect())
            } else {
                Err("selecione uma linha ou dois pontos")
            }
        }
        CKind::Collinear | CKind::Parallel => {
            if lines.len() < 2 || proprias.is_empty() {
                return Err("selecione duas linhas");
            }
            Ok(em_cadeia(sk, &lines, if k == CKind::Parallel { Kind::Parallel } else { Kind::Colinear }))
        }
        CKind::Perpendicular => {
            if lines.len() != 2 || proprias.is_empty() {
                return Err("selecione duas linhas");
            }
            Ok(vec![Kind::Perpendicular(lines[0], lines[1])])
        }
        CKind::Tangent => {
            let splines: Vec<Id> = cvs.iter().copied().filter(|c| matches!(sk.curve(*c).map(|x| &x.geom), Some(Curve::Spline { .. }))).collect();
            Ok(vec![match (lines.len(), rounds.len(), splines.len(), elipses.len()) {
                (1, 0, 0, 1) => Kind::Tangent(lines[0], elipses[0]),
                (0, 1, 0, 1) => Kind::Tangent(rounds[0], elipses[0]),
                (1, 1, 0, 0) => Kind::Tangent(lines[0], rounds[0]),
                (0, 2, 0, 0) => Kind::Tangent(rounds[0], rounds[1]),
                (1, 0, 1, 0) => Kind::Tangent(splines[0], lines[0]),
                (0, 1, 1, 0) => Kind::Tangent(splines[0], rounds[0]),
                (0, 0, 2, 0) if sk.spline_contact(splines[1], splines[0]).is_some() => Kind::Tangent(splines[0], splines[1]),
                (0, 0, 2, 0) => return Err("duas splines só ficam tangentes num ponto comum"),
                (0, .., 1..) => return Err("a elipse só fica tangente a uma linha, círculo ou arco"),
                _ => return Err("selecione linha + círculo/arco, dois círculos, ou spline + outra curva"),
            }])
        }
        CKind::Equal => {
            if lines.iter().any(|l| sk.e_eixo(*l)) {
                return Err("o eixo não tem comprimento");
            }
            match (lines.len(), rounds.len()) {
                (2.., 0) => Ok(em_cadeia(sk, &lines, Kind::Equal)),
                (0, 2..) => Ok(em_cadeia(sk, &rounds, Kind::Equal)),
                _ => Err("selecione duas linhas ou dois círculos/arcos"),
            }
        }
        CKind::Concentric => {
            let com_centro: Vec<Id> = cvs.iter().copied().filter(|c| is_round(sk, *c) || e_elipse(sk, *c)).collect();
            if com_centro.len() < 2 {
                return Err("selecione dois círculos/arcos");
            }
            // o mesmo ponto no centro dos dois já os faz concêntricos
            let centro = |c: Id| match sk.curve(c).map(|x| &x.geom) {
                Some(Curve::Circle { c, .. } | Curve::Arc { c, .. } | Curve::Ellipse { c, .. }) => Some(*c),
                _ => None,
            };
            Ok(em_cadeia(sk, &com_centro, Kind::Concentric).into_iter().filter(|k| !matches!(k, Kind::Concentric(a, b) if centro(*a) == centro(*b))).collect())
        }
        CKind::Midpoint => {
            if pts.len() != 1 || lines.len() != 1 {
                return Err("selecione um ponto e uma linha");
            }
            if sk.curve(lines[0]).is_some_and(|c| SketchData::curve_points(&c.geom).contains(&pts[0])) {
                return Err("a ponta da linha não pode ser o meio dela");
            }
            Ok(vec![Kind::Midpoint(pts[0], lines[0])])
        }
        CKind::Fixed => {
            // fixar uma curva é fixar os pontos dela; o que já é fixo fica como está
            let mut alvo = pts;
            for c in cvs.iter().filter(|c| !sk.e_eixo(**c)) {
                alvo.extend(sk.curve(*c).map(|x| SketchData::curve_points(&x.geom)).unwrap_or_default());
            }
            alvo.sort();
            alvo.dedup();
            if alvo.is_empty() {
                return Err("selecione pontos ou curvas para fixar");
            }
            Ok(alvo.into_iter().filter(|p| !sk.point(*p).is_some_and(|x| x.fixed)).map(Kind::Fixed).collect())
        }
        CKind::Symmetric => {
            if pts.len() != 2 || lines.len() != 1 {
                return Err("selecione dois pontos e uma linha");
            }
            Ok(vec![Kind::Symmetric(pts[0], pts[1], lines[0])])
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::collections::HashMap;

    fn ids() -> impl FnMut() -> Id {
        let mut n = 1000u64;
        move || {
            n += 1;
            Id(n)
        }
    }

    fn linha(sk: &mut SketchData, al: &mut impl FnMut() -> Id, a: [f64; 2], b: [f64; 2]) -> Id {
        let (p, q) = (sk.add_point(al, a[0], a[1]), sk.add_point(al, b[0], b[1]));
        sk.add_curve(al, Curve::Line { a: p, b: q }, false)
    }

    fn comprimento(sk: &SketchData, l: Id) -> f64 {
        sk.measure(&Kind::Length(l, String::new())).unwrap()
    }

    #[test]
    fn igual_e_paralela_valem_para_varias_linhas() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let l = [([0., 0.], [40., 0.]), ([0., 10.], [30., 12.]), ([0., 20.], [20., 25.])].map(|(a, b)| linha(&mut sk, &mut al, a, b));
        sk.add_constraint(&mut al, Kind::Length(l[0], "40".into()));
        let sel = l.map(Ent::Cv);
        aplicar(&mut sk, &mut al, CKind::Equal, &sel).unwrap();
        aplicar(&mut sk, &mut al, CKind::Parallel, &sel).unwrap();
        // 12 coordenadas − 1 cota − 2 igualdades − 2 paralelas = 7
        let r = sk.solve(&HashMap::new(), &[]);
        assert!(r.converged && r.redundant == 0 && r.dof == 7, "{r:?}");
        for x in l {
            assert!((comprimento(&sk, x) - 40.).abs() < 1e-6);
        }
        // de novo, nada a acrescentar: a resposta diz isso e o esboço não ganha restrição em dobro
        let n = sk.constraints.len();
        assert_eq!(aplicar(&mut sk, &mut al, CKind::Equal, &[sel[1], sel[0]]), Err(JA_EXISTE));
        assert_eq!(sk.constraints.len(), n);
    }

    #[test]
    fn o_eixo_manda_na_paralela() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        sk.garantir_eixos(&mut al);
        let e = sk.eixos.unwrap();
        let l = linha(&mut sk, &mut al, [5., 5.], [40., 9.]);
        aplicar(&mut sk, &mut al, CKind::Parallel, &[Ent::Cv(l), Ent::Cv(e.h)]).unwrap();
        assert!(sk.constraints.iter().any(|c| c.kind == Kind::Parallel(e.h, l)));
        assert!(aplicar(&mut sk, &mut al, CKind::Parallel, &[Ent::Cv(e.v), Ent::Cv(e.h)]).is_err(), "eixo com eixo não muda nada");
    }

    #[test]
    fn coincidente_junta_varios_e_recusa_as_pontas_da_mesma_linha() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let p = [[0., 0.], [1., 0.], [0., 1.], [30., 0.]].map(|q| sk.add_point(&mut al, q[0], q[1]));
        let l = sk.add_curve(&mut al, Curve::Line { a: p[0], b: p[3] }, false);
        assert!(aplicar(&mut sk, &mut al, CKind::Coincident, &[Ent::Pt(p[0]), Ent::Pt(p[3])]).is_err());
        assert!(sk.curve(l).is_some(), "a linha continua lá");
        assert!(aplicar(&mut sk, &mut al, CKind::Coincident, &[Ent::Pt(p[0]), Ent::Cv(l)]).is_err(), "a ponta já é da linha");
        aplicar(&mut sk, &mut al, CKind::Coincident, &[Ent::Pt(p[0]), Ent::Pt(p[1]), Ent::Pt(p[2])]).unwrap();
        assert_eq!(sk.points.len(), 2);
    }

    #[test]
    fn fixar_uma_curva_fixa_os_pontos_dela() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let l = linha(&mut sk, &mut al, [0., 0.], [40., 0.]);
        aplicar(&mut sk, &mut al, CKind::Fixed, &[Ent::Cv(l)]).unwrap();
        assert_eq!(sk.solve(&HashMap::new(), &[]).dof, 0);
    }

    #[test]
    fn ponto_na_spline_vira_restricao_de_verdade() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let nos = [[0., 0.], [10., 10.], [20., 0.]].map(|q| sk.add_point(&mut al, q[0], q[1]));
        let s = sk.add_curve(&mut al, Curve::Spline { pts: nos.to_vec() }, false);
        let p = sk.add_point(&mut al, 5., 9.);
        aplicar(&mut sk, &mut al, CKind::Coincident, &[Ent::Pt(p), Ent::Cv(s)]).unwrap();
        assert!(sk.solve(&HashMap::new(), &nos).converged);
        // cordas iguais: a curva é y = 10 − (x − 10)²/10
        let q = sk.pos(p);
        assert!((q[1] - (10. - (q[0] - 10.).powi(2) / 10.)).abs() < 1e-6, "{q:?}");
    }

    #[test]
    fn circulo_fica_tangente_a_elipse() {
        let (mut sk, mut al) = (SketchData::default(), ids());
        let e = sk.add_elipse(&mut al, [0., 0.], [20., 0.], 10., false);
        let c = sk.add_point(&mut al, 27., 0.);
        let k = sk.add_curve(&mut al, Curve::Circle { c, r: 5. }, false);
        aplicar(&mut sk, &mut al, CKind::Tangent, &[Ent::Cv(e.curva), Ent::Cv(k)]).unwrap();
        assert!(sk.constraints.iter().any(|x| x.kind == Kind::Tangent(k, e.curva)));
        assert!(sk.solve(&HashMap::new(), &[]).converged);
        // duas elipses continuam sem conta
        let f = sk.add_elipse(&mut al, [60., 0.], [70., 0.], 5., false);
        assert!(aplicar(&mut sk, &mut al, CKind::Tangent, &[Ent::Cv(e.curva), Ent::Cv(f.curva)]).is_err());
    }

    #[test]
    fn mensagens_tem_traducao() {
        use crate::i18n::tem_traducao;
        for t in [
            JA_EXISTE,
            "os dois pontos são fixos e não podem se juntar",
            "são as duas pontas da mesma linha: juntar apagaria a linha",
            "esse ponto já é da própria curva",
            "a ponta da linha não pode ser o meio dela",
            "a elipse só fica tangente a uma linha, círculo ou arco",
            "selecione pontos ou curvas para fixar",
        ] {
            assert!(tem_traducao(t), "sem tradução: {t}");
        }
    }
}
