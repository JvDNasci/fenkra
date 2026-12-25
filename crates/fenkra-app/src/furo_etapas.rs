// SPDX-License-Identifier: LGPL-2.1-or-later
//! B495: o painel de furo em duas etapas (tipo e posições), as cotas dos centros clicados e as
//! opções da última vez.

use crate::i18n::tr;
use eframe::egui;
use fenkra_core::{Document, Extent, FeatureKind, Hole, HoleKind, PointRef};
use fenkra_solidos::furo_norma::{aplicar_norma, ler_escolha};
use std::cell::RefCell;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Etapa {
    Tipo,
    Posicoes,
}

thread_local! {
    static ULTIMO: RefCell<Option<Hole>> = const { RefCell::new(None) };
}

/// Os dois botões do topo do painel; lembra a etapa de cada furo enquanto o programa está aberto.
pub fn escolher(ui: &mut egui::Ui, idx: usize) -> Etapa {
    let id = egui::Id::new(("etapa_do_furo", idx));
    let mut e = ui.data(|d| d.get_temp::<Etapa>(id)).unwrap_or(Etapa::Tipo);
    ui.horizontal(|ui| {
        for (et, nome, dica) in [(Etapa::Tipo, "1. Tipo", "Norma, tipo, tamanho, ajuste e profundidade do furo."), (Etapa::Posicoes, "2. Posições", "Onde furar: clique na peça ou use os pontos de um sketch. Cada ponto é um furo.")] {
            if ui.selectable_label(e == et, tr(nome)).on_hover_text(tr(dica)).clicked() {
                e = et;
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(id, e));
    e
}

/// Qual cabeça o rebaixo recebe.
pub fn cabeca(ui: &mut egui::Ui, sextavada: &mut bool) {
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Cabeça"));
        ui.radio_value(sextavada, false, tr("Allen")).on_hover_text(tr("Parafuso de cabeça cilíndrica com sextavado interno: o rebaixo é justo na cabeça. Ex.: M6 tem Ø11."));
        ui.radio_value(sextavada, true, tr("Sextavada")).on_hover_text(tr("Parafuso de cabeça sextavada: o rebaixo é maior, para caber a chave soquete. O diâmetro é uma sugestão: confira o da sua chave."));
    });
    if *sextavada {
        ui.label(egui::RichText::new(tr("sugestão: confira o diâmetro da sua chave soquete")).weak().small())
            .on_hover_text(tr("O diâmetro do rebaixo não vem de norma: é um valor de partida, que pode ser editado. A profundidade usa a altura da cabeça da ISO 4017."));
    }
}

/// Cotas dos centros que foram clicados na peça (os de sketch ou de geometria são cotados lá).
pub fn cotas(ui: &mut egui::Ui, pts: &mut [PointRef]) {
    if !pts.iter().any(|p| posicao(p).is_some()) {
        return;
    }
    ui.label(tr("Cotas das posições"));
    for (i, p) in pts.iter_mut().enumerate() {
        let Some(mut q) = posicao(p) else { continue };
        let mut mudou = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{} {}", tr("Ponto"), i + 1));
            for (eixo, v) in ["X ", "Y ", "Z "].into_iter().zip(q.iter_mut()) {
                mudou |= ui
                    .add(crate::ui_ext::dv(v).prefix(eixo).speed(0.5).dica("Coordenada do centro do furo, em mm. O furo continua sendo levado até a superfície da peça. Exemplo: 25."))
                    .changed();
            }
        });
        if mudou {
            // a chave da face vale para o lugar antigo: o próximo cálculo acha a do novo
            *p = PointRef::Fixed(q);
        }
    }
}

/// Posição de um centro clicado na peça (o clique na face vira referência à face no primeiro cálculo).
fn posicao(p: &PointRef) -> Option<[f64; 3]> {
    match p {
        PointRef::Fixed(q) => Some(*q),
        PointRef::OnFace { point, .. } => Some(*point),
        _ => None,
    }
}

/// Guarda as opções do furo mostrado no painel.
pub fn lembrar(h: &Hole) {
    ULTIMO.with(|u| *u.borrow_mut() = Some(h.clone()));
}

/// Furo novo com as opções do último furo da peça (ou do último painel aberto). `tudo`: comando
/// "Furo"; os comandos de rebaixo, escareado e rosca mantêm o tipo deles e só herdam tamanho e ajuste.
pub fn opcoes_da_ultima_vez(doc: &Document, novo: &mut Hole, tudo: bool) {
    let ultimo = doc.features.iter().rev().find_map(|f| match &f.kind {
        FeatureKind::Hole(h) => Some(h.clone()),
        _ => None,
    });
    let Some(u) = ultimo.or_else(|| ULTIMO.with(|u| u.borrow().clone())) else { return };
    if tudo {
        novo.kind = u.kind;
        novo.diameter = u.diameter;
        novo.thread = u.thread;
        novo.thread_modeled = u.thread_modeled;
        novo.standard = u.standard;
        novo.tip = u.tip;
        novo.taper = u.taper;
        novo.left_hand = u.left_hand;
        // término que aponta para um elemento não se copia: o alvo é daquele furo
        if matches!(u.depth, Extent::Blind(_) | Extent::ThroughAll | Extent::UpToNext | Extent::UpToLast) {
            novo.depth = u.depth;
        }
        novo.extra = u.extra;
        novo.extra.thread_start_ref = None;
    } else if u.standard.is_some() {
        let cabeca = match novo.kind {
            HoleKind::Rebaixado { .. } => 1,
            HoleKind::Escareado { .. } => 2,
            HoleKind::Contrafurado { .. } => 4,
            HoleKind::Simples => 0,
        };
        let roscado = novo.thread.is_some();
        aplicar_norma(novo, &ler_escolha(u.standard.as_deref()), cabeca, roscado);
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use fenkra_core::Id;

    fn furo() -> Hole {
        Hole { sketch: Id(1), kind: HoleKind::Simples, diameter: "6.6".into(), depth: Extent::ThroughAll, thread: None, thread_modeled: false, standard: Some("M6 passagem normal".into()), points: vec![], dir: None, reverse: false, tip: None, taper: "0".into(), left_hand: false, extra: Default::default() }
    }

    #[test]
    fn furo_novo_abre_com_o_tamanho_e_o_ajuste_do_ultimo() {
        let mut d = Document::new("u");
        let mut a = furo();
        assert!(aplicar_norma(&mut a, &ler_escolha(Some("ISO métrica grossa|M8x1.25|folgado")), 0, false));
        d.add_feature(FeatureKind::Hole(a));
        let mut b = furo();
        opcoes_da_ultima_vez(&d, &mut b, true);
        assert_eq!(b.diameter, "10");
        let mut c = furo();
        c.kind = HoleKind::Rebaixado { diameter: "11".into(), depth: "6.4".into() };
        opcoes_da_ultima_vez(&d, &mut c, false);
        assert_eq!(c.kind, HoleKind::Rebaixado { diameter: "15".into(), depth: "8.6".into() });
    }
}
