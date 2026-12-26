// SPDX-License-Identifier: LGPL-2.1-or-later
//! Padrão ao longo de curva: cada cópia anda pela curva a distância pedida e, se a pessoa quiser, gira
//! junto com ela.
//!
//! Como funciona no kernel: a curva exata dá o ponto e a tangente a cada comprimento percorrido. O original
//! fica onde está e vale como preso ao começo da curva; a cópia é ele levado pelo mesmo movimento que leva o
//! começo da curva até o ponto dela. Com a orientação que segue a curva, o giro é a soma dos pequenos giros
//! que levam cada tangente à seguinte (transporte paralelo): numa curva plana isso é girar no plano dela, e
//! numa curva torcida a cópia não ganha rotação própria em volta da tangente.

use crate::geo3d::{self, Curve3, V3};
use fenkra_core::{CurveRef, Document, Feature, FeatureKind, Id, PatternKind};
use fenkra_kernel::{Shape, Xform};

/// Passos intermediários entre duas cópias para somar o giro.
const PASSOS: usize = 16;

/// Limite de cópias: acima disso é número digitado errado.
const MAXIMO: usize = 2000;

/// Distância de cada cópia ao começo da curva (a original primeiro, em zero).
pub(crate) fn distancias(comp: f64, fechada: bool, n: usize, passo: Option<f64>) -> Result<Vec<f64>, String> {
    if n > MAXIMO {
        return Err(format!("{n} cópias é demais: use até {MAXIMO}"));
    }
    if n < 2 {
        return Ok(vec![0.]);
    }
    let Some(d) = passo else {
        // por igual: na curva fechada a última não cai em cima da primeira
        let partes = (if fechada { n } else { n - 1 }) as f64;
        return Ok((0..n).map(|i| comp * i as f64 / partes).collect());
    };
    if d <= 1e-9 {
        return Err("o espaçamento precisa ser maior que zero (para começar da outra ponta, inverta o sentido)".into());
    }
    let ultima = d * (n - 1) as f64;
    if ultima > comp + 1e-6 || (fechada && ultima > comp - 1e-6) {
        let cabem = (((comp + 1e-6) / d).floor() as usize + usize::from(!fechada || (comp / d).fract() > 1e-6)).max(1);
        return Err(format!("{n} cópias a cada {d:.2} mm não cabem na curva de {comp:.2} mm: cabem {cabem}"));
    }
    Ok((0..n).map(|i| d * i as f64).collect())
}

/// Quaternião (w, x, y, z) do menor giro que leva a direção `a` à `b` (unitárias).
fn giro_minimo(a: V3, b: V3) -> [f64; 4] {
    let (c, v) = (geo3d::dot(a, b), fenkra_kernel::cross(a, b));
    if c < -1. + 1e-9 {
        // meia-volta: qualquer eixo perpendicular serve
        let e = geo3d::any_perp(a);
        return [0., e[0], e[1], e[2]];
    }
    let w = 1. + c;
    let n = (w * w + geo3d::dot(v, v)).sqrt();
    [w / n, v[0] / n, v[1] / n, v[2] / n]
}

/// `a` depois de `b`.
fn compoe(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3],
        a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
        a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1],
        a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0],
    ]
}

/// Transformação de cada cópia, fora a original. `em` devolve o ponto e a tangente unitária a cada distância.
pub(crate) fn transformacoes(ss: &[f64], seguir: bool, em: impl Fn(&[f64]) -> Result<Vec<(V3, V3)>, String>) -> Result<Vec<Xform>, String> {
    let mut finos = vec![0.];
    for w in ss.windows(2) {
        finos.extend((1..=PASSOS).map(|j| w[0] + (w[1] - w[0]) * j as f64 / PASSOS as f64));
    }
    let q = em(&finos)?;
    if q.len() != finos.len() {
        return Err("a curva não respondeu em todos os pontos do padrão".into());
    }
    let p0 = q[0].0;
    let mut giro = [1., 0., 0., 0.];
    let mut out = vec![];
    for i in 1..ss.len() {
        for j in 0..PASSOS {
            let k = (i - 1) * PASSOS + j;
            giro = compoe(giro_minimo(q[k].1, q[k + 1].1), giro);
        }
        let p = q[i * PASSOS].0;
        let s = geo3d::norm([giro[1], giro[2], giro[3]]);
        out.push(if seguir && s > 1e-9 {
            Xform::Rigida { de: p0, eixo: [giro[1] / s, giro[2] / s, giro[3] / s], graus: (2. * s.atan2(giro[0])).to_degrees(), para: p }
        } else {
            Xform::Translate(geo3d::sub(p, p0))
        });
    }
    Ok(out)
}

/// Cópias pela curva exata.
pub(crate) fn na_curva(c: &Curve3, n: usize, passo: Option<f64>, seguir: bool, inverter: bool) -> Result<Vec<Xform>, String> {
    let mut c = c.clone();
    if inverter {
        c.reverse();
    }
    let exata = c.kernel();
    let (comp, _) = Shape::curva_ao_longo(&exata, &[]).map_err(|e| e.0)?;
    let ss = distancias(comp, c.closed, n, passo)?;
    transformacoes(&ss, seguir, |s| Shape::curva_ao_longo(&exata, s).map(|x| x.1).map_err(|e| e.0))
}

/// A curva do padrão `id`, quando ele é ao longo de curva.
pub fn curva_do_padrao(doc: &Document, id: Id) -> Option<&CurveRef> {
    match &doc.feature(id)?.kind {
        FeatureKind::Pattern(p) => match &p.kind {
            PatternKind::Curve { curve, .. } => Some(curve),
            _ => None,
        },
        _ => None,
    }
}

/// Posição das instâncias pela polilinha de desenho da curva, sem chamar o kernel: é o que a interface usa
/// a cada quadro para os pontos clicáveis (a peça usa a curva exata).
pub fn instancias_no_desenho(doc: &Document, id: Id, pts: &[V3], centro0: V3) -> Vec<crate::padrao::InstanciaPadrao> {
    let Some(Feature { kind: FeatureKind::Pattern(pt), .. }) = doc.feature(id) else { return vec![] };
    let PatternKind::Curve { count, spacing, equal, follow, reverse, .. } = &pt.kind else { return vec![] };
    let calcula = || -> Result<Vec<Xform>, String> {
        let vars = doc.eval_params().map_err(|e| e.to_string())?;
        let n = crate::ev(count, &vars, "quantidade")?.round().max(1.) as usize;
        let passo = if *equal { None } else { Some(crate::ev(spacing, &vars, "espaçamento")?) };
        let fechada = pts.len() > 2 && geo3d::dist(pts[0], pts[pts.len() - 1]) < 1e-3;
        let mut c = Curve3::poly(pts.to_vec(), fechada)?;
        if *reverse {
            c.reverse();
        }
        let ss = distancias(c.length(), fechada, n, passo)?;
        transformacoes(&ss, *follow, |s| Ok(s.iter().map(|x| c.at_dist(*x)).collect()))
    };
    let Ok(xs) = calcula() else { return vec![] };
    let mut v = vec![crate::padrao::InstanciaPadrao { chave: (0, 0), centro: centro0, pulada: false }];
    for (i, x) in xs.iter().enumerate() {
        let chave = (i as u32 + 1, 0);
        v.push(crate::padrao::InstanciaPadrao { chave, centro: geo3d::xform_point(x, centro0), pulada: pt.skip.contains(&chave) });
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distancias_por_igual_e_por_espacamento() {
        assert_eq!(distancias(90., false, 4, None).unwrap(), vec![0., 30., 60., 90.]);
        assert_eq!(distancias(90., true, 3, None).unwrap(), vec![0., 30., 60.]);
        assert_eq!(distancias(90., false, 4, Some(30.)).unwrap(), vec![0., 30., 60., 90.]);
        // aberta de 90 mm a cada 30: cabem 4; fechada: a quarta cairia em cima da primeira
        assert!(distancias(90., false, 5, Some(30.)).unwrap_err().contains("cabem 4"));
        assert!(distancias(90., true, 4, Some(30.)).unwrap_err().contains("cabem 3"));
        assert!(distancias(90., false, 3, Some(0.)).unwrap_err().contains("maior que zero"));
    }

    #[test]
    fn giro_acompanha_o_quarto_de_volta() {
        // quarto de círculo de raio 10 em XY: o começo (10,0,0) com tangente +Y vai a (0,10,0) com tangente -X
        let em = |s: &[f64]| -> Result<Vec<(V3, V3)>, String> { Ok(s.iter().map(|x| { let a = x / 10.; ([10. * a.cos(), 10. * a.sin(), 0.], [-a.sin(), a.cos(), 0.]) }).collect()) };
        let fim = 5. * std::f64::consts::PI;
        let x = transformacoes(&[0., fim], true, em).unwrap();
        // um ponto 5 mm para fora do círculo continua 5 mm para fora
        let p = geo3d::xform_point(&x[0], [15., 0., 3.]);
        assert!(geo3d::dist(p, [0., 15., 3.]) < 1e-9, "{p:?}");
        // orientação fixa: só translada
        let x = transformacoes(&[0., fim], false, em).unwrap();
        let p = geo3d::xform_point(&x[0], [15., 0., 3.]);
        assert!(geo3d::dist(p, [5., 10., 3.]) < 1e-9, "{p:?}");
    }
}
