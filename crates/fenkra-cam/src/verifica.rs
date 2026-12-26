// SPDX-License-Identifier: LGPL-2.1-or-later
//! Verificação de segurança do programa lido de volta. Tudo aqui parte do texto do G-code.
//!
//! Duas contas se completam. O mapa de alturas acompanha o material no tempo e pega o rápido e o cabo
//! que batem no que ainda está lá. A invasão da peça usa áreas exatas: a faixa varrida pela ferramenta em
//! cada altura contra a sombra da peça acima dela, então não depende do tamanho da célula.

use crate::geo::{self, P2, P3};
use crate::interprete::{Leitura, Lido};
use crate::preparo::Montado;
use crate::problema::{curto, Codigo, Problema};
use crate::protecao::Protecao;
use crate::simula::{segmentos, Mapa, Ponta};
use crate::superficie::{invade, Queda};
use fenkra_core::cam::{Maquina, Operacao, TipoFerramenta, TipoMaquina, TipoOp};
use std::collections::BTreeMap;

pub struct Contexto<'a> {
    pub montado: &'a Montado,
    pub maquina: &'a Maquina,
    pub protecao: &'a Protecao,
    /// peça nas coordenadas da máquina
    pub tris: &'a [[P3; 3]],
    /// operações do programa, na ordem
    pub ops: &'a [&'a Operacao],
    pub op_da_linha: &'a [Option<u32>],
    /// folga lateral e em Z antes de acusar invasão (mm)
    pub tolerancia: f64,
}

impl Contexto<'_> {
    /// Operação dona da linha; linha do cabeçalho vale a primeira, do rodapé a última.
    fn op(&self, linha: u32) -> Option<&Operacao> {
        let k = (linha as usize).saturating_sub(1).min(self.op_da_linha.len());
        match self.op_da_linha.get(k).copied().flatten() {
            Some(id) => self.ops.iter().copied().find(|o| o.id == id),
            None if self.op_da_linha[..k].iter().any(Option::is_some) => self.ops.last().copied(),
            None => self.ops.first().copied(),
        }
    }
}

/// Um aviso por operação e texto: o primeiro ponto basta para achar o erro.
fn anotar(v: &mut Vec<Problema>, p: Problema) {
    if !v.iter().any(|x| x.op == p.op && x.codigo == p.codigo && x.texto == p.texto) {
        v.push(p);
    }
}

/// Máquina e valores que não dependem do caminho.
pub fn dados(maq: &Maquina, o: &Operacao) -> Vec<Problema> {
    let id = Some(o.id);
    let mut v = vec![];
    if (o.ferramenta.tipo == TipoFerramenta::Feixe) != (maq.tipo == TipoMaquina::CorteTermico) {
        v.push(Problema::grave(Codigo::Dados, id, "A ferramenta não é desta máquina: laser e plasma pedem máquina de corte, fresa e broca pedem fresadora.", &[]));
    }
    if o.corte.rpm > maq.rpm_max + 1e-6 || o.corte.rpm < maq.rpm_min - 1e-6 {
        v.push(Problema::grave(Codigo::Dados, id, "S {0} está fora da faixa da máquina ({1} a {2}).", &[o.corte.rpm, maq.rpm_min, maq.rpm_max]));
    }
    if o.corte.avanco > maq.avanco_max[0] + 1e-6 || o.corte.avanco_z > maq.avanco_max[1] + 1e-6 {
        v.push(Problema::aviso(Codigo::Ajuste, id, "O avanço passa do máximo da máquina, que vai limitar a velocidade.", &[]));
    }
    v
}

/// Confere o programa e devolve os problemas e o material que sobra. `None` = cancelado.
pub fn verificar(l: &Leitura, cx: &Contexto, mut mapa: Mapa, cancelado: &dyn Fn() -> bool) -> Option<(Vec<Problema>, Mapa)> {
    let mut v = l.problemas.clone();
    let m = cx.montado;
    let topo = m.bloco.max[2];
    let mut mais_fundo = (f64::MAX, None);
    for mv in &l.movs {
        if cancelado() {
            return None;
        }
        let Some(o) = cx.op(mv.linha) else { continue };
        let (id, f) = (Some(o.id), &o.ferramenta);
        let feixe = f.tipo == TipoFerramenta::Feixe;
        let anota = |v: &mut Vec<Problema>, c, t, a: &[f64]| anotar(v, Problema::grave(c, id, t, a).na_linha(mv.linha));
        let nan = |p: &P3, e: std::ops::Range<usize>| p[e].iter().any(|x| x.is_nan());
        // eixo desconhecido que recebe valor também anda
        let anda_xy = (0..2).any(|e| !mv.a[e].is_nan() && mv.a[e] != mv.de[e]);
        if mv.rapido {
            if mv.ligado && feixe {
                anota(&mut v, Codigo::CorteDesligado, "Movimento rápido com o feixe ligado.", &[]);
            }
            // a primeira ordem depois de ligar ou trocar tem de ser subir em Z
            if mv.a[2].is_nan() || (mv.de[2].is_nan() && (anda_xy || mv.a[2] < topo)) {
                anota(&mut v, Codigo::PosicaoDesconhecida, "Movimento sem altura conhecida: suba em Z antes de andar em X e Y.", &[]);
                continue;
            }
            let z = if mv.de[2].is_nan() { mv.a[2] } else { mv.a[2].min(mv.de[2]) };
            // o rápido em XY não anda em linha reta em toda máquina: só vale acima do bloco inteiro
            if anda_xy && z < topo - 1e-6 {
                anota(&mut v, Codigo::RapidoNoMaterial, "Movimento rápido em X e Y abaixo do topo do bloco (Z {0}).", &[z]);
                continue;
            }
            if nan(&mv.a, 0..2) || nan(&mv.de, 0..2) {
                if z < topo {
                    anota(&mut v, Codigo::PosicaoDesconhecida, "Movimento sem altura conhecida: suba em Z antes de andar em X e Y.", &[]);
                }
                continue;
            }
            if feixe {
                continue;
            }
            if mv.a[2] < mv.de[2] && mv.a[2] < m.bloco.min[2] - 1e-6 {
                anota(&mut v, Codigo::RapidoNoMaterial, "Movimento rápido desce abaixo do fundo do bloco (Z {0}): a ferramenta pode bater na mesa.", &[mv.a[2]]);
            }
            let p = Ponta::de(f);
            if mapa.toca(mv.de, mv.a, Ponta { raio: (p.raio - 0.01).max(0.01), ..p }, 0.) {
                anota(&mut v, Codigo::RapidoNoMaterial, "Movimento rápido dentro do material em X {0} Y {1} Z {2}.", &mv.a);
            }
            cabo(&mapa, mv.de, mv.a, o, topo, mv, &mut v);
            continue;
        }
        if nan(&mv.a, 0..3) || nan(&mv.de, 0..3) {
            anota(&mut v, Codigo::PosicaoDesconhecida, "Corte sem posição de partida conhecida.", &[]);
            continue;
        }
        if !mv.ligado || mv.s <= 0. {
            anota(&mut v, Codigo::CorteDesligado, "Movimento de corte com o fuso ou o feixe desligado.", &[]);
        }
        if feixe {
            continue;
        }
        let z = mv.a[2].min(mv.de[2]);
        if z < mais_fundo.0 {
            mais_fundo = (z, id);
        }
        // acabamento com esfera em material alto quebra a ferramenta
        if let TipoOp::Superficie { camadas: false, .. } = o.tipo {
            let h = mapa.profundidade(mv.de, mv.a, Ponta::de(f));
            if h > 1.6 * o.corte.passe_z + 0.05 {
                anotar(&mut v, Problema::aviso(Codigo::Ajuste, id, "A ponta esférica encontra {0} mm de material de uma vez e o passe é de {1} mm: ligue as camadas ou desbaste antes.", &[h, o.corte.passe_z]).na_linha(mv.linha));
            }
        }
        for (a, b) in segmentos(mv) {
            mapa.cortar(a, b, Ponta::de(f));
            cabo(&mapa, a, b, o, topo, mv, &mut v);
        }
    }
    if mais_fundo.0 < m.bloco.min[2] - 1e-6 {
        anotar(&mut v, Problema::aviso(Codigo::AbaixoDoBloco, mais_fundo.1, "O corte passa {0} mm abaixo do bloco: ponha uma placa de sacrifício embaixo.", &[m.bloco.min[2] - mais_fundo.0]));
    }
    curso(l, cx, &mut v);
    for o in cx.ops {
        if cancelado() {
            return None;
        }
        if o.ferramenta.tipo == TipoFerramenta::Esferica {
            invasao_da_esfera(l, cx, o, &mut v, cancelado)?;
        } else {
            invasao(l, cx, o, &mut v);
        }
    }
    Some((v, mapa))
}

/// Cabo e porta-ferramenta contra o que ainda há de material.
fn cabo(mapa: &Mapa, a: P3, b: P3, o: &Operacao, topo: f64, mv: &Lido, v: &mut Vec<Problema>) {
    let f = &o.ferramenta;
    let z = a[2].min(b[2]);
    for (d, sobe, t) in [
        (f.cabo_diametro, f.corte_util, "O cabo da ferramenta bate no material em X {0} Y {1} Z {2}."),
        (f.suporte_diametro, f.balanco, "O porta-ferramenta bate no material em X {0} Y {1} Z {2}."),
    ] {
        // cabo da mesma grossura passa no rasgo; o que é fundo demais já está na conta do comprimento
        if d <= f.diametro + 0.01 || z + sobe >= topo {
            continue;
        }
        if mapa.toca(a, b, Ponta::reta(0.5 * d - 0.01), sobe) {
            anotar(v, Problema::grave(Codigo::CaboNoMaterial, Some(o.id), t, &b).na_linha(mv.linha));
        }
    }
}

fn curso(l: &Leitura, cx: &Contexto, v: &mut Vec<Problema>) {
    let maq = cx.maquina;
    let mut ext = [[(f64::MAX, 0), (f64::MIN, 0)]; 3];
    for m in &l.movs {
        // o arco pode passar da ponta: valem as cordas
        for p in segmentos(m).iter().map(|(_, b)| b) {
            for (e, x) in ext.iter_mut().enumerate() {
                if p[e] < x[0].0 {
                    x[0] = (p[e], m.linha);
                }
                if p[e] > x[1].0 {
                    x[1] = (p[e], m.linha);
                }
            }
        }
    }
    let quem = |k: u32| cx.op(k).map(|o| o.id);
    for (e, [lo, hi]) in ext.into_iter().enumerate() {
        let eixo = ["X", "Y", "Z"][e];
        if hi.0 < lo.0 {
            continue;
        }
        if hi.0 - lo.0 > maq.curso[e] + 1e-6 {
            let mut p = Problema::grave(Codigo::ForaDoCurso, quem(hi.1), "O programa anda {1} mm em {0} e a máquina só tem {2} mm de curso.", &[]).na_linha(hi.1);
            p.args = vec![eixo.into(), curto(hi.0 - lo.0), curto(maq.curso[e])];
            v.push(p);
        } else if let Some(z) = maq.zero_na_maquina {
            for (x, k) in [lo, hi] {
                if x + z[e] < -1e-6 || x + z[e] > maq.curso[e] + 1e-6 {
                    let mut p = Problema::grave(Codigo::ForaDoCurso, quem(k), "{0} {1} sai do curso da máquina com o zero da peça onde está.", &[]).na_linha(k);
                    p.args = vec![eixo.into(), curto(x)];
                    v.push(p);
                }
            }
        }
    }
}

/// Ponta esférica: em cada ponto do caminho lido, a esfera menos a folga não pode entrar na malha da peça.
fn invasao_da_esfera(l: &Leitura, cx: &Contexto, o: &Operacao, v: &mut Vec<Problema>, cancelado: &dyn Fn() -> bool) -> Option<()> {
    let r = 0.5 * o.ferramenta.diametro;
    let q = Queda::nova(cx.tris, r);
    for m in l.movs.iter().filter(|m| m.de.iter().chain(&m.a).all(|x| x.is_finite()) && cx.op(m.linha).is_some_and(|x| x.id == o.id)) {
        if cancelado() {
            return None;
        }
        for (a, b) in segmentos(m) {
            if let Some(p) = invade(&q, a, b, r, cx.tolerancia) {
                anotar(v, Problema::grave(Codigo::InvadeAPeca, Some(o.id), "O corte entra na peça em X {0} Y {1} Z {2}.", &p).na_linha(m.linha));
                return Some(());
            }
        }
    }
    Some(())
}

/// A faixa varrida em cada altura não pode cobrir a sombra da peça acima dela.
fn invasao(l: &Leitura, cx: &Contexto, o: &Operacao, v: &mut Vec<Problema>) {
    let p = Ponta::de(&o.ferramenta);
    let feixe = o.ferramenta.tipo == TipoFerramenta::Feixe;
    let base = cx.montado.peca.min[2] + 1e-3;
    let cortes: Vec<&Lido> = l.movs.iter().filter(|m| !m.rapido && m.de.iter().chain(&m.a).all(|x| x.is_finite()) && cx.op(m.linha).is_some_and(|x| x.id == o.id)).collect();
    let mil = |z: f64| (z * 1000.).round() as i64;
    // alturas dos passes planos: a rampa conta na do passe em que termina
    let mut planos: Vec<i64> = cortes.iter().filter(|m| m.de[2] == m.a[2]).map(|m| mil(m.a[2])).collect();
    planos.sort_unstable();
    planos.dedup();
    let mut por_altura: BTreeMap<i64, Vec<Vec<P2>>> = BTreeMap::new();
    let mut anterior: Option<(i64, P3)> = None;
    for m in &cortes {
        let zmin = mil(m.de[2].min(m.a[2]));
        let z = if feixe { mil(base) } else { planos[..planos.partition_point(|p| *p <= zmin)].last().copied().unwrap_or(zmin) };
        let linhas = por_altura.entry(z).or_default();
        if anterior != Some((z, m.de)) || linhas.is_empty() {
            linhas.push(vec![[m.de[0], m.de[1]]]);
        }
        if let Some(l) = linhas.last_mut() {
            l.extend(segmentos(m).into_iter().map(|(_, b)| [b[0], b[1]]));
        }
        anterior = Some((z, m.a));
    }
    let tol = cx.tolerancia;
    // de cima para baixo: a primeira invasão no tempo costuma ser a mais alta
    for (z, linhas) in por_altura.iter().rev() {
        let z = *z as f64 / 1000.;
        // broca: o cone em quatro alturas, com o raio que ele tem em cada uma
        let fatias: Vec<(f64, f64)> = if p.cone > 0. { (1..=4).map(|k| 0.25 * f64::from(k) * p.raio).map(|r| (r, z + r * p.cone)).collect() } else { vec![(p.raio, z)] };
        for (r, zf) in fatias {
            let sombra = cx.protecao.acima(if feixe { base } else { zf + tol });
            // corte mais fino que a tolerância ainda conta pela linha do centro
            let dentro = geo::intersectar(&geo::varrer(linhas, (r - tol).max(0.005)), &sombra);
            if geo::area(&dentro) <= 0.005 {
                continue;
            }
            let q = dentro.iter().max_by(|a, b| geo::area_laco(a).total_cmp(&geo::area_laco(b))).map_or([0.; 2], |l| l[0]);
            // primeiro corte que chega a esse ponto nessa altura
            let linha = cortes.iter().find(|m| (feixe || m.de[2].min(m.a[2]) <= z + 1e-3) && segmentos(m).iter().any(|(a, b)| ao_segmento(q, [a[0], a[1]], [b[0], b[1]]) <= r)).map(|m| m.linha);
            anotar(v, Problema { linha, ..Problema::grave(Codigo::InvadeAPeca, Some(o.id), "O corte entra na peça em X {0} Y {1} Z {2}.", &[q[0], q[1], zf]) });
            return;
        }
    }
}

fn ao_segmento(p: P2, a: P2, b: P2) -> f64 {
    let (d, u) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 0. { ((u[0] * d[0] + u[1] * d[1]) / l2).clamp(0., 1.) } else { 0. };
    geo::dist(p, [a[0] + d[0] * t, a[1] + d[1] * t])
}
