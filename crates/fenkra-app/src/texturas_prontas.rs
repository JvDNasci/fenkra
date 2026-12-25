// SPDX-License-Identifier: LGPL-2.1-or-later
//! Texturas que vêm com o Fenkra (mapas de cor CC0 do ambientCG, reduzidos a 512 px). O documento
//! guarda só o nome (`embutida:<id>`), então a peça abre igual em qualquer máquina.

use crate::i18n::tr;
use eframe::egui;
use fenkra_core::{Appearance, Document, Finish, TextureRef};

pub struct Pronta {
    pub id: &'static str,
    pub nome: &'static str,
    /// tamanho de uma repetição sugerido, em mm
    pub escala: f64,
    pub acabamento: Finish,
    jpg: &'static [u8],
}

macro_rules! pronta {
    ($id:literal, $nome:literal, $escala:literal, $ac:ident) => {
        Pronta { id: $id, nome: $nome, escala: $escala, acabamento: Finish::$ac, jpg: include_bytes!(concat!("../assets/texturas/", $id, ".jpg")) }
    };
}

pub const PRONTAS: [Pronta; 4] = [
    pronta!("wood049", "Madeira", 300., Acetinado),
    pronta!("metal009", "Aço escovado", 100., MetalEscovado),
    pronta!("metalplates006", "Chapa de revestimento", 500., MetalEscovado),
    pronta!("paintedmetal001", "Pintura desgastada", 300., Acetinado),
];

fn achar(caminho: &str) -> Option<&'static Pronta> {
    let id = caminho.strip_prefix("embutida:")?;
    PRONTAS.iter().find(|p| p.id == id)
}

/// Pixels RGBA da textura embutida, no tamanho que a placa de vídeo usa.
pub fn imagem(caminho: &str) -> Option<Vec<u8>> {
    let img = image::load_from_memory(achar(caminho)?.jpg).ok()?.to_rgba8();
    Some(image::imageops::resize(&img, 512, 512, image::imageops::FilterType::Triangle).into_raw())
}

/// Põe a textura na peça (cor branca, para a imagem sair pura). Reaproveita a que já existe e
/// respeita o limite de oito texturas do documento.
pub fn aplicar(doc: &mut Document, p: &Pronta) {
    let caminho = format!("embutida:{}", p.id);
    let i = match doc.textures.iter().position(|t| t.path == caminho) {
        Some(i) => i,
        None if doc.textures.len() < 8 => {
            doc.textures.push(TextureRef { name: tr(p.nome).to_string(), path: caminho, scale: p.escala });
            doc.textures.len() - 1
        }
        None => return,
    };
    doc.appearance = Some(Appearance { color: [255, 255, 255], finish: p.acabamento, texture: Some(i as u8) });
}

fn miniatura(ctx: &egui::Context, p: &Pronta) -> Option<egui::TextureHandle> {
    let chave = egui::Id::unique(("textura_pronta", p.id));
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(chave)) {
        return Some(t);
    }
    let img = image::load_from_memory(p.jpg).ok()?.thumbnail(192, 192).to_rgba8();
    let cor = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
    let t = ctx.load_texture(p.id, cor, Default::default());
    ctx.data_mut(|d| d.insert_temp(chave, t.clone()));
    Some(t)
}

/// Fileira de amostras clicáveis, com a imagem ampliada na dica.
pub(crate) fn amostras(ui: &mut egui::Ui, doc: &mut Document) {
    ui.label(egui::RichText::new(tr("Texturas prontas")).strong().small());
    ui.horizontal_wrapped(|ui| {
        for p in &PRONTAS {
            let Some(t) = miniatura(ui.ctx(), p) else { continue };
            let r = ui.add(egui::Button::image(egui::load::SizedTexture::new(t.id(), [44., 44.])));
            let r = r.on_hover_ui(|ui| {
                ui.strong(tr(p.nome));
                ui.image(egui::load::SizedTexture::new(t.id(), [160., 160.]));
                ui.label(tr("Clique para aplicar na peça"));
            });
            if r.clicked() {
                aplicar(doc, p);
            }
        }
    });
    ui.label(egui::RichText::new(tr("Clique numa amostra para vestir a peça; o tamanho da repetição muda na lista abaixo.")).weak().small());
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn toda_textura_pronta_abre_e_aplica_uma_vez() {
        let mut doc = Document::new("peça");
        for p in &PRONTAS {
            assert_eq!(imagem(&format!("embutida:{}", p.id)).unwrap().len(), 512 * 512 * 4, "{}", p.id);
            aplicar(&mut doc, p);
            aplicar(&mut doc, p);
        }
        assert_eq!(doc.textures.len(), PRONTAS.len());
        assert_eq!(doc.appearance.unwrap().texture, Some(3));
        assert!(imagem("textura.png").is_none());
    }
}
