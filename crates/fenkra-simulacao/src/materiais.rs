// SPDX-License-Identifier: LGPL-2.1-or-later
//! Propriedades mecânicas dos materiais da tabela do Fenkra (os nomes são os de `fenkra-core`).
//!
//! São valores de partida, do lado baixo do que as tabelas públicas trazem para a condição citada. O
//! escoamento muda muito com tratamento e fornecedor, então a condição aparece na interface e a pessoa
//! pode trocar os números. Onde não há escoamento definido (frágeis, elastômeros, madeira) ou a condição
//! muda tudo (aço ferramenta), e onde duas fontes públicas não fecham, fica `None`, e o verificador pede o
//! valor em vez de chutar. Fontes em docs/arquitetura/procedencia.md.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mecanica {
    pub nome: &'static str,
    /// MPa; `None` = o material não serve para esta conta (não é linear nem isotrópico)
    pub e: Option<f64>,
    pub nu: f64,
    /// MPa
    pub escoamento: Option<f64>,
    /// condição a que o escoamento se refere
    pub condicao: &'static str,
}

const fn m(nome: &'static str, e_gpa: f64, nu: f64, sy: f64, condicao: &'static str) -> Mecanica {
    Mecanica { nome, e: if e_gpa > 0. { Some(e_gpa * 1000.) } else { None }, nu, escoamento: if sy > 0. { Some(sy) } else { None }, condicao }
}

const FRAGIL: &str = "frágil, sem escoamento";
/// As fontes públicas não fecham entre si: o verificador pede o valor do fornecedor.
const NAO_CONFERIDO: &str = "não conferido em duas fontes";
const PLASTICO: &str = "típico, peça injetada";
const ELASTOMERO: &str = "elastômero, não é linear";

pub const TABELA: &[Mecanica] = &[
    m("Aço 1020", 200., 0.29, 210., "laminado a quente"),
    m("Aço 1045", 200., 0.29, 310., "laminado a quente"),
    m("Aço inox 304", 193., 0.29, 205., "recozido"),
    m("Aço inox 316", 193., 0.26, 205., "recozido"),
    m("Aço ferramenta D2", 200., 0.29, 0., "depende da têmpera"),
    m("Aço AISI 4130", 200., 0.29, 360., "recozido"),
    m("Aço AISI 4140", 200., 0.29, 410., "recozido"),
    m("Ferro fundido cinzento", 90., 0.26, 0., FRAGIL),
    m("Alumínio 6061", 68.9, 0.33, 240., "têmpera T6"),
    m("Alumínio 7075", 71., 0.33, 430., "têmpera T6"),
    m("Alumínio 5052", 69.3, 0.33, 158., "têmpera H32"),
    m("Latão", 103., 0.33, 0., NAO_CONFERIDO),
    m("Cobre", 110., 0.35, 0., NAO_CONFERIDO),
    m("Bronze", 100., 0.34, 0., NAO_CONFERIDO),
    m("Titânio Ti-6Al-4V", 110., 0.31, 827., "recozido"),
    m("Magnésio AZ31", 45., 0.35, 0., "depende da têmpera"),
    m("Zinco", 0., 0.25, 0., "depende da liga"),
    m("Nylon", 2.7, 0.39, 45., PLASTICO),
    m("ABS", 2.2, 0.35, 0., NAO_CONFERIDO),
    m("PLA", 0., 0.36, 0., NAO_CONFERIDO),
    m("PETG", 0., 0.38, 0., NAO_CONFERIDO),
    m("Policarbonato", 2.2, 0.37, 0., NAO_CONFERIDO),
    m("Acetal (POM)", 2.7, 0.35, 62., PLASTICO),
    m("Polipropileno", 1.5, 0.42, 0., NAO_CONFERIDO),
    m("Madeira (pinus)", 0., 0.3, 0., "muda com a direção da fibra"),
    m("Concreto", 0., 0.2, 0., FRAGIL),
    m("Vidro", 70., 0.22, 0., FRAGIL),
    m("Borracha natural", 0., 0.49, 0., ELASTOMERO),
    m("Borracha nitrílica (NBR)", 0., 0.49, 0., ELASTOMERO),
    m("Policloropreno (CR)", 0., 0.49, 0., ELASTOMERO),
    m("Poliuretano", 0., 0.49, 0., ELASTOMERO),
];

/// Tensão de ruptura (MPa) dos aços em chapa e barra: o menor entre as condições e as fontes lidas, para a
/// pressão de contato de parafuso. O resto da tabela não tem: quem usa pede o valor. Fontes em
/// procedencia.md (B678).
const RUPTURA: &[(&str, f64)] = &[
    ("Aço 1020", 330.),
    ("Aço 1045", 440.),
    ("Aço AISI 4130", 510.),
    ("Aço AISI 4140", 550.),
    ("Aço inox 304", 510.),
    ("Aço inox 316", 510.),
    ("ASTM A36", 400.),
];

pub fn ruptura(nome: &str) -> Option<f64> {
    RUPTURA.iter().find(|x| x.0.eq_ignore_ascii_case(nome.trim())).map(|x| x.1)
}

/// Propriedades pelo nome exato da tabela de materiais.
pub fn mecanica(nome: &str) -> Option<&'static Mecanica> {
    TABELA.iter().find(|x| x.nome == nome)
}
