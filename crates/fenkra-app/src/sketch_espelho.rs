// SPDX-License-Identifier: LGPL-2.1-or-later
//! Espelhar no esboço (B573).
//!
//! A cópia não guarda conta própria: cada ponto dela é preso ao original por simetria, e a forma sai dos
//! pontos. O que muda em relação a copiar ponto a ponto:
//!
//! - ponto em cima do eixo é o seu próprio espelho. Duplicado, deixava duas pontas no mesmo lugar e a
//!   metade espelhada solta da original; agora as duas metades usam o mesmo ponto, preso ao eixo;
//! - par de pontos que já é simétrico na seleção serve de espelho um do outro, e curva que cai em cima
//!   de uma já selecionada (o círculo centrado no eixo, a linha que o cruza no meio) não se repete;
//! - o raio do círculo não está nos pontos: a cópia fica igual ao original por restrição;
//! - as alças da spline são espelhadas junto.

use crate::sketch_ui::line_ends;
use fenkra_core::sketch::{Curve, Kind, SketchData};
use fenkra_core::Id;
use std::collections::HashMap;

type P = [f64; 2];

pub const SEM_TAMANHO: &str = "a linha de espelho não tem comprimento";
pub const JA_SIMETRICA: &str = "a seleção já é simétrica a essa linha: não há o que espelhar";
pub const SO_DE_FORA: &str = "elipse trazida de fora não se espelha: espelhe a origem dela no 3D";

/// O que o espelho fez.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Feito {
    /// curvas novas
    pub novas: Vec<Id>,
    /// elipses de fora que ficaram sem cópia
    pub sem_copia: usize,
}

/// Reflexão na reta que passa por `a` com direção unitária `u`.
#[derive(Clone, Copy)]
struct Reta {
    a: P,
    u: P,
}

impl Reta {
    fn vetor(&self, v: P) -> P {
        let k = 2. * (v[0] * self.u[0] + v[1] * self.u[1]);
        [k * self.u[0] - v[0], k * self.u[1] - v[1]]
    }
    fn ponto(&self, p: P) -> P {
        let r = self.vetor([p[0] - self.a[0], p[1] - self.a[1]]);
        [self.a[0] + r[0], self.a[1] + r[1]]
    }
    fn distancia(&self, p: P) -> f64 {
        ((p[0] - self.a[0]) * self.u[1] - (p[1] - self.a[1]) * self.u[0]).abs()
    }
}

/// A mesma curva: mesma forma sobre os mesmos pontos, em qualquer sentido.
fn mesma_forma(a: &Curve, b: &Curve) -> bool {
    match (a, b) {
        (Curve::Line { a, b }, Curve::Line { a: c, b: d }) => (a, b) == (c, d) || (a, b) == (d, c),
        (Curve::Circle { c, r }, Curve::Circle { c: d, r: s }) => c == d && (r - s).abs() < 1e-6 * (1. + r),
        (Curve::Arc { c, s, e }, Curve::Arc { c: d, s: t, e: f }) => (c, s, e) == (d, t, f),
        (Curve::Point { p }, Curve::Point { p: q }) => p == q,
        // a inteira se decide pelos eixos: concêntricas têm os mesmos pontos
        (Curve::Ellipse { c, s, e, .. }, Curve::Ellipse { c: d, s: t, e: f, .. }) => s != c && (c, s, e) == (d, t, f),
        (Curve::Spline { pts: p }, Curve::Spline { pts: q }) => p == q || p.iter().eq(q.iter().rev()),
        _ => false,
    }
}

/// Acrescenta a relação só se ela prende alguma coisa: a que já sai das outras deixaria o esboço
/// redundante, e a que as contraria o deixaria sem solução.
fn acrescenta_se_ajuda(sk: &mut SketchData, al: &mut impl FnMut() -> Id, vars: &HashMap<String, f64>, k: Kind) {
    let antes = sk.clone().solve(vars, &[]);
    let id = sk.add_constraint(al, k);
    let depois = sk.clone().solve(vars, &[]);
    if depois.redundant > antes.redundant || (antes.converged && !depois.converged) {
        sk.constraints.retain(|c| c.id != id);
    }
}

/// Espelha as curvas na linha `eixo`. Sem `vars` só a geometria nasce, sem restrição: é o que a prévia
/// precisa a cada movimento do mouse.
pub fn espelhar(sk: &mut SketchData, al: &mut impl FnMut() -> Id, curvas: &[Id], eixo: Id, vars: Option<&HashMap<String, f64>>) -> Result<Feito, &'static str> {
    let (la, lb) = line_ends(sk, eixo).ok_or(SEM_TAMANHO)?;
    let (pa, pb) = (sk.pos(la), sk.pos(lb));
    let d = [pb[0] - pa[0], pb[1] - pa[1]];
    let l = d[0].hypot(d[1]);
    if l < 1e-9 {
        return Err(SEM_TAMANHO);
    }
    let reta = Reta { a: pa, u: [d[0] / l, d[1] / l] };
    let curvas: Vec<Id> = sk.com_eixos_da_elipse(curvas).into_iter().filter(|c| *c != eixo && !sk.e_eixo(*c)).collect();
    let de_fora = |sk: &SketchData, c: Id| matches!(sk.curve(c).map(|x| &x.geom), Some(Curve::Ellipse { .. })) && !sk.e_elipse_propria(c);
    let sem_copia = curvas.iter().filter(|c| de_fora(sk, **c)).count();
    let curvas: Vec<Id> = curvas.into_iter().filter(|c| !de_fora(sk, *c)).collect();
    if curvas.is_empty() {
        return Err(if sem_copia > 0 { SO_DE_FORA } else { JA_SIMETRICA });
    }
    let mut pontos: Vec<Id> = curvas.iter().filter_map(|c| sk.curve(*c)).flat_map(|c| SketchData::curve_points(&c.geom)).collect();
    pontos.sort();
    pontos.dedup();
    let tamanho = pontos.iter().map(|p| sk.pos(*p)).fold(1f64, |m, q| m.max(q[0].abs()).max(q[1].abs()));
    let tol = 1e-6 * tamanho;

    // para onde vai cada ponto: ele mesmo (no eixo), o par já desenhado, ou um novo
    let mut mapa: HashMap<Id, Id> = HashMap::new();
    let (mut no_eixo, mut pares) = (vec![], vec![]);
    for p in &pontos {
        if mapa.contains_key(p) {
            continue;
        }
        let q = sk.pos(*p);
        if reta.distancia(q) < tol {
            mapa.insert(*p, *p);
            no_eixo.push(*p);
            continue;
        }
        let r = reta.ponto(q);
        let par = pontos.iter().copied().find(|x| {
            let w = sk.pos(*x);
            !mapa.contains_key(x) && (w[0] - r[0]).hypot(w[1] - r[1]) < tol
        });
        if let Some(x) = par {
            mapa.insert(*p, x);
            mapa.insert(x, *p);
            pares.push((*p, x));
        }
    }
    let novos: Vec<Id> = pontos.iter().copied().filter(|p| !mapa.contains_key(p)).collect();

    // a imagem de cada curva, com os pontos novos ainda por criar: `None` é ponto que não existe
    let ja_existe = |sk: &SketchData, c: Id| {
        let Some(x) = sk.curve(c) else { return true };
        if !SketchData::curve_points(&x.geom).iter().all(|p| mapa.contains_key(p)) {
            return false;
        }
        let img = imagem(&x.geom, &mapa);
        curvas.iter().filter_map(|k| sk.curve(*k)).any(|k| mesma_forma(&img, &k.geom))
    };
    let mut repetidas: Vec<Id> = curvas.iter().copied().filter(|c| ja_existe(sk, *c)).collect();
    // a elipse própria sai dos eixos: se os dois se repetem, ela também
    for e in sk.elipses.iter().filter(|e| curvas.contains(&e.curva)) {
        let eixos = [e.maior, e.menor].iter().filter(|x| repetidas.contains(x)).count();
        let aparada = matches!(sk.curve(e.curva).map(|x| &x.geom), Some(Curve::Ellipse { c, s, .. }) if s != c);
        if eixos == 2 && (!aparada || repetidas.contains(&e.curva)) {
            if !aparada {
                repetidas.push(e.curva);
            }
        } else {
            repetidas.retain(|x| *x != e.maior && *x != e.menor);
        }
    }
    let fazer: Vec<Id> = curvas.into_iter().filter(|c| !repetidas.contains(c)).collect();
    if fazer.is_empty() {
        return Err(if sem_copia > 0 { SO_DE_FORA } else { JA_SIMETRICA });
    }

    for p in &novos {
        let r = reta.ponto(sk.pos(*p));
        let q = sk.add_point(al, r[0], r[1]);
        mapa.insert(*p, q);
    }
    let mut copias: HashMap<Id, Id> = HashMap::new();
    let mut novas = vec![];
    for c in &fazer {
        let Some(x) = sk.curve(*c).cloned() else { continue };
        let n = sk.add_curve(al, imagem(&x.geom, &mapa), x.construction);
        copias.insert(*c, n);
        novas.push(n);
    }
    sk.copiar_elipses(&copias);
    sk.escreve_elipses();
    copia_alcas(sk, &mapa, &copias, |v| reta.vetor(v));

    let Some(vars) = vars else { return Ok(Feito { novas, sem_copia }) };
    for p in &novos {
        sk.add_constraint(al, Kind::Symmetric(*p, mapa[p], eixo));
    }
    // o raio não está nos pontos
    for (o, n) in &copias {
        if matches!(sk.curve(*o).map(|x| &x.geom), Some(Curve::Circle { .. })) {
            sk.add_constraint(al, Kind::Equal(*o, *n));
        }
    }
    // a tangência da spline num ponto comum não vira equação: ela só manda na alça, e a cópia a segue
    let tangentes: Vec<Kind> = sk
        .constraints
        .iter()
        .filter_map(|k| match k.kind {
            Kind::Tangent(a, b) => {
                let spline = |c: Id| matches!(sk.curve(c).map(|x| &x.geom), Some(Curve::Spline { .. }));
                let (s, o) = if spline(a) { (a, b) } else { (b, a) };
                (spline(s) && sk.spline_contact(s, o).is_some()).then_some(())?;
                let (ns, no) = (*copias.get(&s)?, *copias.get(&o)?);
                sk.spline_contact(ns, no).is_some().then_some(Kind::Tangent(ns, no))
            }
            _ => None,
        })
        .collect();
    for k in tangentes {
        sk.add_constraint(al, k);
    }
    // o que já estava desenhado só ganha a relação que faltar
    let fixo = |sk: &SketchData, p: Id| sk.point(p).is_some_and(|x| x.fixed);
    for p in no_eixo {
        if !fixo(sk, p) && !sk.ponta_na_linha(p, eixo) {
            acrescenta_se_ajuda(sk, al, vars, Kind::PointOnCurve(p, eixo));
        }
    }
    for (p, q) in pares {
        if !(fixo(sk, p) && fixo(sk, q)) {
            acrescenta_se_ajuda(sk, al, vars, Kind::Symmetric(p, q, eixo));
        }
    }
    Ok(Feito { novas, sem_copia })
}

/// A curva com os pontos trocados pelos espelhos. O arco é anti-horário e o espelho inverte o sentido:
/// começo e fim trocam de papel.
fn imagem(g: &Curve, mapa: &HashMap<Id, Id>) -> Curve {
    let m = |x: Id| mapa.get(&x).copied().unwrap_or(x);
    match g {
        Curve::Line { a, b } => Curve::Line { a: m(*a), b: m(*b) },
        Curve::Circle { c, r } => Curve::Circle { c: m(*c), r: *r },
        Curve::Arc { c, s, e } => Curve::Arc { c: m(*c), s: m(*e), e: m(*s) },
        Curve::Point { p } => Curve::Point { p: m(*p) },
        Curve::Spline { pts } => Curve::Spline { pts: pts.iter().map(|x| m(*x)).collect() },
        // a forma da elipse própria sai dos eixos dela, que também foram espelhados
        Curve::Ellipse { c, s, e, major, minor, t0, t1 } => Curve::Ellipse { c: m(*c), s: m(*e), e: m(*s), major: *major, minor: *minor, t0: *t0, t1: *t1 },
    }
}

/// Leva as alças das splines para as cópias, com o vetor passado por `f`.
pub(crate) fn copia_alcas(sk: &mut SketchData, pontos: &HashMap<Id, Id>, curvas: &HashMap<Id, Id>, f: impl Fn(P) -> P) {
    let novas: Vec<(Id, Id, P)> = sk.spline_tan.iter().filter_map(|t| Some((*curvas.get(&t.curve)?, *pontos.get(&t.point)?, f(t.dir)))).collect();
    for (c, p, d) in novas {
        sk.set_spline_tangent(c, p, Some(d));
    }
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

    /// Linha de espelho vertical em x = 0, com as pontas fixas.
    fn com_eixo(al: &mut impl FnMut() -> Id) -> (SketchData, Id) {
        let mut sk = SketchData::default();
        let (a, b) = (sk.add_point(al, 0., -50.), sk.add_point(al, 0., 50.));
        for p in [a, b] {
            sk.point_mut(p).unwrap().fixed = true;
        }
        let l = sk.add_curve(al, Curve::Line { a, b }, true);
        (sk, l)
    }

    fn vars() -> HashMap<String, f64> {
        HashMap::new()
    }

    /// Meia placa aberta sobre o eixo: (0, 0), (30, 0), (30, 20), (0, 20). Espelhada, fecha 60 × 20.
    #[test]
    fn meia_placa_espelhada_fecha_o_contorno() {
        let mut al = ids();
        let (mut sk, eixo) = com_eixo(&mut al);
        let p = [[0., 0.], [30., 0.], [30., 20.], [0., 20.]].map(|q| sk.add_point(&mut al, q[0], q[1]));
        let l: Vec<Id> = (0..3).map(|i| sk.add_curve(&mut al, Curve::Line { a: p[i], b: p[i + 1] }, false)).collect();
        let r = espelhar(&mut sk, &mut al, &l, eixo, Some(&vars())).unwrap();
        assert_eq!(r.novas.len(), 3);
        // só os dois cantos de fora têm cópia: 2 do eixo + 4 + 2
        assert_eq!(sk.points.len(), 8, "o ponto sobre o eixo é o mesmo nas duas metades");
        assert_eq!(sk.pontas_soltas(), Default::default());
        let rep = sk.solve(&vars(), &[]);
        // dois pontos presos ao eixo (1 grau cada) e dois cantos livres (2 cada)
        assert!(rep.converged && rep.redundant == 0 && rep.dof == 6, "{rep:?}");
        // mexer num lado mexe no outro
        sk.point_mut(p[1]).unwrap().x = 40.;
        assert!(sk.solve(&vars(), &[p[1]]).converged);
        let min = sk.points.iter().map(|q| q.x).fold(f64::MAX, f64::min);
        assert!((min + 40.).abs() < 1e-6, "{min}");
    }

    #[test]
    fn meia_placa_espelhada_vira_solido() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let mut al = ids();
        let (mut sk, eixo) = com_eixo(&mut al);
        let p = [[0., 0.], [30., 0.], [30., 20.], [0., 20.]].map(|q| sk.add_point(&mut al, q[0], q[1]));
        let l: Vec<Id> = (0..3).map(|i| sk.add_curve(&mut al, Curve::Line { a: p[i], b: p[i + 1] }, false)).collect();
        espelhar(&mut sk, &mut al, &l, eixo, Some(&vars())).unwrap();
        // 60 × 20 × 10 = 12000 mm³
        let (ok, volume, caixa) = crate::sketch_canto::tests::extruda(sk, 10.);
        assert!(ok && (volume - 12000.).abs() < 1e-3, "{volume}");
        assert!((caixa[0] - 60.).abs() < 1e-3 && (caixa[1] - 20.).abs() < 1e-3, "{caixa:?}");
    }

    #[test]
    fn circulo_espelhado_segue_o_raio() {
        let mut al = ids();
        let (mut sk, eixo) = com_eixo(&mut al);
        let c = sk.add_point(&mut al, 20., 0.);
        let k = sk.add_curve(&mut al, Curve::Circle { c, r: 5. }, false);
        let d = sk.add_constraint(&mut al, Kind::Diameter(k, "10".into()));
        let r = espelhar(&mut sk, &mut al, &[k], eixo, Some(&vars())).unwrap();
        *sk.constraints.iter_mut().find(|x| x.id == d).unwrap().kind.value_mut().unwrap() = "16".into();
        let rep = sk.solve(&vars(), &[]);
        assert!(rep.converged && rep.redundant == 0, "{rep:?}");
        assert!((sk.radius_of(r.novas[0]).unwrap() - 8.).abs() < 1e-6);
    }

    #[test]
    fn o_que_ja_e_simetrico_nao_se_repete() {
        let mut al = ids();
        let (mut sk, eixo) = com_eixo(&mut al);
        let c = sk.add_point(&mut al, 0., 10.);
        let k = sk.add_curve(&mut al, Curve::Circle { c, r: 5. }, false);
        let (a, b) = (sk.add_point(&mut al, -20., 0.), sk.add_point(&mut al, 20., 0.));
        let base = sk.add_curve(&mut al, Curve::Line { a, b }, false);
        let antes = sk.clone();
        assert_eq!(espelhar(&mut sk, &mut al, &[k, base], eixo, Some(&vars())), Err(JA_SIMETRICA));
        assert_eq!(sk, antes, "nada mudou");
        // com um lado inclinado junto, só ele ganha cópia, saindo da outra ponta da base
        let t = sk.add_point(&mut al, 10., 30.);
        let lado = sk.add_curve(&mut al, Curve::Line { a: b, b: t }, false);
        let r = espelhar(&mut sk, &mut al, &[k, base, lado], eixo, Some(&vars())).unwrap();
        assert_eq!(r.novas.len(), 1);
        assert!(matches!(sk.curve(r.novas[0]).unwrap().geom, Curve::Line { a: x, .. } if x == a));
        let rep = sk.solve(&vars(), &[]);
        assert!(rep.converged && rep.redundant == 0, "{rep:?}");
    }

    #[test]
    fn arco_e_alca_da_spline_saem_espelhados() {
        let mut al = ids();
        let (mut sk, eixo) = com_eixo(&mut al);
        let [c, s, e] = [[10., 0.], [15., 0.], [10., 5.]].map(|q| sk.add_point(&mut al, q[0], q[1]));
        let arco = sk.add_curve(&mut al, Curve::Arc { c, s, e }, false);
        let nos = [[20., 0.], [30., 10.], [40., 0.]].map(|q| sk.add_point(&mut al, q[0], q[1]));
        let sp = sk.add_curve(&mut al, Curve::Spline { pts: nos.to_vec() }, false);
        sk.set_spline_tangent(sp, nos[0], Some([3., 7.]));
        let r = espelhar(&mut sk, &mut al, &[arco, sp], eixo, Some(&vars())).unwrap();
        // no espelho vertical a componente x troca de sinal
        assert_eq!(sk.own_tangents(r.novas[1])[0], Some([-3., 7.]));
        assert!((sk.radius_of(r.novas[0]).unwrap() - 5.).abs() < 1e-9);
        let rep = sk.solve(&vars(), &[]);
        assert!(rep.converged && rep.redundant == 0, "{rep:?}");
    }

    #[test]
    fn mensagens_tem_traducao() {
        for t in [SEM_TAMANHO, JA_SIMETRICA, SO_DE_FORA] {
            assert!(crate::i18n::tem_traducao(t), "sem tradução: {t}");
        }
    }
}
