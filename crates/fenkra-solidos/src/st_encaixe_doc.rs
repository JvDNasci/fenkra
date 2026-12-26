// SPDX-License-Identifier: LGPL-2.1-or-later
//! Corte de encaixe (B155) lido do documento: acha as pontas de membros com tratamento "Encaixe",
//! monta a seção e os eixos de cada membro e chama `st_encaixe::calcular`.
//!
//! Como funciona: o recompute trata cada par de linhas que dividem uma ponta (`shared_end`) com a
//! regra do comando posterior (`joint_rule`). Quando o tratamento é Encaixe, quem continua é o
//! hospedeiro e o outro membro é cortado. Aqui o mesmo par vira dados para a máquina: a curva da
//! ponta cortada contra todos os hospedeiros que chegam ao mesmo nó (o de maior alcance segura a
//! ponta). As opções (parede, orçamento, perpendicular) valem para todas as pontas; a folga vem da
//! regra do canto, a mesma que o 3D já usa.

use crate::st_dobra_corte::Desenho;
use crate::st_encaixe::{calcular, tubo_aberto, CorteEncaixe, Membro, Opcoes, Secao};
use crate::{geo3d, shared_end, t_junction, Ctx, MemberGeom};
use fenkra_core::{CornerMode, Document, FeatureKind, FitOptions, Id, SectionKind};
use std::cell::RefCell;
use std::collections::HashMap;

/// Uma ponta cortada: a curva e os hospedeiros que a seguram.
#[derive(Clone, Debug)]
pub struct PontaEncaixe {
    pub corte: CorteEncaixe,
    /// nó do esqueleto onde a ponta encosta
    pub no: [f64; 3],
    /// direção do eixo do membro cortado, do nó para dentro dele
    pub dir: [f64; 3],
    /// de onde cada hospedeiro vem: (comando, linha)
    pub hospedeiros: Vec<(Id, usize)>,
    /// B574: opções de encaixe do canto (corte normal à parede, referências)
    pub fit: FitOptions,
    /// B574: vão, interferência e espessura da borda desta ponta
    pub validacao: crate::st_boca_lobo::Validacao,
}

/// Um membro reto com encaixe numa ou nas duas pontas.
#[derive(Clone, Debug)]
pub struct MembroComEncaixe {
    pub feature: Id,
    pub linha: usize,
    pub designacao: String,
    /// distância entre os nós das duas pontas
    pub comprimento: f64,
    pub ponta1: Option<PontaEncaixe>,
    pub ponta2: Option<PontaEncaixe>,
}

impl MembroComEncaixe {
    /// O contorno plano do tubo aberto com os encaixes (para DXF e SVG).
    pub fn desenho(&self) -> Desenho {
        let normal = self.pontas().any(|p| p.fit.cut == fenkra_core::FitCut::Normal);
        let titulo = format!("{} · {} · linha {}", if normal { "Boca de lobo normal à parede" } else { "Encaixe" }, self.designacao, self.linha + 1);
        tubo_aberto(&titulo, self.comprimento, self.ponta1.as_ref().map(|p| &p.corte), self.ponta2.as_ref().map(|p| &p.corte))
    }
    /// Comprimento de corte dos encaixes (somando as pontas), em mm.
    pub fn comprimento_de_corte(&self) -> f64 {
        [&self.ponta1, &self.ponta2].into_iter().flatten().map(|p| p.corte.comprimento_corte()).sum()
    }
    pub fn pontas(&self) -> impl Iterator<Item = &PontaEncaixe> {
        [&self.ponta1, &self.ponta2].into_iter().flatten()
    }
}

pub(crate) fn secao_do_membro(kind: SectionKind, g: &MemberGeom) -> Option<Secao> {
    Some(match kind {
        SectionKind::TuboRedondo => Secao::Redonda { d: g.w, t: g.wall },
        SectionKind::BarraRedonda => Secao::Redonda { d: g.w, t: 0. },
        SectionKind::TuboQuadrado | SectionKind::TuboRetangular => Secao::Retangular { b: g.w, h: g.h, t: g.wall },
        SectionKind::BarraQuadrada | SectionKind::BarraChata => Secao::Retangular { b: g.w, h: g.h, t: 0. },
        _ => return None,
    })
}

pub(crate) fn membro(doc: &Document, id: Id, g: &MemberGeom, no: [f64; 3], para_dentro: [f64; 3]) -> Option<Membro> {
    let FeatureKind::StructMember(m) = &doc.feature(id)?.kind else { return None };
    Some(Membro {
        // B176: diâmetro e parede reais do lote, quando anotados
        secao: crate::st_tubo_real::ler(doc, &m.designation).aplicar(secao_do_membro(m.kind, g)?),
        ponto: no,
        x: g.x,
        y: g.y,
        para_dentro,
        // a seção nasce centrada na caixa e `shift` a desloca em relação à linha guia
        centro: [-g.shift[0], -g.shift[1]],
        comprimento: geo3d::dist(g.start, g.end),
    })
}

/// Todas as pontas de membros retos com encaixe, calculadas com `opc` (a folga vem de cada canto).
/// Pontas que não dão curva (seção não suportada, eixos paralelos) ficam de fora.
pub fn encaixes_da_estrutura(doc: &Document, opc: &Opcoes) -> Vec<MembroComEncaixe> {
    let Ok(vars) = doc.eval_params() else { return vec![] };
    let cx = Ctx {
        doc,
        vars,
        qualidade: Default::default(),
        bodies: HashMap::new(),
        sketches: HashMap::new(),
        status: HashMap::new(),
        tools: HashMap::new(),
        memo: RefCell::new(HashMap::new()),
        suportes: Default::default(),
        chave_suportes: 0,
        notes: Default::default(),
        body_sig: HashMap::new(),
        last_sheet: None,
        sheet_maps: vec![],
        cut_outlines: vec![],
        roscas: vec![],
        previas: vec![],
        conformacoes: vec![],
        leve: None,
        relatorios_forma: vec![],
        formas_resolvidas: vec![],
        malhas: HashMap::new(),
        steps: HashMap::new(),
        miter_next: false,
        promoted: RefCell::new(None),
        aviso_cantos: RefCell::new(None),
    };
    let lines = cx.all_member_lines();
    // (linha cortada, índice da ponta) -> hospedeiros e a folga do canto
    type Chave = (usize, bool);
    // o hospedeiro leva junto se a ponta cai no meio dele (junta em T, B387)
    let mut grupos: Vec<(Chave, [f64; 3], [f64; 3], Vec<(usize, bool)>, f64, FitOptions)> = vec![];
    for a in 0..lines.len() {
        for b in a + 1..lines.len() {
            let (la, lb) = (&lines[a], &lines[b]);
            // ponta com ponta: quem continua sai da regra; em T a ponta que chega é sempre a cortada
            let junta = match shared_end(&la.3, &lb.3) {
                Some((p, da, db)) => Some((p, da, db, None)),
                None => match (t_junction(&la.3, &lb.3), t_junction(&lb.3, &la.3)) {
                    (Some((p, da, _)), _) => Some((p, da, [0.; 3], Some(a))),
                    (None, Some((p, db, _))) => Some((p, [0.; 3], db, Some(b))),
                    _ => None,
                },
            };
            let Some((p, da, db, em_t)) = junta else { continue };
            let Ok((modo, a_continua, folga)) = cx.joint_rule((la.0, la.1, la.2), (lb.0, lb.1, lb.2)) else { continue };
            if modo != CornerMode::Encaixe {
                continue;
            }
            let fit = cx.joint_fit((la.0, la.1, la.2), (lb.0, lb.1, lb.2));
            let a_continua = match em_t {
                Some(c) => c == b,
                None => a_continua,
            };
            let (corte, host, dir_corte) = if a_continua { (b, a, db) } else { (a, b, da) };
            if !lines[corte].3.straight || !lines[host].3.straight {
                continue;
            }
            let g = &lines[corte].3;
            let fim = geo3d::dist(p, g.start) >= 1e-4;
            let h = (host, em_t.is_some());
            match grupos.iter_mut().find(|x| x.0 == (corte, fim)) {
                Some(x) => {
                    x.3.push(h);
                    x.4 = x.4.max(folga);
                }
                None => grupos.push(((corte, fim), p, dir_corte, vec![h], folga, fit)),
            }
        }
    }
    let mut out: Vec<MembroComEncaixe> = vec![];
    for ((corte, fim), p, dir, hosts, folga, fit) in grupos {
        let lc = &lines[corte];
        let Some(m) = membro(doc, lc.0, &lc.3, p, dir) else { continue };
        let mut hs = vec![];
        let mut origem = vec![];
        for (h, em_t) in hosts {
            let lh = &lines[h];
            // o hospedeiro se estende do nó para dentro dele; em T ele passa pelo ponto e vale inteiro
            let mh = if em_t {
                membro(doc, lh.0, &lh.3, lh.3.start, lh.3.z)
            } else {
                let para_dentro = if geo3d::dist(p, lh.3.start) < 1e-4 { lh.3.z } else { geo3d::mul(lh.3.z, -1.) };
                membro(doc, lh.0, &lh.3, p, para_dentro)
            };
            if let Some(mh) = mh {
                hs.push(mh);
                origem.push((lh.0, lh.1));
            }
        }
        if hs.is_empty() {
            continue;
        }
        // B574: o corte normal à parede do canto manda nas opções da curva (a mesma do sólido)
        let base = Opcoes { folga, ..*opc };
        // o rasgo no tubo que recebe e a ordem de montagem não mudam a curva da ponta: só eles diferentes
        // do padrão, valem as opções pedidas por quem chamou
        let curva_padrao = FitOptions { slot: Default::default(), ordem: 0, ..fit }.e_padrao();
        let opc_ponta = if curva_padrao { base } else { crate::st_boca_lobo::opcoes_do_fit(&fit, base) };
        let Ok(c) = calcular(&m, &hs, opc_ponta) else { continue };
        let validacao = crate::st_boca_lobo::validar(&c, crate::st_boca_lobo::tolerancia_de_vao(m.secao, opc_ponta.orcamento));
        let ponta = PontaEncaixe { corte: c, no: p, dir, hospedeiros: origem, fit, validacao };
        let desig = match doc.feature(lc.0).map(|f| &f.kind) {
            Some(FeatureKind::StructMember(sm)) => format!("{} {}", sm.family, sm.designation),
            _ => String::new(),
        };
        let slot = match out.iter_mut().find(|x| x.feature == lc.0 && x.linha == lc.1) {
            Some(x) => x,
            None => {
                out.push(MembroComEncaixe { feature: lc.0, linha: lc.1, designacao: desig, comprimento: m.comprimento, ponta1: None, ponta2: None });
                out.last_mut().unwrap()
            }
        };
        if fim {
            slot.ponta2 = Some(ponta);
        } else {
            slot.ponta1 = Some(ponta);
        }
    }
    out
}
