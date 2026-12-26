// SPDX-License-Identifier: LGPL-2.1-or-later
//! Filete em camadas (ADR 0156): o que se tenta quando o filete comum do kernel falha.
//!
//! O caminho de sempre vem primeiro, então peça que já funcionava não muda. Depois: a peça preparada
//! (faces iguais unidas, arestas minúsculas fora, tolerâncias refeitas), outra ordem das arestas, uma
//! aresta por vez, a seção exata entre as duas faces e, por último, um raio um fio menor. Só vale sólido
//! válido, e quem chama recebe a frase que diz o que foi feito.

use super::*;

/// Sólido válido e que mudou de volume em relação a `v0`.
fn serve(s: &Shape, v0: f64) -> bool {
    let v = s.mass().volume;
    v > 0. && (v - v0).abs() > 1e-9 * v0.abs() && s.is_valid()
}

/// Filete entre duas faces. Com aresta comum, o do kernel primeiro; sem ela, a esfera que rola entre as
/// duas. `lado`: 0 automático, 1 só o que soma material, 2 só o que tira.
pub(crate) fn entre_faces(b: &Shape, a: [f64; 3], c: [f64; 3], r: f64, lado: u8, tags: &[i32]) -> Result<(Shape, Vec<i32>, Option<String>), String> {
    let v0 = b.mass().volume;
    let comum = b.face_face_fillet_tagged(a, c, r, tags);
    match comum {
        Ok((s, out)) => {
            let soma = s.mass().volume > v0;
            if (lado == 1 && !soma) || (lado == 2 && soma) {
                return Err("entre estas faces a esfera só cabe do outro lado: volte para o lado automático".into());
            }
            Ok((s, out, None))
        }
        Err(e) => {
            let vizinhas = !e.0.contains("não se encontram");
            match b.filete_faces_tagged(a, c, r, lado, tags) {
                Ok((s, out, como)) if serve(&s, v0) => {
                    let aviso = if vizinhas {
                        "o filete foi construído pela seção exata entre as faces: confira as pontas"
                    } else if como == 1 {
                        "Experimental: as faces entre as duas escolhidas saíram e o vão foi preenchido; confira a forma"
                    } else {
                        "Experimental: filete de esfera que rola entre as duas faces; confira se não ficou vazio por baixo dele"
                    };
                    Ok((s, out, Some(aviso.into())))
                }
                // o motivo do kernel leva à busca do maior raio, que já existia
                _ if vizinhas => Err(e.0),
                Ok(_) => Err("o filete entre as faces não deixou um sólido válido: mude o raio".into()),
                Err(e) => Err(e.0),
            }
        }
    }
}

