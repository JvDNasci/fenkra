// SPDX-License-Identifier: LGPL-2.1-or-later
//! B545: texturas desenhadas por código, sem arquivo nem download. Cada uma é uma função do pixel em
//! um quadro de 512 px que emenda consigo mesmo (tudo se repete a cada 512).

pub const LADO: u32 = 512;

/// Valor pseudoaleatório fixo de 0 a 1 para um nó da grade.
fn acaso(x: u32, y: u32) -> f32 {
    let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 13;
    (h & 0xFFFF) as f32 / 65535.
}

/// Ruído suave com células de `cx` por `cy` px (divisores de 512, para emendar).
fn ruido(x: u32, y: u32, cx: u32, cy: u32) -> f32 {
    let (nx, ny) = (LADO / cx, LADO / cy);
    let (i, j) = (x / cx, y / cy);
    let suave = |t: f32| t * t * (3. - 2. * t);
    let (u, v) = (suave((x % cx) as f32 / cx as f32), suave((y % cy) as f32 / cy as f32));
    let n = |a: u32, b: u32| acaso(a % nx, b % ny);
    let de_cima = n(i, j) + (n(i + 1, j) - n(i, j)) * u;
    let de_baixo = n(i, j + 1) + (n(i + 1, j + 1) - n(i, j + 1)) * u;
    de_cima + (de_baixo - de_cima) * v
}

fn mistura(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0., 1.);
    std::array::from_fn(|k| (a[k] as f32 + (b[k] as f32 - a[k] as f32) * t).round() as u8)
}

fn tom(c: [u8; 3], fator: f32) -> [u8; 3] {
    c.map(|v| (v as f32 * fator).round().clamp(0., 255.) as u8)
}

pub fn madeira_escura(x: u32, y: u32) -> [u8; 3] {
    // veios ao longo de x, ondulados pelo ruído
    let v = y as f32 * 14. / LADO as f32 + 1.6 * ruido(x, y, 128, 64);
    let anel = 1. - (v.fract() * 2. - 1.).abs();
    let poro = ruido(x, y, 16, 2);
    tom(mistura([74, 44, 26], [132, 84, 48], anel), 0.88 + 0.24 * poro)
}

pub fn placa_eletronica(x: u32, y: u32) -> [u8; 3] {
    const C: u32 = 32;
    let h = (acaso(x / C + 101, y / C + 7) * 6.) as u32;
    let (u, v) = (x % C, y % C);
    let meio = |t: u32| t.abs_diff(C / 2) <= 2;
    let pad = {
        let d = (u as f32 - 16.).hypot(v as f32 - 16.);
        h == 0 && (3.0..=7.0).contains(&d)
    };
    let trilha = match h {
        1 | 2 => meio(v),
        3 => meio(u),
        4 => (meio(v) && u <= 18) || (meio(u) && v >= 14),
        _ => false,
    };
    let fundo = tom([24, 92, 56], 0.94 + 0.12 * ruido(x, y, 4, 4));
    if pad {
        [214, 178, 92]
    } else if trilha {
        [52, 138, 84]
    } else {
        fundo
    }
}

pub fn pintura_automotiva(x: u32, y: u32) -> [u8; 3] {
    // flocos metálicos finos sobre o verniz
    let floco = acaso(x / 2, y / 2);
    let base = tom([24, 62, 138], 0.94 + 0.12 * ruido(x, y, 64, 64));
    if floco > 0.95 {
        mistura(base, [190, 208, 236], (floco - 0.95) * 14.)
    } else {
        base
    }
}

pub fn aluminio_escovado(x: u32, y: u32) -> [u8; 3] {
    let risco = 0.6 * ruido(x, y, 128, 1) + 0.4 * ruido(x, y, 32, 2);
    mistura([172, 176, 182], [224, 227, 232], risco)
}

pub fn fibra_de_carbono(x: u32, y: u32) -> [u8; 3] {
    // sarja 2 x 2: cada célula mostra o fio deitado ou em pé
    const C: u32 = 32;
    let deitado = (x / C + y / C) % 4 < 2;
    let t = if deitado { (y % C) as f32 } else { (x % C) as f32 } / C as f32;
    let volume = 1. - (t * 2. - 1.) * (t * 2. - 1.);
    let fios = if deitado { ruido(x, y, 64, 2) } else { ruido(x, y, 2, 64) };
    tom(mistura([18, 19, 22], [74, 78, 86], volume), 0.8 + 0.4 * fios)
}

/// Pixels RGBA do quadro inteiro.
pub fn rgba(pixel: fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
    let mut v = Vec::with_capacity((LADO * LADO * 4) as usize);
    for y in 0..LADO {
        for x in 0..LADO {
            let [r, g, b] = pixel(x, y);
            v.extend_from_slice(&[r, g, b, 255]);
        }
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    /// As cinco saem diferentes, com variação, e a borda direita emenda na esquerda.
    #[test]
    fn cada_textura_tem_desenho_e_emenda() {
        let todas: [fn(u32, u32) -> [u8; 3]; 5] = [madeira_escura, placa_eletronica, pintura_automotiva, aluminio_escovado, fibra_de_carbono];
        let mut vistas = std::collections::HashSet::new();
        for p in todas {
            let img = rgba(p);
            assert_eq!(img.len(), (LADO * LADO * 4) as usize);
            assert!(img.chunks(4).any(|c| c != &img[..4]));
            assert!(vistas.insert(img));
        }
        // o ruído repete a cada quadro
        assert_eq!(ruido(0, 5, 64, 2), ruido(LADO, 5, 64, 2));
        assert_eq!(ruido(7, 0, 128, 64), ruido(7, LADO, 128, 64));
    }
}
