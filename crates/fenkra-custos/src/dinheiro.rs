// SPDX-License-Identifier: LGPL-2.1-or-later
//! Dinheiro em inteiros: centavos nos valores e décimos de milésimo nas taxas.
//!
//! Um preço por quilo ou por metro pode ter mais casas que o centavo, por isso a taxa tem quatro. O
//! produto quantidade × taxa é feito em `i128`, com a quantidade fixada em seis casas, e arredonda
//! uma vez só (meio centavo sobe). Depois disso só há soma de inteiros.

use serde::{de, Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// Valor em centavos.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Hash)]
pub struct Valor(pub i64);

/// Preço por unidade, em décimos de milésimo da moeda (4 casas).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Hash)]
pub struct Taxa(pub i64);

const CASAS_QTD: f64 = 1e6;
/// Maior quantidade ou taxa aceita: acima disso o número não é de uma peça, é erro de digitação.
const LIMITE: f64 = 1e12;

fn dividir(n: i128, d: i128) -> i128 {
    // meio sobe em módulo: 0,005 vira 0,01 e -0,005 vira -0,01
    let m = (n.abs() * 2 + d) / (d * 2);
    if n < 0 { -m } else { m }
}

/// Quantidade × taxa, no centavo. `None` para número não finito, negativo ou fora do limite.
pub fn multiplicar(quantidade: f64, taxa: Taxa) -> Option<Valor> {
    if !quantidade.is_finite() || !(0.0..=LIMITE).contains(&quantidade) {
        return None;
    }
    let q = (quantidade * CASAS_QTD).round() as i128;
    // taxa em 1e-4, valor em 1e-2: sobram 1e6 × 1e2
    i64::try_from(dividir(q * i128::from(taxa.0), 100_000_000)).ok().map(Valor)
}

/// `pct` por cento de um valor.
pub fn percentual(v: Valor, pct: f64) -> Option<Valor> {
    if !pct.is_finite() || pct.abs() > 1e6 {
        return None;
    }
    let p = (pct * 1e4).round() as i128;
    i64::try_from(dividir(i128::from(v.0) * p, 1_000_000)).ok().map(Valor)
}

/// Soma de inteiros; `None` se estourar.
pub fn somar(v: impl IntoIterator<Item = Valor>) -> Option<Valor> {
    v.into_iter().try_fold(0i64, |s, x| s.checked_add(x.0)).map(Valor)
}

/// Divide um valor na proporção dos pesos, sem perder nem criar centavo: a soma das partes é o total.
/// Cada parte é a diferença entre dois acumulados arredondados. Pesos todos zero dão partes zero.
pub fn repartir(total: Valor, pesos: &[u64]) -> Vec<Valor> {
    let soma: i128 = pesos.iter().map(|p| i128::from(*p)).sum();
    if soma == 0 {
        return vec![Valor(0); pesos.len()];
    }
    let (mut andou, mut antes) = (0i128, 0i128);
    pesos
        .iter()
        .map(|p| {
            andou += i128::from(*p);
            let ate = dividir(i128::from(total.0) * andou, soma);
            let parte = ate - antes;
            antes = ate;
            Valor(parte as i64)
        })
        .collect()
}

/// Lê um número decimal com até `casas` casas, com ponto ou vírgula. Com os dois, o último separa as
/// casas ("1.234,56" e "1,234.56"). Devolve o inteiro na escala pedida.
fn ler(txt: &str, casas: usize) -> Result<i64, String> {
    let t: String = txt.trim().chars().filter(|c| !c.is_whitespace()).collect();
    let (neg, t) = match t.strip_prefix('-') {
        Some(r) => (true, r.to_string()),
        None => (false, t),
    };
    let erro = || format!("'{}' não é um valor em dinheiro", txt.trim());
    let (int, dec) = match t.rfind([',', '.']) {
        Some(i) => (&t[..i], &t[i + 1..]),
        None => (t.as_str(), ""),
    };
    let sep = t[int.len()..].chars().next();
    // o separador de milhar é o outro sinal, e só ele
    let int: String = int.chars().filter(|c| !(matches!(c, ',' | '.') && Some(*c) != sep)).collect();
    let digitos = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    if (int.is_empty() && dec.is_empty()) || !digitos(&int) || !digitos(dec) {
        return Err(erro());
    }
    let dec = dec.trim_end_matches('0');
    if dec.len() > casas {
        return Err(format!("'{}' tem mais de {casas} casas decimais", txt.trim()));
    }
    let n: i64 = format!("{int}{dec:0<casas$}").parse().map_err(|_| erro())?;
    if n as f64 > LIMITE {
        return Err(erro());
    }
    Ok(if neg { -n } else { n })
}

fn escrever(n: i64, casas: usize, minimo: usize, sep: char) -> String {
    let d = 10u64.pow(casas as u32);
    let a = n.unsigned_abs();
    let mut dec = format!("{:0casas$}", a % d);
    while dec.len() > minimo && dec.ends_with('0') {
        dec.pop();
    }
    format!("{}{}{sep}{dec}", if n < 0 { "-" } else { "" }, a / d)
}

impl Valor {
    pub fn ler(t: &str) -> Result<Self, String> {
        ler(t, 2).map(Valor)
    }
    /// Texto com duas casas e o separador pedido, sem separador de milhar (é o do CSV).
    pub fn texto(self, sep: char) -> String {
        escrever(self.0, 2, 2, sep)
    }
    /// Valor dividido por `n` peças, só para mostrar o preço de cada uma.
    pub fn por(self, n: u64) -> Valor {
        if n == 0 { Valor(0) } else { Valor(dividir(i128::from(self.0), i128::from(n)) as i64) }
    }
}

impl Taxa {
    pub fn ler(t: &str) -> Result<Self, String> {
        ler(t, 4).map(Taxa)
    }
    /// Texto com duas a quatro casas.
    pub fn texto(self, sep: char) -> String {
        escrever(self.0, 4, 2, sep)
    }
    pub fn zero(self) -> bool {
        self.0 == 0
    }
}

impl fmt::Display for Valor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.texto('.'))
    }
}

impl fmt::Display for Taxa {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.texto('.'))
    }
}

/// No JSON o preço é texto decimal ("12.50"), que não passa por ponto flutuante. Quem edita o arquivo
/// à mão pode escrever o número sem aspas: ele é lido pelo texto dele.
impl Serialize for Taxa {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.texto('.'))
    }
}

impl<'de> Deserialize<'de> for Taxa {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        let t = match &v {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Number(n) => n.to_string(),
            _ => return Err(de::Error::custom("preço deve ser um número ou um texto como \"12.50\"")),
        };
        Taxa::ler(&t).map_err(de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soma_de_dez_vezes_dez_centavos_da_um_real() {
        // em ponto flutuante 0,1 somado dez vezes dá 0,9999999999999999
        assert_eq!(somar([Valor(10); 10]), Some(Valor(100)));
        assert_eq!(somar([Valor(i64::MAX), Valor(1)]), None);
    }

    #[test]
    fn quantidade_vezes_taxa_arredonda_meio_centavo_para_cima() {
        // 1,005 × 1,00 = 1,005 → 1,01 (em f64, 1.005 * 100 = 100,49999… e daria 1,00)
        assert_eq!(multiplicar(1.005, Taxa(10_000)), Some(Valor(101)));
        // 2,355 kg × 10,0000 = 23,55
        assert_eq!(multiplicar(2.355, Taxa(100_000)), Some(Valor(2355)));
        // 1000 m × 0,0035 = 3,50: a taxa tem quatro casas
        assert_eq!(multiplicar(1000., Taxa(35)), Some(Valor(350)));
        for ruim in [f64::NAN, f64::INFINITY, -1., 1e13] {
            assert_eq!(multiplicar(ruim, Taxa(1)), None);
        }
        assert_eq!(multiplicar(1e12, Taxa(i64::MAX)), None, "estouro não vira número errado");
    }

    #[test]
    fn percentual_no_centavo() {
        // 20% de 123,45 = 24,69; 12,5% de 0,04 = 0,005 → 0,01
        assert_eq!(percentual(Valor(12345), 20.), Some(Valor(2469)));
        assert_eq!(percentual(Valor(4), 12.5), Some(Valor(1)));
        assert_eq!(percentual(Valor(4), f64::NAN), None);
    }

    #[test]
    fn repartir_nao_perde_centavo() {
        // 10,00 em três partes iguais: 3,33 + 3,34 + 3,33
        let p = repartir(Valor(1000), &[1, 1, 1]);
        assert_eq!(p, vec![Valor(333), Valor(334), Valor(333)]);
        for (t, w) in [(1001, vec![2, 5, 0, 7]), (-7, vec![3, 3]), (1, vec![1; 9])] {
            assert_eq!(somar(repartir(Valor(t), &w)), Some(Valor(t)));
        }
        assert_eq!(repartir(Valor(5), &[0, 0]), vec![Valor(0); 2]);
    }

    #[test]
    fn le_ponto_virgula_e_milhar() {
        for (t, v) in [("12,50", 125_000), ("12.5", 125_000), ("1.234,56", 12_345_600), ("1,234.56", 12_345_600), ("7", 70_000), (" 0,0035 ", 35), (",5", 5_000), ("1.50000", 15_000)] {
            assert_eq!(Taxa::ler(t), Ok(Taxa(v)), "{t}");
        }
        for t in ["", "-", "abc", "1.2.3", "1,00001", "1e5", "99999999999999999999"] {
            assert!(Taxa::ler(t).is_err(), "{t}");
        }
        assert_eq!(Valor::ler("-3,07"), Ok(Valor(-307)));
        assert_eq!(Valor(-307).texto(','), "-3,07");
        assert_eq!(Taxa(35).texto(','), "0,0035");
        assert_eq!(Taxa(125_000).to_string(), "12.50");
    }
}
