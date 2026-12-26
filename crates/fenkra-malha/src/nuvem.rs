// SPDX-License-Identifier: LGPL-2.1-or-later
//! Nuvem de pontos (B158): leitura de texto e de PLY sem faces, limpeza, redução e normais.
//!
//! A nuvem é uma [`Malha`] sem triângulos: mora no documento, muda de lugar e é gravada pelo mesmo
//! caminho. Quem precisa de superfície confere `tris` antes de usar.

use crate::{add, dot, erro, juntar, mul, norma, sub, Erro, Malha, V3};
use std::collections::HashMap;
use std::path::Path;

/// Extensões de nuvem em texto: uma linha por ponto, `x y z` na frente.
pub const EXTENSOES_TEXTO: &[&str] = &["xyz", "txt", "asc", "csv", "pts"];

/// Lê uma nuvem em texto. Aceita espaço, tabulação, vírgula ou ponto e vírgula entre os números; com
/// ponto e vírgula, a vírgula é decimal. Linha de comentário, cabeçalho e a contagem do PTS são puladas.
/// Só as três primeiras colunas são usadas. Devolve a nuvem e quantas linhas não eram ponto.
pub fn ler_texto(bytes: &[u8]) -> Result<(Malha, usize), Erro> {
    let texto = String::from_utf8_lossy(bytes);
    let mut m = Malha::default();
    let mut puladas = 0usize;
    for linha in texto.lines() {
        let l = linha.trim().trim_start_matches('\u{feff}');
        if l.is_empty() || l.starts_with('#') || l.starts_with("//") {
            continue;
        }
        let l = if l.contains(';') { l.replace(',', ".").replace(';', " ") } else { l.replace(',', " ") };
        let v: Vec<f64> = l.split_whitespace().take(3).map_while(|t| t.parse::<f64>().ok()).collect();
        match v[..] {
            [x, y, z] if x.is_finite() && y.is_finite() && z.is_finite() => m.pos.push([x, y, z]),
            _ => puladas += 1,
        }
    }
    if m.pos.is_empty() {
        return Err(erro("nuvem", "nenhuma linha tem três números x y z"));
    }
    // cabeçalho e contagem são poucas linhas; mais que isso é outro tipo de arquivo ou arquivo estragado
    if puladas > 5 && puladas * 10 > m.pos.len() {
        return Err(erro("nuvem", format!("{puladas} linhas não têm três números x y z: confira se o arquivo é uma nuvem em texto")));
    }
    Ok((m, puladas))
}

/// Lê malha ou nuvem pela extensão: STL, OBJ e 3MF são malha, texto é nuvem e PLY é o que tiver dentro.
pub fn ler_malha_ou_nuvem(caminho: &Path) -> Result<Malha, Erro> {
    let ext = caminho.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let texto = EXTENSOES_TEXTO.contains(&ext.as_str());
    if texto || ext == "ply" {
        let bytes = std::fs::read(caminho).map_err(|e| Erro::Leitura(format!("não foi possível ler '{}': {e}", caminho.display())))?;
        if texto {
            return ler_texto(&bytes).map(|r| r.0);
        }
        let cena = crate::ply::ler(&bytes)?;
        if cena.malhas.iter().all(|m| m.tris.is_empty()) {
            let m = juntar(&cena.no_lugar());
            return if m.pos.is_empty() { Err(erro("PLY", "o arquivo não tem pontos nem triângulos")) } else { Ok(m) };
        }
    }
    let cena = crate::ler_arquivo(caminho)?;
    Ok(juntar(&cena.no_lugar()).soldada())
}

/// Autovalores em ordem crescente e autovetores de uma matriz simétrica, por rotações de Jacobi.
#[allow(clippy::needless_range_loop)]
pub fn autovetores<const N: usize>(mut a: [[f64; N]; N]) -> ([f64; N], [[f64; N]; N]) {
    let mut v = [[0.; N]; N];
    for i in 0..N {
        v[i][i] = 1.;
    }
    for _ in 0..60 {
        let fora: f64 = (0..N).flat_map(|i| (0..N).filter(move |j| *j != i).map(move |j| (i, j))).map(|(i, j)| a[i][j] * a[i][j]).sum();
        let total: f64 = a.iter().flatten().map(|x| x * x).sum();
        if fora <= 1e-30 * total || total == 0. {
            break;
        }
        for p in 0..N {
            for q in p + 1..N {
                if a[p][q] == 0. {
                    continue;
                }
                let th = (a[q][q] - a[p][p]) / (2. * a[p][q]);
                let t = th.signum() / (th.abs() + (th * th + 1.).sqrt());
                let c = 1. / (t * t + 1.).sqrt();
                let s = t * c;
                for k in 0..N {
                    let (x, y) = (a[k][p], a[k][q]);
                    a[k][p] = c * x - s * y;
                    a[k][q] = s * x + c * y;
                }
                for k in 0..N {
                    let (x, y) = (a[p][k], a[q][k]);
                    a[p][k] = c * x - s * y;
                    a[q][k] = s * x + c * y;
                }
                for k in 0..N {
                    let (x, y) = (v[k][p], v[k][q]);
                    v[k][p] = c * x - s * y;
                    v[k][q] = s * x + c * y;
                }
            }
        }
    }
    let mut ordem: [usize; N] = std::array::from_fn(|i| i);
    ordem.sort_by(|i, j| a[*i][*i].total_cmp(&a[*j][*j]));
    // cada linha da saída é um autovetor
    (ordem.map(|i| a[i][i]), ordem.map(|i| std::array::from_fn(|k| v[k][i])))
}

/// Árvore de busca dos pontos: a mediana do maior lado divide cada trecho da lista.
pub struct Arvore<'a> {
    pts: &'a [V3],
    ordem: Vec<u32>,
    eixo: Vec<u8>,
}

/// Trecho com até isto de pontos é percorrido inteiro.
const FOLHA: usize = 12;

impl<'a> Arvore<'a> {
    pub fn nova(pts: &'a [V3]) -> Arvore<'a> {
        let mut a = Arvore { pts, ordem: (0..pts.len() as u32).collect(), eixo: vec![0; pts.len()] };
        let mut pilha = vec![(0usize, pts.len())];
        while let Some((i, f)) = pilha.pop() {
            if f - i <= FOLHA {
                continue;
            }
            let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
            for k in &a.ordem[i..f] {
                let p = pts[*k as usize];
                for e in 0..3 {
                    lo[e] = lo[e].min(p[e]);
                    hi[e] = hi[e].max(p[e]);
                }
            }
            let e = (0..3).max_by(|x, y| (hi[*x] - lo[*x]).total_cmp(&(hi[*y] - lo[*y]))).unwrap_or(0);
            let meio = (i + f) / 2;
            a.ordem[i..f].select_nth_unstable_by(meio - i, |x, y| pts[*x as usize][e].total_cmp(&pts[*y as usize][e]));
            a.eixo[meio] = e as u8;
            pilha.push((i, meio));
            pilha.push((meio + 1, f));
        }
        a
    }

    /// Os `k` pontos mais perto de `p`, do mais perto ao mais longe: distância ao quadrado e índice.
    pub fn vizinhos(&self, p: V3, k: usize) -> Vec<(f64, u32)> {
        let mut r: Vec<(f64, u32)> = Vec::with_capacity(k + 1);
        if k > 0 {
            self.descer(0, self.pts.len(), p, k, &mut r);
        }
        r
    }

    fn descer(&self, i: usize, f: usize, p: V3, k: usize, r: &mut Vec<(f64, u32)>) {
        let ver = |j: usize, r: &mut Vec<(f64, u32)>| {
            let id = self.ordem[j];
            let d = sub(self.pts[id as usize], p);
            let d2 = dot(d, d);
            if r.len() < k || d2 < r[r.len() - 1].0 {
                let onde = r.partition_point(|x| x.0 <= d2);
                r.insert(onde, (d2, id));
                r.truncate(k);
            }
        };
        if f - i <= FOLHA {
            for j in i..f {
                ver(j, r);
            }
            return;
        }
        let meio = (i + f) / 2;
        let e = self.eixo[meio] as usize;
        let lado = p[e] - self.pts[self.ordem[meio] as usize][e];
        ver(meio, r);
        let (perto, longe) = if lado < 0. { ((i, meio), (meio + 1, f)) } else { ((meio + 1, f), (i, meio)) };
        self.descer(perto.0, perto.1, p, k, r);
        if r.len() < k || lado * lado < r[r.len() - 1].0 {
            self.descer(longe.0, longe.1, p, k, r);
        }
    }
}

/// Vizinhos de cada ponto, sem ele mesmo.
pub fn vizinhanca(pts: &[V3], k: usize) -> Vec<Vec<u32>> {
    let a = Arvore::nova(pts);
    pts.iter().enumerate().map(|(i, p)| a.vizinhos(*p, k + 1).into_iter().map(|v| v.1).filter(|v| *v as usize != i).take(k).collect()).collect()
}

/// Tira pontos soltos: sai quem está, em média, mais longe dos `vizinhos` do que a média da nuvem mais
/// `sigma` desvios padrão. Devolve a nuvem limpa e quantos saíram.
pub fn limpar(m: &Malha, vizinhos: usize, sigma: f64) -> Result<(Malha, usize), Erro> {
    if m.pos.len() <= vizinhos || vizinhos == 0 {
        return Err(Erro::Operacao(format!("a nuvem tem {} pontos: use de 1 a {} vizinhos", m.pos.len(), m.pos.len().saturating_sub(1))));
    }
    let a = Arvore::nova(&m.pos);
    let media: Vec<f64> = m.pos.iter().map(|p| a.vizinhos(*p, vizinhos + 1).iter().map(|v| v.0.sqrt()).sum::<f64>() / vizinhos as f64).collect();
    let n = media.len() as f64;
    let geral = media.iter().sum::<f64>() / n;
    let dp = (media.iter().map(|x| (x - geral).powi(2)).sum::<f64>() / n).sqrt();
    // a folga relativa evita tirar pontos de uma grade perfeita por arredondamento
    let limite = geral + sigma.max(0.) * dp + 1e-9 * geral;
    let pos: Vec<V3> = m.pos.iter().zip(&media).filter(|(_, d)| **d <= limite).map(|(p, _)| *p).collect();
    let saiu = m.pos.len() - pos.len();
    Ok((Malha { nome: m.nome.clone(), pos, ..Default::default() }, saiu))
}

/// Um ponto por cubo de lado `passo`: o centro dos pontos que caem nele.
pub fn reduzir(m: &Malha, passo: f64) -> Result<Malha, Erro> {
    if !(passo > 0. && passo.is_finite()) {
        return Err(Erro::Operacao("o espaçamento da redução precisa ser maior que zero".into()));
    }
    let mut cubos: HashMap<[i64; 3], usize> = HashMap::new();
    let mut soma: Vec<(V3, f64)> = vec![];
    for p in &m.pos {
        let i = *cubos.entry(p.map(|v| (v / passo).floor() as i64)).or_insert_with(|| {
            soma.push(([0.; 3], 0.));
            soma.len() - 1
        });
        soma[i] = (add(soma[i].0, *p), soma[i].1 + 1.);
    }
    Ok(Malha { nome: m.nome.clone(), pos: soma.iter().map(|(s, n)| mul(*s, 1. / n)).collect(), ..Default::default() })
}

/// Normal de cada ponto pelo plano dos vizinhos, com o sentido propagado de vizinho em vizinho a
/// partir do ponto mais afastado do centro, que aponta para fora.
pub fn normais(pts: &[V3], viz: &[Vec<u32>]) -> Vec<V3> {
    let mut n: Vec<V3> = pts
        .iter()
        .zip(viz)
        .map(|(p, v)| {
            let todos = || v.iter().map(|i| pts[*i as usize]).chain([*p]);
            let c = mul(todos().fold([0.; 3], add), 1. / (v.len() + 1) as f64);
            let mut m = [[0.; 3]; 3];
            for q in todos() {
                let d = sub(q, c);
                for i in 0..3 {
                    for j in 0..3 {
                        m[i][j] += d[i] * d[j];
                    }
                }
            }
            autovetores(m).1[0]
        })
        .collect();
    let centro = mul(pts.iter().fold([0.; 3], |s, p| add(s, *p)), 1. / pts.len().max(1) as f64);
    let mut ordem: Vec<usize> = (0..pts.len()).collect();
    ordem.sort_by(|a, b| norma(sub(pts[*b], centro)).total_cmp(&norma(sub(pts[*a], centro))));
    let mut visto = vec![false; pts.len()];
    for s in ordem {
        if visto[s] {
            continue;
        }
        visto[s] = true;
        if dot(n[s], sub(pts[s], centro)) < 0. {
            n[s] = mul(n[s], -1.);
        }
        // passa primeiro pelos vizinhos mais paralelos: a dobra viva fica por último
        let mut fila = std::collections::BinaryHeap::from([(1_000_000u32, s)]);
        while let Some((_, i)) = fila.pop() {
            for &j in &viz[i] {
                let j = j as usize;
                if !visto[j] {
                    visto[j] = true;
                    let k = dot(n[i], n[j]);
                    if k < 0. {
                        n[j] = mul(n[j], -1.);
                    }
                    fila.push(((k.abs() * 1e6) as u32, j));
                }
            }
        }
    }
    n
}

/// Distância típica entre pontos vizinhos: a mediana da distância ao mais próximo.
pub fn espacamento(m: &Malha) -> f64 {
    if m.pos.len() < 2 {
        return 0.;
    }
    let a = Arvore::nova(&m.pos);
    let mut d: Vec<f64> = m.pos.iter().step_by((m.pos.len() / 2000).max(1)).map(|p| a.vizinhos(*p, 2)[1].0.sqrt()).collect();
    d.sort_by(f64::total_cmp);
    d[d.len() / 2]
}

/// Pontos como pedrinhas de quatro faces, só para mostrar e clicar. Nuvem grande mostra uma parte.
pub fn pedrinhas(m: &Malha, teto: usize) -> Malha {
    let passo = m.pos.len().div_ceil(teto.max(1)).max(1);
    let r = (espacamento(m) * 0.35).max(m.diagonal() * 5e-4).max(1e-6);
    let mut s = Malha::default();
    for p in m.pos.iter().step_by(passo) {
        let b = s.pos.len() as u32;
        s.pos.extend([[1., 1., 1.], [1., -1., -1.], [-1., 1., -1.], [-1., -1., 1.]].map(|d| add(*p, mul(d, r / 3f64.sqrt()))));
        s.tris.extend([[b, b + 1, b + 2], [b, b + 3, b + 1], [b, b + 2, b + 3], [b + 1, b + 3, b + 2]]);
    }
    s
}

/// Ruído com semente fixa, para gerar prova e exemplo sempre iguais: um número de −1 a 1 por chamada.
pub struct Ruido(u64);

impl Ruido {
    pub fn novo(semente: u64) -> Ruido {
        Ruido(semente)
    }

    pub fn proximo(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 52) as f64 - 1.
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::unit;

    #[test]
    fn texto_le_separadores_decimal_e_cabecalho() {
        let (m, p) = ler_texto(b"3\n0 0 0 10 255\n1.5,2.5,3.5\n# nota\n4\t5\t6\n").unwrap();
        assert_eq!(m.pos, vec![[0., 0., 0.], [1.5, 2.5, 3.5], [4., 5., 6.]]);
        assert_eq!(p, 1, "a contagem do PTS é pulada");
        assert_eq!(ler_texto("1,5;2,5;-3\n".as_bytes()).unwrap().0.pos, vec![[1.5, 2.5, -3.]]);
        assert!(ler_texto(b"nada aqui").unwrap_err().to_string().contains("x y z"));
        let lixo = "a b c\n".repeat(20) + "1 2 3\n";
        assert!(ler_texto(lixo.as_bytes()).is_err());
    }

    #[test]
    fn ply_sem_faces_vira_nuvem() {
        let p = std::env::temp_dir().join(format!("fenkra_nuvem_{}.ply", std::process::id()));
        std::fs::write(&p, "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nend_header\n0 0 0\n1 0 0\n0 2 0\n").unwrap();
        let m = ler_malha_ou_nuvem(&p);
        let _ = std::fs::remove_file(&p);
        let m = m.unwrap();
        assert_eq!((m.pos.len(), m.tris.len()), (3, 0));
        assert_eq!(crate::embutir::de_texto(&crate::embutir::para_texto(&m)).unwrap().pos, m.pos, "a nuvem mora no documento");
    }

    #[test]
    fn vizinhos_iguais_a_busca_direta() {
        let mut r = Ruido::novo(7);
        let pts: Vec<V3> = (0..500).map(|_| [r.proximo(), r.proximo(), r.proximo()]).collect();
        let a = Arvore::nova(&pts);
        for p in pts.iter().step_by(37) {
            let mut d: Vec<f64> = pts.iter().map(|q| dot(sub(*p, *q), sub(*p, *q))).collect();
            d.sort_by(f64::total_cmp);
            let v: Vec<f64> = a.vizinhos(*p, 9).iter().map(|x| x.0).collect();
            assert_eq!(v, d[..9]);
        }
    }

    #[test]
    fn limpar_tira_so_os_soltos_e_reduzir_afina() {
        // grade de 30 x 30 com passo 1 e três pontos longe
        let mut m = Malha { pos: (0..900).map(|i| [f64::from(i % 30), f64::from(i / 30), 0.]).collect(), ..Default::default() };
        m.pos.extend([[15., 15., 40.], [-60., 0., 0.], [15., 90., 5.]]);
        let (l, n) = limpar(&m, 8, 3.).unwrap();
        assert_eq!((n, l.pos.len()), (3, 900));
        // cubo de 3: 10 x 10 cubos, cada um com 9 pontos e centro em 1, 4, 7...
        let r = reduzir(&l, 3.).unwrap();
        assert_eq!(r.pos.len(), 100);
        assert!(norma(sub(r.pos[0], [1., 1., 0.])) < 1e-12);
        assert!(limpar(&Malha::default(), 8, 2.).is_err() && reduzir(&l, 0.).is_err());
    }

    #[test]
    fn normais_da_esfera_apontam_para_fora() {
        // espiral de 1000 pontos numa esfera de raio 20
        let pts: Vec<V3> = (0..1000)
            .map(|i| {
                let z = 1. - (2 * i + 1) as f64 / 1000.;
                let (r, f) = ((1. - z * z).sqrt(), i as f64 * 2.399_963);
                [20. * r * f.cos(), 20. * r * f.sin(), 20. * z]
            })
            .collect();
        let n = normais(&pts, &vizinhanca(&pts, 10));
        for (p, n) in pts.iter().zip(&n) {
            assert!(dot(unit(*p), *n) > 0.97, "{p:?} {n:?}");
        }
    }

    #[test]
    fn autovetores_da_diagonal_em_ordem() {
        let (l, v) = autovetores([[3., 0., 0.], [0., 1., 0.], [0., 0., 2.]]);
        assert_eq!(l, [1., 2., 3.]);
        assert_eq!(v[0].map(f64::abs), [0., 1., 0.]);
    }
}
