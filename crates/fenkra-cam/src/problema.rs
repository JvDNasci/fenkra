// SPDX-License-Identifier: LGPL-2.1-or-later
//! O que o cálculo e a verificação têm a dizer. Problema grave bloqueia a exportação.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Codigo {
    /// falta escolher a geometria, ou ela não serve para a operação
    Alvo,
    /// medida da ferramenta, da máquina ou do corte que não faz sentido
    Dados,
    NaoCabe,
    SemEntrada,
    MaisFundoQueOCorte,
    RapidoNoMaterial,
    PosicaoDesconhecida,
    ForaDoCurso,
    CaboNoMaterial,
    InvadeAPeca,
    CorteDesligado,
    Programa,
    Desatualizada,
    /// avisos
    SobraMaterial,
    AbaixoDoBloco,
    PecaSolta,
    Ajuste,
}

/// `texto` é um modelo fixo, que a interface traduz; `{0}`, `{1}`… recebem `args`.
#[derive(Clone, Debug, PartialEq)]
pub struct Problema {
    pub grave: bool,
    pub codigo: Codigo,
    pub op: Option<u32>,
    /// linha do G-code (a partir de 1)
    pub linha: Option<u32>,
    pub texto: &'static str,
    pub args: Vec<String>,
}

impl Problema {
    pub fn grave(codigo: Codigo, op: Option<u32>, texto: &'static str, args: &[f64]) -> Self {
        Problema { grave: true, codigo, op, linha: None, texto, args: args.iter().map(|v| curto(*v)).collect() }
    }
    pub fn aviso(codigo: Codigo, op: Option<u32>, texto: &'static str, args: &[f64]) -> Self {
        Problema { grave: false, ..Self::grave(codigo, op, texto, args) }
    }
    pub fn na_linha(mut self, l: u32) -> Self {
        self.linha = Some(l);
        self
    }
    pub fn com(mut self, t: impl Into<String>) -> Self {
        self.args.push(t.into());
        self
    }
    /// Texto pronto, com o modelo passado por `tr`.
    pub fn mensagem(&self, tr: impl Fn(&'static str) -> &'static str) -> String {
        let mut s = tr(self.texto).to_string();
        for (i, a) in self.args.iter().enumerate() {
            s = s.replace(&format!("{{{i}}}"), a);
        }
        s
    }
}

/// Número com até duas casas, sem zeros à direita.
pub fn curto(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}
