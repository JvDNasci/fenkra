// SPDX-License-Identifier: LGPL-2.1-or-later
//! Avaliações de postura (B178): RULA, REBA, OWAS e a equação revisada do NIOSH.
//!
//! As tabelas são transcrição de números publicados; cada fonte e como foi conferida está em
//! `docs/arquitetura/procedencia.md`. O que os métodos deixam para o olho do avaliador (quando um braço está
//! "aberto", quando um tronco está "torcido") vira ângulo aqui: são as constantes `TOL_*`, critério do
//! Fenkra e não do método. Triagem: não substitui a análise de profissional habilitado.

use super::corpo::{Apoio, Esqueleto, Postura, BRACO, GDL, PERNA, PESCOCO, TRONCO};
use crate::V3;
use serde::{Deserialize, Serialize};

/// Até aqui a junta conta como reta (o método pede "0°").
pub const TOL_RETO: f64 = 5.;
/// A partir daqui a parte conta como girada, inclinada de lado ou aberta.
pub const TOL_LADO: f64 = 10.;
/// Fração do limite em que o giro do antebraço conta como fim de curso.
pub const FIM_DE_CURSO: f64 = 0.75;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Pega {
    #[default]
    Boa,
    Regular,
    Ruim,
    Inaceitavel,
}

/// O que o ângulo das juntas não conta: carga, repetição, pega e apoios.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Tarefa {
    pub carga: f64,
    pub choque: bool,
    /// postura parada por mais de um minuto
    pub estatica: bool,
    /// mais de quatro vezes por minuto
    pub repetida: bool,
    /// mudança brusca de postura ou base instável
    pub brusca: bool,
    pub pega: Pega,
    pub ombro_elevado: [bool; 2],
    pub braco_apoiado: [bool; 2],
    pub tronco_apoiado: bool,
    pub niosh: Niosh,
}

/// Pontos parciais de um método, para a pessoa conferir com a tabela na mão.
#[derive(Clone, PartialEq, Debug)]
pub struct Pontos {
    pub partes: Vec<(&'static str, u8)>,
    pub total: u8,
    /// 0 (aceitável) até 3 (agir já)
    pub nivel: u8,
    pub texto: &'static str,
}

// ------------------------------------------------------------------ RULA

/// `[braço][antebraço][(punho − 1) × 2 + giro − 1]`
const RULA_A: [[[u8; 8]; 3]; 6] = [
    [[1, 2, 2, 2, 2, 3, 3, 3], [2, 2, 2, 2, 3, 3, 3, 3], [2, 3, 3, 3, 3, 3, 4, 4]],
    [[2, 3, 3, 3, 3, 4, 4, 4], [3, 3, 3, 3, 3, 4, 4, 4], [3, 4, 4, 4, 4, 4, 5, 5]],
    [[3, 3, 4, 4, 4, 4, 5, 5], [3, 4, 4, 4, 4, 4, 5, 5], [4, 4, 4, 4, 4, 5, 5, 5]],
    [[4, 4, 4, 4, 4, 5, 5, 5], [4, 4, 4, 4, 4, 5, 5, 5], [4, 4, 4, 5, 5, 5, 6, 6]],
    [[5, 5, 5, 5, 5, 6, 6, 7], [5, 6, 6, 6, 6, 7, 7, 7], [6, 6, 6, 7, 7, 7, 7, 8]],
    [[7, 7, 7, 7, 7, 8, 8, 9], [8, 8, 8, 8, 8, 9, 9, 9], [9, 9, 9, 9, 9, 9, 9, 9]],
];

/// `[pescoço][(tronco − 1) × 2 + pernas − 1]`
const RULA_B: [[u8; 12]; 6] = [
    [1, 3, 2, 3, 3, 4, 5, 5, 6, 6, 7, 7],
    [2, 3, 2, 3, 4, 5, 5, 5, 6, 7, 7, 7],
    [3, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 7],
    [5, 5, 5, 6, 6, 7, 7, 7, 7, 7, 8, 8],
    [7, 7, 7, 7, 7, 8, 8, 8, 8, 8, 8, 8],
    [8, 8, 8, 8, 8, 8, 8, 9, 9, 9, 9, 9],
];

const RULA_C: [[u8; 7]; 8] = [[1, 2, 3, 3, 4, 5, 5], [2, 2, 3, 4, 4, 5, 5], [3, 3, 3, 4, 4, 5, 6], [3, 3, 3, 4, 5, 6, 6], [4, 4, 4, 5, 6, 7, 7], [4, 4, 5, 6, 6, 7, 7], [5, 5, 6, 6, 7, 7, 7], [5, 5, 6, 7, 7, 7, 7]];

/// Consulta às tabelas do RULA com as notas de cada parte já dadas.
/// Devolve (nota A, nota B, nota final); `extra` soma músculo e força nos dois grupos.
pub fn rula_tabelas(braco: u8, antebraco: u8, punho: u8, giro: u8, pescoco: u8, tronco: u8, pernas: u8, extra: u8) -> (u8, u8, u8) {
    let i = |v: u8, n: usize| (v.max(1) as usize - 1).min(n - 1);
    let a = RULA_A[i(braco, 6)][i(antebraco, 3)][i(punho, 4) * 2 + i(giro, 2)];
    let b = RULA_B[i(pescoco, 6)][i(tronco, 6) * 2 + i(pernas, 2)];
    (a, b, RULA_C[i(a + extra, 8)][i(b + extra, 7)])
}

/// O antebraço atravessa a linha do meio do corpo ou sai para o lado, visto pelo tronco.
fn antebraco_fora(e: &Esqueleto, lado: usize) -> bool {
    let s = super::corpo::sinal(lado);
    let mao = e.tronco.to_local(e.pega[lado]);
    let cotovelo = e.tronco.to_local(e.antebraco[lado].origin);
    let d: V3 = crate::sub(mao, cotovelo);
    s * mao[1] < 0. || s * d[1] > crate::norm(d) * TOL_LADO.to_radians().sin()
}

fn nota_braco(flexao: f64) -> u8 {
    match flexao {
        x if x < -20. => 2,
        x if x <= 20. => 1,
        x if x <= 45. => 2,
        x if x <= 90. => 3,
        _ => 4,
    }
}

/// Braço com os ajustes de ombro elevado, abdução e apoio, comuns ao RULA e ao REBA.
fn nota_do_ombro(p: &Postura, t: &Tarefa, lado: usize) -> u8 {
    let b = BRACO[lado];
    let mais = t.ombro_elevado[lado] as u8 + (p.g[b + 1].abs() > TOL_LADO) as u8;
    (nota_braco(p.g[b]) + mais).saturating_sub(t.braco_apoiado[lado] as u8).max(1)
}

fn torcido(p: &Postura, de: usize) -> u8 {
    (p.g[de + 2].abs() > TOL_LADO) as u8 + (p.g[de + 1].abs() > TOL_LADO) as u8
}

pub fn rula(p: &Postura, e: &Esqueleto, t: &Tarefa, lado: usize) -> Pontos {
    let b = BRACO[lado];
    let braco = nota_do_ombro(p, t, lado);
    let antebraco = if (60. ..=100.).contains(&p.g[b + 3]) { 1 } else { 2 } + antebraco_fora(e, lado) as u8;
    let dobra = p.g[b + 5].abs();
    let punho = if dobra <= TOL_RETO { 1 } else if dobra <= 15. { 2 } else { 3 } + (p.g[b + 6].abs() > TOL_RETO) as u8;
    let pron = p.g[b + 4];
    let fim = if pron >= 0. { GDL[b + 4].max } else { -GDL[b + 4].min };
    let giro = if pron.abs() >= FIM_DE_CURSO * fim { 2 } else { 1 };
    let cabeca = p.g[PESCOCO];
    let pescoco = if cabeca < -TOL_RETO {
        4
    } else if cabeca <= 10. {
        1
    } else if cabeca <= 20. {
        2
    } else {
        3
    } + torcido(p, PESCOCO);
    let inclina = p.g[TRONCO];
    let tronco = if inclina.abs() <= TOL_RETO || (p.apoio == Apoio::Sentado && t.tronco_apoiado) {
        1
    } else if inclina <= 20. {
        2
    } else if inclina <= 60. {
        3
    } else {
        4
    } + torcido(p, TRONCO);
    let pernas = if matches!(p.apoio, Apoio::DoisPes | Apoio::Sentado) { 1 } else { 2 };
    let musculo = (t.estatica || t.repetida) as u8;
    let forca = if t.choque && t.carga >= 2. {
        3
    } else if t.carga < 2. {
        0
    } else {
        // 2 a 10 kg: 1, ou 2 se parada ou repetida; acima de 10 kg, um ponto a mais
        1 + (t.carga > 10.) as u8 + musculo
    };
    let (a, bb, total) = rula_tabelas(braco, antebraco, punho, giro, pescoco, tronco, pernas, musculo + forca);
    let (nivel, texto) = match total {
        0..=2 => (0, "Aceitável, se não for mantida nem repetida por muito tempo"),
        3..=4 => (1, "Investigar; pode ser preciso mudar"),
        5..=6 => (2, "Investigar e mudar logo"),
        _ => (3, "Investigar e mudar já"),
    };
    Pontos {
        partes: vec![("Braço", braco), ("Antebraço", antebraco), ("Punho", punho), ("Giro do punho", giro), ("Pescoço", pescoco), ("Tronco", tronco), ("Pernas", pernas), ("Músculo", musculo), ("Força", forca), ("Tabela A", a), ("Tabela B", bb)],
        total,
        nivel,
        texto,
    }
}

// ------------------------------------------------------------------ REBA

/// `[pescoço][tronco][pernas]`
const REBA_A: [[[u8; 4]; 5]; 3] = [
    [[1, 2, 3, 4], [2, 3, 4, 5], [2, 4, 5, 6], [3, 5, 6, 7], [4, 6, 7, 8]],
    [[1, 2, 3, 4], [3, 4, 5, 6], [4, 5, 6, 7], [5, 6, 7, 8], [6, 7, 8, 9]],
    [[3, 3, 5, 6], [4, 5, 6, 7], [5, 6, 7, 8], [6, 7, 8, 9], [7, 8, 9, 9]],
];

/// `[braço][antebraço][punho]`
const REBA_B: [[[u8; 3]; 2]; 6] = [[[1, 2, 2], [1, 2, 3]], [[1, 2, 3], [2, 3, 4]], [[3, 4, 5], [4, 5, 5]], [[4, 5, 5], [5, 6, 7]], [[6, 7, 8], [7, 8, 8]], [[7, 8, 8], [8, 9, 9]]];

const REBA_C: [[u8; 12]; 12] = [
    [1, 1, 1, 2, 3, 3, 4, 5, 6, 7, 7, 7],
    [1, 2, 2, 3, 4, 4, 5, 6, 6, 7, 7, 8],
    [2, 3, 3, 3, 4, 5, 6, 7, 7, 8, 8, 8],
    [3, 4, 4, 4, 5, 6, 7, 8, 8, 9, 9, 9],
    [4, 4, 4, 5, 6, 7, 8, 8, 9, 9, 9, 9],
    [6, 6, 6, 7, 8, 8, 9, 9, 10, 10, 10, 10],
    [7, 7, 7, 8, 9, 9, 9, 10, 10, 11, 11, 11],
    [8, 8, 8, 9, 10, 10, 10, 10, 10, 11, 11, 11],
    [9, 9, 9, 10, 10, 10, 11, 11, 11, 12, 12, 12],
    [10, 10, 10, 11, 11, 11, 11, 12, 12, 12, 12, 12],
    [11, 11, 11, 11, 12, 12, 12, 12, 12, 12, 12, 12],
    [12; 12],
];

/// Consulta às tabelas do REBA. Devolve (A com carga, B com pega, C, final com atividade).
pub fn reba_tabelas(pescoco: u8, tronco: u8, pernas: u8, carga: u8, braco: u8, antebraco: u8, punho: u8, pega: u8, atividade: u8) -> (u8, u8, u8, u8) {
    let i = |v: u8, n: usize| (v.max(1) as usize - 1).min(n - 1);
    let a = REBA_A[i(pescoco, 3)][i(tronco, 5)][i(pernas, 4)] + carga;
    let b = REBA_B[i(braco, 6)][i(antebraco, 2)][i(punho, 3)] + pega;
    let c = REBA_C[i(a, 12)][i(b, 12)];
    (a, b, c, c + atividade)
}

pub fn reba(p: &Postura, t: &Tarefa, lado: usize) -> Pontos {
    let cabeca = p.g[PESCOCO];
    let pescoco = (if (-TOL_RETO..=20.).contains(&cabeca) { 1 } else { 2 } + torcido(p, PESCOCO)).min(3);
    let inclina = p.g[TRONCO];
    let tronco = (match inclina {
        x if x.abs() <= TOL_RETO => 1,
        x if x.abs() <= 20. => 2,
        x if x <= 60. => 3,
        _ => 4,
    } + torcido(p, TRONCO))
    .min(5);
    let joelho = p.g[PERNA[0] + 2].max(p.g[PERNA[1] + 2]);
    let base = if matches!(p.apoio, Apoio::UmPe | Apoio::Ajoelhado) { 2 } else { 1 };
    let pernas = if p.apoio == Apoio::Sentado || joelho < 30. {
        base
    } else if joelho <= 60. {
        base + 1
    } else {
        base + 2
    };
    let carga = if t.carga < 5. { 0 } else if t.carga <= 10. { 1 } else { 2 } + t.choque as u8;
    let b = BRACO[lado];
    let braco = nota_do_ombro(p, t, lado);
    let antebraco = if (60. ..=100.).contains(&p.g[b + 3]) { 1 } else { 2 };
    let punho = if p.g[b + 5].abs() <= 15. { 1 } else { 2 } + (p.g[b + 6].abs() > TOL_RETO || p.g[b + 4].abs() >= FIM_DE_CURSO * GDL[b + 4].max) as u8;
    let pega = t.pega as u8;
    let atividade = t.estatica as u8 + t.repetida as u8 + t.brusca as u8;
    let (a, bb, c, total) = reba_tabelas(pescoco, tronco, pernas, carga, braco, antebraco, punho, pega, atividade);
    let (nivel, texto) = match total {
        0..=1 => (0, "Risco desprezível"),
        2..=3 => (0, "Risco baixo; pode ser preciso mudar"),
        4..=7 => (1, "Risco médio; investigar e mudar"),
        8..=10 => (2, "Risco alto; investigar e mudar logo"),
        _ => (3, "Risco muito alto; mudar já"),
    };
    Pontos {
        partes: vec![("Pescoço", pescoco), ("Tronco", tronco), ("Pernas", pernas), ("Carga", carga), ("Braço", braco), ("Antebraço", antebraco), ("Punho", punho), ("Pega", pega), ("Atividade", atividade), ("Nota A", a), ("Nota B", bb), ("Tabela C", c)],
        total,
        nivel,
        texto,
    }
}

// ------------------------------------------------------------------ OWAS

/// `[(costas − 1) × 3 + braços − 1][(pernas − 1) × 3 + carga − 1]`
const OWAS: [[u8; 21]; 12] = [
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 3, 2, 2, 3, 1, 1, 1, 1, 1, 2],
    [2, 2, 3, 2, 2, 3, 2, 2, 3, 3, 3, 3, 3, 3, 3, 2, 2, 2, 2, 3, 3],
    [2, 2, 3, 2, 2, 3, 2, 3, 3, 3, 4, 4, 3, 4, 4, 3, 3, 4, 2, 3, 4],
    [3, 3, 4, 2, 2, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 2, 3, 4],
    [1, 1, 1, 1, 1, 1, 1, 1, 2, 3, 3, 3, 4, 4, 4, 1, 1, 1, 1, 1, 1],
    [2, 2, 3, 1, 1, 1, 1, 1, 2, 4, 4, 4, 4, 4, 4, 3, 3, 3, 1, 1, 1],
    [2, 2, 3, 1, 1, 1, 2, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 1, 1, 1],
    [2, 3, 3, 2, 2, 3, 2, 2, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 2, 3, 4],
    [3, 3, 4, 2, 3, 4, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 2, 3, 4],
    [4, 4, 4, 2, 3, 4, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 2, 3, 4],
];

/// Categoria de ação para o código de quatro dígitos (costas, braços, pernas, carga).
pub fn owas_tabela(c: [u8; 4]) -> Option<u8> {
    let ok = (1..=4).contains(&c[0]) && (1..=3).contains(&c[1]) && (1..=7).contains(&c[2]) && (1..=3).contains(&c[3]);
    ok.then(|| OWAS[(c[0] as usize - 1) * 3 + c[1] as usize - 1][(c[2] as usize - 1) * 3 + c[3] as usize - 1])
}

pub fn owas_codigo(p: &Postura, e: &Esqueleto, t: &Tarefa) -> [u8; 4] {
    let inclina = p.g[TRONCO].abs() > 20.;
    let torce = p.g[TRONCO + 1].abs() > 20. || p.g[TRONCO + 2].abs() > 20.;
    let costas = 1 + inclina as u8 + 2 * torce as u8;
    // cotovelo ou mão na altura do ombro ou acima dela
    let alto = |l: usize| e.antebraco[l].origin[2].max(e.pega[l][2]) >= e.braco[l].origin[2] - 1e-6;
    let bracos = 1 + alto(0) as u8 + alto(1) as u8;
    let dobrada = [0, 1].map(|l| p.g[PERNA[l] + 2] >= 30.);
    let pernas = match p.apoio {
        Apoio::Sentado => 1,
        Apoio::Ajoelhado => 6,
        Apoio::Andando => 7,
        Apoio::DoisPes => match dobrada {
            [false, false] => 2,
            [true, true] => 4,
            _ => 3,
        },
        Apoio::UmPe => {
            // quem segura o peso é o pé mais baixo
            let l = (e.pe[1].origin[2] < e.pe[0].origin[2]) as usize;
            if dobrada[l] {
                5
            } else {
                3
            }
        }
    };
    let carga = if t.carga <= 10. { 1 } else if t.carga <= 20. { 2 } else { 3 };
    [costas, bracos, pernas, carga]
}

pub fn owas(p: &Postura, e: &Esqueleto, t: &Tarefa) -> Pontos {
    let c = owas_codigo(p, e, t);
    let total = owas_tabela(c).unwrap_or(4);
    let texto = ["Postura normal, sem ação", "Corrigir em futuro próximo", "Corrigir assim que possível", "Corrigir imediatamente"][total as usize - 1];
    Pontos { partes: vec![("Costas", c[0]), ("Braços", c[1]), ("Pernas", c[2]), ("Carga", c[3])], total, nivel: total - 1, texto }
}

// ------------------------------------------------------------------ NIOSH

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Duracao {
    #[default]
    Curta,
    Moderada,
    Longa,
}

/// Um levantamento: distâncias em centímetros, ângulos em graus, frequência por minuto.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Niosh {
    /// horizontal do meio dos tornozelos às mãos, na origem e no destino
    pub h: [f64; 2],
    /// altura das mãos, na origem e no destino
    pub v: [f64; 2],
    /// giro do corpo, na origem e no destino
    pub a: [f64; 2],
    pub freq: f64,
    pub duracao: Duracao,
    /// precisa segurar e ajustar a peça ao pousar: a conta vale também no destino
    pub controle: bool,
}

impl Default for Niosh {
    fn default() -> Self {
        Niosh { h: [25., 25.], v: [75., 75.], a: [0., 0.], freq: 0.2, duracao: Duracao::Curta, controle: true }
    }
}

/// Frequência e os multiplicadores: curta, moderada e longa, cada uma com V < 75 e V ≥ 75.
const NIOSH_FM: [(f64, [f64; 6]); 18] = [
    (0.2, [1., 1., 0.95, 0.95, 0.85, 0.85]),
    (0.5, [0.97, 0.97, 0.92, 0.92, 0.81, 0.81]),
    (1., [0.94, 0.94, 0.88, 0.88, 0.75, 0.75]),
    (2., [0.91, 0.91, 0.84, 0.84, 0.65, 0.65]),
    (3., [0.88, 0.88, 0.79, 0.79, 0.55, 0.55]),
    (4., [0.84, 0.84, 0.72, 0.72, 0.45, 0.45]),
    (5., [0.80, 0.80, 0.60, 0.60, 0.35, 0.35]),
    (6., [0.75, 0.75, 0.50, 0.50, 0.27, 0.27]),
    (7., [0.70, 0.70, 0.42, 0.42, 0.22, 0.22]),
    (8., [0.60, 0.60, 0.35, 0.35, 0.18, 0.18]),
    (9., [0.52, 0.52, 0.30, 0.30, 0., 0.15]),
    (10., [0.45, 0.45, 0.26, 0.26, 0., 0.13]),
    (11., [0.41, 0.41, 0., 0.23, 0., 0.]),
    (12., [0.37, 0.37, 0., 0.21, 0., 0.]),
    (13., [0., 0.34, 0., 0., 0., 0.]),
    (14., [0., 0.31, 0., 0., 0., 0.]),
    (15., [0., 0.28, 0., 0., 0., 0.]),
    (f64::INFINITY, [0.; 6]),
];

/// Multiplicadores de um ponto (origem ou destino) e o peso recomendado.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Fatores {
    pub hm: f64,
    pub vm: f64,
    pub dm: f64,
    pub am: f64,
    pub fm: f64,
    pub cm: f64,
    pub limite: f64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Levantamento {
    pub origem: Fatores,
    pub destino: Option<Fatores>,
    /// menor peso recomendado, em kg
    pub limite: f64,
    /// carga dividida pelo limite; `None` quando o limite é zero (não levantar)
    pub indice: Option<f64>,
}

pub fn niosh(n: &Niosh, carga: f64, pega: Pega) -> Levantamento {
    let d = (n.v[1] - n.v[0]).abs();
    let ponto = |i: usize| {
        let (h, v, a) = (n.h[i], n.v[i], n.a[i].abs());
        let hm = if h <= 25. { 1. } else if h > 63. { 0. } else { 25. / h };
        let vm = if !(0. ..=175.).contains(&v) { 0. } else { 1. - 0.003 * (v - 75.).abs() };
        let dm = if d <= 25. { 1. } else if d > 175. { 0. } else { 0.82 + 4.5 / d };
        let am = if a > 135. { 0. } else { 1. - 0.0032 * a };
        let alta = v >= 75.;
        // entre duas linhas da tabela vale a mais severa
        let fm = NIOSH_FM.iter().find(|(f, _)| n.freq <= f + 1e-9).map_or(0., |(_, c)| c[n.duracao as usize * 2 + alta as usize]);
        let cm = match pega {
            Pega::Boa => 1.,
            Pega::Regular if alta => 1.,
            Pega::Regular => 0.95,
            Pega::Ruim | Pega::Inaceitavel => 0.9,
        };
        Fatores { hm, vm, dm, am, fm, cm, limite: 23. * hm * vm * dm * am * fm * cm }
    };
    let origem = ponto(0);
    let destino = n.controle.then(|| ponto(1));
    let limite = destino.map_or(origem.limite, |x| x.limite.min(origem.limite));
    Levantamento { origem, destino, limite, indice: (limite > 0.).then(|| carga / limite) }
}

/// H, V e giro que a postura mostra: das mãos ao meio dos tornozelos. O giro é a direção das mãos em
/// relação à frente do manequim.
pub fn niosh_da_postura(e: &Esqueleto) -> (f64, f64, f64) {
    let meio = [0, 1, 2].map(|i| (e.pega[0][i] + e.pega[1][i]) / 2.);
    let pes = [0, 1, 2].map(|i| (e.pe[0].origin[i] + e.pe[1].origin[i]) / 2.);
    let (x, y) = (meio[0] - pes[0], meio[1] - pes[1]);
    let h = x.hypot(y);
    let a = if h < 1. { 0. } else { y.atan2(x).to_degrees().abs() };
    (h / 10., meio[2] / 10., a)
}

#[cfg(test)]
mod testes {
    use super::super::corpo::{esqueleto, DIR, ESQ};
    use super::super::medidas::Medidas;
    use super::*;

    fn corpo(p: &Postura) -> Esqueleto {
        esqueleto(&Medidas::default(), p)
    }

    fn parte(p: &Pontos, n: &str) -> u8 {
        p.partes.iter().find(|x| x.0 == n).unwrap().1
    }

    /// Tirado à mão das tabelas do RULA.
    /// Tudo no mínimo: A[1][1][1,1] = 1, B[1][1,1] = 1, C[1][1] = 1.
    /// Braço 3, antebraço 2, punho 3, giro 1: linha "3, 2", coluna "3, 1" = 4. Pescoço 3, tronco 3, pernas 1:
    /// linha 3, coluna "3, 1" = 4. Com 1 de músculo dos dois lados: C[5][5] = 6.
    /// Braço 6, antebraço 3, punho 4, giro 2 = 9; pescoço 6, tronco 6, pernas 2 = 9; C[8+][7+] = 7.
    #[test]
    fn rula_tabelas_a_mao() {
        assert_eq!(rula_tabelas(1, 1, 1, 1, 1, 1, 1, 0), (1, 1, 1));
        assert_eq!(rula_tabelas(3, 2, 3, 1, 3, 3, 1, 1), (4, 4, 6));
        assert_eq!(rula_tabelas(6, 3, 4, 2, 6, 6, 2, 0), (9, 9, 7));
    }

    /// Bancada: braço 15° (1), cotovelo 80° (1), punho reto (1), giro do meio (1) → A = 1.
    /// Pescoço 10° (1), tronco reto (1), dois pés (1) → B = 1. Nota 1, aceitável.
    #[test]
    fn rula_na_bancada_e_aceitavel() {
        let p = Postura::prontas()[1].1;
        for l in [ESQ, DIR] {
            let r = rula(&p, &corpo(&p), &Tarefa::default(), l);
            assert_eq!((r.total, r.nivel), (1, 0), "{:?}", r.partes);
        }
    }

    /// Curvado: braço 70° (3), cotovelo 5° (2), punho 1, giro 1 → A[3][2][1,1] = 3.
    /// Pescoço 0° (1), tronco 70° (4), pernas 1 → B[1][4,1] = 5.
    /// Peça de 12 kg, repetida: músculo 1, força 3 → C[3 + 4 = 7][5 + 4 = 9 → 7+] = 7, mudar já.
    #[test]
    fn rula_curvado_com_carga_manda_mudar_ja() {
        let p = Postura::prontas()[4].1;
        let t = Tarefa { carga: 12., repetida: true, ..Default::default() };
        let r = rula(&p, &corpo(&p), &t, DIR);
        assert_eq!((parte(&r, "Tabela A"), parte(&r, "Tabela B"), parte(&r, "Força")), (3, 5, 3), "{:?}", r.partes);
        assert_eq!((r.total, r.nivel), (7, 3));
        // sem carga: C[3][5] = 4, investigar
        let r = rula(&p, &corpo(&p), &Tarefa::default(), DIR);
        assert_eq!((r.total, r.nivel), (4, 1));
    }

    /// A mão que passa do meio do corpo soma um ponto no antebraço: ombro girado 60° para dentro com o
    /// cotovelo a 90° leva a pegada 363,5 × sen 60° = 314,8 mm para o meio, e o ombro está a 207,5.
    #[test]
    fn rula_antebraco_que_cruza_o_corpo() {
        let mut p = Postura::default();
        p.g[BRACO[DIR] + 3] = 90.;
        assert_eq!(parte(&rula(&p, &corpo(&p), &Tarefa::default(), DIR), "Antebraço"), 1);
        p.g[BRACO[DIR] + 2] = 60.;
        assert_eq!(parte(&rula(&p, &corpo(&p), &Tarefa::default(), DIR), "Antebraço"), 2);
        // girado para fora também
        p.g[BRACO[DIR] + 2] = -40.;
        assert_eq!(parte(&rula(&p, &corpo(&p), &Tarefa::default(), DIR), "Antebraço"), 2);
    }

    /// REBA à mão. Mínimo: A 1, B 1, C 1.
    /// Pescoço 2, tronco 4, pernas 2 → 6, carga 2 → 8; braço 4, antebraço 2, punho 2 → 6, pega 1 → 7;
    /// C[8][7] = 10; atividade 1 → 11.
    #[test]
    fn reba_tabelas_a_mao() {
        assert_eq!(reba_tabelas(1, 1, 1, 0, 1, 1, 1, 0, 0), (1, 1, 1, 1));
        assert_eq!(reba_tabelas(2, 4, 2, 2, 4, 2, 2, 1, 1), (8, 7, 10, 11));
    }

    /// Agachado: pescoço 1, tronco 30° (3), dois pés com joelho a 107° (1 + 2 = 3) → A[1][3][3] = 5; 12 kg
    /// soma 2 → 7. Braço 60° (3), cotovelo 20° (2), punho 1 → B[3][2][1] = 4. C[7][4] = 8. Risco alto.
    #[test]
    fn reba_agachado_com_carga() {
        let p = Postura::prontas()[3].1;
        let r = reba(&p, &Tarefa { carga: 12., ..Default::default() }, ESQ);
        assert_eq!((parte(&r, "Nota A"), parte(&r, "Nota B")), (7, 4), "{:?}", r.partes);
        assert_eq!((r.total, r.nivel), (8, 2));
        // sentado, o joelho dobrado não soma
        let s = Postura::prontas()[2].1;
        assert_eq!(parte(&reba(&s, &Tarefa::default(), ESQ), "Pernas"), 1);
    }

    /// 4152 → 4 é exemplo publicado; 1121 → 1 e 2121 → 2 saem da tabela.
    #[test]
    fn owas_tabela_a_mao() {
        assert_eq!(owas_tabela([4, 1, 5, 2]), Some(4));
        assert_eq!(owas_tabela([1, 1, 2, 1]), Some(1));
        assert_eq!(owas_tabela([2, 1, 2, 1]), Some(2));
        assert_eq!(owas_tabela([3, 2, 1, 3]), Some(3));
        assert_eq!(owas_tabela([1, 1, 8, 1]), None);
    }

    /// Curvado com 15 kg: costas inclinadas (2), braços abaixo do ombro (1), duas pernas retas (2), carga 2
    /// → 2122, categoria 2. Braços acima da cabeça: 1321 → 1. Agachado: 2141 → 3.
    #[test]
    fn owas_le_a_postura() {
        let ps = Postura::prontas();
        let c = |i: usize, kg: f64| {
            let p = ps[i].1;
            let t = Tarefa { carga: kg, ..Default::default() };
            (owas_codigo(&p, &corpo(&p), &t), owas(&p, &corpo(&p), &t).total)
        };
        assert_eq!(c(4, 15.), ([2, 1, 2, 2], 2));
        assert_eq!(c(5, 0.), ([1, 3, 2, 1], 1));
        assert_eq!(c(3, 0.), ([2, 1, 4, 1], 3));
        assert_eq!(c(2, 0.).0[2], 1);
        assert_eq!(c(6, 0.).0[2], 6);
    }

    /// Exemplo público de tarefa única (medidas em polegadas passadas para centímetros): H 38,1, V de 30,48
    /// para 106,68, giro 30° na origem, 0,5/min, longa, pega boa, 12,7 kg. À mão:
    /// 23 × 0,65617 × 0,86644 × 0,87906 × 0,904 × 0,81 = 8,417 kg e índice 1,509. A fonte, com as
    /// constantes em polegadas, dá 8,60 kg e 1,48.
    #[test]
    fn niosh_exemplo_publicado() {
        let n = Niosh { h: [38.1, 38.1], v: [30.48, 106.68], a: [30., 0.], freq: 0.5, duracao: Duracao::Longa, controle: false };
        let r = niosh(&n, 12.7, Pega::Boa);
        assert!((r.limite - 8.417).abs() < 0.01, "{}", r.limite);
        assert!((r.indice.unwrap() - 1.509).abs() < 0.01);
        assert!((r.limite / 8.60 - 1.).abs() < 0.03, "longe do valor publicado");
    }

    /// Condição ideal: 23 kg. Longe demais, alto demais ou rápido demais: limite zero e nenhum índice.
    #[test]
    fn niosh_ideal_e_limites() {
        let n = Niosh::default();
        assert_eq!(niosh(&n, 23., Pega::Boa).limite, 23.);
        for ruim in [Niosh { h: [64., 25.], ..n }, Niosh { v: [180., 75.], ..n }, Niosh { a: [140., 0.], ..n }, Niosh { freq: 16., ..n }] {
            let r = niosh(&ruim, 5., Pega::Boa);
            assert!(r.limite == 0. && r.indice.is_none(), "{ruim:?}");
        }
        // 1,5 por minuto usa a linha de 2: 0,91
        assert_eq!(niosh(&Niosh { freq: 1.5, ..n }, 5., Pega::Boa).origem.fm, 0.91);
        // o destino pior manda: H 50 dá 0,5
        assert_eq!(niosh(&Niosh { h: [25., 50.], ..n }, 5., Pega::Boa).limite, 11.5);
    }
}
