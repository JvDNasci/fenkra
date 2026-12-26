// SPDX-License-Identifier: LGPL-2.1-or-later
//! Textos de folha que não encostam em linha: usado pelo isométrico (B128) e pela prancha do chicote
//! (B138). Cada texto tenta posições em volta do ponto dele, da mais perto para a mais longe, e fica na
//! primeira que não toca linha nem outro texto.

use crate::st_dobra_corte::{largura_texto, Camada, Desenho};

type P = [f64; 2];

/// Folga mínima entre um texto e qualquer linha, em mm de papel.
pub(crate) const FOLGA: f64 = 1.;

/// Caixa de um texto (a mesma estimativa de largura de `Desenho::caixa`).
pub(crate) fn caixa_do_texto(pos: P, altura: f64, t: &str) -> (P, P) {
    (pos, [pos[0] + largura_texto(t, altura), pos[1] + altura])
}

/// O segmento passa pela caixa alargada em `folga`? (recorte pelos dois eixos)
pub(crate) fn toca(caixa: (P, P), folga: f64, a: P, b: P) -> bool {
    let (mut t0, mut t1) = (0f64, 1f64);
    for k in 0..2 {
        let (lo, hi) = (caixa.0[k] - folga, caixa.1[k] + folga);
        let d = b[k] - a[k];
        if d.abs() < 1e-12 {
            if a[k] < lo || a[k] > hi {
                return false;
            }
            continue;
        }
        let (u, v) = ((lo - a[k]) / d, (hi - a[k]) / d);
        t0 = t0.max(u.min(v));
        t1 = t1.min(u.max(v));
    }
    t0 <= t1
}

fn cruzam(a: (P, P), b: (P, P), folga: f64) -> bool {
    (0..2).all(|k| a.0[k] - folga < b.1[k] && b.0[k] - folga < a.1[k])
}

/// Escreve `t` perto de `alvo`. Devolve `false` se nenhuma posição estava livre: aí o texto vai para a
/// mais afastada e quem chama avisa.
pub(crate) fn escrever(d: &mut Desenho, alvo: P, altura: f64, t: &str) -> bool {
    let l = largura_texto(t, altura);
    let outros: Vec<(P, P)> = d.rotulos.iter().map(|r| caixa_do_texto(r.pos, r.altura, &r.texto)).collect();
    let livre = |c: (P, P)| {
        !outros.iter().any(|o| cruzam(c, *o, FOLGA))
            && !d.tracos.iter().any(|t| {
                t.pts.windows(2).any(|w| toca(c, FOLGA, w[0], w[1])) || (t.fechado && t.pts.len() > 2 && toca(c, FOLGA, t.pts[t.pts.len() - 1], t.pts[0]))
            })
    };
    let mut ultimo = [alvo[0], alvo[1]];
    for anel in 1..=16 {
        let raio = 2. + 1.5 * anel as f64;
        for k in 0..16 {
            // começa por cima e alterna os lados
            let a = std::f64::consts::FRAC_PI_2 + std::f64::consts::TAU / 16. * if k % 2 == 0 { (k / 2) as f64 } else { -((k + 1) / 2) as f64 };
            // o centro do texto anda numa elipse que respeita a largura dele
            let c = [alvo[0] + a.cos() * (raio + l / 2.), alvo[1] + a.sin() * (raio + altura / 2.)];
            let pos = [c[0] - l / 2., c[1] - altura / 2.];
            if livre(caixa_do_texto(pos, altura, t)) {
                d.texto(Camada::Cota, pos, altura, t);
                return true;
            }
            ultimo = pos;
        }
    }
    d.texto(Camada::Cota, ultimo, altura, t);
    false
}

/// Quebra o texto em linhas de até `n` letras, nos espaços.
pub(crate) fn quebrar(t: &str, n: usize) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for p in t.split_whitespace() {
        match out.last_mut() {
            Some(l) if l.chars().count() + 1 + p.chars().count() <= n => {
                l.push(' ');
                l.push_str(p);
            }
            _ => out.push(p.to_string()),
        }
    }
    out
}

/// Tabela com o canto de cima à esquerda em (x, y). A última coluna de cada linha quebra se passar da
/// largura. Devolve o y do pé.
pub(crate) fn tabela(d: &mut Desenho, x: f64, y: f64, larguras: &[f64], cabecalho: &[&str], linhas: &[Vec<String>]) -> f64 {
    const H: f64 = 2.2;
    const PASSO: f64 = 3.6;
    let total: f64 = larguras.iter().sum();
    let mut yc = y;
    d.linha(Camada::Contorno, [x, y], [x + total, y], false);
    let todas = std::iter::once(cabecalho.iter().map(|c| c.to_string()).collect::<Vec<_>>()).chain(linhas.iter().cloned());
    for l in todas {
        let celulas: Vec<Vec<String>> = l.iter().zip(larguras).map(|(t, w)| quebrar(t, ((w - 2.) / largura_texto("0", H)).floor().max(1.) as usize)).collect();
        let n = celulas.iter().map(Vec::len).max().unwrap_or(1).max(1);
        let mut xc = x;
        for (c, w) in celulas.iter().zip(larguras) {
            for (k, t) in c.iter().enumerate() {
                d.texto(Camada::Cota, [xc + 1., yc - PASSO * (k + 1) as f64], H, t.clone());
            }
            xc += w;
        }
        yc -= PASSO * n as f64 + 1.4;
        d.linha(Camada::Contorno, [x, yc], [x + total, yc], false);
    }
    let mut xc = x;
    for w in std::iter::once(&0.).chain(larguras) {
        xc += w;
        d.linha(Camada::Contorno, [xc, y], [xc, yc], false);
    }
    yc
}

/// Para os testes: textos que encostam em linha ou em outro texto.
#[cfg(test)]
pub(crate) fn encostados(d: &Desenho, folga: f64) -> Vec<String> {
    let caixas: Vec<_> = d.rotulos.iter().map(|r| (caixa_do_texto(r.pos, r.altura, &r.texto), r.texto.clone())).collect();
    let mut out = vec![];
    for (i, (c, t)) in caixas.iter().enumerate() {
        let linha = d.tracos.iter().any(|q| q.pts.windows(2).any(|w| toca(*c, folga, w[0], w[1])) || (q.fechado && q.pts.len() > 2 && toca(*c, folga, q.pts[q.pts.len() - 1], q.pts[0])));
        if linha || caixas[i + 1..].iter().any(|(o, _)| cruzam(*c, *o, 0.)) {
            out.push(t.clone());
        }
    }
    out
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn texto_desvia_da_linha_e_do_vizinho() {
        let mut d = Desenho::default();
        d.linha(Camada::Contorno, [-50., 0.], [50., 0.], false);
        assert!(escrever(&mut d, [0., 0.], 2.5, "300 mm"));
        assert!(escrever(&mut d, [0., 0.], 2.5, "300 mm"));
        assert!(encostados(&d, 0.9).is_empty());
    }

    #[test]
    fn segmento_e_caixa() {
        let c = ([0., 0.], [10., 5.]);
        assert!(toca(c, 0., [-5., 2.], [15., 2.]) && toca(c, 0., [2., 2.], [3., 3.]));
        assert!(!toca(c, 0., [-5., 6.], [15., 6.]) && toca(c, 1.5, [-5., 6.], [15., 6.]));
        assert!(!toca(c, 0., [-5., 3.], [3., 12.]));
    }
}
