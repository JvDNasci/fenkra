// SPDX-License-Identifier: LGPL-2.1-or-later
//! Torneamento externo (B587, ADR 0126): facear, desbastar, acabar, abrir canal e abrir rosca.
//!
//! A mesma ordem da fresa: gera o caminho, escreve o G-code, **lê de volta** e só então simula e confere.
//! Tudo acontece no plano `[z, r]`: z = 0 na ponta livre da peça, negativo para a castanha, e r é o raio.
//!
//! Fora desta fatia: torneamento interno, sangramento, compensação de raio na máquina e velocidade de
//! corte constante. O que é grave bloqueia o arquivo, como na fresa.

pub mod caminho;
pub mod codigo;
pub mod perfil;
pub mod simula;

use crate::geo::P3;
use crate::pos::Escrito;
use crate::preparo::Quadro;
use crate::problema::{Codigo, Problema};
use crate::programa::{resumo, Evento, MalhaPeca};
use caminho::{Filete, Mesa, MovT};
use codigo::LeituraT;
use fenkra_core::cam::AlvoGeo;
use fenkra_core::torno::{OpTorno, TipoInserto, Torno};
use perfil::PecaTorno;
use simula::{Barra, ComparacaoT, Forma, PassoT, SimulacaoT};
use std::collections::HashMap;

/// O que se sabe da peça sem malha fina.
#[derive(Clone, Debug, PartialEq)]
pub struct SituacaoTorno {
    pub nome: String,
    pub torno: Torno,
    /// um ponto do eixo da peça, no modelo, ou por que não há eixo
    pub centro: Result<P3, String>,
    /// muda quando a forma da peça muda
    pub impressao: String,
    /// face da rosca de cada operação
    pub alvos: HashMap<u32, Result<AlvoGeo, String>>,
}

/// Peça, barra e castanha nas coordenadas do programa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MontadoTorno {
    /// modelo → torno: z ao longo do eixo, com o zero na ponta livre
    pub quadro: Quadro,
    pub comprimento: f64,
    pub raio_peca: f64,
    pub raio_bruto: f64,
    /// fim da barra do lado livre e do lado da castanha (z)
    pub frente: f64,
    pub tras: f64,
    /// face das castanhas (z) e raio delas
    pub castanha_z: f64,
    pub castanha_raio: f64,
    /// a ferramenta não passa deste z
    pub limite: f64,
}

#[derive(Clone, Debug)]
pub struct ProgramaTorno {
    pub gcode: Escrito,
    pub montado: MontadoTorno,
    pub peca: PecaTorno,
    pub problemas: Vec<Problema>,
    pub eventos: Vec<Evento>,
    pub assinatura: String,
    pub simulacao: SimulacaoT,
    /// tempo total com as pausas (s), sem aceleração nem troca de ferramenta
    pub tempo: f64,
    /// tempo de movimento de cada operação (s)
    pub tempo_da_op: Vec<(u32, f64)>,
    /// volume tirado (mm³)
    pub removido: f64,
    pub resto: Barra,
    pub comparacao: ComparacaoT,
}

impl ProgramaTorno {
    pub fn graves(&self) -> impl Iterator<Item = &Problema> {
        self.problemas.iter().filter(|p| p.grave)
    }
}

/// Muda quando a peça, a preparação ou uma operação muda.
pub fn assinatura(s: &SituacaoTorno) -> String {
    let mil = |p: &P3| p.map(|v| (v * 1000.).round() as i64);
    let mut t = format!("{}|{}|{}", s.nome, s.impressao, serde_json::to_string(&s.torno).unwrap_or_default());
    match &s.centro {
        Ok(c) => t.push_str(&format!("{:?}", mil(c))),
        Err(e) => t.push_str(e),
    }
    for o in &s.torno.operacoes {
        match s.alvos.get(&o.id) {
            Some(Ok(AlvoGeo::Cilindro { a, b, raio, interno })) => t.push_str(&format!("{}{:?}{:?}{}{interno}", o.id, mil(a), mil(b), (raio * 1000.).round() as i64)),
            Some(Ok(_)) => t.push_str("outra"),
            Some(Err(e)) => t.push_str(e),
            None => {}
        }
    }
    resumo(&t)
}

/// Situa peça, barra e castanha. O segundo valor é o que impede ou merece aviso.
fn montar(t: &Torno, centro: P3, desloca: f64, peca: &PecaTorno) -> (MontadoTorno, Vec<Problema>) {
    let mut e = vec![];
    let bom = |v: f64| if v.is_finite() { v.max(0.) } else { 0. };
    let eixos = t.eixo.eixos();
    // leva o zero até a ponta livre
    let zero = [0, 1, 2].map(|i| centro[i] + eixos[2][i] * desloca);
    let raio_bruto = match t.bruto {
        Some(d) if d.is_finite() => {
            if 0.5 * d < peca.raio - 1e-6 {
                e.push(Problema::grave(Codigo::NaoCabe, None, "O bruto de {0} mm de diâmetro é menor que a peça, de {1} mm.", &[d, 2. * peca.raio]));
            }
            (0.5 * d).max(peca.raio)
        }
        _ => peca.raio + bom(t.sobra_raio),
    };
    let tras = -peca.comprimento - bom(t.sobra_tras);
    let frente = bom(t.sobra_face);
    if t.preso.is_nan() || t.preso <= 0. || t.preso >= frente - tras {
        e.push(Problema::grave(Codigo::Dados, None, "O comprimento preso na castanha precisa ser maior que zero e menor que a barra.", &[]));
    }
    let castanha_z = tras + bom(t.preso);
    let limite = (-peca.comprimento - 2.).max(castanha_z + 1.);
    if limite > -peca.comprimento + 0.01 {
        e.push(Problema::aviso(Codigo::Ajuste, None, "A castanha segura a própria peça: {0} mm do fim ficam sem tornear. Aumente a sobra atrás ou vire a peça depois.", &[limite + peca.comprimento]));
    }
    if limite >= -0.1 {
        e.push(Problema::grave(Codigo::Dados, None, "A castanha cobre a peça inteira: aumente a sobra atrás ou segure menos.", &[]));
    }
    let m = MontadoTorno { quadro: Quadro::novo(eixos, zero), comprimento: peca.comprimento, raio_peca: peca.raio, raio_bruto, frente, tras, castanha_z, castanha_raio: 0.5 * bom(t.castanha), limite };
    (m, e)
}

/// Calcula tudo. `None` = cancelado. `Err` = nem dá para situar a peça no torno.
pub fn calcular(s: &SituacaoTorno, malha: &MalhaPeca, cancelado: &dyn Fn() -> bool) -> Option<Result<ProgramaTorno, Problema>> {
    let t = &s.torno;
    let centro = match &s.centro {
        Ok(c) => *c,
        Err(e) => return Some(Err(Problema::grave(Codigo::Alvo, None, "A peça não tem eixo de torno: {0}.", &[]).com(e.clone()))),
    };
    let q = Quadro::novo(t.eixo.eixos(), centro);
    let tris: Vec<[P3; 3]> = malha.tris.iter().map(|x| x.map(|p| q.para_maquina(p))).collect();
    let Some((peca, desloca)) = perfil::da_malha(&tris) else {
        return Some(Err(Problema::grave(Codigo::Dados, None, "A peça não tem malha para conferir o caminho.", &[])));
    };
    let (m, mut problemas) = montar(t, centro, desloca, &peca);
    // furo, rasgo de chaveta e chanfrado plano não aparecem no perfil externo
    if peca.envolvente - peca.volume > 0.01 * peca.volume + 0.5 {
        problemas.push(Problema::aviso(Codigo::SobraMaterial, None, "O torno faz só o contorno redondo de fora: {0} cm³ de furos, rasgos e partes não redondas ficam para outra operação.", &[(peca.envolvente - peca.volume) / 1000.]));
    }
    let tol = if t.tolerancia.is_finite() { t.tolerancia.clamp(0.001, 0.5) } else { 0.01 };
    let ops: Vec<&OpTorno> = t.operacoes.iter().filter(|o| o.ativa).collect();
    if ops.is_empty() {
        problemas.push(Problema::grave(Codigo::Alvo, None, "Não há operação ativa.", &[]));
    }
    let folga = if t.folga.is_finite() { t.folga.clamp(0.5, 50.) } else { 2. };
    let (mut frente, mut descida) = (m.frente, None::<f64>);
    let mut filetes: Vec<Filete> = vec![];
    let mut feitas: Vec<(&OpTorno, Vec<MovT>)> = vec![];
    let ha_erro_na_montagem = problemas.iter().any(|p| p.grave);
    for o in &ops {
        if cancelado() {
            return None;
        }
        let d = caminho::dados(o, &t.maquina);
        let serve = !d.iter().any(|p| p.grave);
        problemas.extend(d);
        if !serve || ha_erro_na_montagem {
            continue;
        }
        let alvo = match s.alvos.get(&o.id) {
            Some(Ok(a)) => Some(a),
            Some(Err(e)) => {
                problemas.push(Problema::grave(Codigo::Alvo, Some(o.id), "A geometria escolhida se perdeu: {0}. Escolha de novo.", &[]).com(e.clone()));
                continue;
            }
            None => None,
        };
        let c = caminho::gerar(o, alvo, &Mesa { m: &m, peca: &peca, folga, frente, descida });
        problemas.extend(c.problemas);
        frente = c.frente.map_or(frente, |f| f.min(frente));
        filetes.extend(c.filete);
        if o.ferramenta.tipo == TipoInserto::Externa && !matches!(o.tipo, fenkra_core::torno::TipoTorno::Facear) {
            descida = Some(descida.map_or(o.ferramenta.angulo_descida, |a| a.max(o.ferramenta.angulo_descida)));
        }
        feitas.push((o, c.movs));
    }
    let blocos: Vec<(&OpTorno, &[MovT])> = feitas.iter().filter(|(_, v)| !v.is_empty()).map(|(o, v)| (*o, v.as_slice())).collect();
    let gcode = codigo::escrever(&s.nome, &t.maquina.nome, &t.pos, &m, &blocos);
    let leitura = codigo::ler(&gcode.texto, t.pos.diametro);
    let mut barra = Barra::nova(m.tras, m.frente, m.raio_bruto);
    let bruto = barra.clone();
    let alvo = simula::alvo(&barra, &peca.externo, &filetes);
    let dono = |linha: u32| {
        let k = (linha as usize).saturating_sub(1).min(gcode.op_da_linha.len());
        gcode.op_da_linha.get(k).copied().flatten().and_then(|id| ops.iter().copied().find(|o| o.id == id)).or(ops.last().copied())
    };
    let passos = conferir(&leitura, t, &m, &dono, &mut barra, &alvo, tol + malha.desvio, &mut problemas, cancelado)?;
    problemas.sort_by_key(|p| !p.grave);
    let mut tempo_da_op: Vec<(u32, f64)> = ops.iter().map(|o| (o.id, 0.)).collect();
    let mut antes = 0.;
    for p in &passos {
        if let Some(x) = tempo_da_op.iter_mut().find(|(i, _)| Some(*i) == p.op) {
            x.1 += p.fim - antes;
        }
        antes = p.fim;
    }
    let comparacao = simula::comparar(&barra, &alvo, m.limite.max(-peca.comprimento), tol + malha.desvio);
    if comparacao.sobra_max > 0.05 && !problemas.iter().any(|p| p.grave) {
        problemas.push(Problema::aviso(Codigo::SobraMaterial, None, "Sobram {0} mm³ sobre a peça, até {1} mm de altura: veja se falta acabamento, canal ou uma ferramenta mais fina.", &[comparacao.sobra, comparacao.sobra_max]));
    }
    let removido = bruto.volume() - barra.volume();
    let simulacao = SimulacaoT::nova(passos, bruto);
    let mut eventos: Vec<Evento> = problemas.iter().enumerate().filter(|(_, p)| p.grave).filter_map(|(i, p)| Some(Evento { t: simulacao.instante(p.linha?)?, problema: i })).collect();
    eventos.sort_by(|a, b| a.t.total_cmp(&b.t));
    Some(Ok(ProgramaTorno { tempo: simulacao.duracao() + leitura.pausas, assinatura: assinatura(s), gcode, montado: m, peca, problemas, eventos, simulacao, tempo_da_op, removido, resto: barra, comparacao }))
}

/// Um aviso por operação e texto: o primeiro lugar basta para achar o erro.
fn anotar(v: &mut Vec<Problema>, p: Problema) {
    if !v.iter().any(|x| x.op == p.op && x.texto == p.texto) {
        v.push(p);
    }
}

/// Percorre o programa lido, corta a barra, marca o tempo e aponta colisão, rápido no material e invasão.
#[allow(clippy::too_many_arguments)]
fn conferir<'a>(l: &LeituraT, t: &Torno, m: &MontadoTorno, dono: &dyn Fn(u32) -> Option<&'a OpTorno>, barra: &mut Barra, alvo: &[[f64; 2]], tol: f64, v: &mut Vec<Problema>, cancelado: &dyn Fn() -> bool) -> Option<Vec<PassoT>> {
    v.extend(l.problemas.iter().cloned());
    let mut passos = vec![];
    let mut fim = 0.;
    for mv in &l.movs {
        if cancelado() {
            return None;
        }
        let Some(o) = dono(mv.linha) else { continue };
        let forma = Forma::de(&o.ferramenta);
        let anota = |v: &mut Vec<Problema>, c, t, a: &[f64]| anotar(v, Problema::grave(c, Some(o.id), t, a).na_linha(mv.linha));
        if mv.a.iter().chain(&mv.de).any(|x| x.is_nan()) {
            // só o rápido inicial, para fora no raio, pode sair de um lugar desconhecido
            if !mv.rapido || (!mv.a[1].is_nan() && mv.a[1] < m.raio_bruto) || mv.a[1].is_nan() {
                anota(v, Codigo::PosicaoDesconhecida, "Movimento sem posição conhecida: saia no X para fora do bruto antes de andar no Z.", &[]);
            }
            continue;
        }
        let (dz, dr) = ((mv.a[0] - mv.de[0]).abs(), (mv.a[1] - mv.de[1]).abs());
        let menor_r = mv.a[1].min(mv.de[1]);
        let menor_z = mv.a[0].min(mv.de[0]) + forma.alcance(0.)[0];
        if menor_z < m.castanha_z + 0.5 && menor_r < m.castanha_raio.max(m.raio_bruto) + 1. {
            anota(v, Codigo::CaboNoMaterial, "A ferramenta bate na castanha: chega a Z {0} e a castanha está em Z {1}.", &[menor_z, m.castanha_z]);
        }
        let duracao = if mv.rapido {
            if dz > 1e-6 && dr > 1e-6 && menor_r < m.raio_bruto {
                anota(v, Codigo::RapidoNoMaterial, "Movimento rápido nos dois eixos por dentro do bruto: a máquina pode não andar em linha reta.", &[]);
            }
            // no fim da rosca a ponta sai pelo próprio sulco, que a seção redonda mostra em outro lugar
            let sai_do_filete = passos.last().is_some_and(|p: &PassoT| p.passo.is_some()) && dz < 1e-6 && mv.a[1] > mv.de[1];
            if !sai_do_filete && barra.toca(mv.de, mv.a, forma) > 0.02 {
                anota(v, Codigo::RapidoNoMaterial, "Movimento rápido dentro do material em X {0} Z {1}.", &[2. * mv.a[1], mv.a[0]]);
            }
            (dr / t.maquina.rapido[0].max(1.)).max(dz / t.maquina.rapido[1].max(1.))
        } else {
            if !mv.ligado || mv.s <= 0. {
                anota(v, Codigo::CorteDesligado, "Movimento de corte com o fuso parado.", &[]);
            }
            let mut fundo = 0.0_f64;
            barra.cortar(mv.de, mv.a, mv.passo, forma, |i, r| fundo = fundo.max(alvo[i][0] - r));
            if fundo > tol {
                anota(v, Codigo::InvadeAPeca, "O corte entra {0} mm na peça, perto de X {1} Z {2}.", &[fundo, 2. * mv.a[1], mv.a[0]]);
            }
            let f = mv.passo.map_or(mv.f.min(t.maquina.avanco_max), |p| p * mv.s);
            if f <= 0. {
                anota(v, Codigo::Dados, "Corte sem avanço.", &[]);
                0.
            } else {
                dz.hypot(dr) / f
            }
        };
        fim += duracao * 60.;
        passos.push(PassoT { a: mv.de, b: mv.a, rapido: mv.rapido, passo: mv.passo, op: Some(o.id), linha: mv.linha, fim, forma });
    }
    Some(passos)
}

/// Texto pronto para gravar, ou o que impede.
pub fn exportar(p: &ProgramaTorno, atual: &str) -> Result<String, Vec<Problema>> {
    let mut impede: Vec<Problema> = p.graves().cloned().collect();
    if p.assinatura != atual {
        impede.push(Problema::grave(Codigo::Desatualizada, None, "A peça ou a operação mudou depois do cálculo: calcule de novo.", &[]));
    }
    if impede.is_empty() { Ok(p.gcode.texto.clone()) } else { Err(impede) }
}

/// Malha fechada de um perfil `[z, r]` girado em volta do eixo, para os testes.
#[cfg(test)]
pub(crate) fn revolver(perfil: &[[f64; 2]], n: usize) -> Vec<[P3; 3]> {
    let em = |p: [f64; 2], k: usize| {
        let a = std::f64::consts::TAU * (k % n) as f64 / n as f64;
        [p[1] * a.cos(), p[1] * a.sin(), p[0]]
    };
    let mut v = vec![];
    for w in perfil.windows(2) {
        for k in 0..n {
            let q = [em(w[0], k), em(w[0], k + 1), em(w[1], k + 1), em(w[1], k)];
            for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                v.push(t);
            }
        }
    }
    v
}

#[cfg(test)]
mod testes;
