// SPDX-License-Identifier: LGPL-2.1-or-later
//! Filete em camadas (ADR 0156): o que se tenta quando o filete comum do kernel falha.
//!
//! O caminho de sempre vem primeiro, então peça que já funcionava não muda. Depois: a peça preparada
//! (faces iguais unidas, arestas minúsculas fora, tolerâncias refeitas), outra ordem das arestas, uma
//! aresta por vez, a seção exata entre as duas faces e, por último, um raio um fio menor. Só vale sólido
//! válido, e quem chama recebe a frase que diz o que foi feito.

use super::*;

/// Arestas menores que isto saem na preparação (mm).
const MINIMA: f64 = 1e-3;
/// Raio aproximado por dentro: 0,01% menor.
const FIO: f64 = 0.9999;

type Peca = (Shape, Vec<i32>);

/// Sólido válido e que mudou de volume em relação a `v0`.
fn serve(s: &Shape, v0: f64) -> bool {
    let v = s.mass().volume;
    v > 0. && (v - v0).abs() > 1e-9 * v0.abs() && s.is_valid()
}

/// As mesmas arestas em outra versão da peça: a que passa por cada ponto. `None` se alguma sumiu.
fn mesmas_arestas(s: &Shape, mids: &[[f64; 3]]) -> Option<Vec<[f64; 3]>> {
    let topo = s.topology().ok()?;
    mids.iter()
        .map(|p| match s.edges_through(*p, MINIMA).ok()?[..] {
            [e] => topo.edge_mids.get(e).copied(),
            _ => None,
        })
        .collect()
}

fn todas(b: &Shape, r: f64, mids: &[[f64; 3]], tol: f64, tags: &[i32], v0: f64) -> Option<Peca> {
    b.edges_tagged(r, mids, tol, false, tags).ok().filter(|(s, _)| serve(s, v0))
}

/// A seção exata na aresta que passa por `p`, quando as duas faces dela só se encontram ali.
fn exata(b: &Shape, r: f64, p: [f64; 3], tags: &[i32]) -> Option<Peca> {
    let topo = b.topology().ok()?;
    let [e] = b.edges_through(p, MINIMA).ok()?[..] else { return None };
    let [x, y] = *topo.edge_faces.get(e)?;
    if x == y || x == fenkra_kernel::NO_FACE || y == fenkra_kernel::NO_FACE {
        return None;
    }
    if topo.edge_faces.iter().filter(|f| **f == [x, y] || **f == [y, x]).count() != 1 {
        return None;
    }
    let (s, out, _) = b.filete_faces_tagged(topo.faces.get(x as usize)?.point, topo.faces.get(y as usize)?.point, r, 0, tags).ok()?;
    Some((s, out))
}

/// Uma aresta por vez, da peça de agora para a próxima; onde o kernel falha, a seção exata.
fn uma_a_uma(b: &Shape, r: f64, mids: &[[f64; 3]], tol: f64, tags: &[i32]) -> Option<(Peca, bool)> {
    let (mut s, mut t, mut usou_exata) = (b.clone(), tags.to_vec(), false);
    for p in mids {
        // se ela já saiu com a vizinha tangente, este caminho para aqui
        let m = mesmas_arestas(&s, std::slice::from_ref(p))?;
        let v = s.mass().volume;
        (s, t) = match todas(&s, r, &m, tol, &t, v) {
            Some(x) => x,
            None => {
                usou_exata = true;
                exata(&s, r, m[0], &t).filter(|(x, _)| serve(x, v))?
            }
        };
    }
    Some(((s, t), usou_exata))
}

/// Outros caminhos para um filete de raio constante que falhou. Devolve a peça, as etiquetas e o aviso.
pub(crate) fn insistir(b: &Shape, r: f64, mids: &[[f64; 3]], tol: f64, tags: &[i32]) -> Option<(Shape, Vec<i32>, String)> {
    if r <= 0. || mids.is_empty() {
        return None;
    }
    let v0 = b.mass().volume;
    // preparar não pode mudar a peça: mesmo volume
    let preparada = b.filete_preparar_tagged(MINIMA, tags).ok().filter(|(p, _)| (p.mass().volume - v0).abs() <= 1e-6 * v0.abs()).and_then(|(p, t)| mesmas_arestas(&p, mids).map(|m| (p, t, m)));
    if let Some((s, t)) = preparada.as_ref().and_then(|(p, t, m)| todas(p, r, m, tol, t, v0)) {
        return Some((s, t, "a peça foi ajustada para o filete caber: faces iguais unidas e tolerâncias refeitas, sem mudar a forma".into()));
    }
    if mids.len() > 1 {
        let inverso: Vec<[f64; 3]> = mids.iter().rev().copied().collect();
        if let Some((s, t)) = todas(b, r, &inverso, tol, tags, v0) {
            return Some((s, t, "o filete só saiu com as arestas em outra ordem: confira os cantos".into()));
        }
    }
    if let Some(((s, t), exata)) = uma_a_uma(b, r, mids, tol, tags) {
        let como = if exata { "o filete foi construído pela seção exata entre as faces" } else { "o filete foi feito uma aresta por vez" };
        return Some((s, t, format!("{como}: confira os cantos")));
    }
    let menor = todas(b, r * FIO, mids, tol, tags, v0).or_else(|| preparada.as_ref().and_then(|(p, t, m)| todas(p, r * FIO, m, tol, t, v0)));
    menor.map(|(s, t)| (s, t, format!("o raio exato não fechou; foi usado {:.4} mm, 0,01% menor", r * FIO)))
}

/// Filete entre duas faces. Com aresta comum, o do kernel primeiro; sem ela, a esfera que rola entre as
/// duas. `lado`: 0 automático, 1 só o que soma material, 2 só o que tira. No erro, `true` diz que o filete
/// da aresta comum falhou, e então vale procurar o maior raio que cabe.
pub(crate) fn entre_faces(b: &Shape, a: [f64; 3], c: [f64; 3], r: f64, lado: u8, tags: &[i32]) -> Result<(Shape, Vec<i32>, Option<String>), (String, bool)> {
    let v0 = b.mass().volume;
    let comum = b.face_face_fillet_tagged(a, c, r, tags);
    match comum {
        Ok((s, out)) => {
            let soma = s.mass().volume > v0;
            if (lado == 1 && !soma) || (lado == 2 && soma) {
                return Err(("entre estas faces a esfera só cabe do outro lado: volte para o lado automático".into(), false));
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
                _ if vizinhas => Err((e.0, true)),
                Ok(_) => Err(("o filete entre as faces não deixou um sólido válido: mude o raio".into(), false)),
                Err(e) => Err((e.0, false)),
            }
        }
    }
}

/// O filete sem documento, para o banco de casos: com `camadas` falso, só o caminho de sempre.
pub fn por_arestas(b: &Shape, r: f64, mids: &[[f64; 3]], camadas: bool) -> Result<(Shape, Option<String>), String> {
    let tags = vec![0; b.face_count() as usize];
    let tol = b.bbox().map_or(1., |(a, c)| geo3d::dist(a, c) * 0.05).max(1.);
    match b.edges_tagged(r, mids, tol, false, &tags) {
        Ok((s, _)) => Ok((s, None)),
        Err(e) if !camadas => Err(e.0),
        Err(e) => insistir(b, r, mids, tol, &tags).map(|(s, _, a)| (s, Some(a))).ok_or(e.0),
    }
}

/// Idem, entre duas faces.
pub fn por_faces(b: &Shape, a: [f64; 3], c: [f64; 3], r: f64, camadas: bool) -> Result<(Shape, Option<String>), String> {
    let tags = vec![0; b.face_count() as usize];
    if camadas {
        entre_faces(b, a, c, r, 0, &tags).map(|(s, _, a)| (s, a)).map_err(|e| e.0)
    } else {
        b.face_face_fillet_tagged(a, c, r, &tags).map(|(s, _)| (s, None)).map_err(|e| e.0)
    }
}
