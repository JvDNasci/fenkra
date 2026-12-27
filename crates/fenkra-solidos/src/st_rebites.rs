// SPDX-License-Identifier: LGPL-2.1-or-later
//! B623/B63: resistência de junta rebitada em cisalhamento (rebite maciço, chapa de alumínio).
//!
//! **Fonte**: manual de materiais aeronáuticos da Força Aérea dos EUA, T.O. 1-1A-9 (tabelas em
//! `docs/arquitetura/procedencia.md`). Os valores de chapa são os NOMINAIS do manual, não mínimos de
//! projeto: é pré-dimensionamento, e quem aprova é o engenheiro.
//!
//! **O que se calcula**, com a carga repartida por igual entre os rebites (sem excentricidade):
//! corte do rebite (com o fator de chapa fina), esmagamento da chapa (e/D de 1,5 a 2), rasgamento até
//! a borda e a seção líquida entre furos. Carga última = carga dada × 1,5; na carga dada, o
//! esmagamento e a seção líquida não podem passar do escoamento.
//!
//! **O que fica "não verificado"**: liga sem tabela (aço, cobre, monel), borda abaixo de 1,5·D, chapa
//! fina fora da tabela, tração no rebite e o esmagamento com cabeça escareada.

use crate::rebites::altura_escareada;
use crate::st_verifica_solda::Estado;

/// libra-força em newtons
const LBF: f64 = 4.448_221_615_260_5;
/// libra por polegada quadrada em MPa
const PSI: f64 = 0.006_894_757_293;
const POL: f64 = 25.4;

/// Fator sobre a carga dada para chegar à última.
pub const FATOR_ULTIMO: f64 = 1.5;

/// Diâmetros nominais em polegadas, na ordem das tabelas, e o furo da broca (pol) de cada um.
const DIAMETROS: [f64; 8] = [0.0625, 0.09375, 0.125, 0.15625, 0.1875, 0.25, 0.3125, 0.375];
const FUROS: [f64; 8] = [0.067, 0.096, 0.1285, 0.159, 0.191, 0.257, 0.323, 0.386];

/// Liga do rebite e a resistência ao corte simples (lbf) por diâmetro (tabela 3-19).
pub const LIGAS_REBITE: [(&str, [f64; 8]); 4] = [
    ("2117 (AD)", [106., 217., 388., 596., 862., 1550., 2460., 3510.]),
    ("5056 (B)", [99., 203., 363., 556., 802., 1450., 2290., 3280.]),
    ("2017-T3 (D)", [135., 275., 494., 755., 1090., 1970., 3110., 4450.]),
    ("2024-T31 (DD)", [145., 296., 531., 815., 1180., 2120., 3360., 4800.]),
];

/// Chapa: tração, escoamento e cisalhamento (psi), e esmagamento (escoamento, ruptura) a 1,5·D e 2·D.
pub struct Chapa {
    pub nome: &'static str,
    pub ftu: f64,
    pub fty: f64,
    pub fsu: f64,
    pub e15: (f64, f64),
    pub e20: (f64, f64),
}

const fn chapa(nome: &'static str, ftu: f64, fty: f64, fsu: f64, e15: (f64, f64), e20: (f64, f64)) -> Chapa {
    Chapa { nome, ftu, fty, fsu, e15, e20 }
}

pub const CHAPAS: [Chapa; 7] = [
    chapa("2024-T3", 70e3, 50e3, 41e3, (64e3, 102e3), (74e3, 129e3)),
    chapa("2024-T3 Alclad", 65e3, 45e3, 40e3, (60e3, 96e3), (69e3, 122e3)),
    chapa("5052-H32", 33e3, 28e3, 20e3, (37e3, 54e3), (42e3, 71e3)),
    chapa("5052-H34", 38e3, 31e3, 21e3, (41e3, 59e3), (47e3, 78e3)),
    chapa("6061-T4", 35e3, 21e3, 24e3, (29e3, 56e3), (34e3, 73e3)),
    chapa("6061-T6", 45e3, 35e3, 30e3, (56e3, 72e3), (64e3, 94e3)),
    chapa("7075-T6", 83e3, 73e3, 48e3, (101e3, 123e3), (115e3, 156e3)),
];

/// Chapa da tabela pelo nome.
pub fn chapa_de(nome: &str) -> Option<&'static Chapa> {
    CHAPAS.iter().find(|c| c.nome.eq_ignore_ascii_case(nome.trim()))
}

impl Chapa {
    /// Tensão de esmagamento (escoamento, ruptura) em MPa para a borda `ed`, em diâmetros; `None` abaixo de
    /// 1,5, onde a tabela começa.
    pub fn esmagamento(&self, ed: f64) -> Option<(f64, f64)> {
        let k = ((ed - 1.5) / 0.5).clamp(0., 1.);
        let entre = |a: f64, b: f64| (a + (b - a) * k) * PSI;
        (ed >= 1.5 - 1e-9).then(|| (entre(self.e15.0, self.e20.0), entre(self.e15.1, self.e20.1)))
    }
    /// Força que rasga a chapa de espessura `t` do furo até a borda, com `livre` mm de material no caminho.
    pub fn rasgo(&self, t: f64, livre: f64) -> f64 {
        2. * t * livre.max(0.) * self.fsu * PSI
    }
}

/// (espessura em pol, fator) por diâmetro; da última linha para cima o fator é 1.
type Fatores = [&'static [(f64, f64)]; 8];

const SIMPLES: Fatores = [
    &[(0.016, 0.964), (0.018, 0.984), (0.020, 0.996), (0.025, 1.)],
    &[(0.025, 0.972), (0.032, 1.)],
    &[(0.032, 0.964), (0.036, 0.980), (0.040, 0.996), (0.045, 1.)],
    &[(0.040, 0.964), (0.045, 0.980), (0.050, 0.996), (0.063, 1.)],
    &[(0.050, 0.972), (0.063, 1.)],
    &[(0.063, 0.964), (0.071, 0.980), (0.080, 0.996), (0.090, 1.)],
    &[(0.071, 0.964), (0.080, 0.974), (0.090, 0.984), (0.100, 0.996), (0.125, 1.)],
    &[(0.100, 0.972), (0.125, 1.)],
];

const DUPLO: Fatores = [
    &[(0.016, 0.688), (0.018, 0.753), (0.020, 0.792), (0.025, 0.870), (0.032, 0.935), (0.036, 0.974), (0.040, 0.987), (0.045, 1.)],
    &[(0.025, 0.714), (0.032, 0.818), (0.036, 0.857), (0.040, 0.896), (0.045, 0.922), (0.050, 0.961), (0.063, 1.)],
    &[(0.032, 0.688), (0.036, 0.740), (0.040, 0.792), (0.045, 0.831), (0.050, 0.870), (0.063, 0.935), (0.071, 0.974), (0.080, 1.)],
    &[(0.040, 0.688), (0.045, 0.740), (0.050, 0.792), (0.063, 0.883), (0.071, 0.919), (0.080, 0.948), (0.090, 0.974), (0.100, 1.)],
    &[(0.050, 0.714), (0.063, 0.818), (0.071, 0.857), (0.080, 0.896), (0.090, 0.922), (0.100, 0.961), (0.125, 1.)],
    &[(0.063, 0.688), (0.071, 0.740), (0.080, 0.792), (0.090, 0.831), (0.100, 0.870), (0.125, 0.935), (0.160, 0.987), (0.190, 1.)],
    &[(0.080, 0.688), (0.090, 0.753), (0.100, 0.792), (0.125, 0.883), (0.160, 0.835), (0.190, 0.974), (0.250, 1.)],
    &[(0.100, 0.714), (0.125, 0.818), (0.160, 0.883), (0.190, 0.935), (0.250, 1.)],
];

/// Junta rebitada em cisalhamento. Comprimentos em mm, carga em N.
#[derive(Clone, Debug)]
pub struct Junta {
    /// diâmetro nominal do rebite
    pub d: f64,
    /// liga do rebite, como em [`LIGAS_REBITE`] (vale o começo do nome: "2117")
    pub rebite: String,
    /// liga da chapa, como em [`CHAPAS`]
    pub chapa: String,
    /// espessura da chapa mais fina; no corte duplo, a menor entre a do meio e a soma das de fora
    pub t: f64,
    /// 1 = duas chapas; 2 = três (corte duplo)
    pub planos: u8,
    /// quantidade de rebites que dividem a carga
    pub n: usize,
    /// do centro do furo à borda, no sentido da carga
    pub borda: f64,
    /// entre centros, atravessado à carga
    pub passo: f64,
    /// rebites na primeira fila atravessada à carga (a seção líquida); 0 = todos
    pub na_fila: usize,
    /// diâmetro da cabeça escareada; `None` = universal
    pub cabeca_escareada: Option<f64>,
    /// força de cisalhamento na junta, sem majorar
    pub carga: f64,
    /// força que puxa os rebites
    pub tracao: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verificacao {
    pub estado: Estado,
    pub aproveitamento: Option<f64>,
    /// o que manda
    pub manda: String,
    pub contas: Vec<String>,
}

/// Fator de chapa fina; `None` se a chapa é mais fina que a tabela cobre.
fn fator(tabela: &Fatores, i: usize, t_pol: f64) -> Option<f64> {
    tabela[i].iter().rev().find(|(t, _)| t_pol >= t - 1e-6).map(|x| x.1)
}

/// Corte de um rebite (N) na chapa de espessura `t` (mm), com o fator de chapa fina.
pub fn corte_do_rebite(liga: &str, d: f64, t: f64, planos: u8) -> Result<f64, String> {
    let i = indice(d)?;
    let (_, v) = LIGAS_REBITE.iter().find(|(n, _)| !liga.is_empty() && n.starts_with(liga)).ok_or_else(|| format!("liga de rebite '{liga}' sem tabela: {}", LIGAS_REBITE.map(|x| x.0).join(", ")))?;
    let tabela = if planos == 2 { &DUPLO } else { &SIMPLES };
    let f = fator(tabela, i, t / POL).ok_or_else(|| format!("chapa de {t:.2} mm mais fina que a tabela do fator de chapa fina para este rebite"))?;
    Ok(v[i] * f * planos as f64 * LBF)
}

fn indice(d: f64) -> Result<usize, String> {
    DIAMETROS.iter().position(|x| (x * POL - d).abs() < 0.05).ok_or_else(|| format!("rebite de {d:.2} mm fora da tabela (1/16 a 3/8 pol)"))
}

pub fn verificar(j: &Junta) -> Verificacao {
    let mut r = Verificacao { estado: Estado::Verificada, aproveitamento: None, manda: String::new(), contas: vec![] };
    let mut faltou: Vec<String> = vec![];
    if let Err(e) = conferir(j, &mut r, &mut faltou) {
        faltou.push(e);
    }
    if r.aproveitamento.is_some_and(|u| u > 1. + 1e-9) {
        r.estado = Estado::Reprovada;
        r.contas.extend(faltou);
    } else if !faltou.is_empty() {
        r.estado = Estado::NaoVerificada(faltou.join("; "));
    }
    r
}

fn conferir(j: &Junta, r: &mut Verificacao, faltou: &mut Vec<String>) -> Result<(), String> {
    if !(j.n > 0 && j.t > 0. && j.borda > 0. && j.passo > 0. && (1..=2).contains(&j.planos) && j.carga >= 0.) {
        return Err("junta incompleta: quantidade, espessura, borda, passo e planos (1 ou 2) precisam ser positivos".into());
    }
    let i = indice(j.d)?;
    let dh = FUROS[i] * POL;
    let ultima = FATOR_ULTIMO * j.carga / j.n as f64;
    let usar = |r: &mut Verificacao, nome: &str, carga: f64, resiste: f64| {
        let u = carga / resiste;
        r.contas.push(format!("{nome}: {carga:.0} N de {resiste:.0} N por rebite ({:.0} %)", 100. * u));
        if r.aproveitamento.is_none_or(|x| u > x) {
            r.aproveitamento = Some(u);
            r.manda = nome.to_string();
        }
    };
    if j.tracao > 0. {
        faltou.push("tração no rebite não é calculada: rebite maciço não é para trabalhar puxado".into());
    }
    match corte_do_rebite(&j.rebite, j.d, j.t, j.planos) {
        Ok(v) => usar(r, "corte do rebite", ultima, v),
        Err(e) => faltou.push(e),
    }
    let c = chapa_de(&j.chapa).ok_or_else(|| format!("chapa '{}' sem tabela: {}", j.chapa, CHAPAS.iter().map(|c| c.nome).collect::<Vec<_>>().join(", ")))?;
    // seção líquida: a primeira fila leva a carga inteira
    let fila = if j.na_fila == 0 { j.n } else { j.na_fila.min(j.n) };
    let livre = (j.passo - dh).max(0.) * j.t;
    let por_fila = j.carga / fila as f64;
    usar(r, "seção líquida entre furos (ruptura)", FATOR_ULTIMO * por_fila, livre * c.ftu * PSI);
    usar(r, "seção líquida entre furos (escoamento)", por_fila, livre * c.fty * PSI);
    usar(r, "rasgamento até a borda", ultima, c.rasgo(j.t, j.borda - dh / 2.));
    if let Some(dk) = j.cabeca_escareada {
        let k = altura_escareada(dk, j.d);
        if k >= j.t {
            r.contas.push(format!("cabeça escareada de {k:.2} mm em chapa de {:.2} mm: o escareado atravessa a chapa", j.t));
            r.aproveitamento = Some(k / j.t * (1. + 1e-6));
            r.manda = "cabeça escareada em chapa fina".into();
        } else {
            faltou.push("cabeça escareada: a tabela de esmagamento é de cabeça saliente".into());
        }
        return Ok(());
    }
    let ed = j.borda / j.d;
    let Some((escoa, rompe)) = c.esmagamento(ed) else {
        faltou.push(format!("borda de {ed:.2}·D: a tabela de esmagamento começa em 1,5·D"));
        return Ok(());
    };
    usar(r, "esmagamento da chapa (ruptura)", ultima, rompe * dh * j.t);
    usar(r, "esmagamento da chapa (escoamento)", j.carga / j.n as f64, escoa * dh * j.t);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn junta() -> Junta {
        // 4 rebites AD de 1/8 em 2024-T3 de 0,040 pol, borda 2D, passo 4D, 1000 N
        Junta { d: 3.175, rebite: "2117".into(), chapa: "2024-T3".into(), t: 0.040 * POL, planos: 1, n: 4, borda: 6.35, passo: 12.7, na_fila: 0, cabeca_escareada: None, carga: 1000., tracao: 0. }
    }

    /// Exemplo publicado junto da tabela do fator de chapa fina: AD de 1/8 em chapa de 0,040 pol,
    /// 388 lbf × 0,996 = 386,448 lbf.
    #[test]
    fn corte_confere_com_o_exemplo_publicado() {
        let v = corte_do_rebite("2117", 3.175, 0.040 * POL, 1).unwrap();
        assert!((v / LBF - 386.448).abs() < 1e-6, "{}", v / LBF);
        // tabela contra Fsu · área do furo da broca
        for (liga, fsu) in [("2117", 30e3), ("5056", 28e3), ("2017-T3", 38e3), ("2024-T31", 41e3)] {
            let linha = LIGAS_REBITE.iter().find(|x| x.0.starts_with(liga)).unwrap().1;
            for (i, v) in linha.iter().enumerate() {
                let conta = fsu * std::f64::consts::PI * FUROS[i] * FUROS[i] / 4.;
                assert!((v - conta).abs() < 0.012 * conta, "{liga} {i}: {v} contra {conta}");
            }
        }
    }

    #[test]
    fn junta_contra_a_mao() {
        let v = verificar(&junta());
        assert_eq!(v.estado, Estado::Verificada, "{v:?}");
        // por rebite: 1,5 · 1000 / 4 = 375 N; corte 386,448 lbf = 1719,0 N -> 21,8 %
        // seção: (12,7 − 3,264) · 1,016 · 70 000 psi = 4626 N; esmagamento 129 000 · 3,264 · 1,016 = 2949 N
        // rasgamento: 2 · 1,016 · (6,35 − 1,632) · 41 000 psi = 2710 N
        assert_eq!(v.manda, "corte do rebite", "{v:?}");
        assert!((v.aproveitamento.unwrap() - 375. / 1719.0).abs() < 1e-3, "{v:?}");
        // logo abaixo e logo acima de 100 %
        let limite = 1719.0 * 4. / 1.5;
        assert_eq!(verificar(&Junta { carga: limite * 0.99, ..junta() }).estado, Estado::Verificada);
        assert_eq!(verificar(&Junta { carga: limite * 1.01, ..junta() }).estado, Estado::Reprovada);
    }

    #[test]
    fn o_que_nao_tem_dado_nao_passa() {
        let nao = |j: Junta| matches!(verificar(&j).estado, Estado::NaoVerificada(_));
        assert!(nao(Junta { chapa: "ASTM A36".into(), ..junta() }));
        assert!(nao(Junta { borda: 4., ..junta() }));
        assert!(nao(Junta { tracao: 10., ..junta() }));
        assert!(nao(Junta { d: 4.5, ..junta() }));
        // escareada em chapa mais fina que a cabeça reprova; em chapa grossa fica sem esmagamento
        let esc = |t| Junta { cabeca_escareada: Some(5.7), t, carga: 100., ..junta() };
        assert_eq!(verificar(&esc(0.5)).estado, Estado::Reprovada);
        assert!(nao(esc(2.)));
    }
}
