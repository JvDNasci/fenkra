// SPDX-License-Identifier: LGPL-2.1-or-later
//! Da peça ao arquivo: gera os caminhos, escreve o G-code, lê de volta, verifica, simula e compara.

use crate::geo::{self, P3};
use crate::interprete;
use crate::operacoes::{self, Ambiente};
use crate::pos::{self, Bloco, Escrito};
use crate::preparo::{montar, Caixa, Montado};
use crate::problema::{Codigo, Problema};
use crate::protecao::Protecao;
use crate::simula::{comparar, linha_do_tempo, Comparacao, Mapa, Simulacao};
use crate::verifica::{self, Contexto};
use fenkra_core::cam::{AlvoGeo, Cam, Ferramenta, Operacao};
use std::collections::HashMap;

/// O que se sabe da peça sem malha fina: basta para dizer se um cálculo ainda vale.
#[derive(Clone, Debug, PartialEq)]
pub struct Situacao {
    pub nome: String,
    pub cam: Cam,
    /// caixa da peça no modelo
    pub caixa: Caixa,
    /// muda quando a forma da peça muda
    pub impressao: String,
    /// geometria de cada operação, ou por que a referência não resolveu
    pub alvos: HashMap<u32, Result<Vec<AlvoGeo>, String>>,
}

/// Malha da peça no modelo e o desvio dela para a superfície exata.
#[derive(Clone, Debug, Default)]
pub struct MalhaPeca {
    pub tris: Vec<[P3; 3]>,
    pub desvio: f64,
}

/// Problema com hora marcada na simulação.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Evento {
    /// instante (s)
    pub t: f64,
    /// índice em `Programa::problemas`
    pub problema: usize,
}

#[derive(Clone, Debug)]
pub struct Programa {
    pub gcode: Escrito,
    pub montado: Montado,
    pub problemas: Vec<Problema>,
    /// colisões e outros problemas graves na linha do tempo, em ordem
    pub eventos: Vec<Evento>,
    /// assinatura de cada operação ativa no momento do cálculo
    pub assinaturas: Vec<(u32, String)>,
    /// ferramenta de cada operação, para desenhar
    pub ferramentas: Vec<(u32, Ferramenta)>,
    pub simulacao: Simulacao,
    /// tempo total com as pausas (s), sem aceleração nem troca de ferramenta
    pub tempo: f64,
    /// tempo de movimento de cada operação (s)
    pub tempo_da_op: Vec<(u32, f64)>,
    /// material que resta depois do programa, na grade fina da verificação
    pub resto: Mapa,
    /// volume tirado (mm³), pela grade
    pub removido: f64,
    pub comparacao: Comparacao,
}

impl Programa {
    pub fn graves(&self) -> impl Iterator<Item = &Problema> {
        self.problemas.iter().filter(|p| p.grave)
    }
}

/// FNV-1a de 64 bits: igual em qualquer máquina e versão, porque vai gravada na peça.
pub(crate) fn resumo(t: &str) -> String {
    let h = t.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    format!("{h:016x}")
}

/// Assinatura de cada operação ativa: peça, geometria escolhida, preparação, máquina, pós-processador e
/// os dados da operação e das anteriores (o plano faceado antes muda o início das outras).
pub fn assinaturas(s: &Situacao) -> Vec<(u32, String)> {
    let v = |p: &P3| p.map(|x| (x * 1000.).round() as i64);
    let c = &s.cam;
    let json = |x: Result<String, serde_json::Error>| x.unwrap_or_default();
    let mut antes = format!("{}|{}|{:?}{:?}|{}|{}|{}", s.nome, s.impressao, v(&s.caixa.min), v(&s.caixa.max), json(serde_json::to_string(&c.preparo)), json(serde_json::to_string(&c.maquina)), json(serde_json::to_string(&c.pos)));
    let mut out = vec![];
    for o in c.operacoes.iter().filter(|o| o.ativa) {
        antes.push_str(&json(serde_json::to_string(&Operacao { assinatura: None, ..o.clone() })));
        match s.alvos.get(&o.id) {
            Some(Ok(a)) => a.iter().for_each(|a| match a {
                AlvoGeo::Face { normal, aneis } => antes.push_str(&format!("F{:?}{:?}", v(normal), aneis.iter().map(|l| l.iter().map(v).collect()).collect::<Vec<Vec<_>>>())),
                AlvoGeo::Cilindro { a, b, raio, interno } => antes.push_str(&format!("C{:?}{:?}{}{interno}", v(a), v(b), (raio * 1000.).round() as i64)),
                AlvoGeo::Aresta(l) => antes.push_str(&format!("A{:?}", l.iter().map(v).collect::<Vec<_>>())),
                AlvoGeo::Malha(t) => antes.push_str(&format!("M{:?}", t.iter().map(|t| t.each_ref().map(v)).collect::<Vec<_>>())),
            }),
            Some(Err(e)) => antes.push_str(e),
            None => {}
        }
        antes = resumo(&antes);
        out.push((o.id, antes.clone()));
    }
    out
}

/// Estado de uma operação na lista.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Estado {
    NaoCalculada,
    /// a peça ou a operação mudou depois do cálculo
    Desatualizada,
    /// nada mudou, mas o caminho não fica no arquivo: calcule para ver e exportar
    SemCaminho,
    EmDia,
}

pub fn estado(o: &Operacao, atuais: &[(u32, String)], p: Option<&Programa>) -> Estado {
    let atual = atuais.iter().find(|(i, _)| *i == o.id).map(|(_, s)| s);
    let feito = p.and_then(|p| p.assinaturas.iter().find(|(i, _)| *i == o.id)).map(|(_, s)| s);
    match (atual, feito, &o.assinatura) {
        (Some(a), Some(f), _) if a == f => Estado::EmDia,
        (Some(a), None, Some(g)) if a == g => Estado::SemCaminho,
        (_, None, None) => Estado::NaoCalculada,
        _ => Estado::Desatualizada,
    }
}

/// Calcula tudo. `None` = cancelado.
pub fn calcular(s: &Situacao, malha: &MalhaPeca, cancelado: &dyn Fn() -> bool) -> Option<Programa> {
    let c = &s.cam;
    let montado = montar(&c.preparo, s.caixa);
    let mut problemas = vec![];
    let tris: Vec<[P3; 3]> = malha.tris.iter().map(|t| t.map(|p| montado.quadro.para_maquina(p))).collect();
    let protecao = Protecao::nova(&tris);
    if tris.is_empty() {
        problemas.push(Problema::grave(Codigo::Dados, None, "A peça não tem malha para conferir o caminho.", &[]));
    }
    let tol = c.preparo.tolerancia.clamp(0.001, 0.5);
    let amb = Ambiente { montado: &montado, protecao: &protecao, tris: &tris, aproximacao: c.preparo.aproximacao, tolerancia: tol };
    let ops: Vec<&Operacao> = c.operacoes.iter().filter(|o| o.ativa).collect();
    if ops.is_empty() {
        problemas.push(Problema::grave(Codigo::Alvo, None, "Não há operação ativa.", &[]));
    }
    let mut topo = montado.bloco.max[2];
    let mut caminhos = vec![];
    for o in &ops {
        if cancelado() {
            return None;
        }
        problemas.extend(verifica::dados(&c.maquina, o));
        let alvos = match s.alvos.get(&o.id) {
            Some(Ok(a)) => a.as_slice(),
            Some(Err(e)) => {
                problemas.push(Problema::grave(Codigo::Alvo, Some(o.id), "A geometria escolhida se perdeu: {0}. Escolha de novo.", &[]).com(e.clone()));
                continue;
            }
            None => &[],
        };
        let mut cam = operacoes::gerar(o, alvos, &amb, topo);
        problemas.append(&mut cam.problemas);
        if let Some(t) = cam.topo_novo {
            topo = topo.min(t);
        }
        caminhos.push((*o, cam.movs));
    }
    let blocos: Vec<Bloco> = caminhos.iter().filter(|(_, m)| !m.is_empty()).map(|(op, m)| Bloco { op, movs: m }).collect();
    let gcode = pos::escrever(&s.nome, &c.pos, &c.maquina, &montado, &blocos);
    let leitura = interprete::ler(&gcode.texto, c.pos.pausa_ms);
    let menor = ops.iter().map(|o| o.ferramenta.diametro).fold(f64::MAX, f64::min).clamp(0.5, 1000.);
    let mapa = Mapa::do_bloco(&montado.bloco, Mapa::celula(&montado.bloco, menor, 900));
    let v0 = mapa.volume();
    let cx = Contexto { montado: &montado, maquina: &c.maquina, protecao: &protecao, tris: &tris, ops: &ops, op_da_linha: &gcode.op_da_linha, tolerancia: tol + malha.desvio };
    let (achados, mut resto) = verifica::verificar(&leitura, &cx, mapa, cancelado)?;
    problemas.extend(achados);
    problemas.sort_by_key(|p| !p.grave);
    let quem = |l: u32| {
        let id = gcode.op_da_linha.get(l as usize - 1).copied().flatten();
        let o = id.and_then(|i| ops.iter().find(|o| o.id == i)).or(ops.last())?;
        Some((id, &o.ferramenta))
    };
    let passos = linha_do_tempo(&leitura.movs, &c.maquina, quem);
    // o feixe não entra no mapa da verificação (ele atravessa): aplica aqui, para a comparação
    passos.iter().filter(|p| p.atravessa).for_each(|p| crate::simula::aplicar(&mut resto, p, 0., 1.));
    let mut tempo_da_op: Vec<(u32, f64)> = ops.iter().map(|o| (o.id, 0.)).collect();
    let mut antes = 0.;
    for p in &passos {
        if let Some(t) = tempo_da_op.iter_mut().find(|(i, _)| Some(*i) == p.op) {
            t.1 += p.fim - antes;
        }
        antes = p.fim;
    }
    if cancelado() {
        return None;
    }
    let simulacao = Simulacao::nova(passos, &montado.bloco, Mapa::celula(&montado.bloco, menor, 220));
    let mut eventos: Vec<Evento> = problemas.iter().enumerate().filter(|(_, p)| p.grave).filter_map(|(i, p)| Some(Evento { t: simulacao.instante(p.linha?)?, problema: i })).collect();
    eventos.sort_by(|a, b| a.t.total_cmp(&b.t));
    let silhueta: Vec<geo::Laco> = protecao.acima(montado.peca.min[2] - 1.).iter().filter(|l| geo::area_laco(l) > 0.).cloned().collect();
    let comparacao = comparar(&resto, &tris, &silhueta, tol + malha.desvio);
    Some(Programa {
        tempo: simulacao.duracao() + leitura.pausas,
        removido: v0 - resto.volume(),
        ferramentas: ops.iter().map(|o| (o.id, o.ferramenta.clone())).collect(),
        assinaturas: assinaturas(s),
        gcode,
        montado,
        problemas,
        eventos,
        simulacao,
        tempo_da_op,
        resto,
        comparacao,
    })
}

/// Texto pronto para gravar, ou o que impede. A porta é uma só: programa com problema grave ou
/// desatualizado não sai.
pub fn exportar(p: &Programa, atuais: &[(u32, String)], cam: &Cam) -> Result<String, Vec<Problema>> {
    let mut impede: Vec<Problema> = p.graves().cloned().collect();
    for o in cam.operacoes.iter().filter(|o| o.ativa) {
        if estado(o, atuais, Some(p)) != Estado::EmDia {
            impede.push(Problema::grave(Codigo::Desatualizada, Some(o.id), "A peça ou a operação mudou depois do cálculo: calcule de novo.", &[]));
        }
    }
    // operação desligada, apagada ou fora de ordem ainda está no texto calculado
    if impede.is_empty() && atuais != p.assinaturas.as_slice() {
        impede.push(Problema::grave(Codigo::Desatualizada, None, "A lista de operações mudou depois do cálculo: calcule de novo.", &[]));
    }
    if impede.is_empty() { Ok(p.gcode.texto.clone()) } else { Err(impede) }
}
