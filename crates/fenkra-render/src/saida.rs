// SPDX-License-Identifier: LGPL-2.1-or-later
//! Gravação em disco: PNG, JPEG, sequência de quadros que se retoma, GIF e MP4 pelo `ffmpeg`
//! instalado (chamado como programa à parte, com lista de argumentos; nunca embutido).

use crate::gif::{paleta, Gif};
use crate::imagem::Imagem;
use std::path::{Path, PathBuf};
use std::process::Command;

fn buffer(im: &Imagem) -> Result<image::RgbaImage, String> {
    image::RgbaImage::from_raw(im.l, im.a, im.rgba.clone()).ok_or_else(|| "imagem vazia".into())
}

/// PNG ou JPEG conforme a extensão. JPEG não tem transparência: ela vira fundo branco.
pub fn gravar(im: &Imagem, caminho: &Path) -> Result<(), String> {
    let b = buffer(im)?;
    let jpeg = caminho.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"));
    if jpeg {
        let mut rgb = image::RgbImage::new(im.l, im.a);
        for (d, o) in rgb.pixels_mut().zip(b.pixels()) {
            let a = o[3] as u32;
            d.0 = [0, 1, 2].map(|k| ((o[k] as u32 * a + 255 * (255 - a)) / 255) as u8);
        }
        let f = std::fs::File::create(caminho).map_err(|e| e.to_string())?;
        rgb.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(f), 93)).map_err(|e| e.to_string())
    } else {
        b.save_with_format(caminho, image::ImageFormat::Png).map_err(|e| e.to_string())
    }
}

/// Pasta com os quadros de um filme, um PNG por quadro.
pub struct Sequencia {
    pub pasta: PathBuf,
    pub total: u32,
}

impl Sequencia {
    /// Abre a pasta. `assinatura` descreve o filme: se mudou desde a última gravação, os quadros
    /// antigos deste gravador são apagados; se é a mesma, a gravação continua de onde parou.
    pub fn abrir(pasta: &Path, total: u32, assinatura: &str) -> Result<Sequencia, String> {
        std::fs::create_dir_all(pasta).map_err(|e| e.to_string())?;
        let s = Sequencia { pasta: pasta.to_path_buf(), total };
        let marca = pasta.join("filme.txt");
        if std::fs::read_to_string(&marca).ok().as_deref() != Some(assinatura) {
            for e in std::fs::read_dir(pasta).map_err(|e| e.to_string())?.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.starts_with("quadro_") && (n.ends_with(".png") || n.ends_with(".parcial")) {
                    std::fs::remove_file(e.path()).map_err(|e| e.to_string())?;
                }
            }
            std::fs::write(&marca, assinatura).map_err(|e| e.to_string())?;
        }
        Ok(s)
    }

    pub fn caminho(&self, i: u32) -> PathBuf {
        self.pasta.join(format!("quadro_{:05}.png", i + 1))
    }

    /// Primeiro quadro que falta (`total` se o filme está completo).
    pub fn proximo(&self) -> u32 {
        (0..self.total).find(|&i| !self.caminho(i).is_file()).unwrap_or(self.total)
    }

    /// Grava com nome provisório e renomeia: quadro pela metade não conta como pronto.
    pub fn gravar_quadro(&self, i: u32, im: &Imagem) -> Result<(), String> {
        let tmp = self.pasta.join(format!("quadro_{:05}.parcial", i + 1));
        buffer(im)?.save_with_format(&tmp, image::ImageFormat::Png).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, self.caminho(i)).map_err(|e| e.to_string())
    }

    pub fn ler(&self, i: u32) -> Result<Imagem, String> {
        let b = image::open(self.caminho(i)).map_err(|e| e.to_string())?.to_rgba8();
        Ok(Imagem { l: b.width(), a: b.height(), rgba: b.into_raw() })
    }

    /// GIF animado dos quadros, com o lado maior limitado a `lado_maximo`.
    pub fn gif(&self, destino: &Path, por_segundo: u32, lado_maximo: u32) -> Result<(), String> {
        let ler = |i: u32| -> Result<Imagem, String> {
            let q = self.ler(i)?;
            if q.l.max(q.a) <= lado_maximo {
                return Ok(q);
            }
            let k = lado_maximo as f32 / q.l.max(q.a) as f32;
            let (l, a) = (((q.l as f32 * k) as u32).max(1), ((q.a as f32 * k) as u32).max(1));
            let b = image::imageops::resize(&buffer(&q)?, l, a, image::imageops::FilterType::Triangle);
            Ok(Imagem { l, a, rgba: b.into_raw() })
        };
        // o GIF conta em centésimos: distribui o resto para a duração total sair certa
        let atraso = |i: u32| (((i + 1) * 100 / por_segundo.max(1)) - (i * 100 / por_segundo.max(1))).max(2) as u16;
        let amostra: Vec<Imagem> = (0..self.total).step_by((self.total / 8).max(1) as usize).map(ler).collect::<Result<_, _>>()?;
        let primeiro = ler(0)?;
        let f = std::fs::File::create(destino).map_err(|e| e.to_string())?;
        let mut g = Gif::novo(std::io::BufWriter::new(f), primeiro.l, primeiro.a, paleta(&amostra.iter().collect::<Vec<_>>())).map_err(|e| e.to_string())?;
        for i in 0..self.total {
            g.quadro(&ler(i)?, atraso(i)).map_err(|e| e.to_string())?;
        }
        g.fechar().map_err(|e| e.to_string())
    }

    /// MP4 (H.264) pelo `ffmpeg` informado.
    pub fn mp4(&self, ffmpeg: &Path, destino: &Path, por_segundo: u32) -> Result<(), String> {
        let fps = por_segundo.max(1).to_string();
        let mut c = Command::new(ffmpeg);
        c.args(["-hide_banner", "-loglevel", "error", "-y", "-framerate", &fps, "-i"])
            .arg(self.pasta.join("quadro_%05d.png"))
            .args(["-frames:v", &self.total.to_string(), "-vf", "pad=ceil(iw/2)*2:ceil(ih/2)*2", "-c:v", "libx264", "-crf", "18", "-pix_fmt", "yuv420p"])
            .arg(destino);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // sem janela de console
        }
        let r = c.output().map_err(|e| e.to_string())?;
        if r.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&r.stderr).trim().to_string()) }
    }
}

/// O `ffmpeg` no PATH, se houver.
pub fn achar_ffmpeg() -> Option<PathBuf> {
    let nome = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    std::env::split_paths(&std::env::var_os("PATH")?).filter(|p| p.is_absolute()).map(|p| p.join(nome)).find(|p| p.is_file())
}
