// SPDX-License-Identifier: LGPL-2.1-or-later
//! Imagem da vista 3D para a área de transferência, com fundo do tema ou transparente. A leitura da
//! placa espera o quadro terminar: roda só quando a pessoa pede.

use crate::render::Viewport;
use eframe::egui::{Color32, ColorImage};
use eframe::egui_wgpu::{self, wgpu};

/// Valor (0 a 1) que a vista mostra para um byte da textura. A textura é sRGB e a interface a lê sem
/// reconverter, então o que se vê é o valor decodificado.
fn mostrado(b: u8) -> f32 {
    let x = b as f32 / 255.;
    if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
}

/// Pixel da textura (cor já multiplicada pela opacidade) em cor solta.
fn pixel(p: [u8; 4]) -> Color32 {
    if p[3] == 0 {
        return Color32::TRANSPARENT;
    }
    let a = p[3] as f32 / 255.;
    let c = |b: u8| (mostrado(b) / a * 255.).round().clamp(0., 255.) as u8;
    Color32::from_rgba_unmultiplied(c(p[0]), c(p[1]), c(p[2]), p[3])
}

/// Tira o enchimento de cada linha (a placa exige linhas múltiplas de 256 bytes).
fn montar(bytes: &[u8], w: usize, h: usize, linha: usize) -> ColorImage {
    let mut px = Vec::with_capacity(w * h);
    for l in bytes.chunks(linha).take(h) {
        px.extend(l[..w * 4].chunks_exact(4).map(|p| pixel([p[0], p[1], p[2], p[3]])));
    }
    ColorImage::new([w, h], px)
}

/// Lê o último quadro desenhado pela vista.
pub fn ler(vp: &Viewport, rs: &egui_wgpu::RenderState) -> Result<ColorImage, String> {
    let (tex, [w, h]) = vp.quadro().ok_or("a vista ainda não foi desenhada")?;
    let linha = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buf = rs.device.create_buffer(&wgpu::BufferDescriptor { label: Some("copiar_vista"), size: linha as u64 * h as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let mut enc = rs.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo { texture: tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(linha), rows_per_image: Some(h) } },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    rs.queue.submit([enc.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buf.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    rs.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
    rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let dados = buf.slice(..).get_mapped_range().map_err(|e| e.to_string())?;
    Ok(montar(&dados, w as usize, h as usize, linha as usize))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opaco_transparente_e_meio() {
        assert_eq!(pixel([255, 255, 255, 255]), Color32::WHITE);
        assert_eq!(pixel([9, 9, 9, 0]), Color32::TRANSPARENT);
        // byte 188 decodifica para 0,5029: 128 de 255
        assert_eq!(pixel([188, 188, 188, 255]), Color32::from_rgb(128, 128, 128));
        // branco a 50 %: cor multiplicada 0,5 (byte 188) com opacidade 128 volta a branco
        let [r, _, _, a] = pixel([188, 188, 188, 128]).to_srgba_unmultiplied();
        assert!(r >= 254 && a == 128, "{r} {a}");
    }

    #[test]
    fn o_enchimento_da_linha_fica_fora() {
        // 1 × 2 pixels em linhas de 8 bytes: os 4 últimos de cada uma são enchimento
        let b = [255, 255, 255, 255, 7, 7, 7, 7, 0, 0, 0, 255, 7, 7, 7, 7];
        let i = montar(&b, 1, 2, 8);
        assert_eq!(i.size, [1, 2]);
        assert_eq!(i.pixels, [Color32::WHITE, Color32::BLACK]);
    }

    #[test]
    fn textos_com_traducao() {
        for t in ["Copiar a imagem da vista", "Copiar a imagem da vista   Alt+I", "Copiar a imagem com fundo transparente", "Imagem da vista copiada. Cole com Ctrl+V.", "Não foi possível copiar a imagem da vista:", "Abra uma peça ou montagem: a folha de desenho sai por Exportar."] {
            assert!(crate::i18n::tem_traducao(t), "{t}");
        }
    }
}
