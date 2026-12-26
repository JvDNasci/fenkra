// SPDX-License-Identifier: LGPL-2.1-or-later
//! B629: filete onde um tubo redondo encosta de tangência numa face plana.
//!
//! Ali não há canto: as duas faces têm a mesma normal na linha de contato, e a interseção de
//! superfícies não dá as pernas (e pode não terminar). O contato é calculado pela geometria: um
//! cilindro de raio `R` cujo eixo é paralelo ao plano, a `R` dele, o toca numa reta. O metal enche
//! os dois vãos dessa reta até a altura `a` no tubo e segue `a` sobre a chapa, além da projeção do
//! ponto do tubo: a perna é a mesma medida nas duas peças.

use super::*;
use fenkra_kernel::FaceProps;

/// Uma reta de contato entre um tubo e uma face plana.
pub(super) struct Contato {
    /// extremos da reta, sobre o plano
    pub p0: V3,
    pub p1: V3,
    /// normal de fora da face plana (aponta para o tubo)
    pub n: V3,
    pub raio: f64,
    /// vão entre o tubo e o plano (0 = encostado)
    pub vao: f64,
    /// a face plana é a do conjunto 1
    pub plano_no_1: bool,
}

/// Faces no ponto e, quando o clique foi no próprio contato, nas vizinhas dele.
fn faces_em(corpo: &Shape, p: V3, vizinhas: bool) -> Vec<(FaceProps, V3)> {
    let mut pontos = vec![p];
    if vizinhas {
        // pouco para fora do ponto e bem para o lado: na reta de contato o plano e o tubo empatam,
        // e só de lado o tubo fica mais perto que o plano
        for k in 0..3 {
            for s in [-0.6, 0.6] {
                let mut q = p;
                q[k] += s;
                pontos.push(q);
                for j in (0..3).filter(|j| *j != k) {
                    for lado in [-3., 3.] {
                        let mut r = q;
                        r[j] += lado;
                        pontos.push(r);
                    }
                }
            }
        }
    }
    pontos.into_iter().filter_map(|q| corpo.face_props(q).ok().map(|f| (f, q))).collect()
}

/// Trechos de `t0..t1` da reta `o + t·e` que caem dentro da face de bordas `bordas` (`d` é a outra
/// direção do plano).
fn dentro_da_face(bordas: &[Vec<V3>], o: V3, e: V3, d: V3, t0: f64, t1: f64) -> Vec<(f64, f64)> {
    let mut ts = vec![];
    for w in bordas.iter().flat_map(|b| b.windows(2)) {
        let (a, b) = (geo3d::sub(w[0], o), geo3d::sub(w[1], o));
        let (ua, ub) = (geo3d::dot(a, d), geo3d::dot(b, d));
        if (ua < 0.) != (ub < 0.) {
            let k = ua / (ua - ub);
            ts.push(geo3d::dot(geo3d::lerp(a, b, k), e));
        }
    }
    ts.sort_by(f64::total_cmp);
    ts.chunks_exact(2).map(|c| (c[0].max(t0), c[1].min(t1))).filter(|(a, b)| b - a > 0.5).collect()
}

/// Retas de contato entre as faces escolhidas. Vazio quando não há tubo tangente a um plano: o
/// cordão segue pelo cruzamento das faces, como antes.
pub(super) fn contatos(corpo: &Shape, q1: &[V3], q2: &[V3], limite: f64) -> Vec<Contato> {
    let mut out: Vec<Contato> = vec![];
    let mut vistos: Vec<(V3, V3)> = vec![];
    for p1 in q1 {
        for p2 in q2 {
            let junto = geo3d::dist(*p1, *p2) < 1e-3;
            let (f1, f2) = (faces_em(corpo, *p1, junto), faces_em(corpo, *p2, junto));
            for (a, pa) in &f1 {
                for (b, pb) in &f2 {
                    // 0 = plano, 1 = cilindro
                    let (plano, cil, pp, pc, plano_no_1) = match (a.kind, b.kind) {
                        (0, 1) => (a, b, *pa, *pb, true),
                        (1, 0) => (b, a, *pb, *pa, false),
                        _ => continue,
                    };
                    let n = plano.dir;
                    if geo3d::dot(cil.dir, n).abs() > 1e-4 {
                        continue;
                    }
                    // com sinal: o eixo do lado de fora da face. Do lado de dentro é o canto
                    // arredondado da própria peça, que também é tangente
                    let h = geo3d::dot(geo3d::sub(cil.origin, plano.origin), n);
                    let vao = h - cil.radius;
                    if vao < -0.01 || vao > limite.max(0.01) || vistos.iter().any(|(c, pl)| geo3d::dist(*c, cil.origin) < 1e-6 && geo3d::dist(*pl, plano.origin) < 1e-6) {
                        continue;
                    }
                    vistos.push((cil.origin, plano.origin));
                    let Ok(cy) = corpo.cylinder_at(pc) else { continue };
                    if cy.internal {
                        continue;
                    }
                    let Some(e) = geo3d::unit(cy.dir) else { continue };
                    let Some(d) = geo3d::unit(fenkra_kernel::cross(n, e)) else { continue };
                    let o = geo3d::sub(cy.origin, geo3d::mul(n, geo3d::dot(geo3d::sub(cy.origin, plano.origin), n)));
                    let Ok(bordas) = corpo.face_copy(pp).and_then(|f| f.boundary()) else { continue };
                    let trechos = dentro_da_face(&bordas, o, e, d, cy.h0, cy.h1);
                    for (t0, t1) in trechos {
                        out.push(Contato { p0: geo3d::add(o, geo3d::mul(e, t0)), p1: geo3d::add(o, geo3d::mul(e, t1)), n, raio: cy.radius, vao: vao.max(0.), plano_no_1 });
                    }
                }
            }
        }
    }
    out
}

/// Seção do metal num dos lados do contato, em (`x` sobre a chapa, `y` pela normal): da ponta na
/// chapa sobe ao tubo, desce por ele até o contato e volta. A perna `a` precisa ser menor que o raio.
pub fn secao_tangente(raio: f64, a: f64, vao: f64) -> Vec<[f64; 2]> {
    let teta = (1. - a / raio).clamp(-1., 1.).acos();
    let mut v = vec![[raio * teta.sin() + a, 0.]];
    for f in [1., 0.75, 0.5, 0.25, 0.] {
        let t = teta * f;
        v.push([raio * t.sin(), vao + raio * (1. - t.cos())]);
    }
    if vao > 1e-6 {
        v.push([0., 0.]);
    }
    v
}

/// Prisma fechado do filete entre `p0` e `p1`; `x` e `y` são os eixos da seção.
fn prisma(sec: &[[f64; 2]], p0: V3, p1: V3, x: V3, y: V3) -> Vec<f64> {
    // x × y no sentido do caminho, para os triângulos saírem com a normal para fora
    let (p0, p1) = if geo3d::dot(fenkra_kernel::cross(x, y), geo3d::sub(p1, p0)) < 0. { (p1, p0) } else { (p0, p1) };
    let ponto = |o: V3, q: [f64; 2]| geo3d::add(o, geo3d::add(geo3d::mul(x, q[0]), geo3d::mul(y, q[1])));
    let mut t = vec![];
    let mut tri = |a: V3, b: V3, c: V3| t.extend_from_slice(&[a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2]]);
    let m = sec.len();
    for j in 0..m {
        let k = (j + 1) % m;
        let (a0, b0, a1, b1) = (ponto(p0, sec[j]), ponto(p0, sec[k]), ponto(p1, sec[j]), ponto(p1, sec[k]));
        tri(a0, b0, b1);
        tri(a0, b1, a1);
    }
    // tampas em leque a partir da ponta na chapa, de onde toda a seção é visível
    for j in 1..m - 1 {
        tri(ponto(p0, sec[0]), ponto(p0, sec[j + 1]), ponto(p0, sec[j]));
        tri(ponto(p1, sec[0]), ponto(p1, sec[j]), ponto(p1, sec[j + 1]));
    }
    t
}

impl Ctx<'_> {
    /// O cordão sobre as retas de contato: um de cada lado do tubo.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn solda_tangente(&mut self, f: &Feature, w: &StructWeld, perna: f64, seg: f64, vao: f64, contatos: &[Contato]) -> Result<Option<String>, String> {
        let k = |e: KernelError| e.0;
        if let Some(c) = contatos.iter().find(|c| perna >= c.raio) {
            return Err(format!("a perna de {} mm não cabe junto de um tubo de raio {} mm: use uma perna menor que o raio", num_curto(perna), num_curto(c.raio)));
        }
        let termino = match &w.end_plane {
            Some(pl) => Some(self.plane(pl, 0)?),
            None => None,
        };
        let passo = seg + vao;
        let mut calc = CordaoCalculado { feature: f.id, modo: w.mode, formato: w.shape, padrao: w.pattern, alternado: w.staggered, perna, comprimento_trecho: seg, vao, caminhos: vec![], volume: 0., folga: contatos.iter().fold(0., |a, c| a.max(c.vao)), dois_lados: false, contorno: false };
        let mut solidos = Shape::empty();
        let (mut n_item, mut lado) = (0usize, 0usize);
        for c in contatos {
            let linha = vec![c.p0, c.p1];
            let pedacos = match &termino {
                Some(fr) => recorta_no_plano(&linha, fr.origin, fr.normal, w.end_keep_front),
                None => vec![linha],
            };
            for p in pedacos {
                let Some(e) = geo3d::unit(geo3d::sub(p[1], p[0])) else { continue };
                let Some(d) = geo3d::unit(fenkra_kernel::cross(c.n, e)) else { continue };
                let total = geo3d::dist(p[0], p[1]);
                for s in [-1., 1.] {
                    let sobre_chapa = geo3d::mul(d, s);
                    let (ua, ub) = if c.plano_no_1 { (sobre_chapa, c.n) } else { (c.n, sobre_chapa) };
                    let desloc = if w.staggered && lado % 2 == 1 { passo / 2. } else { 0. };
                    lado += 1;
                    let ivs = match w.pattern {
                        BeadPattern::Continuo => vec![(0., total)],
                        _ => intervalos(total, seg, passo, desloc),
                    };
                    let mut caminho = CaminhoCordao { pts: p.clone(), comprimento: total, fechado: false, trechos: vec![], pernas: vec![(ua, ub)], perna };
                    for (s0, s1) in ivs {
                        let (a, b) = (geo3d::add(p[0], geo3d::mul(e, s0)), geo3d::add(p[0], geo3d::mul(e, s1)));
                        caminho.trechos.push(TrechoCordao { pts: vec![a, b], comprimento: s1 - s0 });
                        if w.mode != BeadMode::Solido {
                            continue;
                        }
                        let solido = Shape::from_mesh(&prisma(&secao_tangente(c.raio, perna, c.vao), a, b, sobre_chapa, c.n), true).map_err(k)?;
                        let volume = solido.mass().volume.abs();
                        if volume < 1e-9 {
                            return Err("o cordão de solda saiu sem volume: confira a perna e as faces".into());
                        }
                        calc.volume += volume;
                        let nome = format!("Cordão z{}", num_curto(perna));
                        let fr = Frame { origin: a, x: e, normal: c.n };
                        log_struct(f, n_item, StructItem::Weld, &nome, format!("Filete z{}", num_curto(perna)), s1 - s0, fr, &solido, &w.material);
                        n_item += 1;
                        solidos = if solidos.is_null() { solido } else { solidos.compound(&solido) };
                    }
                    calc.caminhos.push(caminho);
                }
            }
        }
        if calc.trechos() == 0 {
            return Err("nenhum trecho cabe na linha de contato do tubo com a face: reduza o comprimento do trecho".into());
        }
        if w.mode == BeadMode::Solido {
            self.add_separate(f, solidos);
        }
        WELD_LOG.with(|l| {
            if let Some(v) = l.borrow_mut().as_mut() {
                v.push(calc);
            }
        });
        Ok(None)
    }
}
