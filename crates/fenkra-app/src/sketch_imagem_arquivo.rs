// SPDX-License-Identifier: LGPL-2.1-or-later
//! Leitura segura da imagem de referência do sketch (ADR 0154).
//!
//! O arquivo vem de fora, seja do disco, seja de um projeto recebido de outra pessoa. As duas entradas
//! passam por aqui: tipo pelo conteúdo e não pela extensão, tamanho do arquivo e dimensões conferidos
//! antes de decodificar. O que vai para o projeto é sempre regravado: sai menor e sem os dados que a
//! câmera guarda na foto, como o lugar.

use fenkra_core::sketch_imagem::ImagemEmbutida;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use std::io::Cursor;
use std::path::Path;

/// Maior arquivo aceito, em bytes.
const MAX_ARQUIVO: u64 = 40 * 1024 * 1024;
/// Maior lado e maior área aceitos, em pixels.
const MAX_LADO: u32 = 16_000;
const MAX_PIXELS: u64 = 60_000_000;
/// Lado da imagem guardada: é também a maior textura que toda placa de vídeo aceita.
pub const LADO_GUARDADO: u32 = 2048;
/// Acima disto a imagem sem transparência vai como JPEG, que ocupa bem menos numa foto.
const PNG_GRANDE: usize = 1_500_000;

pub const GRANDE_DEMAIS: &str = "O arquivo passa de 40 MB: reduza a imagem e tente de novo";
pub const PIXELS_DEMAIS: &str = "A imagem é grande demais (até 16000 pixels de lado e 60 megapixels): reduza e tente de novo";
pub const TIPO_NAO_SERVE: &str = "O arquivo não é PNG nem JPEG: salve a imagem num desses formatos e tente de novo";
pub const ESTRAGADA: &str = "A imagem está incompleta ou estragada: abra e salve de novo como PNG ou JPEG";
pub const NAO_LEU: &str = "Não foi possível ler o arquivo: confira se ele ainda existe e se você tem acesso";

/// Decodifica com as conferências. Vale para o arquivo escolhido e para o que está no projeto.
pub fn abre(bytes: &[u8]) -> Result<DynamicImage, &'static str> {
    if bytes.len() as u64 > MAX_ARQUIVO {
        return Err(GRANDE_DEMAIS);
    }
    let formato = image::guess_format(bytes).ok().filter(|f| matches!(f, ImageFormat::Png | ImageFormat::Jpeg)).ok_or(TIPO_NAO_SERVE)?;
    let mut leitor = ImageReader::with_format(Cursor::new(bytes), formato);
    let mut limites = Limits::default();
    // 60 megapixels com 8 bytes cada (o maior PNG) cabem nisto
    limites.max_alloc = Some(MAX_PIXELS * 8 + 16 * 1024 * 1024);
    leitor.limits(limites);
    let mut dec = leitor.into_decoder().map_err(|_| ESTRAGADA)?;
    let (l, a) = dec.dimensions();
    if l == 0 || a == 0 {
        return Err(ESTRAGADA);
    }
    if l > MAX_LADO || a > MAX_LADO || u64::from(l) * u64::from(a) > MAX_PIXELS {
        return Err(PIXELS_DEMAIS);
    }
    // foto de celular vem deitada, com o giro anotado à parte
    let giro = dec.orientation().ok();
    let mut img = DynamicImage::from_decoder(dec).map_err(|_| ESTRAGADA)?;
    if let Some(g) = giro {
        img.apply_orientation(g);
    }
    Ok(img)
}

/// Imagem pronta para o projeto: os pixels e o arquivo regravado.
pub fn prepara(bytes: &[u8]) -> Result<([u32; 2], ImagemEmbutida), &'static str> {
    let mut img = abre(bytes)?;
    if img.width() > LADO_GUARDADO || img.height() > LADO_GUARDADO {
        img = img.resize(LADO_GUARDADO, LADO_GUARDADO, image::imageops::FilterType::Triangle);
    }
    let img = DynamicImage::ImageRgba8(img.to_rgba8());
    let mut png = Cursor::new(Vec::new());
    img.write_to(&mut png, ImageFormat::Png).map_err(|_| ESTRAGADA)?;
    let mut arquivo = png.into_inner();
    let opaca = img.as_rgba8().is_some_and(|i| i.pixels().all(|p| p.0[3] == 255));
    if opaca && arquivo.len() > PNG_GRANDE {
        let mut jpg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 88).encode_image(&img.to_rgb8()).map_err(|_| ESTRAGADA)?;
        arquivo = jpg;
    }
    Ok(([img.width(), img.height()], ImagemEmbutida::nova(&arquivo)))
}

/// Lê do disco, com o tamanho conferido antes de carregar.
pub fn le(caminho: &Path) -> Result<([u32; 2], ImagemEmbutida), &'static str> {
    let tamanho = std::fs::metadata(caminho).map_err(|_| NAO_LEU)?.len();
    if tamanho > MAX_ARQUIVO {
        return Err(GRANDE_DEMAIS);
    }
    prepara(&std::fs::read(caminho).map_err(|_| NAO_LEU)?)
}

/// Desenho de uma chapa de 400 × 300 pixels com quatro furos, para a captura e os testes. Os furos de
/// baixo ficam nos pixels (80, 240) e (320, 240), contados do canto superior esquerdo.
pub fn exemplo() -> Vec<u8> {
    let img = image::RgbaImage::from_fn(400, 300, |x, y| {
        let (x, y) = (f64::from(x), f64::from(y));
        let borda = (x - 20.).abs().min((x - 380.).abs()) < 2. && (20. ..=280.).contains(&y) || (y - 20.).abs().min((y - 280.).abs()) < 2. && (20. ..=380.).contains(&x);
        let furo = [[80., 60.], [320., 60.], [80., 240.], [320., 240.]].iter().any(|c| ((x - c[0]).hypot(y - c[1]) - 18.).abs() < 1.5);
        if borda || furo { image::Rgba([30, 40, 60, 255]) } else { image::Rgba([246, 244, 236, 255]) }
    });
    let mut png = Cursor::new(Vec::new());
    // gravar um PNG na memória não falha; vazio, a leitura recusa com a mensagem de sempre
    let _ = DynamicImage::ImageRgba8(img).write_to(&mut png, ImageFormat::Png);
    png.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(l: u32, a: u32) -> Vec<u8> {
        let mut s = Cursor::new(Vec::new());
        DynamicImage::ImageLuma8(image::GrayImage::new(l, a)).write_to(&mut s, ImageFormat::Png).unwrap();
        s.into_inner()
    }

    #[test]
    fn imagem_boa_entra_e_a_grande_encolhe_na_proporcao() {
        let (px, dados) = prepara(&exemplo()).unwrap();
        assert_eq!(px, [400, 300]);
        assert_eq!(abre(&dados.bytes().unwrap()).unwrap().width(), 400, "o que vai no projeto abre de volta");
        // 3000 × 1500 no lado de 2048: metade de altura
        assert_eq!(prepara(&png(3000, 1500)).unwrap().0, [2048, 1024]);
    }

    #[test]
    fn arquivo_que_nao_serve_diz_o_que_fazer() {
        assert_eq!(abre(b"isto nao e imagem").unwrap_err(), TIPO_NAO_SERVE);
        assert_eq!(abre(b"").unwrap_err(), TIPO_NAO_SERVE);
        assert_eq!(abre(b"GIF89a\x01\x00\x01\x00\x00\x00\x00").unwrap_err(), TIPO_NAO_SERVE, "vale o conteúdo, não a extensão");
        let bom = exemplo();
        assert_eq!(abre(&bom[..bom.len() / 2]).unwrap_err(), ESTRAGADA);
        assert_eq!(abre(&png(MAX_LADO + 1, 1)).unwrap_err(), PIXELS_DEMAIS);
        assert_eq!(le(Path::new("nao/existe.png")).unwrap_err(), NAO_LEU);
    }
}
