// SPDX-License-Identifier: LGPL-2.1-or-later
//! B573: onde a ferramenta Dividir corta a curva sob o cursor, e a prévia dos pedaços.
//!
//! A divisão em si é de `fenkra_core::sketch_divide`. Aqui se escolhe o ponto do corte, nesta ordem: o
//! ponto que já está preso à curva (vira a ponta comum), o cruzamento com outra curva (o corte segue
//! ela), o meio da linha ou do arco e, longe de tudo, o lugar do cursor.

use crate::sketch_relimita::{cortes, traco, Traco};
use fenkra_core::sketch::Kind;
use fenkra_core::sketch_divide::{Corte, Preso, NA_PONTA};
use fenkra_core::{Id, SketchData};

type P = [f64; 2];

pub const OUTRA: &str = "falta o segundo corte: clique na mesma curva";
pub const SAIRAM: &str = "restrição(ões) do comprimento da linha inteira deixaram de valer e saíram";

fn dist(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// O corte de `curva` perto de `cursor`. `tol`, no plano: a que distância um lugar notável atrai.
pub fn corte(sk: &SketchData, curva: Id, cursor: P, tol: f64) -> Result<Corte, &'static str> {
    sk.pode_dividir(curva)?;
    let t = traco(sk, curva).ok_or(NA_PONTA)?;
    if let Some(k) = sk.no_da_spline(curva, cursor) {
        let Some(fenkra_core::sketch::Curve::Spline { pts }) = sk.curve(curva).map(|c| &c.geom) else { return Err(NA_PONTA) };
        return Ok(Corte { p: sk.pos(pts[k]), preso: Preso::Livre });
    }
    let perto = |v: Vec<Corte>| v.into_iter().map(|k| (dist(k.p, cursor), k)).filter(|x| x.0 < tol).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1);
    let presos = sk
        .constraints
        .iter()
        .filter_map(|k| match k.kind {
            Kind::PointOnCurve(q, c) | Kind::Midpoint(q, c) if c == curva && !sk.e_ponto_de_copia(q) => Some(Corte { p: sk.pos(q), preso: Preso::Ponto(q) }),
            _ => None,
        })
        // o ponto preso à reta pode estar fora do trecho
        .filter(|k| t.fechado() || dist(k.p, t.em(0.)) > 1e-6 && dist(k.p, t.em(1.)) > 1e-6 && (0. ..=1.).contains(&t.param(k.p)))
        .collect();
    if let Some(k) = perto(presos).or_else(|| perto(cortes(sk, curva).into_iter().map(|c| Corte { p: c.p, preso: Preso::Curva(c.por) }).collect())) {
        return Ok(k);
    }
    if matches!(t, Traco::Reta { .. } | Traco::Arco { .. }) && !t.fechado() && dist(t.em(0.5), cursor) < tol {
        return Ok(Corte { p: t.em(0.5), preso: Preso::Livre });
    }
    let p = t.em(t.param(cursor).clamp(0., 1.));
    if !t.fechado() && dist(p, t.em(0.)).min(dist(p, t.em(1.))) < tol {
        return Err(NA_PONTA);
    }
    Ok(Corte { p, preso: Preso::Livre })
}

/// Os dois pedaços que os cortes deixam, para a prévia. Curva fechada com um corte só ainda não tem
/// pedaços.
pub fn pedacos(sk: &SketchData, curva: Id, cortes: &[Corte]) -> Vec<Vec<P>> {
    let Some(t) = traco(sk, curva) else { return vec![] };
    match cortes {
        [k] if !t.fechado() => {
            let u = t.param(k.p).clamp(0., 1.);
            vec![t.trecho(0., u), t.trecho(u, 1.)]
        }
        [a, b] => {
            let (u, w) = (t.param(a.p), t.param(b.p));
            vec![t.trecho(u, w), t.trecho(w, u)]
        }
        _ => vec![],
    }
}

/// Textos que a ferramenta mostra, para o teste de tradução.
#[cfg(test)]
pub const TEXTOS_USADOS: &[&str] = {
    use fenkra_core::sketch_divide as d;
    &[OUTRA, SAIRAM, d::EIXO, d::DE_FORA, d::EIXO_DA_ELIPSE, d::NA_PONTA, d::SO_PONTAS, d::SEM_TRECHO, d::DOIS_CORTES]
};

#[cfg(test)]
mod testes {
    use super::*;
    use fenkra_core::sketch::Curve;

    fn ids() -> impl FnMut() -> Id {
        let mut n = 100;
        move || {
            n += 1;
            Id(n)
        }
    }
    fn linha(s: &mut SketchData, al: &mut impl FnMut() -> Id, a: P, b: P) -> (Id, Id) {
        let (p, q) = (s.add_point(al, a[0], a[1]), s.add_point(al, b[0], b[1]));
        (s.add_curve(al, Curve::Line { a: p, b: q }, false), p)
    }

    /// Linha de 0 a 100: montante preso em x = 30, outra linha cruzando em x = 70 e o meio em 50.
    #[test]
    fn corte_procura_o_lugar_notavel() {
        let (mut s, mut al) = (SketchData::default(), ids());
        let (l, _) = linha(&mut s, &mut al, [0., 0.], [100., 0.]);
        let (_, q) = linha(&mut s, &mut al, [30., 0.], [30., 40.]);
        s.add_constraint(&mut al, Kind::PointOnCurve(q, l));
        let (x, _) = linha(&mut s, &mut al, [70., -10.], [70., 10.]);
        let em = |u: f64| corte(&s, l, [u, 0.5], 2.);
        assert_eq!(em(31.), Ok(Corte { p: [30., 0.], preso: Preso::Ponto(q) }));
        let c = em(69.).unwrap();
        assert!(c.preso == Preso::Curva(x) && dist(c.p, [70., 0.]) < 1e-9);
        assert_eq!(em(51.), Ok(Corte { p: [50., 0.], preso: Preso::Livre }));
        let c = em(20.).unwrap();
        assert!(c.preso == Preso::Livre && dist(c.p, [20., 0.]) < 1e-9);
        assert_eq!(em(1.), Err(NA_PONTA));
        let v = pedacos(&s, l, &[c]);
        assert!(v.len() == 2 && dist(v[0][1], [20., 0.]) < 1e-9 && dist(v[1][1], [100., 0.]) < 1e-9);
    }

    /// Dividir não muda o sólido: chapa de 80 × 40 × 10 com um furo de raio 5, com a borda e o furo
    /// divididos. Volume 32000 − 250π.
    #[test]
    fn extrusao_do_perfil_dividido_e_a_mesma() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (mut s, mut al) = (SketchData::default(), ids());
        let (_, l) = s.add_rect(&mut al, [0., 0.], [80., 40.], false);
        let c = s.add_point(&mut al, 40., 20.);
        let furo = s.add_curve(&mut al, Curve::Circle { c, r: 5. }, false);
        let livre = |p: P| Corte { p, preso: Preso::Livre };
        s.dividir(&mut al, l[0], &[livre([30., 0.])]).unwrap();
        s.dividir(&mut al, furo, &[livre([45., 20.]), livre([35., 20.])]).unwrap();
        let (ok, v, d) = crate::sketch_canto::tests::extruda(s, 10.);
        assert!(ok && (v - (32000. - 250. * std::f64::consts::PI)).abs() < 1e-3, "{v}");
        assert!((d[0] - 80.).abs() < 1e-3 && (d[1] - 40.).abs() < 1e-3 && (d[2] - 10.).abs() < 1e-3, "{d:?}");
    }

    #[test]
    fn textos_traduzidos() {
        for x in TEXTOS_USADOS {
            assert!(crate::i18n::tem_traducao(x), "{x}");
        }
    }
}
