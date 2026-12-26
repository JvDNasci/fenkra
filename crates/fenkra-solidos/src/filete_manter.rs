// SPDX-License-Identifier: LGPL-2.1-or-later
//! B494, "manter recursos": filete constante que passa por cima da boca de um furo ou do pé de um
//! ressalto.
//!
//! Como funciona no kernel: o OpenCASCADE não tem essa opção no filete. O caminho é apagar as faces
//! dos recursos alcançados (a face hospedeira se fecha), filetar a peça lisa e devolver os recursos por
//! booleana: o que era material a mais volta por união, com o apoio refeito até a superfície do filete,
//! e o que era vazio volta por corte.

use super::*;

pub(crate) fn aplicar(b: &Shape, owners: &[Id], roles: &[i32], mids: &[[f64; 3]], r: f64, tol: f64, fid: Id) -> Result<Option<(Body, Option<String>)>, String> {
    let k = |e: KernelError| e.0;
    let (pontos, pes) = b.fillet_features(mids, r).map_err(k)?;
    if pontos.is_empty() {
        return Ok(None);
    }
    let (base, out) = b.defeature_tagged(&pontos, &tags_for(owners)).map_err(k)?;
    let (base, bo, br) = remap_body(base, owners, roles, &out, fid);
    let a_mais = b.boolean(&base, Bool::Cut).map_err(k)?;
    let vazios = base.boolean(b, Bool::Cut).map_err(k)?;
    // ADR 0165: o filete da peça lisa passa pela mesma conferência e pelas mesmas camadas do comum
    let etiquetas = tags_for(&bo);
    let pedido = filete_camadas::Pedido::constante(r, mids, tol);
    let (s, out, aviso) = filete_camadas::aceitar(&base, base.edges_tagged(r, mids, tol, false, &etiquetas), &pedido, true, &etiquetas)
        .map_err(|e| format!("o filete não coube nem sem os recursos: {}", e.0))?;
    let mut corpo = remap_body(s, &bo, &br, &out, fid);
    let mut junta = |ferramenta: &Shape, op: Bool| -> Result<(), String> {
        if ferramenta.face_count() > 0 {
            let (s, out) = corpo.0.boolean_tagged(ferramenta, op, &tags_for(&corpo.1)).map_err(k)?;
            corpo = remap_body(s, &corpo.1, &corpo.2, &out, fid);
        }
        Ok(())
    };
    junta(&a_mais, Bool::Fuse)?;
    if pes.face_count() > 0 {
        junta(&pes.boolean(&base, Bool::Common).map_err(k)?, Bool::Fuse)?;
    }
    junta(&vazios, Bool::Cut)?;
    // os recursos voltaram por booleana: a peça pronta também é conferida
    let aviso = aviso.or_else(|| (!corpo.0.is_valid()).then(|| filete_camadas::Defeito::Invalido.texto().to_string()));
    Ok(Some((corpo, aviso)))
}
