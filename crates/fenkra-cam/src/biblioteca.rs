// SPDX-License-Identifier: LGPL-2.1-or-later
//! Biblioteca de fabricação em JSON (começo do B171): ferramentas, máquinas, materiais e
//! pós-processadores. A de fábrica vai no programa; a do usuário é um arquivo ao lado, com o mesmo
//! formato, que a substitui por inteiro.

use fenkra_core::cam::{Corte, Ferramenta, Maquina, Pos, TipoFerramenta};
use serde::{Deserialize, Serialize};

/// Versão do formato que este programa entende.
pub const ESQUEMA: u32 = 1;
const FABRICA: &str = include_str!("../dados/biblioteca.json");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub nome: String,
    /// velocidade de corte (m/min)
    pub vc: f64,
    /// avanço por dente, em fração do diâmetro
    pub avanco_por_dente: f64,
    /// passe em Z, em fração do diâmetro
    pub passe_z: f64,
    /// broca: avanço por volta, em fração do diâmetro
    pub avanco_por_volta: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Biblioteca {
    pub esquema: u32,
    pub versao: String,
    #[serde(default)]
    pub nota: String,
    #[serde(default)]
    pub materiais: Vec<Material>,
    #[serde(default)]
    pub ferramentas: Vec<Ferramenta>,
    #[serde(default)]
    pub maquinas: Vec<Maquina>,
    #[serde(default)]
    pub pos: Vec<Pos>,
}

impl Default for Biblioteca {
    fn default() -> Self {
        Self::ler(FABRICA).expect("a biblioteca de fábrica é conferida em teste")
    }
}

impl Biblioteca {
    pub fn ler(t: &str) -> Result<Self, String> {
        let b: Biblioteca = serde_json::from_str(t).map_err(|e| format!("biblioteca de usinagem: {e}"))?;
        if b.esquema > ESQUEMA {
            return Err(format!("biblioteca de usinagem no formato {}, mais novo que o {ESQUEMA} deste programa", b.esquema));
        }
        for f in &b.ferramentas {
            validar(f).map_err(|e| format!("ferramenta '{}': {e}", f.nome))?;
        }
        Ok(b)
    }
    pub fn para_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
    /// A do usuário, se houver e for válida; senão a de fábrica e o motivo.
    pub fn carregar(arquivo: &std::path::Path) -> (Self, Option<String>) {
        match std::fs::read_to_string(arquivo) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Self::default(), None),
            Err(e) => (Self::default(), Some(format!("{}: {e}", arquivo.display()))),
            Ok(t) => match Self::ler(&t) {
                Ok(b) => (b, None),
                Err(e) => (Self::default(), Some(format!("{}: {e}", arquivo.display()))),
            },
        }
    }
}

/// Medidas que não podem faltar numa ferramenta.
pub fn validar(f: &Ferramenta) -> Result<(), &'static str> {
    let pos = |v: f64| v.is_finite() && v > 0.;
    if !pos(f.diametro) {
        return Err("o diâmetro precisa ser maior que zero");
    }
    if !pos(f.corte.avanco) || !pos(f.corte.avanco_z) {
        return Err("os avanços precisam ser maiores que zero");
    }
    if f.tipo != TipoFerramenta::Feixe {
        if !pos(f.corte_util) || !pos(f.balanco) || f.balanco < f.corte_util {
            return Err("o balanço precisa ser maior ou igual ao comprimento de corte");
        }
        if !pos(f.cabo_diametro) || !pos(f.suporte_diametro) {
            return Err("faltam os diâmetros do cabo e do porta-ferramenta");
        }
    }
    if f.tipo == TipoFerramenta::Broca && !(30. ..=180.).contains(&f.angulo_ponta) {
        return Err("o ângulo da ponta vai de 30 a 180 graus");
    }
    Ok(())
}

/// Condições de partida: n = 1000·Vc / (π·D), limitada à máquina; F = n · dentes · avanço por dente
/// (na broca, n · avanço por volta).
pub fn sugerir(m: &Material, f: &Ferramenta, maq: &Maquina) -> Corte {
    if f.tipo == TipoFerramenta::Feixe {
        return f.corte;
    }
    let broca = f.tipo == TipoFerramenta::Broca;
    let vc = if broca { 0.5 * m.vc } else { m.vc };
    let rpm = (1000. * vc / (std::f64::consts::PI * f.diametro)).clamp(maq.rpm_min, maq.rpm_max.max(maq.rpm_min)).round();
    let (avanco, avanco_z) = if broca {
        let a = rpm * m.avanco_por_volta * f.diametro;
        (a, a)
    } else {
        let a = rpm * f.dentes.max(1) as f64 * m.avanco_por_dente * f.diametro;
        (a, 0.25 * a)
    };
    Corte { rpm, avanco: avanco.min(maq.avanco_max[0]).round().max(1.), avanco_z: avanco_z.min(maq.avanco_max[1]).round().max(1.), passe_z: (m.passe_z * f.diametro * 100.).round() / 100., passo_lateral: f.corte.passo_lateral }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fabrica_valida_e_vai_e_volta() {
        let b = Biblioteca::default();
        assert!(b.ferramentas.len() >= 5 && b.maquinas.len() >= 3 && b.pos.len() >= 2);
        assert_eq!(Biblioteca::ler(&b.para_json()).unwrap(), b);
        assert!(!b.versao.is_empty());
    }

    #[test]
    fn formato_mais_novo_e_ferramenta_ruim_sao_recusados() {
        assert!(Biblioteca::ler(r#"{"esquema":9,"versao":"x"}"#).is_err());
        assert!(Biblioteca::ler(r#"{"esquema":1,"versao":"x","ferramentas":[{"diametro":0}]}"#).is_err());
    }

    #[test]
    fn sugestao_pela_conta() {
        // alumínio, fresa 6, 2 dentes: n = 1000·120/(π·6) = 6366; F = 6366·2·0,005·6 = 382; passe 1,2
        let b = Biblioteca::default();
        let m = b.materiais.iter().find(|m| m.nome == "Alumínio").unwrap();
        let c = sugerir(m, &b.ferramentas[0], &b.maquinas[1]);
        assert_eq!((c.rpm, c.avanco, c.passe_z), (6366., 382., 1.2));
        // a máquina que só chega a 5000 rpm limita a rotação e o avanço cai junto: 5000·0,06 = 300
        let lenta = Maquina { rpm_max: 5000., ..b.maquinas[1].clone() };
        let c = sugerir(m, &b.ferramentas[0], &lenta);
        assert_eq!((c.rpm, c.avanco), (5000., 300.));
    }
}
