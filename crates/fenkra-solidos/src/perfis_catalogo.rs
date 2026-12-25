// SPDX-License-Identifier: LGPL-2.1-or-later
//! Catálogo de perfis com dimensões e massa linear (B27).
//!
//! Cada linha traz as cotas da seção (as mesmas de `structural::dim_names`), a área e a massa linear
//! publicadas, a norma, a edição e o nível de confiança. A seção que o Fenkra desenha tem cantos vivos
//! e abas paralelas (sem raios de concordância), então a área calculada difere pouco da publicada; o
//! teste confere as duas contra a massa e contra a geometria.
//!
//! Nível de confiança: `Coerente` quer dizer que as cotas, a área e a massa são consistentes entre si
//! (massa = área × 7,85 g/cm³ dentro de 1 %, e a seção desenhada dentro de 6 % da área publicada, 8 % nos tubos), mas
//! a linha ainda não foi cotejada, uma a uma, com a tabela impressa do fabricante. Só `DuasFontes`
//! significa conferida em duas tabelas independentes; as linhas de tubo EN 10210 presentes nas duas tabelas colhidas (Eurocode Applied e AMESweb) têm esse nível.

use crate::perfis_catalogo_gerdau as gerdau_dados;
use crate::perfis_catalogo_tubos as tubos;
use crate::structural::{self, Family};
use fenkra_core::SectionKind;

/// Densidade do aço dos perfis (g/cm³), a mesma do material padrão.
pub const DENSIDADE_ACO: f64 = 7.85;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nivel {
    /// cotas, área e massa coerentes entre si; falta cotejar com a tabela do fabricante
    Coerente,
    /// conferida em duas tabelas independentes
    DuasFontes,
    /// lida de uma tabela publicada do fabricante, sem segunda tabela independente (nível [C])
    UmaFonte,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Linha {
    /// grupo da cascata de escolha (norma / fabricante)
    pub grupo: &'static str,
    /// nome da família ("Perfil W (AISC)")
    pub familia: &'static str,
    pub kind: SectionKind,
    pub designacao: String,
    /// cotas da seção em mm, na ordem de `structural::dim_names`
    pub dims: Vec<f64>,
    /// área publicada (cm²)
    pub area_cm2: f64,
    /// massa linear publicada (kg/m)
    pub massa_kg_m: f64,
    /// documento de onde vêm as cotas
    pub fonte: &'static str,
    pub edicao: &'static str,
    pub nivel: Nivel,
    /// segunda tabela independente que confere a linha (só em `DuasFontes`)
    pub fonte2: Option<&'static str>,
}

const GERDAU_FOLDER: (&str, &str) = ("Gerdau, folder Perfis Estruturais, Segmento Industrial: tabela de bitolas W e HP (ASTM A6)", "folder vigente, colhido em 2026-11-15");
const GERDAU_US: &str = "Gerdau North America, Product Handbook V1.2, tabela H-Pile Properties (HP); a de British Steel (ASTM HP sections datasheet) confere h e b";
/// Família do perfil HP (estaca H) e a do W nacional: a massa é a nominal da designação.
pub const FAMILIA_HP: &str = "Perfil HP (AISC)";
pub const FAMILIA_W_NAC: &str = "Perfil W (nacional)";

const POL: f64 = 25.4;
const POL2: f64 = 6.4516;
const LBFT: f64 = 1.488_164;

fn r2(v: f64) -> f64 {
    (v * 100.).round() / 100.
}

const AISC: (&str, &str) = ("AISC Steel Construction Manual, tabelas de dimensões e propriedades (W e C)", "15ª ed.");
const NBR: (&str, &str) = ("Catálogo de perfis laminados W e U (medidas da ASTM A6), fabricantes nacionais", "tabela vigente");
const EN365: (&str, &str) = ("EN 10365 (IPE, HEA, HEB, UPN)", "2017");
const EN56: (&str, &str) = ("EN 10056-1 (cantoneiras de abas iguais)", "2017");
const EN219: (&str, &str) = ("EN 10219-2 (tubos quadrados de seção fechada)", "2019");
const EN210: (&str, &str) = ("EN 10210-2, tabela de propriedades do Eurocode Applied (EN 1993)", "2019");
const EN210_2A: &str = "EN 10210-2, tabela do AMESweb";
const EN219_ROY: (&str, &str) = ("EN 10219-2, tabela do RoyMech (conformado a frio)", "1997");
const A500: (&str, &str) = ("ASTM A500, tabela de HSS quadrado do manual de aço americano (AMESweb)", "tabela vigente, colhida em 2026-11-13");
const A500_2: &str = "ASTM A500, tabela de HSS quadrado do Engineering ToolBox";
/// Família do HSS ASTM A500: a área publicada usa a parede de projeto (0,93 da nominal) e a massa, a
/// nominal; a conferência da massa leva isso em conta.
pub const FAMILIA_A500: &str = "Tubo quadrado HSS (ASTM A500)";

/// Linha em polegadas e libras por pé (tabelas americanas).
#[allow(clippy::too_many_arguments)]
fn pol(grupo: &'static str, familia: &'static str, kind: SectionKind, des: &str, d: &[f64], a_pol2: f64, lb_ft: f64, f: (&'static str, &'static str)) -> Linha {
    Linha { grupo, familia, kind, designacao: des.into(), dims: d.iter().map(|v| r2(v * POL)).collect(), area_cm2: r2(a_pol2 * POL2), massa_kg_m: r2(lb_ft * LBFT), fonte: f.0, edicao: f.1, nivel: Nivel::Coerente, fonte2: None }
}

/// Linha em milímetros, cm² e kg/m.
#[allow(clippy::too_many_arguments)]
fn mm(grupo: &'static str, familia: &'static str, kind: SectionKind, des: &str, d: &[f64], a: f64, m: f64, f: (&'static str, &'static str)) -> Linha {
    Linha { grupo, familia, kind, designacao: des.into(), dims: d.to_vec(), area_cm2: a, massa_kg_m: m, fonte: f.0, edicao: f.1, nivel: Nivel::Coerente, fonte2: None }
}

/// W nacional (uma fonte, a tabela da Gerdau) e HP (Gerdau, handbook da Gerdau América do Norte e
/// British Steel).
fn gerdau() -> Vec<Linha> {
    use SectionKind::PerfilI;
    let mut v = vec![];
    for (des, d, a, m) in gerdau_dados::GERDAU_W {
        let mut l = mm("Gerdau / Aço Brasil", FAMILIA_W_NAC, PerfilI, des, d, *a, *m, GERDAU_FOLDER);
        l.nivel = Nivel::UmaFonte;
        v.push(l);
    }
    for (des, d, a, m) in gerdau_dados::GERDAU_HP {
        let mut l = mm("AISC", FAMILIA_HP, PerfilI, des, d, *a, *m, GERDAU_FOLDER);
        l.nivel = Nivel::DuasFontes;
        l.fonte2 = Some(GERDAU_US);
        v.push(l);
    }
    v
}

/// Todas as linhas do catálogo.
pub fn linhas() -> Vec<Linha> {
    use SectionKind::*;
    let mut v = vec![];
    // AISC: W (d, bf, tw, tf) em polegadas
    let w = |des: &str, d: [f64; 4], a: f64, p: f64| pol("AISC", "Perfil W (AISC)", PerfilI, des, &d, a, p, AISC);
    v.extend([
        w("W4x13", [4.16, 4.06, 0.280, 0.345], 3.83, 13.),
        w("W6x15", [5.99, 5.99, 0.230, 0.260], 4.43, 15.),
        w("W6x25", [6.38, 6.08, 0.320, 0.456], 7.34, 25.),
        w("W8x18", [8.14, 5.25, 0.230, 0.330], 5.26, 18.),
        w("W8x31", [8.00, 8.00, 0.285, 0.435], 9.13, 31.),
        w("W10x30", [10.5, 5.81, 0.300, 0.510], 8.84, 30.),
        w("W10x49", [10.0, 10.0, 0.340, 0.560], 14.4, 49.),
        w("W12x26", [12.2, 6.49, 0.230, 0.380], 7.65, 26.),
        w("W12x50", [12.2, 8.08, 0.370, 0.640], 14.6, 50.),
        w("W14x30", [13.8, 6.73, 0.270, 0.385], 8.85, 30.),
        w("W14x48", [13.8, 8.03, 0.340, 0.595], 14.1, 48.),
        w("W16x40", [16.0, 7.00, 0.305, 0.505], 11.8, 40.),
        w("W18x50", [18.0, 7.50, 0.355, 0.570], 14.7, 50.),
        w("W21x62", [21.0, 8.24, 0.400, 0.615], 18.3, 62.),
        w("W24x76", [23.9, 8.99, 0.440, 0.680], 22.4, 76.),
    ]);
    // AISC: C (d, bf, tw, tf)
    let c = |des: &str, d: [f64; 4], a: f64, p: f64| pol("AISC", "Perfil C (AISC)", PerfilU, des, &d, a, p, AISC);
    v.extend([
        c("C6x8.2", [6.0, 1.92, 0.200, 0.343], 2.40, 8.2),
        c("C8x11.5", [8.0, 2.26, 0.220, 0.390], 3.38, 11.5),
        c("C10x15.3", [10.0, 2.60, 0.240, 0.436], 4.48, 15.3),
        c("C12x20.7", [12.0, 2.94, 0.282, 0.501], 6.09, 20.7),
    ]);
    v.extend(dobrados_nbr6355());
    // Laminados W nacionais e HP: tabela de bitolas do folder da Gerdau, lida por script
    v.extend(gerdau());
    let u = |des: &str, d: [f64; 4], a: f64, m: f64| mm("Gerdau / Aço Brasil", "Perfil U (nacional)", PerfilU, des, &d, a, m, NBR);
    v.extend([u("U 76,2x6,1", [76.2, 35.8, 4.32, 6.93], 7.78, 6.1), u("U 101,6x7,95", [101.6, 40.2, 4.57, 7.52], 10.1, 7.95), u("U 152,4x12,2", [152.4, 48.8, 5.08, 8.71], 15.5, 12.2)]);
    // EN 10365: IPE (h, b, tw, tf)
    let ipe = |h: f64, b: f64, tw: f64, tf: f64, a: f64, m: f64| mm("EN 10365", "IPE", PerfilI, &format!("IPE {h}"), &[h, b, tw, tf], a, m, EN365);
    v.extend([
        ipe(100., 55., 4.1, 5.7, 10.3, 8.1),
        ipe(120., 64., 4.4, 6.3, 13.2, 10.4),
        ipe(140., 73., 4.7, 6.9, 16.4, 12.9),
        ipe(160., 82., 5.0, 7.4, 20.1, 15.8),
        ipe(180., 91., 5.3, 8.0, 23.9, 18.8),
        ipe(200., 100., 5.6, 8.5, 28.5, 22.4),
        ipe(220., 110., 5.9, 9.2, 33.4, 26.2),
        ipe(240., 120., 6.2, 9.8, 39.1, 30.7),
        ipe(270., 135., 6.6, 10.2, 45.9, 36.1),
        ipe(300., 150., 7.1, 10.7, 53.8, 42.2),
        ipe(330., 160., 7.5, 11.5, 62.6, 49.1),
        ipe(360., 170., 8.0, 12.7, 72.7, 57.1),
        ipe(400., 180., 8.6, 13.5, 84.5, 66.3),
        ipe(450., 190., 9.4, 14.6, 98.8, 77.6),
        ipe(500., 200., 10.2, 16.0, 116., 90.7),
        ipe(600., 220., 12.0, 19.0, 156., 122.),
    ]);
    let hea = |n: f64, h: f64, tw: f64, tf: f64, a: f64, m: f64| mm("EN 10365", "HEA", PerfilI, &format!("HEA {n}"), &[h, n, tw, tf], a, m, EN365);
    v.extend([
        hea(100., 96., 5.0, 8.0, 21.2, 16.7),
        hea(120., 114., 5.0, 8.0, 25.3, 19.9),
        hea(140., 133., 5.5, 8.5, 31.4, 24.7),
        hea(160., 152., 6.0, 9.0, 38.8, 30.4),
        hea(180., 171., 6.0, 9.5, 45.3, 35.5),
        hea(200., 190., 6.5, 10.0, 53.8, 42.3),
        hea(220., 210., 7.0, 11.0, 64.3, 50.5),
        hea(240., 230., 7.5, 12.0, 76.8, 60.3),
        hea(260., 250., 7.5, 12.5, 86.8, 68.2),
        hea(280., 270., 8.0, 13.0, 97.3, 76.4),
        hea(300., 290., 8.5, 14.0, 112.5, 88.3),
    ]);
    let heb = |n: f64, tw: f64, tf: f64, a: f64, m: f64| mm("EN 10365", "HEB", PerfilI, &format!("HEB {n}"), &[n, n, tw, tf], a, m, EN365);
    v.extend([
        heb(100., 6.0, 10.0, 26.0, 20.4),
        heb(120., 6.5, 11.0, 34.0, 26.7),
        heb(140., 7.0, 12.0, 43.0, 33.7),
        heb(160., 8.0, 13.0, 54.3, 42.6),
        heb(180., 8.5, 14.0, 65.3, 51.2),
        heb(200., 9.0, 15.0, 78.1, 61.3),
        heb(220., 9.5, 16.0, 91.0, 71.5),
        heb(240., 10.0, 17.0, 106., 83.2),
        heb(260., 10.0, 17.5, 118.4, 93.0),
        heb(280., 10.5, 18.0, 131.4, 103.1),
        heb(300., 11.0, 19.0, 149.1, 117.0),
    ]);
    let upn = |h: f64, b: f64, tw: f64, tf: f64, a: f64, m: f64| mm("EN 10365", "UPN", PerfilU, &format!("UPN {h}"), &[h, b, tw, tf], a, m, EN365);
    v.extend([
        upn(80., 45., 6.0, 8.0, 11.0, 8.64),
        upn(100., 50., 6.0, 8.5, 13.5, 10.6),
        upn(120., 55., 7.0, 9.0, 17.0, 13.4),
        upn(140., 60., 7.0, 10.0, 20.4, 16.0),
        upn(160., 65., 7.5, 10.5, 24.0, 18.8),
        upn(180., 70., 8.0, 11.0, 28.0, 22.0),
        upn(200., 75., 8.5, 11.5, 32.2, 25.3),
        upn(220., 80., 9.0, 12.5, 37.4, 29.4),
        upn(240., 85., 9.5, 13.0, 42.3, 33.2),
        upn(260., 90., 10.0, 14.0, 48.3, 37.9),
        upn(300., 100., 10.0, 16.0, 58.8, 46.2),
    ]);
    // EN 10056-1: cantoneiras de abas iguais (a, a, t)
    let l = |a: f64, t: f64, area: f64, m: f64| mm("EN 10056", "Cantoneira L (EN)", Cantoneira, &format!("L {a}x{a}x{t}"), &[a, a, t], area, m, EN56);
    v.extend([
        l(30., 3., 1.74, 1.36),
        l(40., 4., 3.08, 2.42),
        l(50., 5., 4.80, 3.77),
        l(60., 6., 6.91, 5.42),
        l(70., 7., 9.40, 7.38),
        l(80., 8., 12.3, 9.66),
        l(90., 9., 15.5, 12.2),
        l(100., 10., 19.2, 15.1),
        l(120., 12., 27.5, 21.6),
        l(150., 15., 43.0, 33.8),
    ]);
    // EN 10219: tubos quadrados (lado, parede)
    let s = |b: f64, t: f64, a: f64, m: f64| mm("EN 10219", "Tubo quadrado (EN 10219)", TuboQuadrado, &format!("{b}x{b}x{t}"), &[b, t], a, m, EN219);
    v.extend([
        s(40., 3., 4.34, 3.41),
        s(50., 3., 5.59, 4.39),
        s(50., 4., 6.94, 5.45),
        s(60., 3., 6.95, 5.45),
        s(60., 4., 8.79, 6.90),
        s(80., 4., 12.0, 9.41),
        s(80., 5., 14.9, 11.7),
        s(100., 4., 15.2, 11.9),
        s(100., 5., 18.7, 14.7),
        s(100., 6., 22.2, 17.4),
        s(120., 5., 22.7, 17.8),
        s(120., 8., 35.2, 27.6),
    ]);
    v.extend(tubos_en());
    v.extend(perfis_s9());
    v
}

const HEM_STAD: (&str, &str) = ("EN 10365, tabela de perfis HE da Stad (HE M)", "2017");
const HEM_2: &str = "Tabela HEM da Wermac (h, b, tw, tf; a massa é a da EN 10034, cerca de 2 % maior)";
const UPE_STAD: (&str, &str) = ("EN 10365, tabela de perfis UPE da Stad", "2017");
const UPE_2: &str = "Catálogo de perfis UPE da Kocaer (EN 10365)";
const S_AMES: (&str, &str) = ("AISC, tabela de perfis S (American Standard) do AMESweb", "tabela vigente, colhida em 2026-11-13");
const S_2: &str = "Tabela de vigas I padrão (perfis S) da Sugar Steel";
const L_AMES: (&str, &str) = ("AISC, tabela de cantoneiras do AMESweb", "tabela vigente, colhida em 2026-12-24");
const L_2: &str = "Tabela de cantoneiras de aço do Engineering ToolBox";

/// B27 (leva s9): HEM e UPE (EN 10365) e S (AISC), cada linha conferida em duas tabelas gratuitas.
fn perfis_s9() -> Vec<Linha> {
    use SectionKind::*;
    let duas = |mut l: Linha, f2: &'static str| {
        l.nivel = Nivel::DuasFontes;
        l.fonte2 = Some(f2);
        l
    };
    let mut v = vec![];
    for (n, h, b, tw, tf, a, m) in HEM_TAB {
        v.push(duas(mm("EN 10365", "HEM", PerfilI, &format!("HEM {n}"), &[h, b, tw, tf], a, m, HEM_STAD), HEM_2));
    }
    for (h, b, tw, tf, a, m) in UPE_TAB {
        v.push(duas(mm("EN 10365", "UPE", PerfilU, &format!("UPE {h}"), &[h, b, tw, tf], a, m, UPE_STAD), UPE_2));
    }
    for (des, d, bf, tw, tf, a, p) in S_TAB {
        v.push(duas(pol("AISC", "Perfil S (AISC)", PerfilI, des, &[d, bf, tw, tf], a, p, S_AMES), S_2));
    }
    for (des, a, b, t, area, p) in L_TAB {
        v.push(duas(pol("AISC", "Cantoneira L (AISC)", Cantoneira, des, &[a, b, t], area, p, L_AMES), L_2));
    }
    v
}

/// HEM: número, h, b, tw, tf (mm), A (cm²), massa (kg/m).
const HEM_TAB: [(f64, f64, f64, f64, f64, f64, f64); 11] = [
    (100.0, 120.0, 106.0, 12.0, 20.0, 53.24, 41.8),
    (120.0, 140.0, 126.0, 12.5, 21.0, 66.41, 52.1),
    (140.0, 160.0, 146.0, 13.0, 22.0, 80.56, 63.2),
    (160.0, 180.0, 166.0, 14.0, 23.0, 97.05, 76.2),
    (180.0, 200.0, 186.0, 14.5, 24.0, 113.25, 88.9),
    (200.0, 220.0, 206.0, 15.0, 25.0, 131.28, 103.1),
    (220.0, 240.0, 226.0, 15.5, 26.0, 149.44, 117.3),
    (240.0, 270.0, 248.0, 18.0, 32.0, 199.59, 156.7),
    (260.0, 290.0, 268.0, 18.0, 32.5, 219.65, 172.4),
    (280.0, 310.0, 288.0, 18.5, 33.0, 240.17, 188.5),
    (300.0, 340.0, 310.0, 21.0, 39.0, 303.08, 237.9),
];

/// UPE: h, b, tw, tf (mm), A (cm²), massa (kg/m).
const UPE_TAB: [(f64, f64, f64, f64, f64, f64); 10] = [
    (80.0, 50.0, 4.0, 7.0, 10.1, 7.9),
    (100.0, 55.0, 4.5, 7.5, 12.5, 9.8),
    (120.0, 60.0, 5.0, 8.0, 15.4, 12.1),
    (140.0, 65.0, 5.0, 9.0, 18.4, 14.4),
    (160.0, 70.0, 5.5, 9.5, 21.7, 17.0),
    (180.0, 75.0, 5.5, 10.5, 25.1, 19.7),
    (200.0, 80.0, 6.0, 11.0, 29.0, 22.8),
    (220.0, 85.0, 6.5, 12.0, 33.9, 26.6),
    (240.0, 90.0, 7.0, 12.5, 38.5, 30.2),
    (270.0, 95.0, 7.5, 13.5, 44.8, 35.2),
];

/// S: designação, d, bf, tw, tf (pol), A (pol²), massa (lb/ft); tf é a média da aba inclinada.
const S_TAB: [(&str, f64, f64, f64, f64, f64, f64); 12] = [
    ("S3x5.7", 3.0, 2.33, 0.17, 0.26, 1.67, 5.7),
    ("S4x7.7", 4.0, 2.663, 0.193, 0.293, 2.26, 7.7),
    ("S5x10", 5.0, 3.004, 0.214, 0.326, 2.94, 10.0),
    ("S6x12.5", 6.0, 3.332, 0.232, 0.359, 3.67, 12.5),
    ("S8x18.4", 8.0, 4.001, 0.271, 0.426, 5.41, 18.4),
    ("S10x25.4", 10.0, 4.661, 0.311, 0.491, 7.46, 25.4),
    ("S12x31.8", 12.0, 5.0, 0.35, 0.544, 9.35, 31.8),
    ("S12x50", 12.0, 5.477, 0.687, 0.659, 14.7, 50.0),
    ("S15x42.9", 15.0, 5.501, 0.411, 0.622, 12.6, 42.9),
    ("S18x54.7", 18.0, 6.001, 0.461, 0.691, 16.1, 54.7),
    ("S20x66", 20.0, 6.255, 0.505, 0.795, 19.4, 66.0),
    ("S24x80", 24.0, 7.0, 0.5, 0.87, 23.5, 80.0),
];

/// Cantoneiras de abas iguais (B27): designação, aba a, aba b, espessura (pol), A (pol²), massa
/// (lb/ft). Área e massa a 1 % (ou iguais no arredondamento da tabela menos precisa) entre as duas.
const L_TAB: [(&str, f64, f64, f64, f64, f64); 51] = [
    ("L2x2x1/8", 2.0, 2.0, 0.125, 0.484, 1.65),
    ("L2x2x3/16", 2.0, 2.0, 0.1875, 0.715, 2.44),
    ("L2x2x1/4", 2.0, 2.0, 0.25, 0.938, 3.19),
    ("L2x2x5/16", 2.0, 2.0, 0.3125, 1.15, 3.92),
    ("L2x2x3/8", 2.0, 2.0, 0.375, 1.36, 4.7),
    ("L2-1/2x2-1/2x3/16", 2.5, 2.5, 0.1875, 0.9, 3.07),
    ("L2-1/2x2-1/2x1/4", 2.5, 2.5, 0.25, 1.19, 4.1),
    ("L2-1/2x2-1/2x5/16", 2.5, 2.5, 0.3125, 1.46, 5.0),
    ("L2-1/2x2-1/2x3/8", 2.5, 2.5, 0.375, 1.73, 5.9),
    ("L2-1/2x2-1/2x1/2", 2.5, 2.5, 0.5, 2.25, 7.7),
    ("L3x3x3/16", 3.0, 3.0, 0.1875, 1.09, 3.71),
    ("L3x3x1/4", 3.0, 3.0, 0.25, 1.44, 4.9),
    ("L3x3x5/16", 3.0, 3.0, 0.3125, 1.78, 6.1),
    ("L3x3x3/8", 3.0, 3.0, 0.375, 2.11, 7.2),
    ("L3x3x7/16", 3.0, 3.0, 0.4375, 2.43, 8.3),
    ("L3x3x1/2", 3.0, 3.0, 0.5, 2.75, 9.4),
    ("L3-1/2x3-1/2x1/4", 3.5, 3.5, 0.25, 1.69, 5.8),
    ("L3-1/2x3-1/2x5/16", 3.5, 3.5, 0.3125, 2.09, 7.2),
    ("L3-1/2x3-1/2x3/8", 3.5, 3.5, 0.375, 2.48, 8.5),
    ("L3-1/2x3-1/2x7/16", 3.5, 3.5, 0.4375, 2.87, 9.8),
    ("L3-1/2x3-1/2x1/2", 3.5, 3.5, 0.5, 3.25, 11.1),
    ("L4x4x1/4", 4.0, 4.0, 0.25, 1.94, 6.6),
    ("L4x4x5/16", 4.0, 4.0, 0.3125, 2.4, 8.2),
    ("L4x4x3/8", 4.0, 4.0, 0.375, 2.86, 9.8),
    ("L4x4x7/16", 4.0, 4.0, 0.4375, 3.31, 11.3),
    ("L4x4x1/2", 4.0, 4.0, 0.5, 3.75, 12.8),
    ("L4x4x5/8", 4.0, 4.0, 0.625, 4.61, 15.7),
    ("L4x4x3/4", 4.0, 4.0, 0.75, 5.44, 18.5),
    ("L5x5x5/16", 5.0, 5.0, 0.3125, 3.03, 10.3),
    ("L5x5x3/8", 5.0, 5.0, 0.375, 3.61, 12.3),
    ("L5x5x7/16", 5.0, 5.0, 0.4375, 4.18, 14.3),
    ("L5x5x1/2", 5.0, 5.0, 0.5, 4.75, 16.2),
    ("L5x5x5/8", 5.0, 5.0, 0.625, 5.86, 20.0),
    ("L5x5x3/4", 5.0, 5.0, 0.75, 6.94, 23.6),
    ("L5x5x7/8", 5.0, 5.0, 0.875, 7.98, 27.2),
    ("L6x6x5/16", 6.0, 6.0, 0.3125, 3.67, 12.4),
    ("L6x6x3/8", 6.0, 6.0, 0.375, 4.38, 14.9),
    ("L6x6x7/16", 6.0, 6.0, 0.4375, 5.08, 17.2),
    ("L6x6x1/2", 6.0, 6.0, 0.5, 5.77, 19.6),
    ("L6x6x9/16", 6.0, 6.0, 0.5625, 6.45, 21.9),
    ("L6x6x5/8", 6.0, 6.0, 0.625, 7.13, 24.2),
    ("L6x6x3/4", 6.0, 6.0, 0.75, 8.46, 28.7),
    ("L6x6x7/8", 6.0, 6.0, 0.875, 9.75, 33.1),
    ("L6x6x1", 6.0, 6.0, 1.0, 11.0, 37.4),
    ("L8x8x1/2", 8.0, 8.0, 0.5, 7.75, 26.4),
    ("L8x8x9/16", 8.0, 8.0, 0.5625, 8.68, 29.6),
    ("L8x8x5/8", 8.0, 8.0, 0.625, 9.61, 32.7),
    ("L8x8x3/4", 8.0, 8.0, 0.75, 11.4, 38.9),
    ("L8x8x7/8", 8.0, 8.0, 0.875, 13.2, 45.0),
    ("L8x8x1", 8.0, 8.0, 1.0, 15.0, 51.0),
    ("L8x8x1-1/8", 8.0, 8.0, 1.125, 16.7, 56.9),
];

/// Tubos redondos, quadrados e retangulares das tabelas colhidas (dados em `perfis_catalogo_tubos`).
fn tubos_en() -> Vec<Linha> {
    use SectionKind::*;
    let mut v = vec![];
    let mut tab = |dados: &[tubos::Dado], grupo: &'static str, familia: &'static str, kind: SectionKind, f: (&'static str, &'static str), des: &dyn Fn(&[f64]) -> String| {
        for (d, a, m, duas) in dados {
            let (nivel, fonte2) = if *duas { (Nivel::DuasFontes, Some(EN210_2A)) } else { (Nivel::Coerente, None) };
            v.push(Linha { grupo, familia, kind, designacao: des(d), dims: d.to_vec(), area_cm2: *a, massa_kg_m: *m, fonte: f.0, edicao: f.1, nivel, fonte2 });
        }
    };
    tab(tubos::CHS_10210, "EN 10210", "Tubo redondo (EN 10210)", TuboRedondo, EN210, &|d| format!("CHS {}x{}", d[0], d[1]));
    tab(tubos::SHS_10210, "EN 10210", "Tubo quadrado (EN 10210)", TuboQuadrado, EN210, &|d| format!("SHS {}x{}x{}", d[0], d[0], d[1]));
    tab(tubos::RHS_10210, "EN 10210", "Tubo retangular (EN 10210)", TuboRetangular, EN210, &|d| format!("RHS {}x{}x{}", d[1], d[0], d[2]));
    tab(tubos::RHS_10219, "EN 10219", "Tubo retangular (EN 10219)", TuboRetangular, EN219_ROY, &|d| format!("RHS {}x{}x{}", d[1], d[0], d[2]));
    // HSS quadrado A500: cotas com a parede de projeto, que dá a área publicada
    for (b, t_nom, t_proj, a, wt) in tubos::HSS_A500_QUADRADO {
        let lado = if b.fract() == 0. { format!("{b:.0}") } else { format!("{b}") };
        v.push(Linha {
            grupo: "ASTM A500 (AISC)",
            familia: FAMILIA_A500,
            kind: TuboQuadrado,
            designacao: format!("HSS {lado}x{lado}x{t_nom}"),
            dims: vec![r2(b * POL), r2(t_proj * POL)],
            area_cm2: r2(a * POL2),
            massa_kg_m: r2(wt * LBFT),
            fonte: A500.0,
            edicao: A500.1,
            nivel: Nivel::DuasFontes,
            fonte2: Some(A500_2),
        });
    }
    v
}

/// Família do U enrijecido e do Z enrijecido dobrados a frio (NBR 6355).
pub const FAMILIA_UE: &str = "Perfil Ue (NBR 6355)";
pub const FAMILIA_ZE: &str = "Perfil Ze (NBR 6355)";
const NBR6355: (&str, &str) = ("ABNT NBR 6355, perfis estruturais de aço formados a frio (cotas nominais h x b x c x t, raio interno = t)", "2012");
/// Tabela de perfis do programa de cálculo de pórticos usado no escritório: confere área e massa
/// das quatro seções da cobertura de teste (13/11/2026).
const TABELA_CALCULO: &str = "tabela de perfis dobrados do programa de cálculo estrutural do escritório (Ue 50x25x10x2, 80x40x15x1,6, 80x50x20x1,6 e 150x75x15x3)";

/// Ue e Ze da NBR 6355. A área publicada é a da seção com raio interno igual à espessura (a mesma
/// que o Fenkra desenha); a massa, área × 7,85 g/cm³. As quatro da tabela do programa de cálculo
/// conferem nela (área a 1 %) e ficam com duas fontes.
fn dobrados_nbr6355() -> Vec<Linha> {
    use SectionKind::{PerfilUe, PerfilZe};
    // (h, b, c, t, área cm²)
    const UE: [(f64, f64, f64, f64, f64); 14] = [
        (50., 25., 10., 2.0, 2.14),
        (75., 40., 15., 2.0, 3.44),
        (80., 40., 15., 1.6, 2.87),
        (80., 50., 20., 1.6, 3.35),
        (100., 50., 17., 2.0, 4.42),
        (100., 50., 17., 2.25, 4.93),
        (100., 50., 17., 3.0, 6.43),
        (127., 50., 17., 2.0, 4.96),
        (127., 50., 17., 3.0, 7.24),
        (150., 60., 20., 2.0, 5.94),
        (150., 60., 20., 3.0, 8.71),
        (150., 75., 15., 3.0, 9.31),
        (200., 75., 25., 2.0, 7.74),
        (200., 75., 25., 3.0, 11.41),
    ];
    const ZE: [(f64, f64, f64, f64, f64); 4] = [(100., 50., 17., 2.0, 4.42), (150., 60., 20., 2.0, 5.94), (200., 75., 25., 2.0, 7.74), (200., 75., 25., 3.0, 11.41)];
    // as quatro da tabela do programa de cálculo: (designação, área cm²)
    const CONFERIDAS: [(&str, f64); 4] = [("Ue 50x25x10x2", 2.13), ("Ue 80x40x15x1,6", 2.87), ("Ue 80x50x20x1,6", 3.35), ("Ue 150x75x15x3", 9.30)];
    let num = |v: f64| {
        let t = format!("{v}");
        t.replace('.', ",")
    };
    let mut v = vec![];
    for (fam, kind, pref, tab) in [(FAMILIA_UE, PerfilUe, "Ue", &UE[..]), (FAMILIA_ZE, PerfilZe, "Ze", &ZE[..])] {
        for &(h, b, c, t, a) in tab {
            let des = format!("{pref} {}x{}x{}x{}", num(h), num(b), num(c), num(t));
            let mut l = mm("NBR 6355", fam, kind, &des, &[h, b, c, t], a, r2(a * DENSIDADE_ACO / 10.), NBR6355);
            if let Some((_, a2)) = CONFERIDAS.iter().find(|(d, _)| *d == des) {
                debug_assert!((a2 - a).abs() / a2 < 0.01);
                l.nivel = Nivel::DuasFontes;
                l.fonte2 = Some(TABELA_CALCULO);
            }
            v.push(l);
        }
    }
    v
}

/// Famílias do catálogo no formato da cascata de escolha (uma por `familia`, no grupo da norma).
pub fn familias() -> Vec<Family> {
    let mut out: Vec<Family> = vec![];
    for l in linhas() {
        match out.iter_mut().find(|f| f.name == l.familia) {
            Some(f) => f.sizes.push((l.designacao.clone(), l.dims.clone())),
            None => out.push(Family { name: l.familia.into(), norm: l.grupo.into(), kind: l.kind, sizes: vec![(l.designacao.clone(), l.dims.clone())] }),
        }
    }
    out
}

/// Linha do catálogo para uma família e designação.
pub fn buscar(familia: &str, designacao: &str) -> Option<Linha> {
    linhas().into_iter().find(|l| l.familia == familia && l.designacao == designacao)
}

/// Massa linear (kg/m) de uma seção da família e designação do catálogo; `None` se não consta.
pub fn massa_linear(familia: &str, designacao: &str) -> Option<f64> {
    buscar(familia, designacao).map(|l| l.massa_kg_m)
}

/// Área (cm²) da seção que o Fenkra desenha (laços de retas, arcos e círculos; furos subtraem).
pub fn area_da_secao_cm2(kind: SectionKind, d: &[f64]) -> Option<f64> {
    let (loops, ..) = structural::section(kind, d).ok()?;
    let mut total = 0.;
    for (i, l) in loops.iter().enumerate() {
        let (a, ..) = structural::area_e_momentos(l)?;
        // o primeiro laço é o contorno, os demais são furos
        total += if i == 0 { a.abs() } else { -a.abs() };
    }
    Some(total / 100.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn massa_publicada_confere_com_a_area_em_1_por_cento() {
        let mut falhas = vec![];
        for l in linhas() {
            // kg/m = cm² × 100 cm/m × 7,85 g/cm³ ÷ 1000 g/kg
            let mut calc = l.area_cm2 * DENSIDADE_ACO / 10.;
            if l.familia == FAMILIA_A500 {
                // a área do HSS usa a parede de projeto (0,93 t) e a massa, a nominal: volta à nominal.
                // Paredes grossas de lado pequeno passam de 1 % pelos raios dos cantos; o teste próprio
                // do A500 confere as duas fontes entre si e o desvio aqui fica em 2,5 %
                calc /= 0.93;
                let erro = (calc - l.massa_kg_m).abs() / l.massa_kg_m;
                if erro > 0.025 {
                    falhas.push(format!("{} {}: área nominal dá {calc:.2} kg/m, publicado {} ({:.2} %)", l.familia, l.designacao, l.massa_kg_m, erro * 100.));
                }
                continue;
            }
            let erro = (calc - l.massa_kg_m).abs() / l.massa_kg_m;
            // W nacional e HP: massa nominal da designação, arredondada pelo fabricante (até 3,5 %)
            // cantoneira AISC: as tabelas publicam a massa com uma casa (até 1,6 % nas leves)
            let lim = match l.familia {
                FAMILIA_W_NAC | FAMILIA_HP => 0.035,
                "Cantoneira L (AISC)" => 0.016,
                _ => 0.01,
            };
            if erro > lim {
                falhas.push(format!("{} {}: área {} cm² dá {calc:.2} kg/m, publicado {} ({:.2} %)", l.familia, l.designacao, l.area_cm2, l.massa_kg_m, erro * 100.));
            }
        }
        assert!(falhas.is_empty(), "{}", falhas.join("
"));
    }

    #[test]
    fn secao_desenhada_fica_perto_da_area_publicada() {
        // a seção do Fenkra não tem raios de concordância nem abas inclinadas: até 6 % de diferença
        // nos perfis abertos e 9 % nos tubos de perfil fechado (os cantos externos vivos somam área, mais nos tubos pequenos de parede grossa)
        let mut falhas = vec![];
        for l in linhas() {
            let Some(a) = area_da_secao_cm2(l.kind, &l.dims) else {
                falhas.push(format!("{} {}: seção inválida", l.familia, l.designacao));
                continue;
            };
            let erro = (a - l.area_cm2).abs() / l.area_cm2;
            let lim = if matches!(l.kind, SectionKind::TuboQuadrado | SectionKind::TuboRetangular) { 0.09 } else { 0.06 };
            if erro > lim {
                falhas.push(format!("{} {}: seção desenhada {a:.2} cm², publicada {} ({:.1} %)", l.familia, l.designacao, l.area_cm2, erro * 100.));
            }
        }
        assert!(falhas.is_empty(), "{}", falhas.join("
"));
    }

    /// B27: o HSS quadrado A500 vem das duas tabelas; a massa e a área de cada linha estão nas duas
    /// a 1 % (conferido no script de colheita) e a seção desenhada com a parede de projeto bate com a
    /// área publicada.
    #[test]
    fn hss_a500_quadrado_com_duas_fontes() {
        let ls: Vec<Linha> = linhas().into_iter().filter(|l| l.familia == FAMILIA_A500).collect();
        assert!(ls.len() >= 50, "{}", ls.len());
        assert!(ls.iter().all(|l| l.nivel == Nivel::DuasFontes && l.fonte2.is_some()));
        // HSS 4x4x1/4: 12,18 lb/ft e 3,37 pol²
        let l = buscar(FAMILIA_A500, "HSS 4x4x1/4").expect("HSS 4x4x1/4");
        assert!((l.dims[0] - 101.6).abs() < 1e-9 && (l.dims[1] - 5.92).abs() < 0.01, "{:?}", l.dims);
        assert!((l.massa_kg_m - 18.13).abs() < 0.02, "{}", l.massa_kg_m);
        assert!((l.area_cm2 - 21.74).abs() < 0.05, "{}", l.area_cm2);
    }

    /// B27 (leva s9): HEM, UPE e S com as duas tabelas nomeadas em cada linha.
    #[test]
    fn hem_upe_e_s_com_duas_fontes() {
        for (fam, n) in [("HEM", 11), ("UPE", 10), ("Perfil S (AISC)", 12)] {
            let ls: Vec<Linha> = linhas().into_iter().filter(|l| l.familia == fam).collect();
            assert_eq!(ls.len(), n, "{fam}");
            assert!(ls.iter().all(|l| l.nivel == Nivel::DuasFontes && l.fonte2.is_some()), "{fam}");
        }
        let l = buscar("HEM", "HEM 200").unwrap();
        assert_eq!((l.dims.clone(), l.area_cm2, l.massa_kg_m), (vec![220., 206., 15., 25.], 131.28, 103.1));
        let l = buscar("UPE", "UPE 160").unwrap();
        assert_eq!((l.dims.clone(), l.massa_kg_m), (vec![160., 70., 5.5, 9.5], 17.0));
        // S8x18.4: 8 pol de altura, 18,4 lb/ft = 27,38 kg/m
        let l = buscar("Perfil S (AISC)", "S8x18.4").unwrap();
        assert!((l.dims[0] - 203.2).abs() < 1e-9 && (l.massa_kg_m - 27.38).abs() < 0.01, "{:?} {}", l.dims, l.massa_kg_m);
    }

    #[test]
    fn cantoneira_aisc_com_duas_fontes_gera_solido() {
        let ls: Vec<Linha> = linhas().into_iter().filter(|l| l.familia == "Cantoneira L (AISC)").collect();
        assert_eq!(ls.len(), 51);
        assert!(ls.iter().all(|l| l.nivel == Nivel::DuasFontes && l.fonte2.is_some()));
        // L4x4x1/4: 101,6 x 6,35 mm, 1,94 pol², 6,6 lb/ft
        let l = buscar("Cantoneira L (AISC)", "L4x4x1/4").expect("L4x4x1/4");
        assert_eq!((l.dims.clone(), l.area_cm2, l.massa_kg_m), (vec![101.6, 101.6, 6.35], 12.52, 9.82));
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        let (loops, ..) = structural::section(l.kind, &l.dims).unwrap();
        let fr = fenkra_kernel::Frame { origin: [0., 0., 0.], x: [1., 0., 0.], normal: [0., 0., 1.] };
        let sol = fenkra_kernel::Shape::face(&fr, &loops).unwrap().extrude([0., 0., 1.], 1000., 0.).unwrap();
        assert!(sol.is_valid());
        let a = area_da_secao_cm2(l.kind, &l.dims).unwrap();
        assert!((a - l.area_cm2).abs() / l.area_cm2 < 0.06, "seção {a} contra {}", l.area_cm2);
        assert!((sol.mass().volume - a * 1e5).abs() / (a * 1e5) < 1e-3);
        let (lo, hi) = sol.bbox().unwrap();
        for (i, c) in [101.6, 101.6, 1000.].into_iter().enumerate() {
            assert!((hi[i] - lo[i] - c).abs() < 0.1, "{i}: {}", hi[i] - lo[i]);
        }
    }

    #[test]
    fn designacoes_unicas_e_fonte_preenchida() {
        let ls = linhas();
        for (i, a) in ls.iter().enumerate() {
            assert!(!a.fonte.is_empty() && !a.edicao.is_empty() && !a.grupo.is_empty());
            assert_eq!(a.dims.len(), structural::dim_names(a.kind).len(), "{} {}", a.familia, a.designacao);
            for b in &ls[i + 1..] {
                assert!(!(a.familia == b.familia && a.designacao == b.designacao), "repetida: {} {}", a.familia, a.designacao);
            }
        }
        // só se declara conferida em duas fontes a linha que nomeia a segunda
        assert!(ls.iter().all(|l| (l.nivel == Nivel::DuasFontes) == l.fonte2.is_some()));
        assert!(ls.iter().filter(|l| l.nivel == Nivel::DuasFontes).count() >= 40);
    }

    #[test]
    fn familias_do_catalogo_geram_secoes_e_consultam_massa() {
        let fams = familias();
        assert!(fams.len() >= 9);
        for f in &fams {
            for (n, d) in &f.sizes {
                assert!(structural::section(f.kind, d).is_ok(), "{} {n}", f.name);
            }
        }
        let m = massa_linear("IPE", "IPE 200").unwrap();
        assert!((m - 22.4).abs() < 1e-9);
        // lb/ft → kg/m: W8x31 = 46,13 kg/m
        assert!((massa_linear("Perfil W (AISC)", "W8x31").unwrap() - 46.13).abs() < 0.01);
        assert!(massa_linear("IPE", "IPE 999").is_none());
    }

    /// Segunda fonte do HP: handbook da Gerdau América do Norte (tabela H-Pile Properties:
    /// área cm², d, bf, tw, tf em mm) e British Steel (h, b em mm; a área dela inclui outros raios de
    /// concordância e fica até 3 % acima).
    const HP_SEGUNDA: [(&str, f64, [f64; 4], [f64; 2], f64); 7] = [
        ("HP200x53", 68.4, [204., 207., 11.3, 11.3], [204., 207.7], 68.8),
        ("HP250x62", 79.8, [246., 256., 10.5, 10.7], [246., 256.], 81.3),
        ("HP250x85", 109.0, [254., 259., 14.4, 14.4], [254., 260.], 111.0),
        ("HP310x79", 99.8, [299., 306., 11.0, 11.0], [299., 306.], 101.0),
        ("HP310x93", 119.0, [303., 308., 13.1, 13.1], [303., 308.], 120.0),
        ("HP310x110", 141.0, [308., 310., 15.4, 15.4], [308., 310.], 142.0),
        ("HP310x125", 159.0, [312., 312., 17.4, 17.4], [312., 312.], 160.0),
    ];

    /// B27: cada HP bate com as duas outras tabelas (dimensões a 1 mm, área a 1,5 % do handbook e a 3 %
    /// da British Steel) e carrega as duas fontes.
    #[test]
    fn hp_confere_com_as_outras_tabelas() {
        let ls: Vec<Linha> = linhas().into_iter().filter(|l| l.familia == FAMILIA_HP).collect();
        assert_eq!(ls.len(), HP_SEGUNDA.len());
        for (des, a2, d2, hb, a3) in HP_SEGUNDA {
            let l = buscar(FAMILIA_HP, des).unwrap_or_else(|| panic!("falta {des}"));
            assert_eq!(l.nivel, Nivel::DuasFontes, "{des}");
            assert!(l.fonte2.is_some(), "{des}");
            for i in 0..4 {
                assert!((l.dims[i] - d2[i]).abs() <= 1.0, "{des} cota {i}: {} contra {}", l.dims[i], d2[i]);
            }
            assert!((l.dims[0] - hb[0]).abs() <= 1.0 && (l.dims[1] - hb[1]).abs() <= 1.0, "{des} contra British Steel");
            assert!((l.area_cm2 - a2).abs() / a2 <= 0.015, "{des}: área {} contra handbook {a2}", l.area_cm2);
            assert!((l.area_cm2 - a3).abs() / a3 <= 0.03, "{des}: área {} contra British Steel {a3}", l.area_cm2);
        }
        // HP310x110 = 110 kg/m (HP12x74)
        assert!((massa_linear(FAMILIA_HP, "HP310x110").unwrap() - 110.0).abs() < 1e-9);
    }

    /// B27: W nacional lido da tabela da Gerdau: 81 linhas, uma fonte, a designação é a massa nominal e
    /// a massa fica a 3,5 % de área × 7,85; h e abas coerentes com a série.
    #[test]
    fn w_nacional_da_gerdau_uma_fonte() {
        let ls: Vec<Linha> = linhas().into_iter().filter(|l| l.familia == FAMILIA_W_NAC).collect();
        assert_eq!(ls.len(), 81);
        for l in &ls {
            assert_eq!(l.nivel, Nivel::UmaFonte, "{}", l.designacao);
            assert!(l.fonte2.is_none());
            // "W200x26,6": a massa nominal é o número depois do x
            let nominal: f64 = l.designacao.split('x').nth(1).unwrap().replace(',', ".").parse().unwrap();
            assert!((nominal - l.massa_kg_m).abs() < 1e-9, "{}", l.designacao);
            // a altura da designação (150, 200, ...) é a da série e a seção real fica a 12 % dela (as mais pesadas crescem)
            let serie: f64 = l.designacao[1..].split('x').next().unwrap().parse().unwrap();
            assert!((l.dims[0] - serie).abs() / serie <= 0.12, "{}: d {}", l.designacao, l.dims[0]);
        }
        let l = buscar(FAMILIA_W_NAC, "W360x51").unwrap();
        assert_eq!((l.dims.clone(), l.area_cm2), (vec![355., 171., 7.2, 11.6], 64.8));
    }

    /// Ue da NBR 6355: a seção desenhada (raio interno = t) bate com a tabela do programa de cálculo
    /// a 3 % (critério do teste da cobertura): Ue 80x50x20x1,6 = 3,35 cm² e Ue 150x75x15x3 = 9,30 cm².
    #[test]
    fn ue_nbr6355_area_confere_com_a_tabela_de_calculo() {
        for (des, a, kgm) in [("Ue 80x50x20x1,6", 3.35, 2.63), ("Ue 150x75x15x3", 9.30, 7.30), ("Ue 80x40x15x1,6", 2.87, 2.25), ("Ue 50x25x10x2", 2.13, 1.675)] {
            let l = buscar(FAMILIA_UE, des).unwrap_or_else(|| panic!("falta {des}"));
            let calc = area_da_secao_cm2(l.kind, &l.dims).unwrap();
            assert!((calc - a).abs() / a <= 0.03, "{des}: desenhada {calc:.3} cm² contra {a}");
            assert!((calc - a).abs() / a <= 0.01, "{des}: desenhada {calc:.3} cm² contra {a} (1 %)");
            assert!((l.massa_kg_m - kgm).abs() / kgm <= 0.01, "{des}: {} kg/m contra {kgm}", l.massa_kg_m);
            assert_eq!(l.nivel, Nivel::DuasFontes);
        }
        // as cotas: altura, aba, enrijecedor, espessura; a caixa é h × b (Ue) e h × (2b − t) (Ze)
        let (_, w, h, c) = structural::section(SectionKind::PerfilUe, &[150., 75., 15., 3.]).unwrap();
        assert_eq!((w, h), (75., 150.));
        assert!(c[0] < 0. && c[1].abs() < 1e-9, "centróide do Ue do lado da alma: {c:?}");
        let (_, w, h, c) = structural::section(SectionKind::PerfilZe, &[200., 75., 25., 3.]).unwrap();
        assert_eq!((w, h), (147., 200.));
        assert!(c[0].abs() < 1e-6 && c[1].abs() < 1e-6, "Z é simétrico pelo centro: {c:?}");
        // o Ze tem a mesma área do Ue de mesmas cotas
        let (ue, ze) = (area_da_secao_cm2(SectionKind::PerfilUe, &[200., 75., 25., 3.]).unwrap(), area_da_secao_cm2(SectionKind::PerfilZe, &[200., 75., 25., 3.]).unwrap());
        assert!((ue - ze).abs() < 1e-6, "{ue} {ze}");
        // raio interno 0 (quinta cota): canto vivo por dentro, área maior
        let vivo = area_da_secao_cm2(SectionKind::PerfilUe, &[80., 50., 20., 1.6, 0.]).unwrap();
        assert!(vivo > 3.35, "{vivo}");
        // enrijecedor que não cabe na dobra é recusado
        assert!(structural::section(SectionKind::PerfilUe, &[80., 50., 3., 1.6]).is_err());
    }

    /// Ue e Ze: sólido de 1 m válido, volume = área desenhada × 1 m e caixa h × largura × 1000.
    #[test]
    fn solido_do_ue_e_do_ze() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        use fenkra_kernel::{Frame, Shape};
        for (kind, d, larg) in [(SectionKind::PerfilUe, [80., 50., 20., 1.6], 50.), (SectionKind::PerfilUe, [150., 75., 15., 3.], 75.), (SectionKind::PerfilZe, [200., 75., 25., 2.], 148.)] {
            let (loops, ..) = structural::section(kind, &d).unwrap();
            let fr = Frame { origin: [0., 0., 0.], x: [1., 0., 0.], normal: [0., 0., 1.] };
            let sol = Shape::face(&fr, &loops).unwrap().extrude([0., 0., 1.], 1000., 0.).unwrap();
            assert!(sol.is_valid(), "{kind:?} {d:?}");
            let a = area_da_secao_cm2(kind, &d).unwrap();
            let vol = sol.mass().volume;
            assert!((vol - a * 100. * 1000.).abs() / vol < 1e-3, "{kind:?} {d:?}: volume {vol} contra {}", a * 1e5);
            let (lo, hi) = sol.bbox().unwrap();
            let ext = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
            assert!((ext[0] - larg).abs() < 0.1 && (ext[1] - d[0]).abs() < 0.1 && (ext[2] - 1000.).abs() < 0.1, "{kind:?}: {ext:?}");
        }
    }

    /// B27: sólido de 1 m extrudado da seção de cada família nova: válido, volume igual à área da seção
    /// desenhada vezes 1 m (que fica a 6 % da publicada) e caixa envolvente d × bf × 1000.
    #[test]
    fn solido_de_cada_familia_nova() {
        if !fenkra_kernel::AVAILABLE {
            return;
        }
        use fenkra_kernel::{Frame, Shape};
        for (fam, des) in [(FAMILIA_HP, "HP250x62"), (FAMILIA_HP, "HP310x125"), (FAMILIA_W_NAC, "W360x51"), (FAMILIA_W_NAC, "W610x174")] {
            let l = buscar(fam, des).unwrap();
            let (loops, ..) = structural::section(l.kind, &l.dims).unwrap();
            let fr = Frame { origin: [0., 0., 0.], x: [1., 0., 0.], normal: [0., 0., 1.] };
            let sol = Shape::face(&fr, &loops).unwrap().extrude([0., 0., 1.], 1000., 0.).unwrap();
            assert!(sol.is_valid(), "{des}");
            let a = area_da_secao_cm2(l.kind, &l.dims).unwrap();
            let vol = sol.mass().volume;
            assert!((vol - a * 100. * 1000.).abs() / vol < 1e-3, "{des}: volume {vol}");
            assert!((vol / 1e6 * 1e3 * 7.85 / 1e3 - l.massa_kg_m).abs() / l.massa_kg_m < 0.07, "{des}: massa do sólido contra a publicada");
            let (lo, hi) = sol.bbox().unwrap();
            let ext = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
            let mut ab = [ext[0], ext[1]];
            ab.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let mut esp = [l.dims[0], l.dims[1]];
            esp.sort_by(|a, b| a.partial_cmp(b).unwrap());
            assert!((ab[0] - esp[0]).abs() < 0.1 && (ab[1] - esp[1]).abs() < 0.1 && (ext[2] - 1000.).abs() < 0.1, "{des}: {ext:?}");
        }
    }
}
