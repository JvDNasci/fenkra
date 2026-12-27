// SPDX-License-Identifier: LGPL-2.1-or-later
//! Referências por geometria (ADR 0010). O arquivo diz "a aresta que passa por este ponto", e o ponto
//! pode ser qualquer um sobre ela: o programa de origem não sabe qual é o nosso ponto médio. O recálculo
//! só aceita o ponto médio a até 0,1 mm, então a leitura acha a aresta e troca o ponto pelo médio. Dali
//! em diante a referência é igual à de um clique, e o primeiro recálculo dá a ela dono e papel.
//!
//! Vale a regra da ADR: sem uma aresta claramente mais perto, nada é escolhido. O ponto fica como veio
//! e o comando sai em "referência perdida".

use fenkra_core::{Document, EdgeKey, EdgeSel, FaceKey, FeatureKind, Id, RefKind, SmCornerClose, SmCornerRelief, SmFlange, SmHem};
use fenkra_kernel::NO_FACE;
use fenkra_solidos::{recompute_cached, BodyResult, Cache, Promoted, Status};

/// Distância máxima do ponto à aresta. A mesma tolerância do recálculo, medida agora na curva inteira.
const TOLERANCIA: f64 = 0.1;
/// Abaixo disso o ponto já é o médio; trocar só traria o arredondamento da malha.
const JA_NO_MEIO: f64 = 1e-3;

/// O que aconteceu com as referências de uma peça lida.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Reancoragem {
    /// pontos trocados pelo médio da aresta achada
    pub reancoradas: usize,
    /// comandos em "referência perdida", com a mensagem
    pub perdidas: Vec<(String, String)>,
}

use serde::{Deserialize, Serialize};

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
}

fn dist_ao_segmento(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let ab = [0, 1, 2].map(|i| b[i] - a[i]);
    let quadrado: f64 = ab.iter().map(|x| x * x).sum();
    if quadrado < 1e-18 {
        return dist(p, a);
    }
    let t = ((0..3).map(|i| (p[i] - a[i]) * ab[i]).sum::<f64>() / quadrado).clamp(0., 1.);
    dist(p, [0, 1, 2].map(|i| a[i] + t * ab[i]))
}

fn meio(b: &BodyResult, e: usize) -> [f64; 3] {
    [0, 1, 2].map(|i| b.mesh.edge_mids[e * 3 + i] as f64)
}

/// Distância de `p` à polilinha da aresta `e`.
fn dist_a_aresta(b: &BodyResult, e: usize, p: [f64; 3]) -> f64 {
    let m = &b.mesh;
    let inicio = m.edge_ranges[e] as usize;
    let fim = m.edge_ranges.get(e + 1).map_or(m.edges.len() / 6, |x| *x as usize);
    m.edges[inicio * 6..fim * 6]
        .chunks_exact(6)
        .map(|s| dist_ao_segmento(p, [s[0] as f64, s[1] as f64, s[2] as f64], [s[3] as f64, s[4] as f64, s[5] as f64]))
        .fold(f64::INFINITY, f64::min)
}

/// Aresta que passa por `p`. Um ponto num vértice fica perto de duas, e aí não há o que decidir.
fn aresta_por_ponto(b: &BodyResult, p: [f64; 3]) -> Option<usize> {
    let mut perto: Vec<(usize, f64)> = (0..b.mesh.edge_ranges.len())
        .filter(|e| b.mesh.edge_faces.get(*e).is_some_and(|f| f[0] != NO_FACE && f[1] != NO_FACE))
        .map(|e| (e, dist_a_aresta(b, e, p)))
        .filter(|(_, d)| *d <= TOLERANCIA)
        .collect();
    perto.sort_by(|x, y| x.1.total_cmp(&y.1));
    match perto.as_slice() {
        [] => None,
        [um] => Some(um.0),
        [a, c, ..] => (c.1 - a.1 > 1e-6 && a.1 <= 0.5 * c.1).then_some(a.0),
    }
}

/// Corpo do coletor como estava antes do comando `i`.
fn corpo_antes(doc: &Document, i: usize, cache: &mut Cache) -> Option<BodyResult> {
    let alvo = doc.features[i].target;
    let mut d = doc.clone();
    d.rollback = i;
    // o ponto do comando é do estado da chapa em que ele foi escolhido
    if let Some(s) = d.sheet.as_mut() {
        s.flat = doc.features[i].flat_space;
    }
    recompute_cached(&d, cache).bodies.into_iter().find(|b| b.collector == alvo)
}

fn mesmo_papel(a: &FaceKey, b: &FaceKey) -> bool {
    a.owner == b.owner && a.role == b.role
}

fn mesma_aresta(a: &EdgeKey, b: &EdgeKey) -> bool {
    (mesmo_papel(&a.a, &b.a) && mesmo_papel(&a.b, &b.b)) || (mesmo_papel(&a.a, &b.b) && mesmo_papel(&a.b, &b.a))
}

fn perdidas(doc: &Document, total: &mut Cache) -> (Vec<(String, String)>, std::collections::HashMap<Id, Promoted>) {
    let r = recompute_cached(doc, total);
    let lista = doc
        .features
        .iter()
        .filter_map(|f| match r.status.get(&f.id) {
            Some(Status::Error(m)) if m.starts_with("referência perdida") => Some((f.name.clone(), m.clone())),
            _ => None,
        })
        .collect();
    (lista, r.promoted)
}

/// Leva os pontos de aresta para o médio da aresta achada e grava as chaves.
pub fn reancorar(doc: &mut Document) -> Reancoragem {
    reancorar_com(doc, &mut Cache::default())
}

/// `reancorar` aproveitando o cálculo de quem chama: `total` guarda a peça inteira, e um assistente
/// que a monta a cada comando não refaz o que já está pronto.
pub fn reancorar_com(doc: &mut Document, total: &mut Cache) -> Reancoragem {
    let cru = doc.clone();
    let (desde, antes) = match total.remontada.take() {
        Some(m) if so_acrescenta(&m.0, &cru) => {
            let (n, r) = (m.0.features.len(), m.0.references.len());
            doc.features.splice(..n, m.1.features);
            doc.references.splice(..r, m.1.references);
            (n, m.2)
        }
        _ => (0, 0),
    };
    let mut r = reancorar_desde(doc, total, desde);
    r.reancoradas += antes;
    total.remontada = Some(Box::new((cru, doc.clone(), r.reancoradas)));
    r
}

/// `nova` é `velha` mais comandos e referências no fim: tudo o que `velha` tem vale igual nela.
fn so_acrescenta(velha: &Document, nova: &Document) -> bool {
    let (n, r) = (velha.features.len(), velha.references.len());
    n <= nova.features.len()
        && r <= nova.references.len()
        && velha.rollback >= n
        && nova.rollback >= n
        && velha.params == nova.params
        && velha.sheet == nova.sheet
        && velha.collectors == nova.collectors
        && velha.features[..] == nova.features[..n]
        && velha.references[..] == nova.references[..r]
}

fn reancorar_desde(doc: &mut Document, total: &mut Cache, desde: usize) -> Reancoragem {
    let mut cache = Cache::default();
    let mut reancoradas = 0;
    for i in desde..doc.features.len() {
        let (FeatureKind::Fillet(o) | FeatureKind::Chamfer(o)) = &doc.features[i].kind else { continue };
        let EdgeSel::Edges(pontos) = &o.edges else { continue };
        let mut novos = pontos.clone();
        let Some(b) = corpo_antes(doc, i, &mut cache) else { continue };
        for p in &mut novos {
            let Some(e) = aresta_por_ponto(&b, *p) else { continue };
            let m = meio(&b, e);
            if dist(m, *p) > JA_NO_MEIO {
                *p = m;
                reancoradas += 1;
            }
        }
        if let FeatureKind::Fillet(o) | FeatureKind::Chamfer(o) = &mut doc.features[i].kind {
            o.edges = EdgeSel::Edges(novos);
        }
    }
    let (lista, chaves) = perdidas(doc, total);
    fenkra_solidos::promocao::gravar_todas(doc, &chaves);
    planos_sobre_furo(doc, total);
    Reancoragem { reancoradas, perdidas: lista }
}

/// Plano de face cuja origem não toca mais material: o furo feito a partir dele tirou justamente aquele
/// ponto. A face é a plana que contém o plano e tem o material mais perto da origem.
fn planos_sobre_furo(doc: &mut Document, total: &mut Cache) {
    let sem_chave = |k: &RefKind| matches!(k, RefKind::FacePlane { key: None, .. });
    if !doc.references.iter().any(|r| sem_chave(&r.kind)) {
        return;
    }
    // a origem é um ponto da peça dobrada
    let mut dobrada = doc.clone();
    if let Some(s) = dobrada.sheet.as_mut() {
        s.flat = false;
    }
    let corpos = recompute_cached(&dobrada, total).bodies;
    let escalar = |a: [f64; 3], b: [f64; 3]| (0..3).map(|i| a[i] * b[i]).sum::<f64>();
    for r in &mut doc.references {
        let RefKind::FacePlane { origin, normal, key: key @ None, .. } = &mut r.kind else { continue };
        let mut melhor: Option<(f64, FaceKey)> = None;
        for b in &corpos {
            let m = &b.mesh;
            for (j, f) in m.face_info.iter().enumerate() {
                let fora = escalar([0, 1, 2].map(|i| f.point[i] - origin[i]), *normal).abs();
                if f.kind != 0 || escalar(f.dir, *normal) < 1. - 1e-6 || fora > TOLERANCIA / 10. {
                    continue;
                }
                let Some(k) = b.face_key(j) else { continue };
                let ini = m.face_ranges[j] as usize;
                let fim = m.face_ranges.get(j + 1).map_or(m.indices.len(), |x| *x as usize);
                let d = m.indices[ini..fim]
                    .iter()
                    .map(|v| dist([0, 1, 2].map(|i| m.positions[3 * *v as usize + i] as f64), *origin))
                    .fold(f64::MAX, f64::min);
                if melhor.is_none_or(|(x, _)| d < x) {
                    melhor = Some((d, k));
                }
            }
        }
        *key = melhor.map(|m| m.1);
    }
}

/// O ponto guardado é o do clique: depois de mudar uma cota ele fica para trás e só a chave segue a
/// aresta. O arquivo não leva chaves, então antes de exportar o ponto volta para onde a aresta está.
pub fn atualizar_pontos(doc: &mut Document) {
    let mut cache = Cache::default();
    for i in 0..doc.features.len() {
        match &doc.features[i].kind {
            FeatureKind::Fillet(o) | FeatureKind::Chamfer(o) if o.keys.iter().any(Option::is_some) => {
                let (EdgeSel::Edges(pontos), chaves) = (&o.edges, o.keys.clone()) else { continue };
                let mut novos = pontos.clone();
                let Some(b) = corpo_antes(doc, i, &mut cache) else { continue };
                for (p, k) in novos.iter_mut().zip(&chaves) {
                    let Some(k) = k else { continue };
                    let candidatas = (0..b.mesh.edge_ranges.len()).filter(|e| b.edge_key(*e).is_some_and(|c| mesma_aresta(&c, k)));
                    if let Some(e) = candidatas.min_by(|x, y| dist(meio(&b, *x), *p).total_cmp(&dist(meio(&b, *y), *p))) {
                        *p = meio(&b, e);
                    }
                }
                if let FeatureKind::Fillet(o) | FeatureKind::Chamfer(o) = &mut doc.features[i].kind {
                    o.edges = EdgeSel::Edges(novos);
                }
            }
            FeatureKind::Shell(s) if s.face_keys.iter().any(Option::is_some) => {
                let (mut novos, chaves) = (s.faces.clone(), s.face_keys.clone());
                let Some(b) = corpo_antes(doc, i, &mut cache) else { continue };
                for (p, k) in novos.iter_mut().zip(&chaves) {
                    let Some(k) = k else { continue };
                    let candidatas = (0..b.mesh.face_info.len()).filter(|j| b.face_key(*j).is_some_and(|c| mesmo_papel(&c, k)));
                    if let Some(j) = candidatas.min_by(|x, y| dist(b.mesh.face_info[*x].point, *p).total_cmp(&dist(b.mesh.face_info[*y].point, *p))) {
                        *p = b.mesh.face_info[j].point;
                    }
                }
                if let FeatureKind::Shell(s) = &mut doc.features[i].kind {
                    s.faces = novos;
                }
            }
            FeatureKind::SmFlange(SmFlange { edge: p, edge_key: Some(k), .. }) | FeatureKind::SmHem(SmHem { edge: p, edge_key: Some(k), .. }) => {
                let Some(b) = corpo_antes(doc, i, &mut cache) else { continue };
                let candidatas = (0..b.mesh.edge_ranges.len()).filter(|e| b.edge_key(*e).is_some_and(|c| mesma_aresta(&c, k)));
                let Some(e) = candidatas.min_by(|x, y| dist(meio(&b, *x), *p).total_cmp(&dist(meio(&b, *y), *p))) else { continue };
                let novo = meio(&b, e);
                if let FeatureKind::SmFlange(SmFlange { edge, .. }) | FeatureKind::SmHem(SmHem { edge, .. }) = &mut doc.features[i].kind {
                    *edge = novo;
                }
            }
            _ => {}
        }
    }
}

/// A mesma peça com outros valores de parâmetro ou de chapa. O arquivo de árvore só guarda pontos, e o
/// ponto antigo não está mais na aresta quando uma cota muda: as referências seguem pelas chaves da peça de
/// antes, e o ponto de cada uma vai para onde a aresta ou a face está agora. Sem isto a aba dizia
/// "referência perdida" a cada mudança de largura.
pub fn seguir(antes: &Document, doc: &mut Document, total: &mut Cache) {
    fenkra_solidos::promocao::levar(antes, doc);
    atualizar_pontos(doc);
    cantos_seguem(antes, doc);
    let planos: Vec<_> = recompute_cached(doc, total).planes;
    let abas: Vec<_> = doc.features.iter().filter_map(|f| Some((f.id, passo_da_aba(antes, doc, f.id)?))).collect();
    for r in &mut doc.references {
        if let RefKind::FacePlane { origin, normal, key: Some(k), .. } = &mut r.kind {
            let Some(p) = planos.iter().find(|p| p.id == Some(r.id)) else { continue };
            // o cálculo só anda na normal; na aba inclinada que foi para o lado, isso escorrega a origem ao
            // longo da parede. O passo da aresta da aba leva a origem ao mesmo lugar da parede
            let anda = |v: [f64; 3]| (0..3).map(|i| v[i] * normal[i]).sum::<f64>();
            let na_normal = anda([0, 1, 2].map(|i| p.frame.origin[i] - origin[i]));
            *origin = match abas.iter().find(|a| a.0 == k.owner) {
                Some((_, d)) if (anda(*d) - na_normal).abs() < 1e-3 => [0, 1, 2].map(|i| origin[i] + d[i]),
                _ => p.frame.origin,
            };
        }
    }
}

/// O vértice do canto fechado e do alívio fica no cruzamento das arestas de duas abas e anda com elas.
fn cantos_seguem(antes: &Document, doc: &mut Document) {
    let abas: Vec<_> = antes.features.iter().filter_map(|f| Some((aresta_da_aba(antes, f.id)?, passo_da_aba(antes, doc, f.id)?))).collect();
    let escalar = |a: [f64; 3], b: [f64; 3]| (0..3).map(|i| a[i] * b[i]).sum::<f64>();
    for f in &mut doc.features {
        let (FeatureKind::SmCornerClose(SmCornerClose { at, .. }) | FeatureKind::SmCornerRelief(SmCornerRelief { at, .. })) = &mut f.kind else { continue };
        let no_canto: Vec<_> = abas
            .iter()
            .filter(|((p, e), _)| {
                let v = [0, 1, 2].map(|i| at[i] - p[i]);
                let s = escalar(v, *e);
                (0..3).map(|i| (v[i] - s * e[i]).powi(2)).sum::<f64>().sqrt() < TOLERANCIA
            })
            .collect();
        let passo = match no_canto.as_slice() {
            [] => continue,
            [(_, d)] => *d,
            [((_, ea), da), resto @ ..] => {
                // desliza sobre a primeira aresta até cair na outra
                let Some(((_, eb), db)) = resto.iter().find(|((_, e), _)| escalar(*e, *ea).abs() < 0.999) else { continue };
                let w = fenkra_kernel::cross(fenkra_kernel::cross(*ea, *eb), *eb);
                let s = escalar([0, 1, 2].map(|i| db[i] - da[i]), w) / escalar(*ea, w);
                [0, 1, 2].map(|i| da[i] + s * ea[i])
            }
        };
        *at = [0, 1, 2].map(|i| at[i] + passo[i]);
    }
}

/// Ponto e direção da aresta em que a aba nasce.
fn aresta_da_aba(d: &Document, aba: Id) -> Option<([f64; 3], [f64; 3])> {
    let FeatureKind::SmFlange(SmFlange { edge, edge_key: Some(k), .. }) = &d.feature(aba)?.kind else { return None };
    let e = fenkra_kernel::cross(k.a.normal_or_axis, k.b.normal_or_axis);
    let l = e.iter().map(|c| c * c).sum::<f64>().sqrt();
    (l > 1e-6).then(|| (*edge, e.map(|c| c / l)))
}

/// Quanto a aresta de uma aba andou de um documento para o outro, sem o que é ao longo da própria aresta
/// (o ponto guardado fica no meio dela e anda quando ela cresce).
fn passo_da_aba(antes: &Document, doc: &Document, aba: Id) -> Option<[f64; 3]> {
    let ((a, e), (b, _)) = (aresta_da_aba(antes, aba)?, aresta_da_aba(doc, aba)?);
    let d = [0, 1, 2].map(|i| b[i] - a[i]);
    let ao_longo: f64 = (0..3).map(|i| d[i] * e[i]).sum();
    Some([0, 1, 2].map(|i| d[i] - ao_longo * e[i]))
}
