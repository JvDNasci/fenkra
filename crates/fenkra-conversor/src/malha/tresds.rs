// SPDX-License-Identifier: LGPL-2.1-or-later
//! 3DS (B600): blocos binários aninhados, cada um com um código de 2 bytes e o tamanho em 4. Leva
//! malhas, nomes curtos e cor difusa. Não declara unidade e não tem árvore que valha para uma peça.
//!
//! Os índices têm 16 bits: um objeto não passa de 65 535 vértices nem de 65 535 triângulos. A gravação
//! recusa a malha maior, em vez de cortá-la em cascas abertas.

use super::{erro, Cena, Malha};
use crate::ErroConv;
use std::collections::{BTreeMap, HashMap, HashSet};

const PRINCIPAL: u16 = 0x4d4d;
const VERSAO: u16 = 0x0002;
const EDITOR: u16 = 0x3d3d;
const MATERIAL: u16 = 0xafff;
const MAT_NOME: u16 = 0xa000;
const MAT_DIFUSA: u16 = 0xa020;
const MAT_TRANSPARENCIA: u16 = 0xa050;
const MAT_TEXTURA: u16 = 0xa200;
const COR_FRACAO: [u16; 2] = [0x0010, 0x0013];
const COR_BYTES: [u16; 2] = [0x0011, 0x0012];
const POR_CENTO: u16 = 0x0030;
const POR_CENTO_FRACAO: u16 = 0x0031;
const OBJETO: u16 = 0x4000;
const TRIMALHA: u16 = 0x4100;
const VERTICES: u16 = 0x4110;
const FACES: u16 = 0x4120;
const FACES_MATERIAL: u16 = 0x4130;
const LUZ: u16 = 0x4600;
const CAMERA: u16 = 0x4700;
const ANIMACAO: u16 = 0xb000;

/// Maior quantidade que cabe num índice.
const TETO: usize = u16::MAX as usize;

fn ruim(m: &str) -> ErroConv {
    erro("3DS", m)
}

fn u16_em(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i.checked_add(2)?)?.try_into().ok()?))
}

fn f32_em(b: &[u8], i: usize) -> Option<f32> {
    Some(f32::from_le_bytes(b.get(i..i.checked_add(4)?)?.try_into().ok()?))
}

pub(crate) fn parece(b: &[u8]) -> bool {
    let tamanho = b.get(2..6).and_then(|x| x.try_into().ok()).map(u32::from_le_bytes).unwrap_or(0) as usize;
    u16_em(b, 0) == Some(PRINCIPAL) && (6..=b.len()).contains(&tamanho) && matches!(u16_em(b, 6), Some(VERSAO | EDITOR | ANIMACAO))
}

/// Blocos de um trecho. Tamanho que passa do pai é arquivo cortado.
fn blocos(b: &[u8]) -> Result<Vec<(u16, &[u8])>, ErroConv> {
    let (mut v, mut i) = (Vec::new(), 0);
    while i + 6 <= b.len() {
        let codigo = u16::from_le_bytes([b[i], b[i + 1]]);
        let n = u32::from_le_bytes([b[i + 2], b[i + 3], b[i + 4], b[i + 5]]) as usize;
        let corpo = if n < 6 { None } else { b.get(i + 6..i.saturating_add(n)) };
        v.push((codigo, corpo.ok_or_else(|| ruim("bloco maior que o arquivo: ele está cortado ou corrompido"))?));
        i += n;
    }
    Ok(v)
}

/// Texto até o zero, e o que vem depois dele.
fn texto(b: &[u8]) -> Result<(String, &[u8]), ErroConv> {
    let fim = b.iter().position(|c| *c == 0).ok_or_else(|| ruim("nome sem fim"))?;
    Ok((String::from_utf8_lossy(&b[..fim]).trim().to_string(), &b[fim + 1..]))
}

/// Cor de um bloco de cor. Vale o primeiro valor: os outros repetem a mesma cor com correção de brilho.
fn cor(b: &[u8]) -> Result<Option<[f32; 3]>, ErroConv> {
    for (codigo, c) in blocos(b)? {
        if COR_BYTES.contains(&codigo) && c.len() >= 3 {
            return Ok(Some([c[0], c[1], c[2]].map(|v| f32::from(v) / 255.)));
        }
        if COR_FRACAO.contains(&codigo) {
            if let (Some(r), Some(g), Some(a)) = (f32_em(c, 0), f32_em(c, 4), f32_em(c, 8)) {
                return Ok(Some([r, g, a].map(|v| if v.is_finite() { v.clamp(0., 1.) } else { 0.8 })));
            }
        }
    }
    Ok(None)
}

fn material(b: &[u8], c: &mut Cena, nomes: &mut HashMap<String, usize>) -> Result<(), ErroConv> {
    let (mut nome, mut tinta, mut opaco) = (String::new(), [0.8f32; 3], 1f32);
    for (codigo, corpo) in blocos(b)? {
        match codigo {
            MAT_NOME => nome = texto(corpo)?.0,
            MAT_DIFUSA => tinta = cor(corpo)?.unwrap_or(tinta),
            MAT_TRANSPARENCIA => {
                for (k, v) in blocos(corpo)? {
                    let parte = match k {
                        POR_CENTO => u16_em(v, 0).map(|p| f32::from(p) / 100.),
                        POR_CENTO_FRACAO => f32_em(v, 0).map(|p| p / 100.),
                        _ => None,
                    };
                    if let Some(p) = parte.filter(|p| p.is_finite()) {
                        opaco = 1. - p.clamp(0., 1.);
                    }
                }
            }
            MAT_TEXTURA => c.ignorar("textura", 1),
            _ => {}
        }
    }
    let i = c.material(&nome, [tinta[0], tinta[1], tinta[2], opaco]);
    nomes.insert(nome, i);
    Ok(())
}

/// Uma malha por material do objeto. O nó junta todas, e o corpo continua um só.
fn trimalha(nome: &str, b: &[u8], c: &mut Cena, materiais: &HashMap<String, usize>) -> Result<(), ErroConv> {
    let (mut pos, mut tris, mut dono): (Vec<[f64; 3]>, Vec<[u32; 3]>, Vec<Option<usize>>) = Default::default();
    for (codigo, corpo) in blocos(b)? {
        match codigo {
            VERTICES => {
                let n = usize::from(u16_em(corpo, 0).ok_or_else(|| ruim("lista de vértices cortada"))?);
                let dados = corpo.get(2..2 + n * 12).ok_or_else(|| ruim("lista de vértices cortada"))?;
                pos = dados.chunks_exact(12).map(|q| [0, 4, 8].map(|k| f64::from(f32::from_le_bytes([q[k], q[k + 1], q[k + 2], q[k + 3]])))).collect();
            }
            FACES => {
                let n = usize::from(u16_em(corpo, 0).ok_or_else(|| ruim("lista de faces cortada"))?);
                let dados = corpo.get(2..2 + n * 8).ok_or_else(|| ruim("lista de faces cortada"))?;
                tris = dados.chunks_exact(8).map(|q| [0, 2, 4].map(|k| u32::from(u16::from_le_bytes([q[k], q[k + 1]])))).collect();
                dono = vec![None; n];
                for (k, v) in blocos(&corpo[2 + n * 8..])? {
                    if k != FACES_MATERIAL {
                        continue;
                    }
                    let (qual, resto) = texto(v)?;
                    let m = materiais.get(&qual).copied();
                    c.ignorar("material sem definição", usize::from(m.is_none()));
                    let quantas = usize::from(u16_em(resto, 0).ok_or_else(|| ruim("lista de materiais cortada"))?);
                    for q in resto.get(2..2 + quantas * 2).ok_or_else(|| ruim("lista de materiais cortada"))?.chunks_exact(2) {
                        let i = usize::from(u16::from_le_bytes([q[0], q[1]]));
                        *dono.get_mut(i).ok_or_else(|| ruim("material em face inexistente"))? = m;
                    }
                }
            }
            _ => {}
        }
    }
    if tris.is_empty() {
        return Ok(());
    }
    Malha { pos: pos.clone(), tris: tris.clone(), ..Default::default() }.conferir("3DS")?;
    let mut grupos: BTreeMap<Option<usize>, Vec<[u32; 3]>> = BTreeMap::new();
    for (t, d) in tris.into_iter().zip(dono) {
        grupos.entry(d).or_default().push(t);
    }
    let mut no = super::No::novo(nome);
    for (material, tris) in grupos {
        let mut novo: HashMap<u32, u32> = HashMap::new();
        let mut m = Malha { nome: nome.into(), material, ..Default::default() };
        for t in tris {
            let t = t.map(|v| {
                *novo.entry(v).or_insert_with(|| {
                    m.pos.push(pos[v as usize]);
                    (m.pos.len() - 1) as u32
                })
            });
            m.tris.push(t);
        }
        no.malhas.push(c.malhas.len());
        c.malhas.push(m);
    }
    c.nos.push(no);
    c.raizes.push(c.nos.len() - 1);
    Ok(())
}

pub(crate) fn ler(b: &[u8]) -> Result<Cena, ErroConv> {
    let topo = blocos(b)?;
    let Some((PRINCIPAL, corpo)) = topo.first().copied() else { return Err(ruim("o arquivo não começa com o bloco principal")) };
    let mut c = Cena::default();
    for (codigo, corpo) in blocos(corpo)? {
        match codigo {
            EDITOR => {
                let partes = blocos(corpo)?;
                let mut nomes = HashMap::new();
                for (_, m) in partes.iter().filter(|(k, _)| *k == MATERIAL) {
                    material(m, &mut c, &mut nomes)?;
                }
                for (_, o) in partes.iter().filter(|(k, _)| *k == OBJETO) {
                    let (nome, resto) = texto(o)?;
                    for (k, corpo) in blocos(resto)? {
                        match k {
                            TRIMALHA => trimalha(&nome, corpo, &mut c, &nomes)?,
                            LUZ => c.ignorar("luz", 1),
                            CAMERA => c.ignorar("câmera", 1),
                            _ => {}
                        }
                    }
                }
            }
            ANIMACAO => c.ignorar("animação", 1),
            _ => {}
        }
    }
    Ok(c)
}

fn bloco(codigo: u16, corpo: &[u8]) -> Result<Vec<u8>, ErroConv> {
    let n = u32::try_from(corpo.len() + 6).map_err(|_| ErroConv::Gravacao("3DS: arquivo maior que 4 GB".into()))?;
    let mut v = codigo.to_le_bytes().to_vec();
    v.extend_from_slice(&n.to_le_bytes());
    v.extend_from_slice(corpo);
    Ok(v)
}

/// Nome curto, em ASCII e sem repetir: o formato reserva 10 letras ao objeto e 16 ao material.
fn curto(nome: &str, teto: usize, usados: &mut HashSet<String>) -> String {
    let limpo: String = nome.chars().map(|c| if c.is_ascii_graphic() { c } else { '_' }).take(teto).collect();
    let limpo = if limpo.is_empty() { "Peca".to_string() } else { limpo };
    let mut tentativa = limpo.clone();
    let mut i = 1;
    while !usados.insert(tentativa.clone()) {
        i += 1;
        let fim = i.to_string();
        let base: String = limpo.chars().take(teto - fim.len()).collect();
        tentativa = format!("{base}{fim}");
    }
    tentativa
}

fn com_zero(t: &str) -> Vec<u8> {
    let mut v = t.as_bytes().to_vec();
    v.push(0);
    v
}

pub(crate) fn gravar(cena: &Cena, mm: f64) -> Result<Vec<u8>, ErroConv> {
    let mut editor = bloco(0x3d3e, &3u32.to_le_bytes())?;
    let mut usados = HashSet::new();
    let nomes: Vec<String> = cena.materiais.iter().map(|m| curto(&m.nome, 16, &mut usados)).collect();
    for (m, nome) in cena.materiais.iter().zip(&nomes) {
        let k = m.cor.map(|v| (v.clamp(0., 1.) * 255.).round() as u8);
        let mut corpo = bloco(MAT_NOME, &com_zero(nome))?;
        corpo.extend(bloco(MAT_DIFUSA, &bloco(COR_BYTES[0], &k[..3])?)?);
        let transparente = ((1. - m.cor[3].clamp(0., 1.)) * 100.).round() as u16;
        corpo.extend(bloco(MAT_TRANSPARENCIA, &bloco(POR_CENTO, &transparente.to_le_bytes())?)?);
        editor.extend(bloco(MATERIAL, &corpo)?);
    }
    let mut usados = HashSet::new();
    for m in cena.no_lugar() {
        let s = m.soldada();
        if s.pos.len() > TETO || s.tris.len() > TETO {
            return Err(ErroConv::Gravacao(format!("3DS: '{}' tem {} vértices e {} triângulos, e o formato para em {TETO} por peça: aumente o desvio da malha ou use 3MF, OBJ ou GLB", m.nome, s.pos.len(), s.tris.len())));
        }
        if s.tris.is_empty() {
            continue;
        }
        let mut v = (s.pos.len() as u16).to_le_bytes().to_vec();
        for x in s.pos.iter().flatten() {
            v.extend_from_slice(&((x / mm) as f32).to_le_bytes());
        }
        let mut f = (s.tris.len() as u16).to_le_bytes().to_vec();
        for t in &s.tris {
            for i in t {
                f.extend_from_slice(&(*i as u16).to_le_bytes());
            }
            // as três arestas visíveis
            f.extend_from_slice(&7u16.to_le_bytes());
        }
        if let Some(nome) = s.material.and_then(|i| nomes.get(i)) {
            let mut g = com_zero(nome);
            g.extend_from_slice(&(s.tris.len() as u16).to_le_bytes());
            for i in 0..s.tris.len() as u16 {
                g.extend_from_slice(&i.to_le_bytes());
            }
            f.extend(bloco(FACES_MATERIAL, &g)?);
        }
        let mut malha = bloco(VERTICES, &v)?;
        malha.extend(bloco(FACES, &f)?);
        let mut objeto = com_zero(&curto(&m.nome, 10, &mut usados));
        objeto.extend(bloco(TRIMALHA, &malha)?);
        editor.extend(bloco(OBJETO, &objeto)?);
    }
    let mut corpo = bloco(VERSAO, &3u32.to_le_bytes())?;
    corpo.extend(bloco(EDITOR, &editor)?);
    bloco(PRINCIPAL, &corpo)
}

#[cfg(test)]
mod testes {
    use super::*;
    use fenkra_malha::cena::cubo;

    fn cena() -> Cena {
        let mut c = Cena::default();
        for (i, tinta) in [[1., 0., 0., 1.], [0., 0., 1., 0.5]].into_iter().enumerate() {
            let mut m = cubo("Peça de nome comprido", 10.);
            m.material = Some(c.material(&format!("Cor {i}"), tinta));
            let n = c.raiz_com(m);
            c.nos[n].local[3] = 50. * i as f64;
        }
        c
    }

    #[test]
    fn duas_pecas_voltam_no_lugar_com_cor_e_nome_que_nao_repete() {
        let b = gravar(&cena(), 1.).unwrap();
        assert!(parece(&b));
        let v = ler(&b).unwrap();
        let l = v.no_lugar();
        assert_eq!(l.len(), 2);
        assert!(l.iter().all(|m| (m.volume() - 1000.).abs() < 1e-6));
        assert_eq!(l[1].caixa().unwrap().1, [60., 10., 10.]);
        assert_eq!(v.cor_de(&v.malhas[0]), Some([1., 0., 0., 1.]));
        assert_eq!(v.cor_de(&v.malhas[1]).unwrap()[3], 0.5);
        assert_ne!(v.nos[0].nome, v.nos[1].nome);
    }

    #[test]
    fn qualquer_corte_ou_byte_trocado_nao_derruba() {
        let b = gravar(&cena(), 1.).unwrap();
        for n in 0..b.len() {
            assert!(ler(&b[..n]).is_err(), "cortado em {n}");
            let mut t = b.clone();
            t[n] ^= 0xff;
            let _ = ler(&t);
        }
    }

    #[test]
    fn peca_acima_de_65535_vertices_e_recusada_com_orientacao() {
        let mut m = Malha { nome: "Grande".into(), ..Default::default() };
        m.pos = (0..65_538).map(|i| [f64::from(i), f64::from(i % 7), 0.]).collect();
        m.tris = (0..21_846u32).map(|i| [i * 3, i * 3 + 1, i * 3 + 2]).collect();
        let mut c = Cena::default();
        c.raiz_com(m);
        let e = gravar(&c, 1.).unwrap_err();
        assert!(e.to_string().contains("desvio da malha"), "{e}");
    }
}
