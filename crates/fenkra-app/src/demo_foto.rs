// SPDX-License-Identifier: LGPL-2.1-or-later
//! `FENKRA_DEMO_FOTO=<arquivo.png>`: grava a janela depois de alguns segundos e fecha o programa. Serve
//! para conferir mudança visual sem depender do que está na tela.

use eframe::egui;
use std::sync::atomic::{AtomicBool, Ordering};

/// Segundos até a foto: a abertura, a composição e a primeira cena precisam ter passado.
const ESPERA: f64 = 9.;

pub fn quadro(ctx: &egui::Context, estado: impl FnOnce() -> serde_json::Value) {
    crate::demo_dica::quadro(ctx);
    static LIGADA: std::sync::Once = std::sync::Once::new();
    LIGADA.call_once(|| crate::confere_textos::ligar(ctx));
    let Ok(arquivo) = std::env::var("FENKRA_DEMO_FOTO") else { return };
    static FEITA: AtomicBool = AtomicBool::new(false);
    ctx.request_repaint();
    // montagem grande pede mais tempo: `FENKRA_DEMO_FOTO_ESPERA=<segundos>`
    let espera = std::env::var("FENKRA_DEMO_FOTO_ESPERA").ok().and_then(|v| v.parse().ok()).unwrap_or(ESPERA);
    if ctx.input(|i| i.time) > espera && !FEITA.swap(true, Ordering::Relaxed) {
        // o que a tela mostra, em texto, para a validação conferir que o painel abriu (B431)
        let _ = std::fs::write(format!("{arquivo}.estado.json"), estado().to_string());
        ctx.request_screenshot(move |img| {
            crate::confere_textos::gravar(&arquivo);
            let [w, h] = img.size;
            let mut bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
            // FENKRA_DEMO_SIMULAR=protanopia|deuteranopia|tritanopia: grava a captura como essa visão a veria (B321)
            let def = match std::env::var("FENKRA_DEMO_SIMULAR").as_deref() {
                Ok("protanopia") => Some(crate::acessibilidade::Deficiencia::Protanopia),
                Ok("deuteranopia") => Some(crate::acessibilidade::Deficiencia::Deuteranopia),
                Ok("tritanopia") => Some(crate::acessibilidade::Deficiencia::Tritanopia),
                _ => None,
            };
            if let Some(d) = def {
                crate::acessibilidade::simular_quadro(&mut bytes, d);
            }
            if let Some(b) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                let _ = b.save(&arquivo);
            }
            std::process::exit(0);
        });
    }
}

/// `FENKRA_DEMO_APARENCIA=preto|branco|<RRGGBB>` pinta a peça aberta com essa cor, para conferir o
/// contraste dela com o fundo do tema (B425). `FENKRA_DEMO_TEMA` escolhe o tema.
pub fn aparencia(doc: &mut fenkra_core::Document) {
    furo(doc);
    let Ok(v) = std::env::var("FENKRA_DEMO_APARENCIA") else { return };
    let cor = match v.as_str() {
        "preto" => [12, 12, 14],
        "branco" => [250, 250, 250],
        hex => {
            let n = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0x808080);
            [(n >> 16) as u8, (n >> 8) as u8, n as u8]
        }
    };
    doc.appearance = Some(fenkra_core::Appearance { color: cor, finish: fenkra_core::Finish::Acetinado, texture: None });
}

/// `FENKRA_DEMO_FURO=escareado|contrafurado|simples` troca o tipo dos furos da peça aberta antes de
/// abri-los com `FENKRA_ABRIR`, para a captura ver os campos do tipo logo abaixo dele (B360).
fn furo(doc: &mut fenkra_core::Document) {
    use fenkra_core::{FeatureKind, HoleKind};
    let Ok(v) = std::env::var("FENKRA_DEMO_FURO") else { return };
    let tipo = match v.as_str() {
        "escareado" => HoleKind::Escareado { diameter: "12".into(), angle: "90".into() },
        "contrafurado" => HoleKind::Contrafurado { diameter: "11".into(), depth: "4".into(), angle: "90".into() },
        _ => HoleKind::Simples,
    };
    for f in doc.features.iter_mut() {
        if let FeatureKind::Hole(h) = &mut f.kind {
            h.kind = tipo.clone();
        }
    }
}

/// `FENKRA_DEMO_APRESENTACAO=1` esconde a origem (planos e eixos) da peça aberta, como se prepara uma
/// captura para apresentação: sem ela, os três planos cruzados cobrem a peça e a árvore (B430).
pub fn apresentacao(doc: &mut fenkra_core::Document) {
    if std::env::var("FENKRA_DEMO_APRESENTACAO").is_ok_and(|v| v != "0") {
        doc.origin_visible = false;
    }
}

/// O mesmo para a montagem aberta: a origem dela também cruzava o kart inteiro nas capturas.
pub fn apresentacao_montagem(a: &mut fenkra_montagem::Assembly) {
    if std::env::var("FENKRA_DEMO_APRESENTACAO").is_ok_and(|v| v != "0") {
        a.origem_oculta = true;
    }
}
