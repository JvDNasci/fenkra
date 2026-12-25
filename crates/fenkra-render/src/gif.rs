// SPDX-License-Identifier: LGPL-2.1-or-later
//! Gravador de GIF animado próprio: paleta por corte pela mediana, pontilhado ordenado (parado entre
//! quadros, para não cintilar) e compressão LZW, conforme a especificação GIF89a.

use crate::imagem::Imagem;
use std::collections::HashMap;
use std::io::{self, Write};

const CORES: usize = 256;
const BAYER: [[i32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// Paleta para um conjunto de quadros (ou amostra deles).
pub fn paleta(amostras: &[&Imagem]) -> Vec<[u8; 3]> {
    let mut h: HashMap<[u8; 3], u32> = HashMap::new();
    for im in amostras {
        for p in im.rgba.chunks_exact(4) {
            *h.entry([p[0] & 0xf8, p[1] & 0xf8, p[2] & 0xf8]).or_insert(0) += 1;
        }
    }
    let mut caixas: Vec<Vec<([u8; 3], u32)>> = vec![h.into_iter().collect()];
    caixas[0].sort_unstable();
    while caixas.len() < CORES {
        // parte a caixa de maior peso × extensão
        let medida = |c: &[([u8; 3], u32)]| {
            (0..3)
                .map(|k| {
                    let (lo, hi) = c.iter().fold((255u8, 0u8), |(a, b), x| (a.min(x.0[k]), b.max(x.0[k])));
                    ((hi.saturating_sub(lo)) as u64, k)
                })
                .max()
                .unwrap()
        };
        let Some((i, k)) = caixas
            .iter()
            .enumerate()
            .filter(|(_, c)| c.len() > 1)
            .map(|(i, c)| {
                let (ext, k) = medida(c);
                (ext * c.iter().map(|x| x.1 as u64).sum::<u64>(), i, k)
            })
            .max()
            .map(|(_, i, k)| (i, k))
        else {
            break;
        };
        let mut c = std::mem::take(&mut caixas[i]);
        c.sort_unstable_by_key(|x| (x.0[k], x.0));
        let meio = c.iter().map(|x| x.1 as u64).sum::<u64>() / 2;
        let mut s = 0;
        let mut corte = 1;
        for (j, x) in c.iter().enumerate() {
            s += x.1 as u64;
            if s >= meio {
                corte = (j + 1).min(c.len() - 1);
                break;
            }
        }
        let resto = c.split_off(corte);
        caixas[i] = c;
        caixas.push(resto);
    }
    caixas
        .iter()
        .map(|c| {
            let n: u64 = c.iter().map(|x| x.1 as u64).sum::<u64>().max(1);
            // o 4 devolve o meio da faixa cortada pelos três bits
            [0, 1, 2].map(|k| ((c.iter().map(|x| x.0[k] as u64 * x.1 as u64).sum::<u64>() / n) as u8).saturating_add(if c.iter().all(|x| x.0[k] >= 248) { 7 } else { 3 }))
        })
        .collect()
}

pub struct Gif<W: Write> {
    saida: W,
    l: u32,
    a: u32,
    paleta: Vec<[u8; 3]>,
    perto: HashMap<[u8; 3], u8>,
}

impl<W: Write> Gif<W> {
    pub fn novo(mut saida: W, l: u32, a: u32, mut paleta: Vec<[u8; 3]>) -> io::Result<Gif<W>> {
        paleta.resize(CORES, [0, 0, 0]);
        saida.write_all(b"GIF89a")?;
        saida.write_all(&(l as u16).to_le_bytes())?;
        saida.write_all(&(a as u16).to_le_bytes())?;
        saida.write_all(&[0xf7, 0, 0])?;
        saida.write_all(paleta.as_flattened())?;
        // repete para sempre
        saida.write_all(b"\x21\xff\x0bNETSCAPE2.0\x03\x01\x00\x00\x00")?;
        Ok(Gif { saida, l, a, paleta, perto: HashMap::new() })
    }

    pub fn quadro(&mut self, im: &Imagem, atraso_cs: u16) -> io::Result<()> {
        assert_eq!((im.l, im.a), (self.l, self.a), "quadro de outro tamanho");
        let mut idx = Vec::with_capacity((self.l * self.a) as usize);
        for (i, p) in im.rgba.chunks_exact(4).enumerate() {
            let d = BAYER[i / self.l as usize % 4][i % self.l as usize % 4] / 2 - 3;
            let c = [0, 1, 2].map(|k| (p[k] as i32 + d).clamp(0, 255) as u8);
            let paleta = &self.paleta;
            let j = *self.perto.entry(c).or_insert_with(|| {
                let dist = |q: &[u8; 3]| [2i32, 4, 3].iter().enumerate().map(|(k, w)| w * (q[k] as i32 - c[k] as i32).pow(2)).sum::<i32>();
                (0..paleta.len()).min_by_key(|j| dist(&paleta[*j])).unwrap() as u8
            });
            idx.push(j);
        }
        let s = &mut self.saida;
        s.write_all(&[0x21, 0xf9, 4, 0x04])?;
        s.write_all(&atraso_cs.to_le_bytes())?;
        s.write_all(&[0, 0, 0x2c, 0, 0, 0, 0])?;
        s.write_all(&(self.l as u16).to_le_bytes())?;
        s.write_all(&(self.a as u16).to_le_bytes())?;
        s.write_all(&[0, 8])?;
        for bloco in lzw(&idx).chunks(255) {
            s.write_all(&[bloco.len() as u8])?;
            s.write_all(bloco)?;
        }
        s.write_all(&[0])
    }

    pub fn fechar(mut self) -> io::Result<()> {
        self.saida.write_all(&[0x3b])?;
        self.saida.flush()
    }
}

/// LZW do GIF com mínimo de 8 bits.
fn lzw(dados: &[u8]) -> Vec<u8> {
    const LIMPAR: u16 = 256;
    const FIM: u16 = 257;
    let mut out = vec![];
    let (mut acc, mut bits) = (0u32, 0u32);
    let mut largura = 9u32;
    let mut dic: HashMap<(u16, u8), u16> = HashMap::new();
    let mut prox = FIM + 1;
    let mut emitir = |c: u16, largura: u32, out: &mut Vec<u8>| {
        acc |= (c as u32) << bits;
        bits += largura;
        while bits >= 8 {
            out.push(acc as u8);
            acc >>= 8;
            bits -= 8;
        }
    };
    emitir(LIMPAR, largura, &mut out);
    let mut it = dados.iter();
    if let Some(&p) = it.next() {
        let mut atual = p as u16;
        for &c in it {
            if let Some(&k) = dic.get(&(atual, c)) {
                atual = k;
                continue;
            }
            emitir(atual, largura, &mut out);
            if prox < 4096 {
                dic.insert((atual, c), prox);
                if prox == (1 << largura) && largura < 12 {
                    largura += 1;
                }
                prox += 1;
            } else {
                emitir(LIMPAR, largura, &mut out);
                dic.clear();
                prox = FIM + 1;
                largura = 9;
            }
            atual = c as u16;
        }
        emitir(atual, largura, &mut out);
    }
    emitir(FIM, largura, &mut out);
    // sobra de menos de um byte
    emitir(0, 7, &mut out);
    out
}
