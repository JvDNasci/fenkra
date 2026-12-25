// SPDX-License-Identifier: LGPL-2.1-or-later
//! Avaliação de sketches: resolve as restrições com os parâmetros e extrai perfis fechados,
//! pontos (centros de furo), linhas (eixos) e polilinhas para exibição.

use fenkra_core::sketch::{Curve, Seg, SketchPos, SolveReport};
use fenkra_core::{expr, Id, SketchData};
use fenkra_kernel::{Frame, Loop2, Seg2};
use std::collections::HashMap;
use std::f64::consts::PI;

pub type Vars = HashMap<String, f64>;

pub fn ev(src: &str, vars: &Vars, field: &str) -> Result<f64, String> {
    expr::eval_str(src, vars).map_err(|e| format!("campo '{field}' = '{src}': {e}"))
}

/// Sketch avaliado em coordenadas do plano.
#[derive(Default, Clone)]
pub struct EvalSketch {
    pub loops: Vec<Loop2>,
    /// cadeias abertas (polilinhas amostradas), para parede fina
    pub open: Vec<Vec<[f64; 2]>>,
    pub points: Vec<[f64; 2]>,
    /// linhas por id da curva (para eixos de revolução)
    pub lines: HashMap<Id, ([f64; 2], [f64; 2])>,
    /// polilinhas para exibir: (é construção, pontos)
    pub viz: Vec<(bool, Vec<[f64; 2]>)>,
    /// cada curva amostrada, pelo id (outro sketch pode projetá-la)
    pub curves: HashMap<Id, Vec<[f64; 2]>>,
    /// B559: a geometria exata de cada curva (reta, arco, círculo, spline pelos pontos, elipse)
    pub exatas: HashMap<Id, Seg2>,
    /// curvas de construção (ids)
    pub cons: Vec<Id>,
    /// todos os pontos resolvidos (para referências a pontos do sketch)
    pub pts: HashMap<Id, [f64; 2]>,
    /// posições atuais da geometria externa (pontos e raios), para o editor sincronizar
    pub link_pts: Vec<(Id, [f64; 2])>,
    pub link_r: Vec<(Id, f64)>,
    /// elipses externas: curva, semieixo maior, semieixo menor, t0 e t1
    pub link_e: Vec<(Id, [f64; 2], f64, f64, f64)>,
    /// geometria externa que perdeu a origem: fica onde estava, à espera dela
    pub link_quebrados: Vec<Id>,
    /// geometria externa que mudou de estrutura neste cálculo
    pub link_ops: Vec<fenkra_core::vinculo::OpVinculo>,
    pub warnings: Vec<String>,
    pub report: SolveReport,
    /// B578: o sketch visto só pelas curvas de cada domínio
    pub dominios: HashMap<Id, std::sync::Arc<EvalSketch>>,
    /// contorno (aberto ou fechado) na forma exata, na ordem do percurso: um domínio serve de guia
    pub cadeias: Vec<Vec<Seg2>>,
}

fn seg(s: Seg) -> Seg2 {
    match s {
        Seg::Line(a, b) => Seg2::Line(a, b),
        Seg::Arc(a, m, b) => Seg2::Arc(a, m, b),
        Seg::Circle(c, r) => Seg2::Circle(c, r),
        Seg::Spline(p) => Seg2::Spline(p),
        Seg::Ellipse(c, m, r, t0, t1) => Seg2::Ellipse(c, m, r, t0, t1),
    }
}

/// Plano do sketch sobre o plano-base, com a origem e a orientação próprias.
pub fn posiciona(f: Frame, p: &SketchPos) -> Frame {
    posiciona_em(f, p, None, None).unwrap_or(f)
}

/// Plano do sketch com a origem e a direção de H vindas de referências (B437). `o3` é a origem no
/// espaço e `h3` a direção que H segue; as duas são projetadas no plano-base. Sem elas, vale o plano-
/// base, como nos arquivos antigos. O deslocamento `p.origem` anda nos eixos já orientados, antes de
/// trocar e inverter: assim inverter um eixo não leva a origem para outro lugar.
pub fn posiciona_em(f: Frame, p: &SketchPos, o3: Option<[f64; 3]>, h3: Option<[f64; 3]>) -> Result<Frame, String> {
    use crate::geo3d::{add, dot, mul, sub, unit};
    let n = f.normal;
    let base = match o3 {
        Some(q) => sub(q, mul(n, dot(sub(q, f.origin), n))),
        None => f.origin,
    };
    let h0 = match h3 {
        Some(d) => unit(sub(d, mul(n, dot(d, n)))).ok_or("a direção escolhida para H é perpendicular ao plano do sketch")?,
        None => f.x,
    };
    let v0 = fenkra_kernel::cross(n, h0);
    let origin = add(base, add(mul(h0, p.origem[0]), mul(v0, p.origem[1])));
    let (mut h, mut v) = (h0, v0);
    if p.trocar {
        std::mem::swap(&mut h, &mut v);
    }
    if p.inverter_h {
        h = h.map(|x| -x);
    }
    if p.inverter_v {
        v = v.map(|x| -x);
    }
    let normal = [h[1] * v[2] - h[2] * v[1], h[2] * v[0] - h[0] * v[2], h[0] * v[1] - h[1] * v[0]];
    Ok(Frame { origin, x: h, normal })
}

/// Plano do sketch na forma que a projeção exata usa.
pub fn plano_do(f: &Frame) -> fenkra_core::projecao::Plano {
    fenkra_core::projecao::Plano { origem: f.origin, h: f.x, v: f.y(), n: f.normal }
}

pub fn eval_sketch(data: &SketchData, vars: &Vars) -> Result<EvalSketch, String> {
    let mut sk = data.clone();
    // B613: quantidade que mudou por parâmetro. O documento só ganha as cópias ao ser editado; aqui elas
    // recebem ids longe dos dele, sempre os mesmos para a mesma quantidade
    let mut livre = ID_COPIA;
    sk.sincronizar_padroes(
        &mut || {
            livre += 1;
            Id(livre)
        },
        vars,
    )?;
    let report = sk.solve(vars, &[]);
    if !report.errors.is_empty() {
        return Err(report.errors.join("; "));
    }
    let mut out = extrai(&sk);
    if !report.converged {
        out.warnings.push(format!("restrições em conflito ({} não satisfeitas)", report.failing.len()));
    }
    for d in &sk.dominios {
        let mut e = extrai(&sk.so_curvas(&d.curvas));
        e.warnings = out.warnings.clone();
        e.report = report.clone();
        out.dominios.insert(d.id, std::sync::Arc::new(e));
    }
    out.report = report;
    Ok(out)
}

/// Primeiro id das cópias criadas só no recompute.
const ID_COPIA: u64 = 1 << 48;

/// Perfis, pontos e curvas do sketch já resolvido.
fn extrai(sk: &SketchData) -> EvalSketch {
    let mut out = EvalSketch::default();
    let (loops, open) = sk.chains();
    out.cadeias = open.iter().chain(&loops).map(|l| l.iter().cloned().map(seg).collect()).collect();
    out.loops = loops.into_iter().map(|l| l.into_iter().map(seg).collect()).collect();
    // cadeias abertas: servem de perfil para parede fina (não é erro)
    out.open = open.into_iter().map(|c| sample(&c.into_iter().map(seg).collect::<Vec<_>>())).filter(|v| v.len() >= 2).collect();
    out.points = sk.hole_points();
    out.pts = sk.points.iter().map(|p| (p.id, [p.x, p.y])).collect();
    for c in &sk.curves {
        // os eixos servem de eixo de revolução, mas não se desenham fora do editor
        if sk.e_eixo(c.id) {
            if let Curve::Line { a, b } = c.geom {
                out.lines.insert(c.id, (sk.pos(a), sk.pos(b)));
            }
            continue;
        }
        let exata = match c.geom {
            Curve::Line { a, b } => {
                out.lines.insert(c.id, (sk.pos(a), sk.pos(b)));
                Seg2::Line(sk.pos(a), sk.pos(b))
            }
            Curve::Circle { c: ctr, r } => Seg2::Circle(sk.pos(ctr), r),
            Curve::Arc { c: ctr, s, e } => {
                let (pc, ps, pe) = (sk.pos(ctr), sk.pos(s), sk.pos(e));
                Seg2::Arc(ps, SketchData::arc_mid(pc, ps, pe), pe)
            }
            Curve::Point { p } => {
                out.curves.insert(c.id, vec![sk.pos(p)]);
                continue;
            }
            Curve::Spline { .. } => Seg2::Spline(sk.spline_uv(c.id)),
            Curve::Ellipse { c: ctr, major, minor, t0, t1, .. } => Seg2::Ellipse(sk.pos(ctr), major, minor, t0, t1),
        };
        let pts = match &exata {
            Seg2::Line(a, b) => vec![*a, *b],
            s => sample(std::slice::from_ref(s)),
        };
        out.exatas.insert(c.id, exata);
        out.curves.insert(c.id, pts.clone());
        if c.construction {
            out.cons.push(c.id);
        }
        out.viz.push((c.construction, pts));
    }
    out
}

/// B559: o segmento exato do sketch no espaço, no plano `fr`.
pub fn trecho3(fr: &Frame, s: &Seg2) -> fenkra_kernel::Trecho3 {
    use fenkra_kernel::Trecho3;
    let p = |q: [f64; 2]| fr.point(q[0], q[1]);
    match s {
        Seg2::Line(a, b) => Trecho3::Reta(p(*a), p(*b)),
        Seg2::Arc(a, m, b) => Trecho3::Arco(p(*a), p(*m), p(*b)),
        Seg2::Circle(c, r) => Trecho3::Circulo { centro: p(*c), normal: fr.normal, x: fr.x, raio: *r },
        Seg2::Spline(v) => Trecho3::Interpolada { pts: v.iter().map(|q| p(*q)).collect(), fechada: false },
        Seg2::Ellipse(c, m, r, t0, t1) => {
            let y = fr.y();
            let maior = [0, 1, 2].map(|i| fr.x[i] * m[0] + y[i] * m[1]);
            Trecho3::Elipse { centro: p(*c), normal: fr.normal, maior, menor: *r, t0: *t0, t1: *t1 }
        }
    }
}

/// Domínio como guia: as curvas dele encadeadas numa só, na forma exata.
pub fn guia(fr: &Frame, d: &EvalSketch) -> Result<crate::geo3d::Curve3, String> {
    let [cadeia] = d.cadeias.as_slice() else {
        return Err(if d.cadeias.is_empty() {
            "o domínio só tem pontos ou linhas de construção: a guia precisa de uma curva".into()
        } else {
            format!("o domínio tem {} trechos separados: a guia precisa de curvas ligadas pelas pontas", d.cadeias.len())
        });
    };
    let mut p: Vec<[f64; 3]> = sample(cadeia).iter().map(|q| fr.point(q[0], q[1])).collect();
    let fechada = p.len() > 2 && crate::geo3d::dist(p[0], p[p.len() - 1]) < 1e-6;
    if fechada {
        p.pop();
    }
    let trechos = cadeia.iter().map(|s| trecho3(fr, s)).collect();
    Ok(crate::geo3d::Curve3::poly(p, fechada)?.com_exata(crate::geo3d::Curva3(trechos)))
}

/// Amostra o laço em pontos para desenhar.
pub fn sample(l: &[Seg2]) -> Vec<[f64; 2]> {
    let mut pts = vec![];
    for s in l {
        match *s {
            Seg2::Spline(ref p) => {
                let v = fenkra_core::sketch::spline_samples(p, 12);
                let skip = usize::from(!pts.is_empty());
                pts.extend(v.into_iter().skip(skip));
            }
            Seg2::Line(a, b) => {
                if pts.is_empty() {
                    pts.push(a)
                }
                pts.push(b)
            }
            Seg2::Ellipse(c, m, r, t0, t1) => {
                let v = fenkra_core::projecao::elipse_amostras(c, m, r, t0, t1);
                let skip = usize::from(!pts.is_empty());
                pts.extend(v.into_iter().skip(skip));
            }
            Seg2::Circle(c, r) => {
                pts.extend((0..=64).map(|i| {
                    let a = 2. * PI * i as f64 / 64.;
                    [c[0] + r * a.cos(), c[1] + r * a.sin()]
                }));
            }
            Seg2::Arc(a, m, b) => {
                if let Some((c, r, a0, sweep)) = arc_params(a, m, b) {
                    if pts.is_empty() {
                        pts.push(a)
                    }
                    pts.extend((1..=24).map(|i| {
                        let t = a0 + sweep * i as f64 / 24.;
                        [c[0] + r * t.cos(), c[1] + r * t.sin()]
                    }));
                }
            }
        }
    }
    pts
}

/// Centro, raio, ângulo inicial e varredura (com sinal) de um arco por 3 pontos.
pub fn arc_params(a: [f64; 2], m: [f64; 2], b: [f64; 2]) -> Option<([f64; 2], f64, f64, f64)> {
    let d = 2. * (a[0] * (m[1] - b[1]) + m[0] * (b[1] - a[1]) + b[0] * (a[1] - m[1]));
    if d.abs() < 1e-12 {
        return None;
    }
    let sq = |p: [f64; 2]| p[0] * p[0] + p[1] * p[1];
    let cx = (sq(a) * (m[1] - b[1]) + sq(m) * (b[1] - a[1]) + sq(b) * (a[1] - m[1])) / d;
    let cy = (sq(a) * (b[0] - m[0]) + sq(m) * (a[0] - b[0]) + sq(b) * (m[0] - a[0])) / d;
    let ang = |p: [f64; 2]| (p[1] - cy).atan2(p[0] - cx);
    let (t0, tm, t1) = (ang(a), ang(m), ang(b));
    let norm = |x: f64| (x % (2. * PI) + 2. * PI) % (2. * PI);
    let ccw = norm(t1 - t0);
    let sweep = if norm(tm - t0) < ccw { ccw } else { ccw - 2. * PI };
    Some(([cx, cy], ((a[0] - cx).powi(2) + (a[1] - cy).powi(2)).sqrt(), t0, sweep))
}

pub fn to3d(f: &Frame, p: [f64; 2]) -> [f32; 3] {
    f.point(p[0], p[1]).map(|x| x as f32)
}

#[cfg(test)]
#[path = "sketch_b613_b578_testes.rs"]
mod testes_b613_b578;

#[cfg(test)]
mod tests {
    use super::*;
    use fenkra_core::sketch::Kind;

    #[test]
    fn retangulo_parametrico_gera_perfil() {
        let mut n = 0;
        let mut al = || {
            n += 1;
            Id(n)
        };
        let mut s = SketchData::default();
        let (p, l) = s.add_rect(&mut al, [0., 0.], [10., 10.], false);
        s.add_constraint(&mut al, Kind::Fixed(p[0]));
        s.add_constraint(&mut al, Kind::Length(l[0], "L".into()));
        s.add_constraint(&mut al, Kind::Length(l[1], "L/2".into()));
        let mut v = Vars::new();
        v.insert("L".into(), 40.);
        let e = eval_sketch(&s, &v).unwrap();
        assert_eq!(e.loops.len(), 1);
        assert!(e.warnings.is_empty());
        assert_eq!(e.report.dof, 0);
    }

    #[test]
    fn arco_meia_volta() {
        let (c, r, _, sw) = arc_params([1., 0.], [0., 1.], [-1., 0.]).unwrap();
        assert!(c[0].abs() < 1e-12 && (r - 1.).abs() < 1e-12 && (sw - PI).abs() < 1e-12);
    }
}
