// SPDX-License-Identifier: LGPL-2.1-or-later
//! Restrições de tangente e de largura (B615).
//!
//! **Tangente** não encosta superfícies uma na outra: ela mede a partir do eixo. Um cilindro toca um
//! plano quando o eixo é paralelo a ele e está a um raio de distância; dois cilindros se tocam quando
//! os eixos são paralelos e a distância entre eles é a soma dos raios (um ao lado do outro) ou a
//! diferença (um dentro do outro). O raio vem da peça e é relido quando ela muda.
//!
//! **Largura** põe B no plano médio de duas faces de A. O plano médio é recalculado em cada passo a
//! partir das duas faces, então o item continua no centro quando a largura muda.

use crate::load::LoadedPart;
use crate::releitura::{reencontrar_face, Viva};
use crate::*;

/// Parte de `v` perpendicular à direção unitária `d`.
fn transversal(v: V3, d: V3) -> V3 {
    let k = dot(v, d);
    [0, 1, 2].map(|i| v[i] - d[i] * k)
}

/// Ponto e direção no mundo. O ponto solto não tem direção.
fn no_mundo(g: &Geom, pl: &Placement) -> (V3, V3) {
    match *g {
        Geom::Plane { p, n: d } | Geom::Axis { p, d } => (pl.point(p), unit(pl.dir(d))),
        Geom::Point(p) => (pl.point(p), [0.; 3]),
    }
}

/// Distância que os dois eixos precisam ter: por fora, a soma dos raios; por dentro, a diferença.
fn entre_eixos(raios: [f64; 2], por_dentro: bool) -> f64 {
    if por_dentro {
        (raios[0] - raios[1]).abs()
    } else {
        raios[0] + raios[1]
    }
}

/// Leva o ponto de uma face até o plano médio entre ela e a outra face da mesma peça.
fn no_meio(p: V3, n: V3, outra: V3) -> V3 {
    let k = dot(sub(outra, p), n) / 2.;
    [0, 1, 2].map(|i| p[i] + n[i] * k)
}

fn paralelas(sentido: Sentido, u: V3, v: V3, out: &mut Vec<f64>) {
    match sentido {
        Sentido::Livre => out.extend(cross(u, v)),
        Sentido::Mesmo => out.extend([0, 1, 2].map(|i| u[i] - v[i])),
        Sentido::Oposto => out.extend([0, 1, 2].map(|i| u[i] + v[i])),
    }
}

/// Resíduos das duas restrições. `ga` é o elemento A já com o deslocamento pedido.
pub(crate) fn residuos(m: &Mate, ga: &Geom, pa: &Placement, pb: &Placement, out: &mut Vec<f64>) {
    let ((oa, da), (ob, db)) = (no_mundo(ga, pa), no_mundo(&m.b.geom, pb));
    match &m.kind {
        MateKind::Tangent { raios } => {
            let lado = if m.lado_invertido { -1. } else { 1. };
            match (ga, &m.b.geom) {
                // o eixo fica paralelo ao plano, a um raio dele, do lado para onde a face aponta
                (Geom::Plane { .. }, Geom::Axis { .. }) => out.extend([dot(da, db), dot(sub(ob, oa), da) - lado * raios[1]]),
                (Geom::Axis { .. }, Geom::Plane { .. }) => out.extend([dot(da, db), dot(sub(oa, ob), db) - lado * raios[0]]),
                (Geom::Axis { .. }, Geom::Axis { .. }) => {
                    paralelas(m.sentido, da, db, out);
                    let afasta = transversal(sub(ob, oa), da);
                    let alvo = entre_eixos(*raios, m.lado_invertido);
                    // raios iguais por dentro: os eixos são o mesmo, e o módulo não tem derivada em zero
                    if alvo < 1e-9 {
                        out.extend(afasta);
                    } else {
                        out.push(norm(afasta) - alvo);
                    }
                }
                _ => {}
            }
        }
        MateKind::Width { a2, b2 } => {
            let (o2, d2) = no_mundo(&a2.geom, pa);
            // o deslocamento pedido anda inteiro: só a face entra na conta do meio
            let sem = no_mundo(&m.a.geom, pa).0;
            let meio = no_meio(sem, da, o2);
            let meio = [0, 1, 2].map(|i| meio[i] + oa[i] - sem[i]);
            // faces que deixaram de ser paralelas não têm plano médio: o resíduo é fixo e a restrição
            // aparece como não satisfeita, em vez de centralizar num lugar qualquer
            out.extend(cross(da, d2));
            match m.b.geom {
                Geom::Plane { .. } => {
                    paralelas(m.sentido, da, db, out);
                    let mb = match b2 {
                        Some(s) => {
                            let (q, e) = no_mundo(&s.geom, pb);
                            out.extend(cross(db, e));
                            no_meio(ob, db, q)
                        }
                        None => ob,
                    };
                    out.push(dot(sub(mb, meio), da));
                }
                Geom::Axis { .. } => out.extend([dot(da, db), dot(sub(ob, meio), da)]),
                Geom::Point(_) => out.push(dot(sub(ob, meio), da)),
            }
        }
        _ => {}
    }
}

/// Empurrão que tira a tangente de uma partida sem derivada: eixo a 90° do plano, ou os dois eixos um
/// em cima do outro. `solta` diz se a peça pode andar. Devolve se empurrou.
pub(crate) fn empurrar(a: &mut Assembly, m: &Mate, solta: impl Fn(&Assembly, Id) -> bool) -> bool {
    let MateKind::Tangent { raios } = &m.kind else { return false };
    let (Some(pa), Some(pb)) = (a.lugar(m.a.comp), a.lugar(m.b.comp)) else { return false };
    let ((oa, da), (ob, db)) = (no_mundo(&m.a.geom, &pa), no_mundo(&m.b.geom, &pb));
    let alvo = entre_eixos(*raios, m.lado_invertido);
    let (t, w) = match (&m.a.geom, &m.b.geom) {
        (Geom::Axis { .. }, Geom::Axis { .. }) if alvo > 1e-9 && norm(transversal(sub(ob, oa), da)) < 1e-7 => {
            let e1 = any_perp(da);
            let e2 = cross(da, e1);
            ([0, 1, 2].map(|i| alvo * 0.5 * (0.8 * e1[i] + 0.6 * e2[i])), [0.; 3])
        }
        (Geom::Plane { .. }, Geom::Axis { .. }) | (Geom::Axis { .. }, Geom::Plane { .. }) if norm(cross(da, db)) < 1e-7 => {
            let e1 = any_perp(db);
            let e2 = cross(db, e1);
            ([0.; 3], [0, 1, 2].map(|i| 0.05 * (0.8 * e1[i] + 0.6 * e2[i])))
        }
        _ => return false,
    };
    let Some(comp) = [m.b.comp, m.a.comp].into_iter().find(|c| solta(a, *c)) else { return false };
    let o = a.node(comp).map(|n| n.placement.origin).unwrap_or_default();
    let juntos: Vec<Id> = a.rigid.iter().find(|g| g.comps.contains(&comp)).map_or_else(|| vec![comp], |g| g.comps.clone());
    for c in juntos {
        if let Some(n) = a.node_mut(c) {
            n.placement = n.placement.moved(t, w, o);
        }
    }
    true
}

/// Raio do elemento escolhido e se é uma parede interna (furo). `None`: a face não é um cilindro.
/// Plano, ponto e aresta reta não têm raio: zero.
pub fn raio_na_peca(lp: &LoadedPart, r: &MateRef) -> Option<(f64, bool)> {
    let Geom::Axis { p, d } = r.geom else { return Some((0., false)) };
    match r.viva {
        Some(Viva::Aresta { ponto, .. } | Viva::ArestaNomeada { ponto, .. }) => {
            // a aresta vem da malha, em precisão simples: a sobra do arredondamento não é medida
            let k = (norm(transversal(sub(ponto, p), unit(d))) * 1e4).round() / 1e4;
            Some((k, false))
        }
        _ => {
            let forma = lp.shape.as_ref()?;
            let q = match (&r.viva, r.pick) {
                (Some(v), Some(q)) => reencontrar_face(lp, v, q).map_or(q, |x| x.0),
                (_, q) => q?,
            };
            raio_no_ponto(forma, q)
        }
    }
}

/// Raio da face cilíndrica da forma mais perto do ponto, e se ela é a parede de um furo.
pub fn raio_no_ponto(forma: &fenkra_kernel::Shape, q: V3) -> Option<(f64, bool)> {
    let (q, _) = forma.surface_near(q).ok()?;
    let c = forma.cylinder_at(q).ok()?;
    Some((c.radius, c.internal))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proposta::{Classe, Comando, Elemento, Tipo};

    fn par(z: f64) -> (Assembly, Id, Id) {
        let mut a = Assembly::new("t");
        let f = a.add_component("Base", NodeKind::Part { path: "b".into() }, Placement::default(), None);
        let m = a.add_component("Rolo", NodeKind::Part { path: "r".into() }, Placement { origin: [7., 3., z], ..Default::default() }, None);
        (a, f, m)
    }

    fn el(comp: Id, geom: Geom, raio: Option<f64>, interno: bool) -> Elemento {
        let mut e = Elemento::novo(MateRef { comp, geom, pick: None, viva: None }, Classe::Face);
        (e.raio, e.interno) = (raio, interno);
        e
    }

    fn plano(comp: Id, p: V3, n: V3) -> Elemento {
        el(comp, Geom::Plane { p, n }, None, false)
    }

    fn eixo(comp: Id, p: V3, d: V3, r: f64) -> Elemento {
        el(comp, Geom::Axis { p, d }, Some(r), false)
    }

    fn comando(t: MateKind, els: Vec<Elemento>) -> Comando {
        let mut c = Comando::novo(Tipo::Restricao(t));
        els.into_iter().for_each(|e| {
            c.receber(e);
        });
        c
    }

    fn tangente() -> MateKind {
        MateKind::Tangent { raios: [0.; 2] }
    }

    /// Rolo Ø10 deitado em X sobre o topo (z = 20) da base: o eixo fica em z = 20 + 5 = 25. O giro em
    /// volta de X, o de Z e as translações em X e Y continuam livres: 6 − 2 = 4.
    #[test]
    fn rolo_encosta_na_face_e_passa_para_o_outro_lado() {
        let (a, f, m) = par(60.);
        let mut c = comando(tangente(), vec![plano(f, [0., 0., 20.], [0., 0., 1.]), eixo(m, [0.; 3], [1., 0., 0.], 5.)]);
        let p = c.resolver(&a).unwrap();
        assert!(!p.falhou());
        assert!((p.copia.node(m).unwrap().placement.origin[2] - 25.).abs() < 1e-6);
        assert_eq!(p.report.dof, 4);
        assert!(p.aceita_lado && !p.aceita_alinhamento);
        assert!(c.inverter(Some(&p)));
        // do outro lado da face: 20 − 5 = 15
        assert!((c.resolver(&a).unwrap().copia.node(m).unwrap().placement.origin[2] - 15.).abs() < 1e-6);
    }

    /// Rolo em pé (eixo na normal da face): a derivada do paralelismo é zero ali, e mesmo assim ele deita.
    #[test]
    fn rolo_em_pe_deita() {
        let (a, f, m) = par(60.);
        let p = comando(tangente(), vec![plano(f, [0., 0., 20.], [0., 0., 1.]), eixo(m, [0.; 3], [0., 0., 1.], 5.)]).resolver(&a).unwrap();
        assert!(!p.falhou(), "{:?}", p.report);
        assert!((p.copia.node(m).unwrap().placement.origin[2] - 25.).abs() < 1e-5);
    }

    /// Cilindros Ø20 e Ø10 lado a lado: 10 + 5 = 15 entre eixos. O furo Ø20 com o pino Ø10: 10 − 5 = 5.
    #[test]
    fn dois_cilindros_por_fora_e_por_dentro() {
        let (a, f, m) = par(0.);
        let fora = |q: &crate::proposta::Previa| {
            let o = q.copia.node(m).unwrap().placement.origin;
            (o[0] * o[0] + o[1] * o[1]).sqrt()
        };
        let p = comando(tangente(), vec![eixo(f, [0.; 3], [0., 0., 1.], 10.), eixo(m, [0.; 3], [0., 0., 1.], 5.)]).resolver(&a).unwrap();
        assert!((fora(&p) - 15.).abs() < 1e-6 && !p.falhou());
        let p = comando(tangente(), vec![el(f, Geom::Axis { p: [0.; 3], d: [0., 0., 1.] }, Some(10.), true), eixo(m, [0.; 3], [0., 0., 1.], 5.)]).resolver(&a).unwrap();
        assert!((fora(&p) - 5.).abs() < 1e-6 && !p.falhou(), "pino encosta na parede do furo");
        // partindo com um eixo em cima do outro também sai
        let mut b = a.clone();
        b.node_mut(m).unwrap().placement.origin = [0.; 3];
        let p = comando(tangente(), vec![eixo(f, [0.; 3], [0., 0., 1.], 10.), eixo(m, [0.; 3], [0., 0., 1.], 5.)]).resolver(&b).unwrap();
        assert!((fora(&p) - 15.).abs() < 1e-6 && !p.falhou());
    }

    #[test]
    fn tangente_sem_cilindro_recusa_e_diz_por_que() {
        let (a, f, m) = par(30.);
        let e = comando(tangente(), vec![plano(f, [0.; 3], [0., 0., 1.]), plano(m, [0.; 3], [0., 0., 1.])]).resolver(&a).unwrap_err();
        assert!(e.contains("cilíndrica"), "{e}");
    }

    /// Rasgo entre x = 10 e x = 30 (centro 20) e lingueta de x = 0 a 8 no sistema dela (centro 4): a
    /// origem vai para 20 − 4 = 16. Com o rasgo até 40, o centro passa a 25 e a origem a 21.
    #[test]
    fn lingueta_fica_no_centro_quando_o_rasgo_muda() {
        let (a, f, m) = par(0.);
        let faces = vec![plano(f, [10., 0., 0.], [1., 0., 0.]), plano(f, [30., 0., 0.], [-1., 0., 0.]), plano(m, [0.; 3], [-1., 0., 0.]), plano(m, [8., 0., 0.], [1., 0., 0.])];
        let c = comando(MateKind::largura(), faces);
        assert!(c.completo());
        let p = c.resolver(&a).unwrap();
        assert!(!p.falhou());
        assert!((p.copia.node(m).unwrap().placement.origin[0] - 16.).abs() < 1e-6);
        // sobra: Y, Z e o giro em volta da normal
        assert_eq!(p.report.dof, 3);
        let mut b = Assembly::from_json(&p.copia.to_json()).unwrap();
        assert_eq!(b.mates, p.copia.mates, "salvar e abrir guarda as segundas faces");
        let MateKind::Width { a2, .. } = &mut b.mates[0].kind else { panic!() };
        a2.geom = Geom::Plane { p: [40., 0., 0.], n: [-1., 0., 0.] };
        assert!(solve::solve(&mut b).converged);
        assert!((b.node(m).unwrap().placement.origin[0] - 21.).abs() < 1e-6);
    }

    /// Um furo centralizado entre as duas faces: um elemento só do lado de B.
    #[test]
    fn eixo_no_meio_de_duas_faces() {
        let (a, f, m) = par(0.);
        let mut c = Comando::novo(Tipo::Restricao(MateKind::largura()));
        c.trocar_modo_origem(1, crate::proposta::ModoOrigem::EmPonto);
        c.ativa = 0;
        for e in [plano(f, [0., -6., 0.], [0., -1., 0.]), plano(f, [0., 14., 0.], [0., 1., 0.]), eixo(m, [0.; 3], [0., 0., 1.], 3.)] {
            c.receber(e);
        }
        let p = c.resolver(&a).unwrap();
        // meio de −6 e 14
        assert!((p.copia.node(m).unwrap().placement.origin[1] - 4.).abs() < 1e-6 && !p.falhou());
    }

    #[test]
    fn largura_recusa_faces_inclinadas_e_pecas_misturadas() {
        let (a, f, m) = par(0.);
        let inclinada = plano(f, [30., 0., 0.], unit([-1., 0.2, 0.]));
        let e = comando(MateKind::largura(), vec![plano(f, [10., 0., 0.], [1., 0., 0.]), inclinada, plano(m, [0.; 3], [-1., 0., 0.]), plano(m, [8., 0., 0.], [1., 0., 0.])]).resolver(&a).unwrap_err();
        assert!(e.contains("paralelas"), "{e}");
        let e = comando(MateKind::largura(), vec![plano(f, [10., 0., 0.], [1., 0., 0.]), plano(m, [30., 0., 0.], [1., 0., 0.]), plano(m, [0.; 3], [-1., 0., 0.]), plano(m, [8., 0., 0.], [1., 0., 0.])]).resolver(&a).unwrap_err();
        assert!(e.contains("mesma peça"), "{e}");
    }

    /// Trocar o modo da largura para outro limpa a segunda face, que só ela usa.
    #[test]
    fn trocar_o_modo_guarda_o_primeiro_elemento() {
        let (_, f, m) = par(0.);
        let mut c = comando(MateKind::largura(), vec![plano(f, [10., 0., 0.], [1., 0., 0.]), plano(f, [30., 0., 0.], [-1., 0., 0.]), plano(m, [0.; 3], [-1., 0., 0.])]);
        assert_eq!(c.etapa(), 1, "falta a segunda face da lingueta");
        c.trocar_tipo(Tipo::Restricao(MateKind::Contact));
        assert!(c.completo() && c.segundos == [None, None]);
        c.trocar_tipo(Tipo::Restricao(MateKind::largura()));
        assert!(!c.completo() && c.pede_segundo(0));
    }
}
