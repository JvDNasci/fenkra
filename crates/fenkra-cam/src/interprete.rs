// SPDX-License-Identifier: LGPL-2.1-or-later
//! Lê o G-code de volta, como a máquina leria.
//!
//! A verificação roda sobre o que este módulo leu do texto final, com o cabeçalho e o rodapé da pessoa
//! dentro, e não sobre o caminho que o gerador quis escrever. Código que muda o significado dos números
//! (polegadas, incremental, outro plano) ou que não se sabe interpretar vira erro.

use crate::geo::{P2, P3};
use crate::problema::{Codigo, Problema};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arco {
    pub centro: P2,
    pub horario: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lido {
    /// linha do texto, a partir de 1
    pub linha: u32,
    pub rapido: bool,
    /// eixo ainda desconhecido vale NaN
    pub de: P3,
    pub a: P3,
    pub arco: Option<Arco>,
    pub f: f64,
    pub s: f64,
    /// fuso ou feixe ligado
    pub ligado: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Leitura {
    pub movs: Vec<Lido>,
    pub problemas: Vec<Problema>,
    /// segundos de pausa
    pub pausas: f64,
    /// chegou ao M2 ou M30
    pub fim: bool,
}

/// Códigos G que não movem nem mudam a leitura dos números.
const NEUTROS: [u32; 13] = [400, 490, 540, 550, 560, 570, 580, 590, 610, 640, 800, 940, 911];

pub fn ler(texto: &str, pausa_ms: bool) -> Leitura {
    let mut out = Leitura::default();
    let mut pos: P3 = [f64::NAN; 3];
    let (mut modo, mut f, mut s, mut ligado) = (None::<u8>, f64::NAN, 0., false);
    let (mut mm, mut abs, mut xy) = (false, false, false);
    'linhas: for (k, bruta) in texto.lines().enumerate() {
        let linha = k as u32 + 1;
        let mut erro = |t: &'static str, a: String| out.problemas.push(Problema::grave(Codigo::Programa, None, t, &[]).com(a).na_linha(linha));
        let palavras = match palavras(bruta) {
            Ok(p) => p,
            Err(t) => {
                erro("Linha {0} do G-code não pôde ser lida.", format!("{linha}: {t}"));
                continue;
            }
        };
        let mut alvo = [None::<f64>; 3];
        let (mut i, mut j, mut p) = (None, None, None);
        let (mut pausa, mut casa, mut esquece) = (false, false, false);
        for (l, v) in palavras {
            match l {
                'G' => match (v * 10.).round() as u32 {
                    g @ (0 | 10 | 20 | 30) => modo = Some((g / 10) as u8),
                    40 => pausa = true,
                    210 => mm = true,
                    900 => abs = true,
                    170 => xy = true,
                    430 => {}
                    280 | 300 | 530 => casa = true,
                    n if NEUTROS.contains(&n) => {}
                    _ => erro("O código {0} não é aceito: a verificação não sabe o que a máquina faria.", format!("G{v}")),
                },
                'M' => match v as u32 {
                    3 | 4 => ligado = true,
                    5 => ligado = false,
                    0 | 1 | 6 => esquece = true,
                    2 | 30 => {
                        out.fim = true;
                        ligado = false;
                    }
                    7..=9 => {}
                    _ => erro("O código {0} não é aceito: a verificação não sabe o que a máquina faria.", format!("M{v}")),
                },
                'X' => alvo[0] = Some(v),
                'Y' => alvo[1] = Some(v),
                'Z' => alvo[2] = Some(v),
                'I' => i = Some(v),
                'J' => j = Some(v),
                'F' => f = v,
                'S' => s = v,
                'P' => p = Some(v),
                'N' | 'T' | 'H' | 'O' => {}
                _ => erro("O código {0} não é aceito: a verificação não sabe o que a máquina faria.", format!("{l}{v}")),
            }
        }
        if esquece {
            // parada ou troca: a pessoa ou o trocador mexe nos eixos
            pos = [f64::NAN; 3];
        }
        if pausa {
            match p {
                Some(v) if v >= 0. => out.pausas += if pausa_ms { v / 1000. } else { v },
                _ => erro("Linha {0} do G-code não pôde ser lida.", format!("{linha}: G4")),
            }
        }
        if casa {
            erro("O código {0} não é aceito: a verificação não sabe o que a máquina faria.", bruta.trim().into());
            pos = [f64::NAN; 3];
            continue;
        }
        if alvo.iter().any(Option::is_some) || i.is_some() || j.is_some() {
            if !(mm && abs && xy) {
                erro("O cabeçalho precisa ter G21, G90 e G17 antes do primeiro movimento.", String::new());
                break 'linhas;
            }
            let Some(m) = modo else {
                erro("Linha {0} do G-code não pôde ser lida.", format!("{linha}: {}", bruta.trim()));
                continue;
            };
            let a = [0, 1, 2].map(|e| alvo[e].unwrap_or(pos[e]));
            let arco = if m >= 2 {
                let c = [pos[0] + i.unwrap_or(0.), pos[1] + j.unwrap_or(0.)];
                let (r0, r1) = ((pos[0] - c[0]).hypot(pos[1] - c[1]), (a[0] - c[0]).hypot(a[1] - c[1]));
                // folga comum dos controles: 0,005 mm ou 0,1% do raio
                let serve = r0 > 0. && (r0 - r1).abs() <= 0.005_f64.max(0.001 * r0);
                if !serve {
                    erro("Arco com início e fim a distâncias diferentes do centro ({0}).", bruta.trim().into());
                }
                Some(Arco { centro: c, horario: m == 2 })
            } else {
                None
            };
            if m != 0 && (f.is_nan() || f <= 0.) {
                erro("Movimento de corte sem avanço F ({0}).", bruta.trim().into());
            }
            out.movs.push(Lido { linha, rapido: m == 0, de: pos, a, arco, f, s, ligado });
            pos = a;
        }
        if out.fim {
            break;
        }
    }
    if !out.fim {
        out.problemas.push(Problema::grave(Codigo::Programa, None, "O programa não termina com M2 ou M30.", &[]));
    }
    out
}

/// Separa letra e número, sem os comentários.
fn palavras(l: &str) -> Result<Vec<(char, f64)>, String> {
    let mut limpa = String::new();
    let mut dentro = false;
    for c in l.chars() {
        match c {
            '(' => dentro = true,
            ')' if dentro => dentro = false,
            ';' if !dentro => break,
            _ if dentro => {}
            c if c.is_whitespace() || c == '%' => {}
            c => limpa.push(c.to_ascii_uppercase()),
        }
    }
    if dentro {
        return Err("(".into());
    }
    let mut out = vec![];
    let mut it = limpa.chars().peekable();
    while let Some(c) = it.next() {
        if !c.is_ascii_uppercase() {
            return Err(c.to_string());
        }
        let mut n = String::new();
        while let Some(d) = it.peek().copied().filter(|d| d.is_ascii_digit() || matches!(d, '.' | '-' | '+')) {
            n.push(d);
            it.next();
        }
        out.push((c, n.parse::<f64>().map_err(|_| format!("{c}{n}"))?));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAB: &str = "G21 G90 G17\n";

    #[test]
    fn le_modal_e_comentario() {
        let l = ler(&format!("{CAB}G0 Z5 (sobe) \nX1 Y2 ; vai\nM3 S1000\nG1 Z-1 F100\nG3 X3 Y2 I1 J0\nM5\nM30\n"), false);
        assert!(l.problemas.is_empty(), "{:?}", l.problemas);
        assert_eq!(l.movs.len(), 4);
        assert!(l.movs[0].a[0].is_nan() && l.movs[1].a == [1., 2., 5.] && l.movs[1].rapido);
        assert_eq!(l.movs[3].arco, Some(Arco { centro: [2., 2.], horario: false }));
        assert!(l.movs[2].ligado && l.movs[2].s == 1000.);
    }

    #[test]
    fn recusa_o_que_muda_a_leitura() {
        for t in ["G20\nG0 Z5\nM30", "G91\nG0 Z5\nM30", "G53 G0 Z0\nM30", "G28\nM30", "G1 X1,5 F100\nM30", "G1 X1\nM30", "G2 X10 Y0 I1 J0 F100\nM30", "M98 P1\nM30", "G0 Z5"] {
            let l = ler(&format!("{CAB}{t}\n"), false);
            assert!(l.problemas.iter().any(|p| p.grave), "{t}");
        }
        assert!(ler("G0 Z5\nM30\n", false).problemas.iter().any(|p| p.grave), "sem G21, G90 e G17");
    }

    #[test]
    fn troca_faz_esquecer_a_posicao() {
        let l = ler(&format!("{CAB}G0 Z5\nG0 X1 Y1\nT2 M6\nG0 X2\nM30\n"), false);
        assert!(l.movs[2].de[2].is_nan() && l.movs[2].a[2].is_nan());
    }
}
