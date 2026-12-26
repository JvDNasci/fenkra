// SPDX-License-Identifier: LGPL-2.1-or-later
//! Parafusos, chumbadores e placa de base com os esforços do pórtico (B631).
//!
//! Para cada ligação, o esforço que o pórtico dá na ponta da barra entra no lugar do que se digitava,
//! e o plano da ligação faz a conta de sempre (`st_lig_plano` e `st_ligacoes`). Arrancamento do
//! concreto e ancoragem dependem do produto e da fundação: não são calculados; saem os esforços por
//! chumbador para o engenheiro. Pré-dimensionamento. Unidades: N, mm.

use crate::geo3d::{self, V3};
use crate::st_portico::{Portico, Resultado};
use crate::st_verifica_solda::{analisar_caso, esforco_na_ponta, Estado, AVISO};
use fenkra_core::{Document, FeatureKind, Fixacao, Id, Ligacao, SectionKind, TipoLigacao};
use serde_json::{json, Value};

/// O que nunca é conferido aqui.
pub const NAO_CALCULADO_NA_BASE: &str = "arrancamento do concreto, ancoragem e aderência do chumbador não calculados (dependem do produto e da fundação); concreto suposto C25 e aço da chapa e do chumbador 250/400 MPa";

#[derive(Clone, Debug, PartialEq)]
pub struct LigacaoVerificada {
    pub feature: Id,
    pub nome: String,
    pub estado: Estado,
    pub aproveitamento: Option<f64>,
    /// na ponta da barra ligada: normal (tração positiva), cortante e momento
    pub n: f64,
    pub v: f64,
    pub m: f64,
    /// tração e cortante no chumbador mais carregado
    pub por_chumbador: Option<(f64, f64)>,
    pub contas: Vec<String>,
    pub avisos: Vec<String>,
}

impl LigacaoVerificada {
    pub fn json(&self) -> Value {
        json!({
            "nome": self.nome,
            "estado": match &self.estado { Estado::Verificada => "verificada", Estado::Reprovada => "reprovada", Estado::NaoVerificada(_) => "nao_verificada" },
            "motivo": match &self.estado { Estado::NaoVerificada(m) => Some(m), _ => None },
            "aproveitamento": self.aproveitamento,
            "esforcos": { "n": self.n, "v": self.v, "m": self.m },
            "por_chumbador": self.por_chumbador.map(|(t, c)| json!({ "tracao": t, "cortante": c })),
            "contas": self.contas, "avisos": self.avisos,
        })
    }
}

/// Separa a força e o momento que o resto da estrutura faz na ponta, `fora` sendo o eixo da barra
/// apontado para fora dela: (tração, cortante, flexão).
pub fn decompor(f: V3, m: V3, fora: V3) -> (f64, f64, f64) {
    let n = geo3d::dot(f, fora);
    let t = geo3d::dot(m, fora);
    (n, geo3d::norm(geo3d::sub(f, geo3d::mul(fora, n))), geo3d::norm(geo3d::sub(m, geo3d::mul(fora, t))))
}

/// Confere as placas de base e as ligações parafusadas da peça. Vazio quando não há nenhuma.
pub fn verificar_ligacoes(doc: &Document) -> Vec<LigacaoVerificada> {
    verificar_com(doc, analisar_caso(doc).as_ref())
}

/// Como `verificar_ligacoes`, com o pórtico já analisado por quem chama.
pub fn verificar_ligacoes_caso(doc: &Document, p: &Portico, origem: &[(Id, usize)], r: &Resultado) -> Vec<LigacaoVerificada> {
    let caso = (p.clone(), origem.to_vec(), r.clone());
    verificar_com(doc, Ok(&caso))
}

fn verificar_com(doc: &Document, analise: Result<&(Portico, Vec<(Id, usize)>, Resultado), &String>) -> Vec<LigacaoVerificada> {
    let lista: Vec<(Id, &Ligacao)> = doc
        .active_features()
        .filter_map(|(_, f)| match &f.kind {
            FeatureKind::StructLigacao(l) if l.tipo == TipoLigacao::PlacaDeBase || (l.fixacao == Fixacao::Parafusado && l.tipo != TipoLigacao::Dobradica) => Some((f.id, l)),
            _ => None,
        })
        .collect();
    if lista.is_empty() {
        return vec![];
    }
    lista
        .into_iter()
        .map(|(id, l)| {
            let mut s = LigacaoVerificada { feature: id, nome: doc.name_of(id), estado: Estado::Verificada, aproveitamento: None, n: 0., v: 0., m: 0., por_chumbador: None, contas: vec![], avisos: vec![] };
            let base = l.tipo == TipoLigacao::PlacaDeBase;
            let feito = (|| -> Result<(), String> {
                let (p, origem, r) = analise.map_err(|e| e.clone())?;
                let ks: Vec<usize> = (0..origem.len()).filter(|k| origem[*k] == (l.a.membro, l.a.trecho as usize)).collect();
                let (Some(primeiro), Some(ultimo)) = (ks.first(), ks.last()) else { return Err("a barra da ligação não entra no pórtico ou não tem caminho até um apoio".into()) };
                let no = if l.a.fim { p.barras[*ultimo].j } else { p.barras[*primeiro].i };
                let apoiado = p.nos[no].apoio.iter().any(|x| *x);
                if base && !apoiado {
                    return Err("não há apoio do pórtico nesta base".into());
                }
                let (f, m) = esforco_na_ponta(p, r, &ks, l.a.fim, p.nos[no].p);
                let eixos = r.barras[if l.a.fim { *ultimo } else { *primeiro }].eixos;
                let eixo = eixos[0];
                (s.n, s.v, s.m) = decompor(f, m, geo3d::mul(eixo, if l.a.fim { 1. } else { -1. }));
                if geo3d::norm(f) < 1e-6 && geo3d::norm(m) < 1e-6 {
                    return Err("o pórtico não dá esforço nesta ponta: confira as cargas".into());
                }
                // a conta do plano é num plano só: momento no eixo de maior inércia da barra
                let (torcao, fraco, forte) = (geo3d::dot(m, eixos[0]).abs(), geo3d::dot(m, eixos[1]).abs(), geo3d::dot(m, eixos[2]).abs());
                let relevante = |x: f64| x > 1e4 && x > 0.05 * geo3d::norm(m);
                let mut fora_do_plano = None;
                if relevante(torcao) {
                    fora_do_plano = Some(format!("torção de {torcao:.0} N·mm na ponta: não é calculada nos parafusos"));
                } else if relevante(fraco) {
                    if base && quadrada(doc, l) {
                        // seção e placa quadradas: somar os dois momentos num plano só erra para o lado seguro
                        s.m = fraco + forte;
                        s.avisos.push("momento nos dois planos somado num só (seção e placa quadradas): a favor da segurança".into());
                    } else {
                        fora_do_plano = Some(format!("momento de {fraco:.0} N·mm no plano de menor inércia: a ligação é calculada num plano só"));
                    }
                }
                let mut l = l.clone();
                // na placa de base o plano toma a compressão como positiva; nas outras, a tração
                l.n = format!("{:.6}", if base { -s.n } else { s.n } / 1e3);
                l.v = format!("{:.6}", s.v / 1e3);
                l.m = format!("{:.6}", s.m / 1e6);
                let plano = crate::ligacoes::plano_de(doc, &l)?;
                s.aproveitamento = plano.utilizacao;
                s.por_chumbador = plano.por_chumbador;
                s.contas = plano.contas;
                s.avisos.extend(plano.avisos);
                // a cantoneira é conta de cortante: momento ou normal que o pórtico põe na ponta ficam sem conta
                let so_cortante = (l.tipo == TipoLigacao::Cantoneira && (s.m > 1e4 || s.n.abs() > 100f64.max(0.05 * s.n.hypot(s.v))))
                    .then(|| format!("momento de {:.0} N·mm e normal de {:.0} N na ponta: a cantoneira só é calculada ao cortante (articule a ponta no pórtico ou use a placa de topo)", s.m, s.n));
                match plano.nao_coberto.or(fora_do_plano).or(so_cortante) {
                    // já reprovada pela parte calculada continua reprovada
                    Some(t) if s.aproveitamento.is_none_or(|u| u <= 1.) => Err(t),
                    Some(t) => {
                        s.avisos.push(t);
                        Ok(())
                    }
                    None => Ok(()),
                }
            })();
            if base {
                s.avisos.push(NAO_CALCULADO_NA_BASE.into());
            } else {
                s.avisos.push("efeito de alavanca nos parafusos tracionados e flexão das chapas não calculados".into());
            }
            s.estado = match (feito, s.aproveitamento) {
                (Err(e), _) => Estado::NaoVerificada(e),
                (Ok(()), None) => Estado::NaoVerificada("o plano da ligação não tem conta para este esforço".into()),
                (Ok(()), Some(u)) if u > 1. => Estado::Reprovada,
                _ => Estado::Verificada,
            };
            s
        })
        .collect()
}

/// Placa de base de um tubo quadrado ou redondo com largura e altura iguais.
fn quadrada(doc: &Document, l: &Ligacao) -> bool {
    let secao = matches!(doc.feature(l.a.membro).map(|f| &f.kind), Some(FeatureKind::StructMember(m)) if matches!(m.kind, SectionKind::TuboQuadrado | SectionKind::TuboRedondo | SectionKind::BarraQuadrada | SectionKind::BarraRedonda));
    secao && l.largura.trim() == l.altura.trim() && l.linhas.trim() == l.colunas.trim()
}

/// Trecho do memorial das ligações; vazio quando não há nenhuma.
pub fn memorial(v: &[LigacaoVerificada]) -> String {
    if v.is_empty() {
        return String::new();
    }
    let mut t = format!("\nParafusos, chumbadores e placas de base ({AVISO})\n");
    for s in v {
        t += &format!("\n{}: {}", s.nome, s.estado.rotulo());
        if let Some(u) = s.aproveitamento {
            t += &format!(", {:.1} %", 100. * u);
        }
        t += &format!("\n  na ponta: N = {:.0} N, V = {:.0} N, M = {:.0} N·mm\n", s.n, s.v, s.m);
        if let Estado::NaoVerificada(m) = &s.estado {
            t += &format!("  motivo: {m}\n");
        }
        if let Some((tr, co)) = s.por_chumbador {
            t += &format!("  por chumbador: tração {tr:.0} N, cortante {co:.0} N\n");
        }
        s.contas.iter().for_each(|x| t += &format!("  {x}\n"));
        s.avisos.iter().for_each(|x| t += &format!("  aviso: {x}\n"));
    }
    t
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::st_ligacoes::{contato, GAMA_A2};

    #[test]
    fn decompoe_na_ponta() {
        // base de pilar (ponta inicial, eixo para fora −Z): o apoio empurra para cima e de lado
        let (n, v, m) = decompor([300., 400., 1000.], [6e5, 8e5, 7.], [0., 0., -1.]);
        assert_eq!((n, v, m), (-1000., 500., 1e6));
    }

    /// Esmagamento e rasgamento contra o exemplo publicado (Steel Tube Institute, "Deep Dive into HSS
    /// Shear and Moment Connection Examples", jan. 2023, p. 3): parafuso 3/4", chapa 3/8", Fu 58 ksi,
    /// distância livre 0,844": 22,0 kip no rasgamento e 39,1 kip no contato (valores nominais).
    #[test]
    fn contato_e_rasgamento_do_exemplo_publicado() {
        assert!((contato(0.75, 0.375, 58., 0.844) * GAMA_A2 - 22.0).abs() < 0.05);
        assert!((contato(0.75, 0.375, 58., 2.19) * GAMA_A2 - 39.1).abs() < 0.05);
    }
}
