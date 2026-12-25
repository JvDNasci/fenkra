// SPDX-License-Identifier: LGPL-2.1-or-later
//! O modelo de custo: um JSON que a pessoa edita no painel ou num editor de texto.
//!
//! `formato` é a versão do arquivo e `revisao` a dos preços: ela sobe a cada gravação que muda algo, e
//! a revisão anterior fica ao lado (`modelo.rev3.json`). Todo relatório cita nome e revisão, então dá
//! para refazer um orçamento antigo com os preços da época.

use crate::dinheiro::Taxa;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Versão do formato do arquivo.
pub const FORMATO: u32 = 1;

fn sim() -> bool {
    true
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Moeda {
    /// o que aparece antes do valor
    pub simbolo: String,
}

impl Default for Moeda {
    fn default() -> Self {
        Moeda { simbolo: "R$".into() }
    }
}

/// Em que unidade o material é comprado.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Base {
    #[default]
    Kg,
    M2,
    M,
}

impl Base {
    pub const TODAS: [Base; 3] = [Base::Kg, Base::M2, Base::M];
    pub fn unidade(self) -> &'static str {
        match self {
            Base::Kg => "kg",
            Base::M2 => "m²",
            Base::M => "m",
        }
    }
}

/// Preço de um material. `perfil` restringe a linha a um perfil da lista de corte ("U 150"): a barra é
/// vendida por metro e cada bitola tem o seu preço. Vazio vale para qualquer forma.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct PrecoMaterial {
    pub material: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub perfil: String,
    #[serde(default)]
    pub por: Base,
    pub preco: Taxa,
    /// perda própria deste material; sem ela vale a do modelo
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perda_pct: Option<f64>,
    /// veio de fábrica e ninguém confirmou
    #[serde(default)]
    pub exemplo: bool,
}

/// O que faz o processo andar.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grandeza {
    /// metro de contorno e de furos da chapa plana
    CorteM,
    /// cada laço do corte começa com uma perfuração
    Perfuracao,
    Dobra,
    /// furo feito por comando, fora da chapa (na chapa ele já está no corte)
    Furo,
    SoldaM,
    /// barra cortada da lista de corte
    Barra,
    /// a peça inteira: acabamento, inspeção, embalagem
    Peca,
}

impl Grandeza {
    pub const TODAS: [Grandeza; 7] = [Grandeza::CorteM, Grandeza::Perfuracao, Grandeza::Dobra, Grandeza::Furo, Grandeza::SoldaM, Grandeza::Barra, Grandeza::Peca];
    pub fn rotulo(self) -> &'static str {
        match self {
            Grandeza::CorteM => "metro de corte",
            Grandeza::Perfuracao => "entrada de corte",
            Grandeza::Dobra => "dobra",
            Grandeza::Furo => "furo",
            Grandeza::SoldaM => "metro de solda",
            Grandeza::Barra => "barra cortada",
            Grandeza::Peca => "peça",
        }
    }
    /// Quando o modelo 3D tem esta grandeza, o custo só fecha com um processo para ela.
    pub fn obrigatoria(self) -> bool {
        !matches!(self, Grandeza::Perfuracao | Grandeza::Peca)
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Processo {
    pub nome: String,
    pub por: Grandeza,
    /// minutos para preparar, uma vez por lote
    #[serde(default)]
    pub preparo_min: f64,
    /// minutos por unidade da grandeza
    pub min_por_unidade: f64,
    pub hora_maquina: Taxa,
    pub hora_homem: Taxa,
    #[serde(default = "sim")]
    pub ativo: bool,
    #[serde(default)]
    pub exemplo: bool,
}

/// Preço de um item comprado pronto (parafuso, rolamento, serviço de fora), pelo PN ou pelo nome.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct PrecoCompra {
    pub item: String,
    pub preco: Taxa,
    #[serde(default)]
    pub exemplo: bool,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ModeloCusto {
    pub formato: u32,
    pub nome: String,
    #[serde(default)]
    pub revisao: u32,
    #[serde(default)]
    pub moeda: Moeda,
    /// perda de material, em % sobre a quantidade líquida
    #[serde(default)]
    pub perda_pct: f64,
    /// margem, em % sobre o custo
    #[serde(default)]
    pub margem_pct: f64,
    /// perda e margem ainda são as de fábrica
    #[serde(default)]
    pub percentuais_exemplo: bool,
    #[serde(default)]
    pub materiais: Vec<PrecoMaterial>,
    #[serde(default)]
    pub processos: Vec<Processo>,
    #[serde(default)]
    pub comprados: Vec<PrecoCompra>,
}

pub(crate) fn chave(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

impl ModeloCusto {
    /// O modelo que vem com o programa. Os números são redondos de propósito, só para a conta andar:
    /// nenhum é preço de mercado, e todos saem marcados como exemplo.
    pub fn de_exemplo() -> Self {
        let m = |material: &str| PrecoMaterial { material: material.into(), por: Base::Kg, preco: Taxa(100_000), exemplo: true, ..Default::default() };
        let p = |nome: &str, por, preparo_min, min_por_unidade| Processo { nome: nome.into(), por, preparo_min, min_por_unidade, hora_maquina: Taxa(1_000_000), hora_homem: Taxa(500_000), ativo: true, exemplo: true };
        ModeloCusto {
            formato: FORMATO,
            nome: "Exemplo".into(),
            revisao: 0,
            moeda: Moeda::default(),
            perda_pct: 10.,
            margem_pct: 20.,
            percentuais_exemplo: true,
            materiais: ["Aço 1020", "Aço 1045", "Aço inox 304", "Alumínio 6061", "Aço carbono (SAE 1010/1020)", "Aço galvanizado", "Alumínio 5052-H32"].map(m).to_vec(),
            processos: vec![
                p("Corte da chapa", Grandeza::CorteM, 10., 1.),
                p("Dobra", Grandeza::Dobra, 10., 1.),
                p("Furação", Grandeza::Furo, 10., 1.),
                p("Corte de barra", Grandeza::Barra, 10., 5.),
                p("Solda", Grandeza::SoldaM, 10., 10.),
            ],
            comprados: vec![],
        }
    }

    /// Ainda há preço ou percentual de exemplo no modelo?
    pub fn tem_exemplo(&self) -> bool {
        self.percentuais_exemplo || self.materiais.iter().any(|m| m.exemplo) || self.processos.iter().any(|p| p.exemplo) || self.comprados.iter().any(|c| c.exemplo)
    }

    /// Preço do material para este perfil: a linha do perfil vem antes da linha geral.
    pub fn material(&self, material: &str, perfil: &str) -> Option<&PrecoMaterial> {
        let (m, p) = (chave(material), chave(perfil));
        let linhas = || self.materiais.iter().filter(|x| chave(&x.material) == m);
        linhas().find(|x| !x.perfil.trim().is_empty() && chave(&x.perfil) == p).or_else(|| linhas().find(|x| x.perfil.trim().is_empty()))
    }

    /// Preço de compra pela primeira das chaves (PN, nome) que estiver no modelo.
    pub fn compra(&self, chaves: &[String]) -> Option<&PrecoCompra> {
        chaves.iter().map(|c| chave(c)).filter(|c| !c.is_empty()).find_map(|c| self.comprados.iter().find(|x| chave(&x.item) == c))
    }

    /// Números que não dão conta: negativo, não finito, ou perda que não faz sentido.
    pub fn conferir(&self) -> Result<(), String> {
        let pct = |v: f64, max: f64, o_que: &str| if v.is_finite() && (0.0..=max).contains(&v) { Ok(()) } else { Err(format!("{o_que}: {v}% está fora da faixa de 0 a {max}%")) };
        pct(self.perda_pct, 1000., "perda")?;
        pct(self.margem_pct, 10_000., "margem")?;
        for m in &self.materiais {
            if let Some(p) = m.perda_pct {
                pct(p, 1000., &m.material)?;
            }
            if m.preco.0 < 0 {
                return Err(format!("{}: preço negativo", m.material));
            }
        }
        for p in &self.processos {
            if [p.preparo_min, p.min_por_unidade].iter().any(|t| !t.is_finite() || *t < 0. || *t > 1e6) {
                return Err(format!("{}: tempo fora da faixa", p.nome));
            }
            if p.hora_maquina.0 < 0 || p.hora_homem.0 < 0 {
                return Err(format!("{}: preço negativo", p.nome));
            }
        }
        match self.comprados.iter().find(|c| c.preco.0 < 0) {
            Some(c) => Err(format!("{}: preço negativo", c.item)),
            None => Ok(()),
        }
    }

    pub fn de_json(t: &str) -> Result<Self, String> {
        let v: serde_json::Value = serde_json::from_str(t).map_err(|e| format!("o arquivo não é um JSON válido: {e}"))?;
        match v["formato"].as_u64() {
            Some(f) if f > u64::from(FORMATO) => return Err(format!("o modelo de custo é do formato {f}, mais novo que este programa (formato {FORMATO})")),
            Some(_) => {}
            None => return Err("o arquivo não é um modelo de custo: falta o campo 'formato'".into()),
        }
        let m: ModeloCusto = serde_json::from_value(v).map_err(|e| format!("modelo de custo: {e}"))?;
        m.conferir()?;
        Ok(m)
    }

    pub fn para_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn abrir(p: &Path) -> Result<Self, String> {
        Self::de_json(&std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?)
    }

    /// Onde fica guardada uma revisão antiga do modelo em `p`.
    pub fn caminho_da_revisao(p: &Path, revisao: u32) -> PathBuf {
        p.with_extension(format!("rev{revisao}.json"))
    }

    /// Grava em `p`. Se o conteúdo mudou, a revisão sobe e a anterior fica ao lado. A gravação passa por
    /// um arquivo temporário: uma queda no meio não deixa o modelo pela metade.
    pub fn gravar(&mut self, p: &Path) -> Result<(), String> {
        self.conferir()?;
        let erro = |e: std::io::Error| format!("{}: {e}", p.display());
        if p.exists() {
            // arquivo que não abre não é sobrescrito: pode ser um preço digitado à mão com um erro
            let antes = Self::abrir(p)?;
            if (ModeloCusto { revisao: antes.revisao, ..self.clone() }) == antes {
                self.revisao = antes.revisao;
                return Ok(());
            }
            std::fs::copy(p, Self::caminho_da_revisao(p, antes.revisao)).map_err(erro)?;
            self.revisao = antes.revisao.max(self.revisao) + 1;
        } else {
            if let Some(d) = p.parent() {
                std::fs::create_dir_all(d).map_err(erro)?;
            }
            self.revisao += 1;
        }
        let tmp = p.with_extension("json.tmp");
        std::fs::write(&tmp, self.para_json()).map_err(erro)?;
        std::fs::rename(&tmp, p).map_err(erro)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modelo_de_fabrica_e_todo_exemplo_e_vai_e_volta() {
        let m = ModeloCusto::de_exemplo();
        assert!(m.materiais.iter().all(|x| x.exemplo) && m.processos.iter().all(|x| x.exemplo) && m.percentuais_exemplo);
        assert_eq!(m.moeda.simbolo, "R$");
        let t = m.para_json();
        assert!(t.contains("\"preco\": \"10.00\""), "o preço vai como texto decimal: {t}");
        assert_eq!(ModeloCusto::de_json(&t).unwrap(), m);
    }

    #[test]
    fn le_o_que_a_pessoa_escreve_a_mao() {
        let m = ModeloCusto::de_json(r#"{"formato":1,"nome":"Oficina","materiais":[{"material":"Aço 1020","por":"m2","preco":7.35}],
            "processos":[{"nome":"Dobra","por":"dobra","min_por_unidade":0.5,"hora_maquina":"80,00","hora_homem":45}]}"#).unwrap();
        assert_eq!(m.materiais[0].preco, Taxa(73_500));
        assert_eq!(m.materiais[0].por, Base::M2);
        assert_eq!(m.processos[0].hora_maquina, Taxa(800_000));
        assert!(m.processos[0].ativo && !m.tem_exemplo());
        assert_eq!(m.moeda.simbolo, "R$", "sem moeda, vale o padrão");
    }

    #[test]
    fn recusa_formato_novo_numero_ruim_e_outro_json() {
        let e = |t: &str| ModeloCusto::de_json(t).unwrap_err();
        assert!(e(r#"{"formato":9,"nome":"x"}"#).contains("mais novo"));
        assert!(e(r#"{"nome":"x"}"#).contains("falta o campo"));
        assert!(e("nada").contains("JSON"));
        assert!(e(r#"{"formato":1,"nome":"x","materiais":[{"material":"Aço","preco":"-2"}]}"#).contains("negativo"));
        assert!(e(r#"{"formato":1,"nome":"x","perda_pct":-1}"#).contains("perda"));
    }

    #[test]
    fn preco_do_perfil_vem_antes_do_geral() {
        let l = |perfil: &str, p| PrecoMaterial { material: "Aço  1020".into(), perfil: perfil.into(), preco: Taxa(p), ..Default::default() };
        let m = ModeloCusto { materiais: vec![l("", 1), l("U 150", 2)], ..ModeloCusto::de_exemplo() };
        assert_eq!(m.material("aço 1020", "u 150").unwrap().preco, Taxa(2));
        assert_eq!(m.material("Aço 1020", "L 50").unwrap().preco, Taxa(1));
        assert!(m.material("Latão", "").is_none());
    }

    #[test]
    fn gravar_sobe_a_revisao_e_guarda_a_anterior() {
        let d = std::env::temp_dir().join(format!("fenkra_custos_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join("modelo.json");
        let mut m = ModeloCusto::de_exemplo();
        m.gravar(&p).unwrap();
        assert_eq!(m.revisao, 1);
        m.gravar(&p).unwrap();
        assert_eq!(m.revisao, 1, "gravar sem mudar não cria revisão");
        m.materiais[0].preco = Taxa(75_000);
        m.gravar(&p).unwrap();
        assert_eq!(m.revisao, 2);
        assert_eq!(ModeloCusto::abrir(&p).unwrap(), m);
        assert_eq!(ModeloCusto::abrir(&ModeloCusto::caminho_da_revisao(&p, 1)).unwrap().materiais[0].preco, Taxa(100_000));
        std::fs::write(&p, "{quebrado").unwrap();
        assert!(m.gravar(&p).is_err(), "arquivo que não abre não é sobrescrito");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "{quebrado");
        let _ = std::fs::remove_dir_all(&d);
    }
}
