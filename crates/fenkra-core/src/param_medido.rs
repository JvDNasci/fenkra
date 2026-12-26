// SPDX-License-Identifier: LGPL-2.1-or-later
//! Parâmetro medido: um parâmetro cujo valor vem de uma medida mantida (ADR 0155).
//!
//! O parâmetro guarda qual medida segue e qual leitura dela ([`Medido`]); `expr` fica com o último
//! número lido, então todo o resto do programa (recálculo, exportação, linha de comando) continua lendo
//! um parâmetro comum. Quem mede é a interface, depois de cada cálculo.
//!
//! O perigo é o círculo: o parâmetro mudar a peça que ele mede. [`Document::circulo_da_medida`] acha
//! isso sem calcular nada: junta tudo o que usa o parâmetro (direto, por outro parâmetro ou por outra
//! medida seguida) e compara com tudo de que o elemento medido depende.

use crate::doc::{DocError, Document, FeatureKind, Id, Unit};
use crate::Medida;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Ligação de um parâmetro com uma medida mantida.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Medido {
    pub medida: Id,
    /// rótulo da leitura seguida, em português, como o cálculo da medida o escreve ("Raio", "Área"…)
    pub leitura: String,
    /// por que o valor não está sendo atualizado (vazio = em dia)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problema: Option<ProblemaMedida>,
}

/// Motivo de o parâmetro medido ficar parado no último valor.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum ProblemaMedida {
    /// o elemento medido sumiu, ou não tem mais essa leitura
    Perdida,
    /// a leitura passou a sair da malha de tela (curva livre): mudaria com a qualidade
    DaMalha,
    /// o elemento medido depende deste item, que usa o parâmetro
    Circulo(String),
    /// o elemento medido depende da chapa, e a espessura, o raio ou outro dado dela usa o parâmetro
    CirculoChapa,
    /// o parâmetro muda a própria medida a cada cálculo
    NaoEstabiliza,
}

/// O texto cita o parâmetro `nome` (palavra inteira)?
fn cita(texto: &str, nome: &str) -> bool {
    texto.split(|c: char| !(c.is_alphanumeric() || c == '_')).any(|p| p == nome)
}

fn cita_algum(texto: &str, nomes: &HashSet<String>) -> bool {
    nomes.iter().any(|n| cita(texto, n))
}

/// Algum texto dentro do valor cita um dos nomes? (só os valores: nome de campo não conta)
fn json_cita(v: &serde_json::Value, nomes: &HashSet<String>) -> bool {
    match v {
        serde_json::Value::String(s) => cita_algum(s, nomes),
        serde_json::Value::Array(a) => a.iter().any(|x| json_cita(x, nomes)),
        serde_json::Value::Object(o) => o.values().any(|x| json_cita(x, nomes)),
        _ => false,
    }
}

/// Donos das chaves de face e de aresta guardadas num comando ou referência (`"owner": N`).
fn donos<T: Serialize>(x: &T) -> Vec<Id> {
    fn anda(v: &serde_json::Value, out: &mut Vec<Id>) {
        match v {
            serde_json::Value::Array(a) => a.iter().for_each(|x| anda(x, out)),
            serde_json::Value::Object(o) => {
                if let Some(n) = o.get("owner").and_then(|x| x.as_u64()) {
                    out.push(Id(n));
                }
                o.values().for_each(|x| anda(x, out));
            }
            _ => {}
        }
    }
    let mut out = vec![];
    anda(&serde_json::to_value(x).unwrap_or_default(), &mut out);
    out
}

impl Medida {
    /// Comandos e superfícies donos dos elementos medidos.
    pub fn donos(&self) -> Vec<Id> {
        let mut v = vec![];
        for r in self.a.iter().chain(&self.b) {
            v.extend(r.face.iter().map(|k| k.owner));
            v.extend(r.aresta.iter().flat_map(|k| [k.a.owner, k.b.owner]));
        }
        v
    }
}

impl Document {
    /// Cria um parâmetro que segue a leitura `leitura` da medida; `valor` é o número lido agora.
    pub fn add_param_medido(&mut self, nome: &str, medida: Id, leitura: &str, valor: &str, unidade: Unit) -> Result<Id, DocError> {
        if self.medida(medida).is_none() {
            return Err(DocError::NotFound);
        }
        let id = self.add_param(nome, valor, unidade)?;
        if let Some(p) = self.params.iter_mut().find(|p| p.id == id) {
            p.medido = Some(Medido { medida, leitura: leitura.into(), problema: None });
        }
        Ok(id)
    }

    /// Tudo de que os itens `de` dependem, eles inclusive: entradas, donos das chaves e, no corpo, os
    /// comandos anteriores dele. Conta a mais de propósito (um comando anterior do corpo pode não tocar
    /// na face medida): recusar um caso raro é melhor que deixar passar um círculo.
    fn montante(&self, de: &[Id]) -> HashSet<Id> {
        let mut vistos = HashSet::new();
        let mut fila = de.to_vec();
        while let Some(id) = fila.pop() {
            if !vistos.insert(id) {
                continue;
            }
            if let Some(i) = self.feature_index(id) {
                let f = &self.features[i];
                fila.extend(self.refs_com_donos(&f.kind));
                fila.extend(donos(&f.kind));
                if !matches!(f.kind, FeatureKind::Sketch(_)) {
                    fila.extend(self.features[..i].iter().filter(|g| g.target == f.target && !matches!(g.kind, FeatureKind::Sketch(_))).map(|g| g.id));
                }
            } else if let Some(r) = self.reference(id) {
                fila.extend(r.kind.deps());
                fila.extend(donos(&r.kind));
            } else if self.collectors.iter().any(|c| c.id == id) {
                fila.extend(self.features.iter().filter(|g| g.target == id && !matches!(g.kind, FeatureKind::Sketch(_))).map(|g| g.id));
            }
        }
        vistos
    }

    /// Comandos e referências que usam algum dos parâmetros, na ordem do documento.
    fn usuarios_dos_params(&self, nomes: &HashSet<String>) -> Vec<Id> {
        let mut out = vec![];
        for r in &self.references {
            let mut usa = false;
            r.kind.clone().walk(&mut |_| {}, &mut |e| usa |= cita_algum(e, nomes));
            if usa {
                out.push(r.id);
            }
        }
        for f in &self.features {
            let mut usa = cita_algum(&f.suppress_if, nomes);
            f.kind.clone().walk(&mut |_| {}, &mut |e| usa |= cita_algum(e, nomes));
            if usa {
                out.push(f.id);
            }
        }
        out
    }

    /// O parâmetro `nome` seguir esta medida fecharia um círculo? Devolve quem fecha.
    pub fn circulo_da_medida(&self, nome: &str, m: &Medida) -> Option<ProblemaMedida> {
        let mut nomes: HashSet<String> = [nome.to_string()].into();
        let usuarios = loop {
            // parâmetros calculados a partir dos que já estão na lista
            loop {
                let novos: Vec<String> = self.params.iter().filter(|p| !nomes.contains(&p.name) && p.tipo.numerico() && cita_algum(&p.expr, &nomes)).map(|p| p.name.clone()).collect();
                if novos.is_empty() {
                    break;
                }
                nomes.extend(novos);
            }
            let usuarios = self.usuarios_dos_params(&nomes);
            // e os que seguem uma medida que esses comandos mudam
            let novos: Vec<String> = self
                .params
                .iter()
                .filter(|p| !nomes.contains(&p.name))
                .filter(|p| {
                    let outra = p.medido.as_ref().and_then(|l| self.medida(l.medida));
                    outra.is_some_and(|o| {
                        let up = self.montante(&o.donos());
                        usuarios.iter().any(|u| up.contains(u))
                    })
                })
                .map(|p| p.name.clone())
                .collect();
            if novos.is_empty() {
                break usuarios;
            }
            nomes.extend(novos);
        };
        let up = self.montante(&m.donos());
        if let Some(u) = usuarios.iter().find(|u| up.contains(u)) {
            return Some(ProblemaMedida::Circulo(self.name_of(*u)));
        }
        // a chapa inteira depende dos dados dela (espessura, raio, fator K)
        let chapa = self.sheet.as_ref().and_then(|s| serde_json::to_value(s).ok()).is_some_and(|v| json_cita(&v, &nomes));
        chapa.then_some(ProblemaMedida::CirculoChapa)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BoolOp, ElemMedida, Extent, Extrude, FaceKey, ModoMedida, OriginPlane, PlaneRef, RefMedida, Sketch, SketchData};

    fn extrusao(d: &mut Document, altura: &str) -> Id {
        let sk = d.add_feature(FeatureKind::Sketch(Sketch { plane: PlaneRef::Origin(OriginPlane::XY), data: SketchData::default() }));
        d.add_feature(FeatureKind::Extrude(Extrude { sketch: sk, op: BoolOp::Add, extent: Extent::Blind(altura.into()), reverse: false, taper: "0".into(), thin: None, dir: None, thin_side: 0, ends: Default::default() }))
    }

    /// Medida de uma face feita pelo comando `dono`.
    fn medida(d: &mut Document, dono: Id) -> Id {
        let face = FaceKey { owner: dono, role: 1, kind: 0, normal_or_axis: [0., 0., 1.], area: 1. };
        d.add_medida(ModoMedida::Item, vec![RefMedida { elem: ElemMedida::Face, ponto: [0.; 3], face: Some(face), aresta: None }], vec![], false)
    }

    fn circulo(d: &Document, nome: &str) -> Option<ProblemaMedida> {
        let l = d.params.iter().find(|p| p.name == nome).unwrap().medido.clone().unwrap();
        d.circulo_da_medida(nome, d.medida(l.medida).unwrap())
    }

    #[test]
    fn quem_vem_depois_pode_usar_e_quem_faz_a_face_medida_nao() {
        let mut d = Document::new("circulo");
        let a = extrusao(&mut d, "10");
        let m = medida(&mut d, a);
        d.add_param_medido("M", m, "Área", "1", Unit::Numero).unwrap();
        // um comando seguinte do mesmo corpo usa a medida: permitido
        extrusao(&mut d, "M*2");
        assert_eq!(circulo(&d, "M"), None);
        // o próprio comando medido usa, por meio de outro parâmetro: círculo, com o nome dele
        d.add_param("N", "M + 1", Unit::Comprimento).unwrap();
        if let FeatureKind::Extrude(e) = &mut d.feature_mut(a).unwrap().kind {
            e.extent = Extent::Blind("N".into());
        }
        assert_eq!(circulo(&d, "M"), Some(ProblemaMedida::Circulo(d.name_of(a))));
        // nome parecido não conta
        if let FeatureKind::Extrude(e) = &mut d.feature_mut(a).unwrap().kind {
            e.extent = Extent::Blind("NM".into());
        }
        assert_eq!(circulo(&d, "M"), None);
        // supressão por expressão também muda a peça
        d.feature_mut(a).unwrap().suppress_if = "M > 5".into();
        assert!(matches!(circulo(&d, "M"), Some(ProblemaMedida::Circulo(_))));
    }

    #[test]
    fn duas_medidas_que_se_perseguem_em_corpos_diferentes_fecham_o_circulo() {
        let mut d = Document::new("duas");
        let a = extrusao(&mut d, "Q");
        let outro = d.add_collector("Corpo 2");
        d.active_collector = outro;
        let b = extrusao(&mut d, "P");
        // P segue o corpo A (que usa Q) e Q segue o corpo B (que usa P)
        let (ma, mb) = (medida(&mut d, a), medida(&mut d, b));
        d.add_param_medido("P", ma, "Área", "1", Unit::Numero).unwrap();
        assert_eq!(circulo(&d, "P"), None, "Q ainda não existe");
        d.add_param_medido("Q", mb, "Área", "1", Unit::Numero).unwrap();
        assert!(matches!(circulo(&d, "P"), Some(ProblemaMedida::Circulo(_))));
        assert!(matches!(circulo(&d, "Q"), Some(ProblemaMedida::Circulo(_))));
    }

    #[test]
    fn grava_abre_e_renomeia_sem_perder_a_ligacao_e_avisa_medida_apagada() {
        let mut d = Document::new("gravar");
        let a = extrusao(&mut d, "10");
        let m = medida(&mut d, a);
        let id = d.add_param_medido("M", m, "Raio", "12.5", Unit::Comprimento).unwrap();
        d.rename_param(id, "Largura").unwrap();
        let lido = Document::from_json(&d.to_json()).unwrap();
        assert_eq!(lido.params, d.params);
        assert_eq!(lido.eval_params().unwrap()["Largura"], 12.5);
        assert!(lido.avisos_param().is_empty());
        d.remover_medida(m);
        assert_eq!(d.avisos_param()[0].tipo, crate::parametros::AvisoTipo::MedidaApagada);
        assert_eq!(d.eval_params().unwrap()["Largura"], 12.5, "o valor fica no último");
        // parâmetro comum de um documento antigo não ganha campo novo no arquivo
        let mut c = Document::new("comum");
        c.add_param("L", "10", Unit::Comprimento).unwrap();
        assert!(!c.to_json().contains("medido"));
    }
}
