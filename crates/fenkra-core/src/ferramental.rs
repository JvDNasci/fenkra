// SPDX-License-Identifier: LGPL-2.1-or-later
//! B171: biblioteca de máquinas e ferramentas da fabricação (ADR 0143). Dobradeira, punção, matriz,
//! tocha, soquete e chave ficam num arquivo JSON da pessoa, com o mesmo formato da de fábrica. A
//! sequência de dobra e o acesso da tocha (B167) e o acesso ao parafuso (B168) leem daqui.
//!
//! As ferramentas de usinagem continuam em `fenkra_cam::biblioteca`, com o arquivo delas.
//!
//! - `esquema` é a versão do formato: arquivo mais novo que o programa é recusado, sem perder nada.
//! - `revisao` sobe a cada gravação, e a anterior fica em `historico/`.
//! - Item de fábrica vem com `sugestao: true`; a interface mostra isso até a pessoa conferir a medida.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Versão do formato que este programa entende.
pub const ESQUEMA: u32 = 1;
const FABRICA: &str = include_str!("../ferramental.json");

/// Dobradeira. As medidas valem com o punção embaixo, na posição de dobrar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dobradeira {
    pub nome: String,
    /// comprimento útil de dobra
    pub comprimento: f64,
    /// altura livre acima dos ombros da matriz; 0 = não conferir
    #[serde(default)]
    pub altura_livre: f64,
    /// avental: a viga que segura o punção
    pub avental_espessura: f64,
    pub avental_altura: f64,
    /// mesa: a viga que segura a matriz
    pub mesa_largura: f64,
    pub mesa_altura: f64,
    #[serde(default)]
    pub sugestao: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Puncao {
    pub nome: String,
    /// ângulo da ponta (graus)
    pub angulo: f64,
    pub raio_ponta: f64,
    pub altura: f64,
    pub largura_corpo: f64,
    #[serde(default)]
    pub sugestao: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Matriz {
    pub nome: String,
    pub abertura_v: f64,
    pub angulo_v: f64,
    pub altura: f64,
    /// largura do ombro além da borda do V, de cada lado
    pub ombro: f64,
    #[serde(default)]
    pub sugestao: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tocha {
    pub nome: String,
    #[serde(default)]
    pub processo: String,
    pub raio_bocal: f64,
    /// distância do ponto de solda à ponta do bocal
    pub afastamento: f64,
    /// comprimento que precisa caber, medido do ponto de solda
    pub comprimento: f64,
    /// ângulos aceitos em torno da bissetriz (± graus)
    pub faixa_trabalho: f64,
    pub faixa_deslocamento: f64,
    #[serde(default)]
    pub sugestao: bool,
}

/// Soquete ou ponta sextavada, com a extensão que vai em cima.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Soquete {
    pub nome: String,
    /// medida entre faces do sextavado
    pub abertura: f64,
    /// entra no sextavado interno da cabeça, em vez de abraçar a cabeça
    #[serde(default)]
    pub interno: bool,
    pub diametro: f64,
    pub comprimento: f64,
    pub extensao_diametro: f64,
    pub extensao_comprimento: f64,
    #[serde(default)]
    pub sugestao: bool,
}

/// Chave fixa ou estrela: a cabeça em volta do parafuso e o cabo que precisa girar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chave {
    pub nome: String,
    pub abertura: f64,
    pub cabeca_diametro: f64,
    pub espessura: f64,
    pub cabo_largura: f64,
    /// do centro do parafuso à ponta do cabo
    pub comprimento: f64,
    /// giro que o cabo precisa ter livre para trabalhar (graus)
    pub giro_minimo: f64,
    #[serde(default)]
    pub sugestao: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ferramental {
    pub esquema: u32,
    pub versao: String,
    #[serde(default)]
    pub revisao: u32,
    #[serde(default)]
    pub nota: String,
    #[serde(default)]
    pub dobradeiras: Vec<Dobradeira>,
    #[serde(default)]
    pub puncoes: Vec<Puncao>,
    #[serde(default)]
    pub matrizes: Vec<Matriz>,
    #[serde(default)]
    pub tochas: Vec<Tocha>,
    #[serde(default)]
    pub soquetes: Vec<Soquete>,
    #[serde(default)]
    pub chaves: Vec<Chave>,
}

impl Default for Ferramental {
    fn default() -> Self {
        Self::ler(FABRICA).expect("a biblioteca de fábrica é conferida em teste")
    }
}

/// Um campo numérico de um item: nome na tela, unidade, faixa aceita e o valor.
pub struct Medida<'a> {
    pub nome: &'static str,
    pub unidade: &'static str,
    pub min: f64,
    pub max: f64,
    pub valor: &'a mut f64,
}

fn mm<'a>(nome: &'static str, min: f64, max: f64, valor: &'a mut f64) -> Medida<'a> {
    Medida { nome, unidade: "mm", min, max, valor }
}

fn graus<'a>(nome: &'static str, min: f64, max: f64, valor: &'a mut f64) -> Medida<'a> {
    Medida { nome, unidade: "°", min, max, valor }
}

/// O que todo item da biblioteca tem: nome, a marca de sugestão e as medidas com as faixas.
pub trait Item {
    fn nome(&self) -> &str;
    fn nome_mut(&mut self) -> &mut String;
    fn sugestao(&self) -> bool;
    fn conferido(&mut self);
    fn medidas(&mut self) -> Vec<Medida<'_>>;

    /// Nome vazio, medida que não é número ou fora da faixa.
    fn validar(&self) -> Result<(), String>
    where
        Self: Clone,
    {
        if self.nome().trim().is_empty() {
            return Err("item sem nome: escreva um nome".into());
        }
        let mut c = self.clone();
        for m in c.medidas() {
            if !m.valor.is_finite() || *m.valor < m.min || *m.valor > m.max {
                return Err(format!("'{}': {} vai de {} a {} {}, e está {}", self.nome(), m.nome, m.min, m.max, m.unidade, m.valor));
            }
        }
        Ok(())
    }
}

macro_rules! item {
    ($t:ty, |$s:ident| $m:expr) => {
        impl Item for $t {
            fn nome(&self) -> &str {
                &self.nome
            }
            fn nome_mut(&mut self) -> &mut String {
                &mut self.nome
            }
            fn sugestao(&self) -> bool {
                self.sugestao
            }
            fn conferido(&mut self) {
                self.sugestao = false;
            }
            fn medidas(&mut self) -> Vec<Medida<'_>> {
                let $s = self;
                $m
            }
        }
    };
}

item!(Dobradeira, |s| vec![
    mm("Comprimento de dobra", 10., 20000., &mut s.comprimento),
    mm("Altura livre", 0., 5000., &mut s.altura_livre),
    mm("Espessura do avental", 1., 2000., &mut s.avental_espessura),
    mm("Altura do avental", 1., 5000., &mut s.avental_altura),
    mm("Largura da mesa", 1., 2000., &mut s.mesa_largura),
    mm("Altura da mesa", 1., 5000., &mut s.mesa_altura),
]);
item!(Puncao, |s| vec![
    graus("Ângulo", 5., 175., &mut s.angulo),
    mm("Raio da ponta", 0., 200., &mut s.raio_ponta),
    mm("Altura", 1., 1000., &mut s.altura),
    mm("Largura do corpo", 1., 500., &mut s.largura_corpo),
]);
item!(Matriz, |s| vec![
    mm("Abertura do V", 1., 1000., &mut s.abertura_v),
    graus("Ângulo do V", 5., 175., &mut s.angulo_v),
    mm("Altura", 1., 1000., &mut s.altura),
    mm("Ombro", 0., 500., &mut s.ombro),
]);
item!(Tocha, |s| vec![
    mm("Raio do bocal", 2., 40., &mut s.raio_bocal),
    mm("Afastamento", 0., 60., &mut s.afastamento),
    mm("Comprimento livre", 30., 1000., &mut s.comprimento),
    graus("Ângulo de trabalho", 0., 80., &mut s.faixa_trabalho),
    graus("Ângulo de deslocamento", 0., 80., &mut s.faixa_deslocamento),
]);
item!(Soquete, |s| vec![
    mm("Entre faces", 1., 200., &mut s.abertura),
    mm("Diâmetro externo", 1., 500., &mut s.diametro),
    mm("Comprimento", 1., 1000., &mut s.comprimento),
    mm("Diâmetro da extensão", 1., 500., &mut s.extensao_diametro),
    mm("Comprimento da extensão", 0., 2000., &mut s.extensao_comprimento),
]);
item!(Chave, |s| vec![
    mm("Entre faces", 1., 200., &mut s.abertura),
    mm("Diâmetro da cabeça", 2., 500., &mut s.cabeca_diametro),
    mm("Espessura", 0.5, 200., &mut s.espessura),
    mm("Largura do cabo", 1., 200., &mut s.cabo_largura),
    mm("Comprimento", 5., 3000., &mut s.comprimento),
    graus("Giro mínimo", 1., 360., &mut s.giro_minimo),
]);

fn conferir_lista<T: Item + Clone>(tipo: &str, v: &[T]) -> Result<(), String> {
    for (i, x) in v.iter().enumerate() {
        x.validar().map_err(|e| format!("{tipo}: {e}"))?;
        // as outras telas acham o item pelo nome
        if v[..i].iter().any(|y| y.nome() == x.nome()) {
            return Err(format!("{tipo}: há dois itens com o nome '{}'; mude um deles", x.nome()));
        }
    }
    Ok(())
}

impl Ferramental {
    pub fn ler(t: &str) -> Result<Self, String> {
        // o número do formato vem antes: um arquivo mais novo pode ter campos que aqui dariam outro erro
        #[derive(Deserialize)]
        struct SoEsquema {
            esquema: u32,
        }
        let e: SoEsquema = serde_json::from_str(t).map_err(|e| format!("biblioteca de ferramentas: {e}"))?;
        if e.esquema > ESQUEMA {
            return Err(format!("biblioteca de ferramentas no formato {}, mais novo que o {ESQUEMA} deste programa: atualize o programa", e.esquema));
        }
        let b: Ferramental = serde_json::from_str(t).map_err(|e| format!("biblioteca de ferramentas: {e}"))?;
        b.validar()?;
        Ok(b)
    }

    pub fn validar(&self) -> Result<(), String> {
        conferir_lista("Dobradeira", &self.dobradeiras)?;
        conferir_lista("Punção", &self.puncoes)?;
        conferir_lista("Matriz", &self.matrizes)?;
        conferir_lista("Tocha", &self.tochas)?;
        conferir_lista("Soquete", &self.soquetes)?;
        conferir_lista("Chave", &self.chaves)
    }

    pub fn para_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// A da pessoa, se houver e for válida; senão a de fábrica e o motivo.
    pub fn carregar(arquivo: &Path) -> (Self, Option<String>) {
        match std::fs::read_to_string(arquivo) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Self::default(), None),
            Err(e) => (Self::default(), Some(format!("{}: {e}", arquivo.display()))),
            Ok(t) => match Self::ler(&t) {
                Ok(b) => (b, None),
                Err(e) => (Self::default(), Some(format!("{}: {e}", arquivo.display()))),
            },
        }
    }

    /// Grava com a revisão seguinte à que está no disco. O arquivo de antes vai para `historico/`,
    /// inclusive quando não abria: nada da pessoa se perde.
    pub fn gravar(&mut self, arquivo: &Path) -> Result<Option<PathBuf>, String> {
        self.validar()?;
        let erro = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
        let pasta = arquivo.parent().ok_or("caminho da biblioteca sem pasta")?;
        std::fs::create_dir_all(pasta).map_err(|e| erro(pasta, e))?;
        let mut guardada = None;
        if arquivo.exists() {
            let antes = std::fs::read_to_string(arquivo).ok().and_then(|t| Self::ler(&t).ok()).map_or(self.revisao, |b| b.revisao);
            let hist = pasta.join("historico");
            std::fs::create_dir_all(&hist).map_err(|e| erro(&hist, e))?;
            let copia = (0..).map(|n: u32| hist.join(if n == 0 { format!("ferramental_r{antes}.json") } else { format!("ferramental_r{antes}_{n}.json") })).find(|p| !p.exists()).ok_or("histórico cheio")?;
            std::fs::copy(arquivo, &copia).map_err(|e| erro(&copia, e))?;
            self.revisao = self.revisao.max(antes);
            guardada = Some(copia);
        }
        let nova = Ferramental { esquema: ESQUEMA, revisao: self.revisao + 1, ..self.clone() };
        // grava ao lado e troca: queda de energia no meio não deixa a biblioteca pela metade
        let meio = arquivo.with_extension("json.novo");
        std::fs::write(&meio, nova.para_json()).map_err(|e| erro(&meio, e))?;
        std::fs::rename(&meio, arquivo).map_err(|e| erro(arquivo, e))?;
        *self = nova;
        Ok(guardada)
    }
}

/// Nome livre a partir de `base`: "X", "X 2", "X 3"…
pub fn nome_livre<T: Item>(v: &[T], base: &str) -> String {
    let usado = |n: &str| v.iter().any(|x| x.nome() == n);
    if !usado(base) {
        return base.to_string();
    }
    (2..).map(|k| format!("{base} {k}")).find(|n| !usado(n)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fabrica_valida_marcada_como_sugestao_e_vai_e_volta() {
        let b = Ferramental::default();
        assert!(b.dobradeiras.len() >= 2 && b.puncoes.len() >= 2 && b.matrizes.len() >= 2 && b.tochas.len() >= 2 && b.soquetes.len() >= 4 && b.chaves.len() >= 2);
        assert!(b.dobradeiras.iter().all(|x| x.sugestao) && b.puncoes.iter().all(|x| x.sugestao) && b.matrizes.iter().all(|x| x.sugestao));
        assert!(b.tochas.iter().all(|x| x.sugestao) && b.soquetes.iter().all(|x| x.sugestao) && b.chaves.iter().all(|x| x.sugestao));
        assert_eq!(Ferramental::ler(&b.para_json()).unwrap(), b);
    }

    #[test]
    fn formato_mais_novo_medida_ruim_e_nome_repetido_sao_recusados_com_o_motivo() {
        // campo desconhecido num formato novo: o motivo dito é o formato, não o campo
        assert!(Ferramental::ler(r#"{"esquema":9,"versao":"x","puncoes":3}"#).unwrap_err().contains("mais novo"));
        let mut b = Ferramental::default();
        b.puncoes[0].altura = 0.;
        let e = b.validar().unwrap_err();
        assert!(e.contains(&b.puncoes[0].nome) && e.contains("Altura"), "{e}");
        let mut b = Ferramental::default();
        b.chaves[1].nome = b.chaves[0].nome.clone();
        assert!(b.validar().unwrap_err().contains("dois itens"));
        let mut b = Ferramental::default();
        b.tochas[0].raio_bocal = f64::NAN;
        assert!(b.validar().is_err());
    }

    #[test]
    fn lista_que_falta_no_arquivo_abre_vazia() {
        let b = Ferramental::ler(r#"{"esquema":1,"versao":"minha"}"#).unwrap();
        assert!(b.puncoes.is_empty() && b.revisao == 0);
    }

    #[test]
    fn gravar_sobe_a_revisao_e_guarda_a_anterior() {
        let dir = std::env::temp_dir().join(format!("fenkra_ferramental_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let arq = dir.join("ferramental.json");
        assert_eq!(Ferramental::carregar(&arq), (Ferramental::default(), None), "sem arquivo vale a de fábrica, sem aviso");
        let mut b = Ferramental::default();
        assert_eq!(b.gravar(&arq).unwrap(), None);
        assert_eq!(b.revisao, 1);
        b.puncoes[0].altura = 77.;
        let copia = b.gravar(&arq).unwrap().expect("a revisão 1 foi guardada");
        assert_eq!(b.revisao, 2);
        let (lida, erro) = Ferramental::carregar(&arq);
        assert!(erro.is_none());
        assert_eq!((lida.revisao, lida.puncoes[0].altura), (2, 77.));
        assert_ne!(Ferramental::carregar(&copia).0.puncoes[0].altura, 77.);
        // arquivo estragado: abre a de fábrica, diz o motivo e não some ao gravar por cima
        std::fs::write(&arq, "{").unwrap();
        assert!(Ferramental::carregar(&arq).1.is_some());
        let copia = Ferramental::default().gravar(&arq).unwrap().unwrap();
        assert_eq!(std::fs::read_to_string(copia).unwrap(), "{");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nome_livre_nao_repete() {
        let b = Ferramental::default();
        let n = b.chaves[0].nome.clone();
        assert_eq!(nome_livre(&b.chaves, &n), format!("{n} 2"));
        assert_eq!(nome_livre(&b.chaves, "Outra"), "Outra");
    }
}
