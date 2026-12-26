// SPDX-License-Identifier: LGPL-2.1-or-later
//! OFF (B600): lista de vértices e de faces em texto. Sem unidade, nome nem árvore.
//!
//! O cabeçalho diz o que cada vértice traz: `C` cor, `N` normal e `ST` textura, como em `CNOFF`. A cor
//! de face vem no fim da linha da face. As duas viram cor por vértice, e peça de uma cor só volta a ter
//! material, como no PLY. O Fenkra grava `COFF` quando há cor e `OFF` quando não há.

use super::{erro, Cena, Malha};
use crate::ErroConv;
use std::collections::HashMap;
use std::fmt::Write as _;

/// Colunas que cada vértice traz além da posição.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Colunas {
    textura: bool,
    cor: bool,
    normal: bool,
}

/// Lê a palavra do cabeçalho. `None` se ela não é de OFF.
fn cabecalho(palavra: &str) -> Option<Colunas> {
    let mut resto = palavra.strip_suffix("OFF")?;
    let mut c = Colunas::default();
    if let Some(r) = resto.strip_prefix("ST") {
        (c.textura, resto) = (true, r);
    }
    if let Some(r) = resto.strip_prefix('C') {
        (c.cor, resto) = (true, r);
    }
    if let Some(r) = resto.strip_prefix('N') {
        (c.normal, resto) = (true, r);
    }
    // `4OFF` e `nOFF` são de quatro ou mais dimensões
    matches!(resto, "" | "4" | "n" | "4n").then_some(c)
}

/// Linhas com conteúdo, sem o que vem depois de `#`.
fn linhas(t: &str) -> impl Iterator<Item = &str> {
    t.lines().map(|l| l.split('#').next().unwrap_or("").trim()).filter(|l| !l.is_empty())
}

pub(crate) fn parece(b: &[u8]) -> bool {
    let t = String::from_utf8_lossy(&b[..b.len().min(1024)]);
    let primeira = linhas(t.trim_start_matches('\u{feff}')).next().and_then(|l| l.split_whitespace().next()).and_then(cabecalho);
    primeira.is_some()
}

/// Cor escrita como inteiros de 0 a 255 ou como frações de 0 a 1.
fn cor(w: &[&str]) -> Option<[u8; 4]> {
    if w.len() < 3 {
        return None;
    }
    let v: Vec<f64> = w.iter().take(4).filter_map(|x| x.parse().ok()).collect();
    if v.len() < 3 {
        return None;
    }
    let fracao = w.iter().take(4).any(|x| x.contains('.')) && v.iter().all(|x| *x <= 1.);
    let canal = |x: f64| if fracao { (x * 255.).round().clamp(0., 255.) as u8 } else { x.clamp(0., 255.) as u8 };
    Some([canal(v[0]), canal(v[1]), canal(v[2]), v.get(3).map(|x| canal(*x)).unwrap_or(255)])
}

pub(crate) fn ler(b: &[u8]) -> Result<Cena, ErroConv> {
    let ruim = |m: &str| erro("OFF", m);
    let t = String::from_utf8_lossy(b);
    let mut it = linhas(t.trim_start_matches('\u{feff}'));
    let primeira = it.next().ok_or_else(|| ruim("arquivo vazio"))?;
    let mut w: Vec<&str> = primeira.split_whitespace().collect();
    let palavra = w.remove(0);
    let colunas = cabecalho(palavra).ok_or_else(|| ruim("cabeçalho desconhecido"))?;
    if palavra.contains('4') || palavra.contains('n') {
        return Err(ruim("pontos de quatro ou mais dimensões não cabem numa peça: grave o arquivo em três dimensões"));
    }
    if w.first().is_some_and(|x| x.eq_ignore_ascii_case("BINARY")) {
        return Err(ruim("a versão binária não é lida: grave o OFF em texto"));
    }
    // as contagens podem vir na mesma linha da palavra
    if w.is_empty() {
        w = it.next().ok_or_else(|| ruim("arquivo cortado antes das contagens"))?.split_whitespace().collect();
    }
    let conta = |i: usize| w.get(i).and_then(|x| x.parse::<usize>().ok()).ok_or_else(|| ruim("contagem inválida"));
    let (nv, nf) = (conta(0)?, conta(1)?);
    // cada vértice gasta ao menos 6 bytes e cada face, 4: contagem maior que o arquivo é mentira
    if nv.saturating_mul(6).saturating_add(nf.saturating_mul(4)) > b.len().saturating_add(8) || nv > u32::MAX as usize {
        return Err(ruim("as contagens do cabeçalho não cabem no arquivo: ele está cortado ou corrompido"));
    }
    let mut m = Malha::default();
    for _ in 0..nv {
        let linha = it.next().ok_or_else(|| ruim("arquivo cortado na lista de vértices"))?;
        let w: Vec<&str> = linha.split_whitespace().collect();
        let v: Vec<f64> = w.iter().take(3).filter_map(|x| x.parse().ok()).collect();
        let [x, y, z] = v[..] else { return Err(ruim("vértice inválido")) };
        m.pos.push([x, y, z]);
        let mut i = 3;
        if colunas.normal {
            let n: Vec<f32> = w.iter().skip(i).take(3).filter_map(|x| x.parse().ok()).collect();
            if let [a, b, c] = n[..] {
                m.nrm.push([a, b, c]);
            }
            i += 3;
        }
        if colunas.cor {
            m.cor_v.push(w.get(i..).and_then(cor).unwrap_or([204, 204, 204, 255]));
        }
    }
    if m.nrm.len() != m.pos.len() {
        m.nrm.clear();
    }
    let mut faces: Vec<(Vec<u32>, Option<[u8; 4]>)> = Vec::new();
    for _ in 0..nf {
        let linha = it.next().ok_or_else(|| ruim("arquivo cortado na lista de faces"))?;
        let w: Vec<&str> = linha.split_whitespace().collect();
        let n: usize = w[0].parse().map_err(|_| ruim("face inválida"))?;
        let indices = w.get(1..n.saturating_add(1)).ok_or_else(|| ruim("face com menos vértices do que diz"))?;
        let face: Vec<u32> = indices.iter().filter_map(|x| x.parse().ok()).filter(|i| (*i as usize) < nv).collect();
        if face.len() != n {
            return Err(ruim("face com vértice inexistente"));
        }
        faces.push((face, if colunas.cor { None } else { w.get(n + 1..).and_then(cor) }));
    }
    let mut c = Cena::default();
    c.ignorar("textura", usize::from(colunas.textura));
    c.ignorar("linha ou ponto solto", faces.iter().filter(|(f, _)| f.len() < 3).count());
    if faces.iter().any(|(_, k)| k.is_some()) {
        colorir_faces(&mut m, &mut faces);
    }
    for (f, _) in &faces {
        for k in 1..f.len().saturating_sub(1) {
            m.tris.push([f[0], f[k], f[k + 1]]);
        }
    }
    m.conferir("OFF")?;
    c.raiz_com(m);
    c.separar_por_cor();
    Ok(c)
}

/// Cor de face vira cor de vértice: o vértice se repete uma vez por cor que o usa.
fn colorir_faces(m: &mut Malha, faces: &mut [(Vec<u32>, Option<[u8; 4]>)]) {
    let origem = std::mem::take(&mut m.pos);
    m.nrm.clear();
    m.cor_v.clear();
    let mut novo: HashMap<(u32, [u8; 4]), u32> = HashMap::new();
    for (f, k) in faces {
        let cor = k.unwrap_or([204, 204, 204, 255]);
        for v in f.iter_mut() {
            *v = *novo.entry((*v, cor)).or_insert_with(|| {
                m.pos.push(origem[*v as usize]);
                m.cor_v.push(cor);
                (m.pos.len() - 1) as u32
            });
        }
    }
}

pub(crate) fn gravar(cena: &Cena, mm: f64) -> String {
    let malhas: Vec<Malha> = cena.no_lugar().iter().map(Malha::soldada).collect();
    let com_cor = malhas.iter().any(|m| cena.cor_de(m).is_some());
    let (nv, nf) = (malhas.iter().map(|m| m.pos.len()).sum::<usize>(), malhas.iter().map(|m| m.tris.len()).sum::<usize>());
    let mut s = String::from(if com_cor { "COFF\n" } else { "OFF\n" });
    let _ = writeln!(s, "# Fenkra\n{nv} {nf} 0");
    for m in &malhas {
        let unica = cena.cor_de(m).map(|c| c.map(|v| (v.clamp(0., 1.) * 255.).round() as u8)).unwrap_or([204, 204, 204, 255]);
        for (i, p) in m.pos.iter().enumerate() {
            let _ = write!(s, "{} {} {}", p[0] / mm, p[1] / mm, p[2] / mm);
            if com_cor {
                let k = m.cor_v.get(i).copied().unwrap_or(unica);
                let _ = write!(s, " {} {} {} {}", k[0], k[1], k[2], k[3]);
            }
            s.push('\n');
        }
    }
    let mut base = 0u32;
    for m in &malhas {
        for t in &m.tris {
            let _ = writeln!(s, "3 {} {} {}", t[0] + base, t[1] + base, t[2] + base);
        }
        base += m.pos.len() as u32;
    }
    s
}

#[cfg(test)]
mod testes {
    use super::*;
    use fenkra_malha::cena::cubo;

    #[test]
    fn cubo_vai_e_volta_com_volume_e_cor() {
        let mut c = Cena::default();
        let mut m = cubo("c", 10.);
        m.material = Some(c.material("Cor", [1., 0., 0., 1.]));
        c.raiz_com(m);
        let volta = ler(gravar(&c, 1.).as_bytes()).unwrap();
        let l = volta.no_lugar();
        assert!((l[0].volume() - 1000.).abs() < 1e-9);
        assert_eq!(volta.cor_de(&volta.malhas[0]), Some([1., 0., 0., 1.]));
    }

    #[test]
    fn faces_de_quatro_lados_e_cor_na_face() {
        // quadrado de 2 x 3 com a cor escrita na face, e as contagens na mesma linha do cabeçalho
        let c = ler(b"OFF 4 1 0 # comentario\n0 0 0\n2 0 0\n2 3 0\n0 3 0\n4 0 1 2 3 0 255 0\n").unwrap();
        assert!((c.malhas[0].area() - 6.).abs() < 1e-12);
        assert_eq!(c.cor_de(&c.malhas[0]), Some([0., 1., 0., 1.]));
    }

    #[test]
    fn contagem_mentirosa_e_arquivo_cortado_dao_erro() {
        for t in ["OFF\n4000000000 1 0\n0 0 0\n", "OFF\n3 1 0\n0 0 0\n1 0 0\n", "OFF\n3 1 0\n0 0 0\n1 0 0\n0 1 0\n3 0 1 9\n", "OFF\n", "OFF\n3 1 0\n0 0 0\n1 0 0\n0 1 0\n18446744073709551615 0 1 2\n", "4OFF\n1 1 1\n", "OFF BINARY\n"] {
            assert!(ler(t.as_bytes()).is_err(), "{t}");
        }
    }
}
