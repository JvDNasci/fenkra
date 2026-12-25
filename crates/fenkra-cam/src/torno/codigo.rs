// SPDX-License-Identifier: LGPL-2.1-or-later
//! G-code do torno, escrito e lido de volta. O que se confere e simula é o texto lido, como na fresa
//! (ADR 0114). O leitor só aceita o que este módulo sabe conferir; o resto é erro grave.

use super::caminho::MovT;
use super::MontadoTorno;
use crate::geo::P2;
use crate::pos::{ascii, numero, Escrito, AVISO};
use crate::problema::{Codigo, Problema};
use fenkra_core::torno::{OpTorno, PalavraRosca, PalavraTroca, PosTorno};

/// Ponto de troca de ferramenta além do bruto: no raio e na frente (mm).
pub const TROCA: P2 = [50., 25.];

fn com(t: &str) -> String {
    format!("({})", ascii(t))
}

/// Escreve o programa inteiro.
pub fn escrever(nome: &str, maquina: &str, pos: &PosTorno, m: &MontadoTorno, blocos: &[(&OpTorno, &[MovT])]) -> Escrito {
    let mut l: Vec<(String, Option<u32>)> = vec![];
    l.push((com(nome), None));
    l.extend(AVISO.iter().map(|a| (com(a), None)));
    l.push((com(&format!("{maquina} - X EM {}", if pos.diametro { "DIAMETRO" } else { "RAIO" })), None));
    l.push((com(&format!("ZERO NA PONTA LIVRE - BRUTO D{} - CASTANHA EM Z{}", numero(2. * m.raio_bruto, 2), numero(m.castanha_z, 2))), None));
    l.extend(pos.cabecalho.lines().map(|x| (x.trim().to_string(), None)));
    let k = if pos.diametro { 2. } else { 1. };
    let x = |r: f64| format!("X{}", numero(r * k, 4));
    let z = |v: f64| format!("Z{}", numero(v, 4));
    let troca = [m.frente + TROCA[0], m.raio_bruto + TROCA[1]];
    let mut ferramenta = None;
    for (o, movs) in blocos {
        let id = Some(o.id);
        l.push((com(&format!("{} - {}", o.nome, o.ferramenta.nome)), id));
        // sempre para fora no raio antes de andar no eixo
        l.push((format!("G0 {}", x(troca[1])), id));
        l.push((format!("G0 {}", z(troca[0])), id));
        if ferramenta != Some(o.ferramenta.numero) {
            let n = o.ferramenta.numero;
            if ferramenta.is_some() {
                l.push(("M5".into(), id));
            }
            l.push((match pos.troca { PalavraTroca::TM6 => format!("T{n} M6"), PalavraTroca::Torre => format!("T{n:02}{n:02}") }, id));
            ferramenta = Some(n);
        }
        l.push((format!("S{} M3", numero(o.rpm, 0)), id));
        let mut f = String::new();
        for mv in *movs {
            let eixos = |p: &P2| [(!p[1].is_nan()).then(|| x(p[1])), (!p[0].is_nan()).then(|| z(p[0]))].into_iter().flatten().collect::<Vec<_>>().join(" ");
            let t = match mv {
                MovT::Rapido(p) => format!("G0 {}", eixos(p)),
                MovT::Reta(p, v) => {
                    let novo = format!(" F{}", numero(*v, 2));
                    let t = format!("G1 {}{}", eixos(p), if novo == f { "" } else { novo.as_str() });
                    f = novo;
                    t
                }
                MovT::Rosca(p, passo) => {
                    // na G32 o F vira passo: o próximo G1 repete o avanço
                    f.clear();
                    match pos.rosca {
                        PalavraRosca::G33K => format!("G33 {} K{}", z(p[0]), numero(*passo, 4)),
                        PalavraRosca::G32F => format!("G32 {} F{}", z(p[0]), numero(*passo, 4)),
                    }
                }
                MovT::Pausa(s) => format!("G4 P{}", numero(*s, 2)),
            };
            l.push((t, id));
        }
    }
    let ultima = blocos.last().map(|b| b.0.id);
    if !blocos.is_empty() {
        l.push((format!("G0 {}", x(troca[1])), ultima));
        l.push((format!("G0 {}", z(troca[0])), ultima));
    }
    l.extend(pos.rodape.lines().map(|x| (x.trim().to_string(), None)));
    let mut e = Escrito::default();
    for (t, o) in l {
        e.texto.push_str(&t);
        e.texto.push('\n');
        e.op_da_linha.push(o);
    }
    e
}

/// Um movimento lido: `[z, r]` da ponta, com o raio já convertido.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LidoT {
    pub linha: u32,
    pub rapido: bool,
    /// passo, quando preso à volta do fuso
    pub passo: Option<f64>,
    pub de: P2,
    pub a: P2,
    /// mm/min
    pub f: f64,
    pub s: f64,
    pub ligado: bool,
}

#[derive(Clone, Debug, Default)]
pub struct LeituraT {
    pub movs: Vec<LidoT>,
    pub problemas: Vec<Problema>,
    pub pausas: f64,
}

/// Palavras `letra + número` de uma linha, sem comentários. `None` = linha que não dá para ler.
fn palavras(l: &str) -> Option<Vec<(char, f64)>> {
    let mut limpa = String::new();
    let mut nivel = false;
    for c in l.chars() {
        match c {
            '(' => nivel = true,
            ')' => nivel = false,
            ';' if !nivel => break,
            c if !nivel && !c.is_whitespace() => limpa.push(c.to_ascii_uppercase()),
            _ => {}
        }
    }
    let mut v = vec![];
    let mut it = limpa.chars().peekable();
    while let Some(c) = it.next() {
        if c == '%' {
            continue;
        }
        if !c.is_ascii_alphabetic() {
            return None;
        }
        let mut n = String::new();
        while let Some(d) = it.next_if(|d| d.is_ascii_digit() || matches!(d, '.' | '-' | '+')) {
            n.push(d);
        }
        v.push((c, n.parse::<f64>().ok()?));
    }
    Some(v)
}

/// Lê o programa. `diametro` diz como o X foi pedido; G7 e G8 no texto têm de concordar.
pub fn ler(texto: &str, diametro: bool) -> LeituraT {
    let mut out = LeituraT::default();
    let grave = |v: &mut Vec<Problema>, c, t, l: u32, a: String| v.push(Problema::grave(c, None, t, &[]).com(a).na_linha(l));
    let (mut g, mut pos, mut f, mut s, mut ligado, mut mm) = (None::<u32>, [f64::NAN; 2], 0., 0., false, false);
    let k = if diametro { 0.5 } else { 1. };
    for (i, t) in texto.lines().enumerate() {
        let linha = i as u32 + 1;
        let Some(ps) = palavras(t) else {
            grave(&mut out.problemas, Codigo::Programa, "Linha que o programa não sabe ler: {0}.", linha, t.trim().into());
            continue;
        };
        let (mut novo, mut passo, mut espera, mut f_lido, mut pausa) = (pos, None, None, None, false);
        let mut anda = false;
        for (c, v) in &ps {
            match c {
                'G' => match (v * 10.).round() as i64 {
                    0 => g = Some(0),
                    10 => g = Some(1),
                    320 => g = Some(32),
                    330 => g = Some(33),
                    40 => pausa = true,
                    210 => mm = true,
                    70 | 80 if (*v == 7.) != diametro => grave(&mut out.problemas, Codigo::Programa, "{0} no texto não combina com a opção de X em diâmetro.", linha, format!("G{v}")),
                    // plano ZX, absoluto, avanço por minuto, rotação fixa, sem compensação, zero da peça
                    70 | 80 | 180 | 900 | 940 | 980 | 970 | 400 | 490 | 800 | 540 | 550 | 560 | 570 | 580 | 590 => {}
                    _ => grave(&mut out.problemas, Codigo::Programa, "{0} não é conferido pelo programa: tire do começo ou do fim do arquivo.", linha, format!("G{v}")),
                },
                'M' => match *v as i64 {
                    3 | 4 => ligado = true,
                    5 | 2 | 30 => ligado = false,
                    // trocar para o fuso
                    6 => ligado = false,
                    0 | 1 | 8 | 9 | 7 => {}
                    _ => grave(&mut out.problemas, Codigo::Programa, "{0} não é conferido pelo programa: tire do começo ou do fim do arquivo.", linha, format!("M{v}")),
                },
                'X' => (novo[1], anda) = (v * k, true),
                'Z' => (novo[0], anda) = (*v, true),
                'F' => f_lido = Some(*v),
                'K' => passo = Some(*v),
                'S' => s = *v,
                'P' => espera = Some(*v),
                'T' | 'N' | 'O' => {}
                _ => grave(&mut out.problemas, Codigo::Programa, "{0} não é conferido pelo programa: tire do começo ou do fim do arquivo.", linha, format!("{c}{v}")),
            }
        }
        if pausa {
            out.pausas += espera.unwrap_or(0.).max(0.);
            continue;
        }
        // na G32 o F é o passo e não muda o avanço
        match (g, f_lido) {
            (Some(32), Some(v)) => passo = Some(v),
            (_, Some(v)) => f = v,
            _ => {}
        }
        if !anda {
            continue;
        }
        let presa = matches!(g, Some(32 | 33));
        if g.is_none() {
            grave(&mut out.problemas, Codigo::Programa, "Movimento sem G0 nem G1 antes: {0}.", linha, t.trim().into());
        }
        if presa && passo.is_none_or(|p| p <= 0.) {
            grave(&mut out.problemas, Codigo::Programa, "Rosca sem passo: {0}.", linha, t.trim().into());
        }
        out.movs.push(LidoT { linha, rapido: g == Some(0), passo: passo.filter(|_| presa), de: pos, a: novo, f, s, ligado });
        pos = novo;
    }
    if !mm {
        out.problemas.push(Problema::grave(Codigo::Programa, None, "O começo do arquivo precisa ter G21, que é milímetro.", &[]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diametro_vira_raio_e_rosca_guarda_o_passo() {
        let l = ler("G21 G18\nS300 M3\nG0 X20 Z2\nG1 Z-10 F60\nG33 Z-20 K1.5\nG4 P0.5\nM5\n", true);
        assert!(l.problemas.is_empty(), "{:?}", l.problemas);
        assert_eq!(l.pausas, 0.5);
        assert_eq!((l.movs[0].a, l.movs[0].rapido), ([2., 10.], true));
        assert_eq!((l.movs[1].a, l.movs[1].f), ([-10., 10.], 60.));
        assert_eq!((l.movs[2].passo, l.movs[2].f, l.movs[2].s), (Some(1.5), 60., 300.));
        // G32: o F é o passo e o avanço antigo continua valendo
        let l = ler("G21\nG0 X20 Z2\nG1 Z0 F60\nG32 Z-20 F1.5\nG1 X22\n", false);
        assert_eq!((l.movs[2].passo, l.movs[3].f), (Some(1.5), 60.));
        assert_eq!(l.movs[0].a, [2., 20.]);
    }

    #[test]
    fn o_que_nao_se_confere_e_erro() {
        for t in ["G20", "G91", "G95", "G96 S200", "G2 X10 Z-5 R5", "G71 U1 R1", "G41", "M98 P10", "X=5", "U1"] {
            let l = ler(&format!("G21\n{t}\n"), true);
            assert!(l.problemas.iter().any(|p| p.grave && p.linha == Some(2)), "{t}");
        }
        assert!(ler("G0 X1\n", true).problemas.iter().any(|p| p.texto.contains("G21")));
        // G8 é X em raio: não combina com diâmetro
        assert_eq!(ler("G21\nG8\n", true).problemas.len(), 1);
        assert_eq!(ler("G21\nG8\n", false).problemas.len(), 0);
        assert_eq!(ler("G21\nG7\n", true).problemas.len(), 0);
    }
}
