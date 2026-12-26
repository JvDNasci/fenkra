// SPDX-License-Identifier: LGPL-2.1-or-later
//! IDF 2.0 e 3.0: um arquivo de texto com a placa e outro, ao lado, com a biblioteca de componentes. Cada
//! seção vai de `.NOME` a `.END_NOME`, com campos separados por espaço e texto entre aspas.
//!
//! O arquivo da placa só traz o nome de cada componente. Contorno e altura vêm da biblioteca, com o mesmo
//! nome e outra extensão. Sem ela a placa entra e os componentes vão contados para o relatório.

use super::{fechar, Furo, Lugar, Pacote, Placa, AREA, FURO_VIA, NAO_COLOCADO, SEM_ALTURA, SEM_BIBLIOTECA};
use crate::ErroConv;
use fenkra_dxf::{Entidade, Vertice};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// Extensões que a biblioteca usa, na ordem de procura.
const BIBLIOTECAS: [&str; 5] = ["emp", "idl", "ldf", "pro", "lib"];

fn ruim(m: impl std::fmt::Display) -> ErroConv {
    ErroConv::Leitura(format!("IDF: {m}"))
}

/// Campos de uma linha; texto entre aspas é um campo só.
fn campos(l: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut resto = l.trim();
    while !resto.is_empty() {
        let (campo, depois) = match resto.strip_prefix('"') {
            Some(r) => r.split_once('"').unwrap_or((r, "")),
            None => resto.split_once(char::is_whitespace).unwrap_or((resto, "")),
        };
        v.push(campo.to_string());
        resto = depois.trim_start();
    }
    v
}

struct Secao {
    nome: String,
    /// número da primeira linha, para a mensagem
    linha: usize,
    linhas: Vec<Vec<String>>,
}

pub(crate) fn parece(texto: &str) -> bool {
    let mut l = texto.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'));
    l.next().is_some_and(|l| l.eq_ignore_ascii_case(".HEADER")) && l.next().is_some_and(|l| campos(l).first().is_some_and(|c| c.to_uppercase().ends_with("_FILE")))
}

fn secoes(b: &[u8]) -> Result<Vec<Secao>, ErroConv> {
    let t = String::from_utf8_lossy(b);
    let mut v: Vec<Secao> = Vec::new();
    let mut aberta: Option<Secao> = None;
    for (i, l) in t.trim_start_matches('\u{feff}').lines().enumerate() {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if let Some(nome) = l.strip_prefix('.').filter(|n| n.starts_with(|c: char| c.is_ascii_alphabetic())) {
            let nome = nome.split_whitespace().next().unwrap_or("").to_uppercase();
            match (nome.strip_prefix("END_"), aberta.take()) {
                (Some(fim), Some(s)) if fim == s.nome => v.push(s),
                (None, None) => aberta = Some(Secao { nome, linha: i + 1, linhas: vec![] }),
                (_, Some(s)) => return Err(ruim(format!("a seção .{} da linha {} não termina: o arquivo está cortado ou corrompido", s.nome, s.linha))),
                (Some(_), None) => return Err(ruim(format!("a linha {} fecha uma seção que não foi aberta", i + 1))),
            }
        } else if let Some(s) = &mut aberta {
            s.linhas.push(campos(l));
        }
    }
    match aberta {
        Some(s) => Err(ruim(format!("a seção .{} da linha {} não termina: o arquivo está cortado", s.nome, s.linha))),
        None => Ok(v),
    }
}

fn numero(c: &[String], i: usize, s: &Secao) -> Result<f64, ErroConv> {
    c.get(i).and_then(|t| t.parse::<f64>().ok()).filter(|v| v.is_finite() && v.abs() < 1e9).ok_or_else(|| ruim(format!("número inválido na seção .{} da linha {}", s.nome, s.linha)))
}

fn em_mm(unidade: &str) -> Result<f64, ErroConv> {
    match unidade.to_uppercase().as_str() {
        "MM" => Ok(1.),
        // milésimo de polegada
        "THOU" => Ok(0.0254),
        // décimo de micrometro, da versão 2
        "TNM" => Ok(1e-5),
        outra => Err(ruim(format!("unidade desconhecida: '{outra}'"))),
    }
}

/// Laços de um contorno, pelo número no primeiro campo. O ângulo de cada linha é o do arco que chega nela;
/// 360 é um círculo com centro no ponto anterior.
fn lacos(linhas: &[Vec<String>], s: &Secao, mm: f64) -> Result<Vec<Entidade>, ErroConv> {
    let mut por_laco: BTreeMap<i64, Vec<[f64; 3]>> = BTreeMap::new();
    for c in linhas {
        let laco = numero(c, 0, s)? as i64;
        por_laco.entry(laco).or_default().push([numero(c, 1, s)? * mm, numero(c, 2, s)? * mm, numero(c, 3, s)?]);
    }
    let mut v = Vec::new();
    for pontos in por_laco.into_values() {
        if let [c, p] = pontos[..] {
            if p[2].abs() >= 360. - 1e-6 {
                v.push(Entidade::Circulo { centro: [c[0], c[1]], raio: (p[0] - c[0]).hypot(p[1] - c[1]) });
                continue;
            }
        }
        let vertices = pontos.iter().enumerate().map(|(i, p)| Vertice { p: [p[0], p[1]], bojo: pontos.get(i + 1).map(|q| (q[2].to_radians() / 4.).tan()).unwrap_or(0.) }).collect();
        v.push(fechar(vertices).ok_or_else(|| ruim(format!("contorno com pontos de menos na seção .{} da linha {}", s.nome, s.linha)))?);
    }
    Ok(v)
}

struct Cabecalho {
    tipo: String,
    versao: f64,
    nome: String,
    mm: f64,
    unidade: String,
}

fn cabecalho(v: &[Secao]) -> Result<Cabecalho, ErroConv> {
    let s = v.iter().find(|s| s.nome == "HEADER").ok_or_else(|| ruim("falta o cabeçalho"))?;
    let um = s.linhas.first().ok_or_else(|| ruim("cabeçalho vazio"))?;
    let tipo = um.first().cloned().unwrap_or_default().to_uppercase();
    let versao = numero(um, 1, s)?;
    if !(2. ..4.).contains(&versao) {
        return Err(ruim(format!("versão {versao} não é lida: exporte em 2.0 ou 3.0")));
    }
    // a biblioteca não tem a segunda linha: cada componente diz a própria unidade
    let dois = s.linhas.get(1);
    let unidade = dois.and_then(|l| l.last()).cloned().unwrap_or_else(|| "MM".into());
    let mm = em_mm(&unidade)?;
    let nome = dois.filter(|l| l.len() > 1).map(|l| l[0].clone()).unwrap_or_default();
    Ok(Cabecalho { tipo, versao, nome, mm, unidade: unidade.to_uppercase() })
}

/// Biblioteca: componente por geometria e código, em maiúsculas. `None` é o que não tem altura.
type Biblioteca = HashMap<(String, String), Option<Pacote>>;

fn chave(geometria: &str, codigo: &str) -> (String, String) {
    (geometria.to_uppercase(), codigo.to_uppercase())
}

fn biblioteca(b: &[u8]) -> Result<Biblioteca, ErroConv> {
    let v = secoes(b)?;
    if cabecalho(&v)?.tipo != "LIBRARY_FILE" {
        return Err(ruim("o arquivo ao lado da placa não é uma biblioteca de componentes"));
    }
    let mut m = Biblioteca::new();
    for s in v.iter().filter(|s| s.nome == "ELECTRICAL" || s.nome == "MECHANICAL") {
        let c = s.linhas.first().filter(|c| c.len() >= 4).ok_or_else(|| ruim(format!("componente incompleto na linha {}", s.linha)))?;
        let mm = em_mm(&c[2])?;
        let altura = numero(c, 3, s)? * mm;
        let pontos: Vec<Vec<String>> = s.linhas[1..].iter().filter(|l| l.first().is_some_and(|x| x.parse::<f64>().is_ok())).cloned().collect();
        let contorno = lacos(&pontos, s, mm)?.into_iter().next();
        let nome = if c[1].is_empty() || c[1] == c[0] { c[0].clone() } else { format!("{} {}", c[0], c[1]) };
        m.insert(chave(&c[0], &c[1]), contorno.filter(|_| altura > 0.).map(|contorno| Pacote { nome, contorno, altura }));
    }
    Ok(m)
}

/// Biblioteca ao lado da placa. Não achar é comum e não é erro; achar uma ilegível é.
fn biblioteca_ao_lado(caminho: &Path) -> Result<Biblioteca, ErroConv> {
    for e in BIBLIOTECAS {
        for e in [e.to_string(), e.to_uppercase()] {
            let c = caminho.with_extension(e);
            if c.is_file() && c != caminho {
                let b = crate::importar::ler_arquivo(&c)?;
                if parece(&String::from_utf8_lossy(&b[..b.len().min(4096)])) {
                    return biblioteca(&b);
                }
            }
        }
    }
    Ok(Biblioteca::new())
}

pub(crate) fn ler(caminho: &Path, b: &[u8]) -> Result<Placa, ErroConv> {
    let v = secoes(b)?;
    let h = cabecalho(&v)?;
    match h.tipo.as_str() {
        "BOARD_FILE" => {}
        "LIBRARY_FILE" => return Err(ruim("este arquivo é a biblioteca de componentes: abra o da placa (.emn, .idb ou .bdf), que a biblioteca ao lado entra junto")),
        "PANEL_FILE" => return Err(ruim("este arquivo é um painel com várias placas: exporte a placa sozinha")),
        outro => return Err(ruim(format!("'{outro}' não é um arquivo de placa"))),
    }
    let tres = h.versao >= 3.;
    let mut p = Placa { nome: h.nome.clone(), unidade: h.unidade.clone(), versao: format!("IDF {:.1}", h.versao), ..Default::default() };
    let pacotes = biblioteca_ao_lado(caminho)?;
    let mut indices: HashMap<(String, String), usize> = HashMap::new();
    for s in &v {
        match s.nome.as_str() {
            "HEADER" => {}
            "BOARD_OUTLINE" => {
                let um = s.linhas.first().ok_or_else(|| ruim("contorno da placa vazio"))?;
                p.espessura = numero(um, 0, s)? * h.mm;
                p.contornos = lacos(&s.linhas[1..], s, h.mm)?;
            }
            "DRILLED_HOLES" => {
                for c in &s.linhas {
                    if c.iter().skip(3).any(|t| t.eq_ignore_ascii_case("VIA")) {
                        p.ignorar(FURO_VIA, 1);
                        continue;
                    }
                    p.furos.push(Furo { raio: numero(c, 0, s)? * h.mm / 2., centro: [numero(c, 1, s)? * h.mm, numero(c, 2, s)? * h.mm] });
                }
            }
            "PLACEMENT" => {
                if s.linhas.len() % 2 != 0 {
                    return Err(ruim("a lista de componentes tem uma linha sobrando: o arquivo está corrompido"));
                }
                for par in s.linhas.chunks_exact(2) {
                    let (quem, onde) = (&par[0], &par[1]);
                    // a versão 2 não tem a distância até a face
                    let i = if tres { 1 } else { 0 };
                    let lado = onde.get(3 + i).map(|t| t.to_uppercase()).unwrap_or_default();
                    if onde.get(4 + i).is_some_and(|t| t.eq_ignore_ascii_case("UNPLACED")) {
                        p.ignorar(NAO_COLOCADO, 1);
                        continue;
                    }
                    if lado != "TOP" && lado != "BOTTOM" {
                        return Err(ruim(format!("componente sem o lado da placa na seção .PLACEMENT da linha {}", s.linha)));
                    }
                    let vazio = String::new();
                    let codigo = quem.get(1).unwrap_or(&vazio);
                    let k = chave(quem.first().unwrap_or(&vazio), codigo);
                    let indice = match (indices.get(&k), pacotes.get(&k)) {
                        (Some(i), _) => *i,
                        (None, Some(Some(q))) => {
                            p.pacotes.push(q.clone());
                            indices.insert(k, p.pacotes.len() - 1);
                            p.pacotes.len() - 1
                        }
                        (None, Some(None)) => {
                            p.ignorar(SEM_ALTURA, 1);
                            continue;
                        }
                        (None, None) => {
                            p.ignorar(SEM_BIBLIOTECA, 1);
                            continue;
                        }
                    };
                    let refdes = quem.get(2).filter(|r| !r.is_empty() && !r.eq_ignore_ascii_case("NOREFDES")).cloned();
                    p.lugares.push(Lugar {
                        nome: refdes.unwrap_or_else(|| p.pacotes[indice].nome.clone()),
                        pacote: indice,
                        pos: [numero(onde, 0, s)? * h.mm, numero(onde, 1, s)? * h.mm],
                        afastado: if tres { numero(onde, 2, s)? * h.mm } else { 0. },
                        giro: numero(onde, 2 + i, s)?,
                        embaixo: lado == "BOTTOM",
                    });
                }
            }
            _ => p.ignorar(AREA, 1),
        }
    }
    Ok(p)
}

/// Placa de 100 x 60 x 1,6 mm em milésimos de polegada, com um furo de 4 mm e dois componentes iguais.
pub(crate) const AMOSTRA: &str = "\
.HEADER
BOARD_FILE 3.0 \"Fenkra\" 2026/12/25.00:00:00 1
\"Placa de prova\" THOU
.END_HEADER
.BOARD_OUTLINE MCAD
62.99212598425197
0 0 0 0
0 3937.0078740157483 0 0
0 3937.0078740157483 2362.2047244094488 0
0 0 2362.2047244094488 0
0 0 0 0
.END_BOARD_OUTLINE
.DRILLED_HOLES
157.48031496062993 393.7007874015748 393.7007874015748 NPTH BOARD MTG ECAD
12 1000 1000 PTH BOARD VIA ECAD
.END_DRILLED_HOLES
.PLACEMENT
CAIXA CI-1 U1
1968.5039370078741 1181.1023622047244 0 90 TOP PLACED
CAIXA CI-1 U2
1968.5039370078741 1181.1023622047244 0 0 BOTTOM PLACED
SEM MEDIDA X1
0 0 0 0 TOP PLACED
.END_PLACEMENT
";

/// Componente de 20 x 10 x 5 mm, com a origem no canto.
pub(crate) const AMOSTRA_BIBLIOTECA: &str = "\
.HEADER
LIBRARY_FILE 3.0 \"Fenkra\" 2026/12/25.00:00:00 1
.END_HEADER
.ELECTRICAL
CAIXA CI-1 MM 5
0 0 0 0
0 20 0 0
0 20 10 0
0 0 10 0
0 0 0 0
PROP POWER_MAX 1
.END_ELECTRICAL
";

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn campos_com_aspas_e_espaco() {
        assert_eq!(campos("a \"b c\"  1.5 \"\" d"), ["a", "b c", "1.5", "", "d"]);
    }

    #[test]
    fn placa_de_amostra_sem_biblioteca_conta_os_componentes() {
        let p = ler(Path::new("Z:/nao existe/placa.emn"), AMOSTRA.as_bytes()).unwrap();
        assert!((p.espessura - 1.6).abs() < 1e-9);
        assert_eq!(p.furos.len(), 1);
        assert!((p.furos[0].raio - 2.).abs() < 1e-9 && (p.furos[0].centro[0] - 10.).abs() < 1e-9);
        assert_eq!((p.lugares.len(), p.ignorados[SEM_BIBLIOTECA], p.ignorados[FURO_VIA]), (0, 3, 1));
    }

    #[test]
    fn arco_e_circulo_no_contorno() {
        let s = Secao { nome: "T".into(), linha: 1, linhas: vec![] };
        let l = |t: &str| lacos(&t.lines().map(campos).collect::<Vec<_>>(), &s, 1.);
        // meio círculo de 180 graus que chega no segundo ponto: bojo 1 no primeiro
        let v = l("0 0 0 0\n0 10 0 180\n0 0 0 0\n1 5 1 0\n1 6 1 360").unwrap();
        let Entidade::Polilinha { vertices, .. } = &v[0] else { panic!("{v:?}") };
        assert!(vertices.len() == 2 && (vertices[0].bojo - 1.).abs() < 1e-12);
        assert_eq!(v[1], Entidade::Circulo { centro: [5., 1.], raio: 1. });
        assert!(l("0 0 0 0\n0 1 0 0").is_err());
    }

    #[test]
    fn corte_e_tipo_errado_dao_mensagem() {
        let erro = |t: &str| ler(Path::new("Z:/nao existe/p.emn"), t.as_bytes()).unwrap_err().to_string();
        assert!(erro(&AMOSTRA[..AMOSTRA.len() / 2]).contains("não termina"));
        assert!(erro(AMOSTRA_BIBLIOTECA).contains("biblioteca"));
        assert!(erro(&AMOSTRA.replace("BOARD_FILE 3.0", "PANEL_FILE 3.0")).contains("painel"));
        assert!(erro(&AMOSTRA.replace("THOU", "LEGUA")).contains("unidade"));
        assert!(erro(&AMOSTRA.replace("BOARD_FILE 3.0", "BOARD_FILE 4.0")).contains("versão"));
        for n in 0..AMOSTRA.len() {
            let _ = ler(Path::new("Z:/nao existe/p.emn"), &AMOSTRA.as_bytes()[..n]);
        }
    }
}
