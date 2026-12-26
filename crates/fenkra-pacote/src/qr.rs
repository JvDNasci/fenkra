// SPDX-License-Identifier: LGPL-2.1-or-later
//! Código QR escrito aqui, sem biblioteca (B184): só o que um endereço pede. Modo byte, correção de erro
//! média (M, recupera perto de 15 %), versões 1 a 10, que levam até 213 bytes.
//!
//! O teste compara a matriz inteira com duas geradas e lidas por programas independentes.

/// Bytes de correção por bloco, blocos e total de bytes de cada versão, no nível M.
const VERSOES: [(usize, usize, usize); 10] = [(10, 1, 26), (16, 1, 44), (26, 1, 70), (18, 2, 100), (24, 2, 134), (16, 4, 172), (18, 4, 196), (22, 4, 242), (22, 5, 292), (26, 5, 346)];

/// Centros dos alvos de alinhamento de cada versão.
const ALVOS: [&[usize]; 10] = [&[], &[6, 18], &[6, 22], &[6, 26], &[6, 30], &[6, 34], &[6, 22, 38], &[6, 24, 42], &[6, 26, 46], &[6, 28, 50]];

/// Maior texto aceito, em bytes: 216 bytes de dados da versão 10 menos modo e tamanho (20 bits).
pub const MAXIMO: usize = 213;

/// Margem branca pedida em volta, em módulos.
pub const MARGEM: usize = 4;

/// O código pronto: `true` é módulo escuro.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Qr {
    pub lado: usize,
    modulos: Vec<bool>,
}

impl Qr {
    pub fn escuro(&self, x: usize, y: usize) -> bool {
        x < self.lado && y < self.lado && self.modulos[y * self.lado + x]
    }

    /// Imagem vetorial, preto no branco e com a margem: não acompanha tema, porque a câmera precisa do
    /// contraste.
    pub fn svg(&self) -> String {
        let l = self.lado + 2 * MARGEM;
        let mut d = String::new();
        for y in 0..self.lado {
            for x in 0..self.lado {
                if self.escuro(x, y) {
                    d.push_str(&format!("M{} {}h1v1h-1z", x + MARGEM, y + MARGEM));
                }
            }
        }
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {l} {l}\" shape-rendering=\"crispEdges\"><path fill=\"#fff\" d=\"M0 0h{l}v{l}H0z\"/><path fill=\"#000\" d=\"{d}\"/></svg>")
    }
}

/// Produto no corpo de 256 elementos do QR (polinômio 0x11d).
fn produto(a: u8, b: u8) -> u8 {
    let mut r = 0u32;
    for i in (0..8).rev() {
        r = (r << 1) ^ ((r >> 7) * 0x11d);
        r ^= u32::from((b >> i) & 1) * u32::from(a);
    }
    r as u8
}

/// Bytes de correção Reed-Solomon de um bloco: o resto da divisão pelo polinômio gerador.
fn correcao(dados: &[u8], n: usize) -> Vec<u8> {
    let mut gerador = vec![1u8];
    let mut raiz = 1u8;
    for _ in 0..n {
        let mut novo = gerador.clone();
        novo.push(0);
        for (i, c) in gerador.iter().enumerate() {
            novo[i + 1] ^= produto(*c, raiz);
        }
        gerador = novo;
        raiz = produto(raiz, 2);
    }
    let mut b = dados.to_vec();
    b.resize(dados.len() + n, 0);
    for i in 0..dados.len() {
        let c = b[i];
        for (j, g) in gerador.iter().enumerate() {
            b[i + j] ^= produto(*g, c);
        }
    }
    b.split_off(dados.len())
}

/// Texto em bytes com cabeçalho, enchimento, correção e blocos intercalados.
fn fluxo(texto: &[u8], versao: usize) -> Vec<u8> {
    let (ec, blocos, total) = VERSOES[versao - 1];
    let capacidade = total - ec * blocos;
    let mut bits: Vec<bool> = vec![false, true, false, false];
    let largura = if versao == 10 { 16 } else { 8 };
    bits.extend((0..largura).rev().map(|i| texto.len() >> i & 1 == 1));
    for b in texto {
        bits.extend((0..8).rev().map(|i| b >> i & 1 == 1));
    }
    let fim = (8 * capacidade - bits.len()).min(4);
    bits.resize(bits.len() + fim, false);
    bits.resize(bits.len().div_ceil(8) * 8, false);
    let mut dados: Vec<u8> = bits.chunks_exact(8).map(|c| c.iter().fold(0u8, |a, b| a << 1 | u8::from(*b))).collect();
    let mut enchimento = [0xecu8, 0x11].into_iter().cycle();
    while dados.len() < capacidade {
        dados.extend(enchimento.next());
    }
    // os últimos blocos levam um byte a mais quando a divisão não é exata
    let (curto, longos) = (capacidade / blocos, capacidade % blocos);
    let mut partes: Vec<&[u8]> = vec![];
    let mut resto = &dados[..];
    for i in 0..blocos {
        let (a, b) = resto.split_at(curto + usize::from(i >= blocos - longos));
        partes.push(a);
        resto = b;
    }
    let correcoes: Vec<Vec<u8>> = partes.iter().map(|p| correcao(p, ec)).collect();
    let mut saida = Vec::with_capacity(total);
    for i in 0..=curto {
        saida.extend(partes.iter().filter_map(|p| p.get(i)));
    }
    for i in 0..ec {
        saida.extend(correcoes.iter().map(|c| c[i]));
    }
    saida
}

fn inverte(mascara: u8, x: usize, y: usize) -> bool {
    0 == match mascara {
        0 => (x + y) % 2,
        1 => y % 2,
        2 => x % 3,
        3 => (x + y) % 3,
        4 => (x / 3 + y / 2) % 2,
        5 => x * y % 2 + x * y % 3,
        6 => (x * y % 2 + x * y % 3) % 2,
        _ => ((x + y) % 2 + x * y % 3) % 2,
    }
}

/// Resto do código BCH que protege o formato e a versão.
fn bch(valor: u32, gerador: u32, grau: u32) -> u32 {
    let mut r = valor;
    for _ in 0..grau {
        r = (r << 1) ^ ((r >> (grau - 1)) * gerador);
    }
    r
}

fn com_mascara(texto: &[u8], versao: usize, mascara: u8) -> Qr {
    let l = 17 + 4 * versao;
    let mut m: Vec<Option<bool>> = vec![None; l * l];
    let por = |m: &mut Vec<Option<bool>>, x: usize, y: usize, v: bool| m[y * l + x] = Some(v);
    for i in 0..l {
        por(&mut m, i, 6, i % 2 == 0);
        por(&mut m, 6, i, i % 2 == 0);
    }
    // três cantos com a borda clara
    for (cx, cy) in [(3i32, 3i32), (l as i32 - 4, 3), (3, l as i32 - 4)] {
        for dy in -4i32..=4 {
            for dx in -4i32..=4 {
                let (x, y) = (cx + dx, cy + dy);
                if (0..l as i32).contains(&x) && (0..l as i32).contains(&y) {
                    let d = dx.abs().max(dy.abs());
                    por(&mut m, x as usize, y as usize, d != 2 && d != 4);
                }
            }
        }
    }
    let alvos = ALVOS[versao - 1];
    let ultimo = alvos.last().copied().unwrap_or(0);
    for &ax in alvos {
        for &ay in alvos {
            if [(6, 6), (6, ultimo), (ultimo, 6)].contains(&(ax, ay)) {
                continue;
            }
            for dy in 0..5usize {
                for dx in 0..5usize {
                    por(&mut m, ax + dx - 2, ay + dy - 2, dx.abs_diff(2).max(dy.abs_diff(2)) != 1);
                }
            }
        }
    }
    if versao >= 7 {
        let v = versao as u32;
        let w = v << 12 | bch(v, 0x1f25, 12);
        for i in 0..18 {
            let (a, b) = (l - 11 + i % 3, i / 3);
            por(&mut m, a, b, w >> i & 1 == 1);
            por(&mut m, b, a, w >> i & 1 == 1);
        }
    }
    // o nível M vale 00 no formato, então sobra a máscara
    let f = (u32::from(mascara) << 10 | bch(u32::from(mascara), 0x537, 10)) ^ 0x5412;
    for i in 0..15usize {
        let b = f >> i & 1 == 1;
        let (x, y) = match i {
            0..=5 => (8, i),
            6 => (8, 7),
            7 => (8, 8),
            8 => (7, 8),
            _ => (14 - i, 8),
        };
        por(&mut m, x, y, b);
        let (x, y) = if i < 8 { (l - 1 - i, 8) } else { (8, l + i - 15) };
        por(&mut m, x, y, b);
    }
    por(&mut m, 8, l - 8, true);

    // dados em colunas de dois, da direita para a esquerda, subindo e descendo
    let bytes = fluxo(texto, versao);
    let mut bits = bytes.iter().flat_map(|b| (0..8).rev().map(move |i| b >> i & 1 == 1));
    let mut dir = l as i32 - 1;
    while dir >= 1 {
        if dir == 6 {
            dir = 5;
        }
        for q in 0..l {
            let y = if (dir + 1) & 2 == 0 { l - 1 - q } else { q };
            for x in [dir as usize, dir as usize - 1] {
                if m[y * l + x].is_none() {
                    let b = bits.next().unwrap_or(false);
                    m[y * l + x] = Some(b ^ inverte(mascara, x, y));
                }
            }
        }
        dir -= 2;
    }
    Qr { lado: l, modulos: m.into_iter().map(|v| v == Some(true)).collect() }
}

/// Quanto a matriz atrapalha a leitura: faixas longas, blocos, falsos cantos e desequilíbrio de escuros.
fn castigo(q: &Qr) -> usize {
    let l = q.lado;
    let mut total = 0;
    const CANTO: [bool; 11] = [true, false, true, true, true, false, true, false, false, false, false];
    for deitado in [true, false] {
        let em = |a: usize, b: usize| if deitado { q.escuro(b, a) } else { q.escuro(a, b) };
        for a in 0..l {
            let mut corrida = 1;
            for b in 1..=l {
                if b < l && em(a, b) == em(a, b - 1) {
                    corrida += 1;
                } else {
                    if corrida >= 5 {
                        total += corrida - 2;
                    }
                    corrida = 1;
                }
            }
            for b in 0..=l - 11 {
                if (0..11).all(|k| em(a, b + k) == CANTO[k]) || (0..11).all(|k| em(a, b + k) == CANTO[10 - k]) {
                    total += 40;
                }
            }
        }
    }
    for y in 1..l {
        for x in 1..l {
            let c = q.escuro(x, y);
            if c == q.escuro(x - 1, y) && c == q.escuro(x, y - 1) && c == q.escuro(x - 1, y - 1) {
                total += 3;
            }
        }
    }
    let escuros = q.modulos.iter().filter(|m| **m).count();
    total + (escuros * 20).abs_diff(l * l * 10) / (l * l) * 10
}

/// O QR do texto, na menor versão que o comporta e com a máscara mais fácil de ler.
pub fn gerar(texto: &str) -> Result<Qr, String> {
    let t = texto.as_bytes();
    if t.is_empty() {
        return Err("o código QR precisa de um texto".into());
    }
    let cabe = |v: &usize| {
        let (ec, blocos, total) = VERSOES[v - 1];
        4 + (if *v == 10 { 16 } else { 8 }) + 8 * t.len() <= 8 * (total - ec * blocos)
    };
    let versao = (1..=10usize).find(cabe).ok_or_else(|| format!("o endereço tem {} letras e o código QR leva até {MAXIMO}; use um endereço mais curto", t.len()))?;
    (0..8u8).map(|m| com_mascara(t, versao, m)).min_by_key(castigo).ok_or_else(|| "código QR vazio".to_string())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn linhas(q: &Qr) -> Vec<u64> {
        (0..q.lado).map(|y| (0..q.lado).fold(0, |a, x| a << 1 | u64::from(q.escuro(x, y)))).collect()
    }

    #[test]
    fn correcao_confere_com_o_exemplo_publicado() {
        // exemplo clássico da versão 1-M, "HELLO WORLD"
        let d = [32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236, 17, 236, 17];
        assert_eq!(correcao(&d, 10), [196, 35, 39, 119, 235, 215, 231, 226, 93, 23]);
    }

    #[test]
    fn formato_e_versao_conferem_com_a_tabela_da_norma() {
        // nível M, máscara 0 = 101010000010010; versão 7 = 000111110010010100
        assert_eq!(bch(0, 0x537, 10) ^ 0x5412, 0b101010000010010);
        assert_eq!((5 << 10 | bch(5, 0x537, 10)) ^ 0x5412, 0b100000011001110);
        assert_eq!(7 << 12 | bch(7, 0x1f25, 12), 0b000111110010010100);
    }

    #[test]
    fn versao_2_igual_a_matriz_conhecida() {
        let q = com_mascara(b"https://exemplo.org/ra/", 2, 0);
        assert_eq!(q.lado, 25);
        assert_eq!(linhas(&q), [0x1fc227f, 0x105e341, 0x174865d, 0x174945d, 0x175d65d, 0x104a641, 0x1fd557f, 0xfd00, 0x1549f12, 0x39e041, 0x196a837, 0x1ea9d82, 0x54bbcb, 0x13dc9, 0x15e7de7, 0xda9b12, 0x11d6bf8, 0x1ab1b, 0x1fc475b, 0x104ad19, 0x1751dfb, 0x174b23c, 0x175f911, 0x1045d5a, 0x1fdb7e3]);
    }

    /// Versão 7: quatro blocos intercalados, seis alvos e o campo da versão.
    #[test]
    fn versao_7_igual_a_matriz_conhecida() {
        let t = format!("https://exemplo.org/{}", "p".repeat(100));
        let q = com_mascara(t.as_bytes(), 7, 5);
        assert_eq!(q.lado, 45);
        assert_eq!(linhas(&q), [0x1fc631c7797f, 0x1057543c3241, 0x175044117a5d, 0x1751ae977b5d, 0x1740ebfac75d, 0x104f791c8841, 0x1fd55555557f, 0x14111d7900, 0x105099fe62ce, 0xb1cd56edf66, 0xd6254bc85e6, 0xea81493713c, 0x79573ddcd2, 0xd8a8828cb87, 0x96d67be85e6, 0x178017d6856d, 0x115b7c50a808, 0x922e8284b87, 0xafb5cd3b03d, 0xb14a693723c, 0x5faddf06bf8, 0x714a91ddf1e, 0x1956455e8756, 0x1f1d2d11751c, 0x11fd0dfddff3, 0x1290ffd9c925, 0x18e548ae8ca6, 0x1a0f7176669d, 0x1951f1106959, 0x10bad7d8c967, 0x55dbfc332fd, 0x1101dc33b24c, 0x155dc1102918, 0x9a6169dfd76, 0x16b34ae35a6, 0xf01ec3373cc, 0x13493bfddff3, 0x11a718cb1f, 0x1fcf1b5e8756, 0x104e27166f1d, 0x1748adf063f8, 0x174ae89bca37, 0x1741c33039dd, 0x10467723718c, 0x1fd292b069ea]);
    }

    #[test]
    fn escolhe_a_menor_versao_e_recusa_o_que_nao_cabe() {
        // versão 1-M: 16 bytes de dados, 14 de texto; versão 9: 180; versão 10: 213
        for (n, lado) in [(1, 21), (14, 21), (15, 25), (180, 53), (181, 57), (MAXIMO, 57)] {
            assert_eq!(gerar(&"a".repeat(n)).unwrap().lado, lado, "{n} letras");
        }
        assert!(gerar(&"a".repeat(MAXIMO + 1)).unwrap_err().contains("mais curto"));
        assert!(gerar("").is_err());
    }

    #[test]
    fn a_mascara_escolhida_e_a_de_menor_castigo() {
        let t = "https://exemplo.org/ra/";
        let q = gerar(t).unwrap();
        let todos: Vec<Qr> = (0..8).map(|m| com_mascara(t.as_bytes(), 2, m)).collect();
        assert!(todos.contains(&q));
        assert_eq!(castigo(&q), todos.iter().map(castigo).min().unwrap());
    }

    #[test]
    fn svg_tem_margem_e_um_quadrado_por_modulo() {
        let q = gerar("a").unwrap();
        let s = q.svg();
        // 21 módulos mais 4 de cada lado = 29
        assert!(s.contains("viewBox=\"0 0 29 29\""));
        assert_eq!(s.matches("h1v1h-1z").count(), q.modulos.iter().filter(|m| **m).count());
    }
}
