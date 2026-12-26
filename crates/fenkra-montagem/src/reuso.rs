// SPDX-License-Identifier: LGPL-2.1-or-later
//! Reusar padrão (B497): o parafuso preso num furo de um padrão é montado nos outros furos, com as
//! mesmas restrições.
//!
//! O padrão é achado pela própria restrição: o eixo a que o parafuso está preso passa pela boca de um
//! dos furos. Dali saem os deslocamentos até os outros. Cada cópia é um componente comum, com
//! restrições dela, e não uma instância presa a uma regra: dá para trocar ou apagar uma sem mexer nas
//! outras. Quem quer a regra usa a Repetição pelos furos.
//!
//! Uma restrição passa para a cópia de dois jeitos. Se o elemento não muda quando se anda até o outro
//! furo (a face onde a cabeça apoia, uma direção), fica igual. Se muda (a parede do furo), é procurado
//! no lugar novo e relido na peça. O que não existe no lugar novo não é inventado: a restrição fica de
//! fora e aparece no relatório.

use crate::load::{full_path, PartCache};
use crate::releitura::{perdida, viva_da_aresta, viva_da_face, Leitor, Viva};
use crate::*;
use std::path::{Path, PathBuf};

/// Dois lugares são o mesmo abaixo disto (mm).
const MESMO: f64 = 1e-2;

/// Um furo livre ou ocupado do padrão.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Lugar {
    /// deslocamento, no mundo, do furo de agora até este
    pub anda: V3,
    /// boca do furo, no mundo
    pub centro: V3,
    /// já há ali um componente do mesmo arquivo
    pub ocupado: bool,
}

/// Padrão achado e os outros furos dele.
#[derive(Clone, PartialEq, Debug)]
pub struct Plano {
    pub base: Id,
    pub padrao: String,
    pub lugares: Vec<Lugar>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Relatorio {
    pub criados: Vec<Id>,
    pub restricoes: usize,
    /// restrições sem elemento correspondente em algum furo, pelo nome da original
    pub nao_herdadas: Vec<String>,
}

fn fora_do_eixo(v: V3, d: V3) -> f64 {
    let (d, k) = (unit(d), dot(v, unit(d)));
    norm([0, 1, 2].map(|i| v[i] - d[i] * k))
}

fn mais(p: V3, d: V3) -> V3 {
    [0, 1, 2].map(|i| p[i] + d[i])
}

/// O elemento é o mesmo depois de andar `d` (no sistema dele)?
fn nao_muda(g: &Geom, d: V3) -> bool {
    match *g {
        Geom::Plane { n, .. } => dot(d, unit(n)).abs() < 1e-6,
        Geom::Axis { d: e, .. } => fora_do_eixo(d, e) < 1e-6,
        Geom::Point(_) => norm(d) < 1e-6,
    }
}

fn deslocada(g: &Geom, d: V3) -> Geom {
    match *g {
        Geom::Plane { p, n } => Geom::Plane { p: mais(p, d), n },
        Geom::Axis { p, d: e } => Geom::Axis { p: mais(p, d), d: e },
        Geom::Point(p) => Geom::Point(mais(p, d)),
    }
}

/// As duas geometrias são o mesmo plano, eixo ou ponto?
fn mesma(a: &Geom, b: &Geom) -> bool {
    match (a, b) {
        (Geom::Plane { p, n }, Geom::Plane { p: q, n: m }) => norm(cross(unit(*n), unit(*m))) < 1e-4 && dot(sub(*p, *q), unit(*n)).abs() < MESMO,
        (Geom::Axis { p, d }, Geom::Axis { p: q, d: e }) => norm(cross(unit(*d), unit(*e))) < 1e-4 && fora_do_eixo(sub(*p, *q), *d) < MESMO,
        (Geom::Point(p), Geom::Point(q)) => norm(sub(*p, *q)) < MESMO,
        _ => false,
    }
}

fn arquivo(a: &Assembly, comp: Id, dir: Option<&Path>) -> Option<PathBuf> {
    match &a.node(comp)?.kind {
        NodeKind::Part { path } => Some(full_path(dir, path)),
        _ => None,
    }
}

/// Procura no lugar novo o elemento `r`, deslocado `d` no sistema da peça dele.
fn procurar(a: &Assembly, dir: Option<&Path>, cache: &mut PartCache, r: &MateRef, d: V3) -> Option<MateRef> {
    let esperada = deslocada(&r.geom, d);
    let pick = r.pick.map(|p| mais(p, d));
    // sem nada que diga de onde o elemento veio não há como conferir se ele existe no outro furo
    if r.viva.is_none() && pick.is_none() {
        return None;
    }
    let viva = {
        let lp = cache.get(&arquivo(a, r.comp, dir)?, true).ok()?;
        match r.viva {
            Some(Viva::Aresta { ponto, .. } | Viva::ArestaNomeada { ponto, .. }) => Some(viva_da_aresta(lp, mais(ponto, d))),
            Some(Viva::Face { .. }) => Some(viva_da_face(lp, pick?)?),
            Some(v @ (Viva::Vertice | Viva::Encaixe { .. })) => Some(v),
            // o plano pelo eixo e a geometria da montagem não têm irmão no outro furo
            Some(Viva::PlanoNoEixo { .. } | Viva::Geometria { .. }) => return None,
            None => None,
        }
    };
    let mut novo = MateRef { comp: r.comp, geom: esperada, pick, viva };
    Leitor::novo(a, cache, dir).reler(&mut novo);
    (!perdida(&novo) && mesma(&novo.geom, &esperada)).then_some(novo)
}

/// Restrições que ligam o grupo a outra peça e as de dentro dele.
fn restricoes_do_grupo(a: &Assembly, comps: &[Id]) -> Vec<Mate> {
    a.mates.iter().filter(|m| !m.suppressed && !m.kind.is_motion() && (comps.contains(&m.a.comp) || comps.contains(&m.b.comp))).cloned().collect()
}

/// Acha o padrão em que o grupo está preso. `comps` é o parafuso e o que vai junto com ele (arruela,
/// porca); o que estiver preso ao furo é achado sozinho.
pub fn planejar(a: &Assembly, dir: Option<&Path>, cache: &mut PartCache, comps: &[Id]) -> Result<Plano, String> {
    if comps.is_empty() {
        return Err("escolha o parafuso já montado num dos furos".into());
    }
    let mut preso = false;
    for m in restricoes_do_grupo(a, comps) {
        let (dele, outro) = if comps.contains(&m.a.comp) { (m.a, m.b) } else { (m.b, m.a) };
        if comps.contains(&outro.comp) || !matches!(m.kind, MateKind::Coincident { .. }) {
            continue;
        }
        let Geom::Axis { p, d } = outro.geom else { continue };
        let (Some(arq), Some(pl), Some(no)) = (arquivo(a, outro.comp, dir), a.lugar(outro.comp), a.node(dele.comp).cloned()) else { continue };
        preso = true;
        let doc = cache.get(&arq, false)?.doc.clone();
        // um furo pode estar em dois padrões: vale o que tem mais furos
        let achado = repeticao::padroes_de_furos(&doc)
            .into_iter()
            .filter_map(|f| f.pontos.iter().position(|q| fora_do_eixo(sub(*q, p), d) < MESMO).map(|i| (f, i)))
            .max_by_key(|(f, _)| f.pontos.len());
        let Some((padrao, atual)) = achado else { continue };
        let aqui = padrao.pontos[atual];
        let lugares = padrao
            .pontos
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != atual)
            .map(|(_, q)| {
                let anda = pl.dir(sub(*q, aqui));
                let alvo = mais(no.placement.origin, anda);
                let ocupado = a.nodes.iter().any(|n| n.id != no.id && n.kind == no.kind && norm(sub(n.placement.origin, alvo)) < MESMO);
                Lugar { anda, centro: pl.point(*q), ocupado }
            })
            .collect();
        return Ok(Plano { base: outro.comp, padrao: padrao.nome, lugares });
    }
    Err(if preso { "o furo deste parafuso não faz parte de um padrão" } else { "o parafuso ainda não está preso ao eixo de um furo: faça a coincidência entre os eixos primeiro" }.into())
}

/// Monta o grupo nos furos escolhidos (índices de `plano.lugares`). Não resolve: as cópias já nascem
/// no lugar.
pub fn montar(a: &mut Assembly, dir: Option<&Path>, cache: &mut PartCache, comps: &[Id], plano: &Plano, escolhidos: &[usize]) -> Relatorio {
    let mut rel = Relatorio::default();
    let mates = restricoes_do_grupo(a, comps);
    let juntos: Vec<RigidGroup> = a.rigid.iter().filter(|g| g.comps.len() > 1 && g.comps.iter().all(|c| comps.contains(c))).cloned().collect();
    for l in escolhidos.iter().filter_map(|i| plano.lugares.get(*i)) {
        let mut par: Vec<(Id, Id)> = vec![];
        for c in comps {
            let Some(orig) = a.node(*c).cloned() else { continue };
            let nome = a.unique_pub(&orig.name);
            let id = a.alloc();
            let mut n = Node { id, name: nome, number: 0, ..orig };
            n.placement.origin = mais(n.placement.origin, l.anda);
            let config = a.config_de(*c).to_string();
            a.nodes.push(n);
            if !config.is_empty() {
                a.definir_config(id, &config);
            }
            par.push((*c, id));
            rel.criados.push(id);
        }
        let copia = |c: Id| par.iter().find(|x| x.0 == c).map(|x| x.1);
        for m in &mates {
            let mut novo = m.clone();
            let mut lado = |r: &MateRef| -> Option<MateRef> {
                if let Some(c) = copia(r.comp) {
                    return Some(MateRef { comp: c, ..*r });
                }
                // ângulo e paralelismo só usam a direção: andar não muda nada
                let direcao = matches!(m.kind, MateKind::Angle(_) | MateKind::Parallel | MateKind::Perpendicular);
                let d = a.lugar(r.comp)?.dir_to_local(l.anda);
                if direcao || nao_muda(&r.geom, d) {
                    return Some(*r);
                }
                procurar(a, dir, cache, r, d)
            };
            let feito = (|| {
                novo.a = lado(&m.a)?;
                novo.b = lado(&m.b)?;
                if let (MateKind::Width { a2, b2 }, MateKind::Width { a2: na, b2: nb }) = (&m.kind, &mut novo.kind) {
                    *na = Segunda::de(&lado(&a2.em(m.a.comp))?);
                    if let Some(s) = b2 {
                        *nb = Some(Segunda::de(&lado(&s.em(m.b.comp))?));
                    }
                }
                Some(())
            })();
            if feito.is_none() {
                if !rel.nao_herdadas.contains(&m.name) {
                    rel.nao_herdadas.push(m.name.clone());
                }
                continue;
            }
            novo.name = a.unique_pub(m.kind.label());
            novo.id = a.alloc();
            a.mates.push(novo);
            rel.restricoes += 1;
        }
        for g in &juntos {
            let ids: Vec<Id> = g.comps.iter().filter_map(|c| copia(*c)).collect();
            a.add_rigid(ids);
        }
    }
    rel
}

#[cfg(test)]
mod tests {
    use super::*;
    use fenkra_core::{sketch::Curve, BoolOp, Document, Extent, Extrude, FeatureKind, Hole, HoleKind, OriginPlane, PlaneRef, Sketch, SketchData};

    fn pasta(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("fenkra_reuso_{nome}"));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn extrudar(d: &mut Document, pts: &[[f64; 2]], circulo: Option<f64>, h: f64, para_baixo: bool) {
        let mut s = SketchData::default();
        {
            let mut al = || d.alloc();
            let ids: Vec<Id> = pts.iter().map(|p| s.add_point(&mut al, p[0], p[1])).collect();
            for i in 0..ids.len() {
                s.add_curve(&mut al, Curve::Line { a: ids[i], b: ids[(i + 1) % ids.len()] }, false);
            }
            if let Some(r) = circulo {
                let c = s.add_point(&mut al, 0., 0.);
                s.add_curve(&mut al, Curve::Circle { c, r }, false);
            }
        }
        let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: s }));
        d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind(h.to_string()), reverse: para_baixo, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }));
    }

    /// Placa de 100 × 60 × 10 com quatro furos Ø6,6 passantes num comando só.
    fn placa() -> Document {
        let mut d = Document::new("Placa");
        extrudar(&mut d, &[[0., 0.], [100., 0.], [100., 60.], [0., 60.]], None, 10., false);
        let topo = d.add_offset_plane(PlaneRef::Origin(OriginPlane::XY), "10");
        let mut centros = SketchData::default();
        {
            let mut al = || d.alloc();
            for q in [[20., 15.], [80., 15.], [20., 45.], [80., 45.]] {
                let p = centros.add_point(&mut al, q[0], q[1]);
                centros.add_curve(&mut al, Curve::Point { p }, false);
            }
        }
        let sc = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Datum(topo), data: centros }));
        d.add_feature(FeatureKind::Hole(Hole { sketch: sc, kind: HoleKind::Simples, diameter: "6.6".into(), depth: Extent::ThroughAll, thread: None, thread_modeled: false, standard: None, points: vec![], dir: None, reverse: false, tip: None, taper: "0".into(), left_hand: false, extra: Default::default() }));
        d
    }

    /// Parafuso: cabeça Ø10 × 4 acima de z = 0 e haste Ø6 × 16 abaixo.
    fn parafuso() -> Document {
        let mut d = Document::new("Parafuso");
        extrudar(&mut d, &[], Some(5.), 4., false);
        extrudar(&mut d, &[], Some(3.), 16., true);
        d
    }

    /// Parafuso no furo (20, 15): eixo com eixo, cabeça apoiada no topo e uma distância até a lateral
    /// x = 0. Os outros três furos ficam a (60, 0), (0, 30) e (60, 30). O eixo e o apoio passam para os
    /// três: 6 restrições. A lateral só serve ao furo de mesmo x: mais 1.
    #[test]
    fn um_parafuso_vira_quatro_com_as_restricoes() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let dir = pasta("quatro");
        std::fs::write(dir.join("placa.fkp"), placa().to_json()).unwrap();
        std::fs::write(dir.join("parafuso.fkp"), parafuso().to_json()).unwrap();
        let mut a = Assembly::new("t");
        let base = a.add_component("Placa", NodeKind::Part { path: "placa.fkp".into() }, Placement::default(), None);
        let par = a.add_component("Parafuso", NodeKind::Part { path: "parafuso.fkp".into() }, Placement { origin: [20., 15., 10.], ..Default::default() }, None);
        let mut cache = PartCache::default();
        let mut face = |comp: Id, arq: &str, q: V3| {
            let lp = cache.get(&dir.join(arq), true).unwrap();
            MateRef { comp, geom: load::geom_at(lp.shape.as_ref().unwrap(), q).unwrap(), pick: Some(q), viva: viva_da_face(lp, q) }
        };
        let (furo, haste) = (face(base, "placa.fkp", [23.3, 15., 5.]), face(par, "parafuso.fkp", [3., 0., -8.]));
        let (topo, apoio) = (face(base, "placa.fkp", [50., 5., 10.]), face(par, "parafuso.fkp", [4., 0., 0.]));
        let lateral = face(base, "placa.fkp", [0., 30., 5.]);
        // o eixo do furo e o da haste podem vir do kernel em sentidos contrários: vale o de agora, com a
        // cabeça para cima, senão a coincidência viraria o parafuso contra o apoio
        let flip = solve::sentido_atual(&furo.geom, &a.lugar(base).unwrap(), &haste.geom, &a.lugar(par).unwrap()) == Sentido::Oposto;
        a.add_mate(MateKind::Coincident { flip }, furo, haste);
        a.add_mate(MateKind::Contact, topo, apoio);
        let dist = a.add_mate(MateKind::Distance("20".into()), lateral, haste);
        a.iniciar_medida(dist);
        assert!(solve::solve(&mut a).converged);

        let plano = planejar(&a, Some(&dir), &mut cache, &[par]).unwrap();
        assert_eq!((plano.base, plano.lugares.len()), (base, 3));
        assert!(plano.lugares.iter().all(|l| !l.ocupado));
        let rel = montar(&mut a, Some(&dir), &mut cache, &[par], &plano, &[0, 1, 2]);
        assert_eq!((rel.criados.len(), rel.restricoes), (3, 7), "{rel:?}");
        assert_eq!(rel.nao_herdadas, vec!["Distância".to_string()]);
        let r = solve::solve(&mut a);
        assert!(r.converged, "{:?}", r.failed);
        // cada parafuso só gira no próprio eixo
        assert_eq!(r.dof, 4);
        let mut onde: Vec<[i64; 3]> = rel.criados.iter().map(|c| a.node(*c).unwrap().placement.origin.map(|v| v.round() as i64)).collect();
        onde.sort();
        assert_eq!(onde, vec![[20, 45, 10], [80, 15, 10], [80, 45, 10]]);
        // de novo: todos os furos já têm parafuso
        let plano = planejar(&a, Some(&dir), &mut cache, &[par]).unwrap();
        assert!(plano.lugares.iter().all(|l| l.ocupado));
        assert_eq!(Assembly::from_json(&a.to_json()).unwrap().mates, a.mates);
    }

    #[test]
    fn elemento_que_nao_muda_e_o_que_anda() {
        let topo = Geom::Plane { p: [0., 0., 10.], n: [0., 0., 1.] };
        assert!(nao_muda(&topo, [40., 20., 0.]) && !nao_muda(&topo, [0., 0., 1.]));
        let furo = Geom::Axis { p: [10., 10., 0.], d: [0., 0., 1.] };
        assert!(nao_muda(&furo, [0., 0., 5.]) && !nao_muda(&furo, [40., 0., 0.]));
        assert!(mesma(&deslocada(&furo, [40., 0., 0.]), &Geom::Axis { p: [50., 10., 7.], d: [0., 0., -1.] }));
        assert!(!mesma(&furo, &Geom::Axis { p: [50., 10., 0.], d: [0., 0., 1.] }));
    }

    #[test]
    fn sem_eixo_de_furo_diz_o_que_fazer() {
        let mut a = Assembly::new("t");
        let p = a.add_component("P", NodeKind::Part { path: "p.fkp".into() }, Placement::default(), None);
        let mut c = PartCache::default();
        assert!(planejar(&a, None, &mut c, &[p]).unwrap_err().contains("coincidência"));
        assert!(planejar(&a, None, &mut c, &[]).unwrap_err().contains("parafuso"));
    }
}
