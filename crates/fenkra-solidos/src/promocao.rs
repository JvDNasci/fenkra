// SPDX-License-Identifier: LGPL-2.1-or-later
//! Grava no documento as chaves que o cálculo achou para as referências que só tinham o ponto. O
//! aplicativo faz isso depois de cada cálculo; a linha de comando e o servidor de agentes usam estas funções.

use crate::Promoted;
use fenkra_core::{ChaveAncora, Document, EdgeSel, Feature, FeatureKind, RefKind};

/// Grava em `f` a promoção dele. Só o que é chave: centro de furo e linha guia que mudam de tipo ficam
/// com quem edita o documento.
pub fn gravar(f: &mut Feature, p: &Promoted) {
    match (&mut f.kind, p) {
        (_, Promoted::Ancoras(a)) => f.guardar_ancoras(a),
        (FeatureKind::Fillet(o) | FeatureKind::Chamfer(o), Promoted::Edges(k)) => {
            if matches!(&o.edges, EdgeSel::Edges(m) if m.len() == k.len()) {
                o.keys = k.clone();
            }
        }
        (FeatureKind::SmFlange(a), Promoted::Edges(k)) if k.len() == 1 => a.edge_key = k[0],
        (FeatureKind::SmHem(a), Promoted::Edges(k)) if k.len() == 1 => a.edge_key = k[0],
        (FeatureKind::SmCurveFlange(a), Promoted::Edges(k)) if k.len() == 1 => a.edge_key = k[0],
        (FeatureKind::SmFlangeLoop(a), Promoted::Edges(k)) if k.len() == a.edges.len() => a.edge_keys = k.clone(),
        (FeatureKind::Shell(s), Promoted::Faces(k)) if s.faces.len() == k.len() => s.face_keys = k.clone(),
        (FeatureKind::Draft(d), Promoted::Faces(k)) if d.faces.len() == k.len() => d.face_keys = k.clone(),
        (FeatureKind::Thickness(t), Promoted::Faces(k)) if t.faces.len() == k.len() => t.face_keys = k.clone(),
        _ => {}
    }
}

/// Grava as promoções de um cálculo: as dos comandos e as dos planos de face.
pub fn gravar_todas(doc: &mut Document, promovidas: &std::collections::HashMap<fenkra_core::Id, Promoted>) {
    for f in &mut doc.features {
        if let Some(p) = promovidas.get(&f.id) {
            gravar(f, p);
        }
    }
    for r in &mut doc.references {
        if let (RefKind::FacePlane { key: k @ None, .. }, Some(Promoted::Referencia(ChaveAncora::Face(f)))) = (&mut r.kind, promovidas.get(&r.id)) {
            *k = Some(*f);
        }
    }
}

/// Passa as chaves (e os pontos delas) de `de` para `para`, o mesmo documento com outros valores: a
/// referência segue a aresta ou a face em vez de procurar no ponto antigo.
pub fn levar(de: &Document, para: &mut Document) {
    for f in &mut para.features {
        let Some(a) = de.feature(f.id) else { continue };
        match (&a.kind, &mut f.kind) {
            (FeatureKind::Fillet(x), FeatureKind::Fillet(y)) | (FeatureKind::Chamfer(x), FeatureKind::Chamfer(y)) => {
                y.edges = x.edges.clone();
                y.keys = x.keys.clone();
            }
            (FeatureKind::SmFlange(x), FeatureKind::SmFlange(y)) => (y.edge, y.edge_key) = (x.edge, x.edge_key),
            (FeatureKind::SmHem(x), FeatureKind::SmHem(y)) => (y.edge, y.edge_key) = (x.edge, x.edge_key),
            (FeatureKind::Shell(x), FeatureKind::Shell(y)) => {
                y.faces = x.faces.clone();
                y.face_keys = x.face_keys.clone();
            }
            _ => {}
        }
        f.ancoras = a.ancoras.clone();
    }
    for r in &mut para.references {
        let Some(a) = de.reference(r.id) else { continue };
        if let (RefKind::FacePlane { key: x, .. }, RefKind::FacePlane { key: y, .. }) = (&a.kind, &mut r.kind) {
            *y = *x;
        }
    }
}
