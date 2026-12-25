// SPDX-License-Identifier: LGPL-2.1-or-later
//! B616: texto como perfil de extrusão (gravado quando remove, em relevo quando adiciona).
//!
//! Como funciona no kernel: cada letra da fonte é um conjunto de contornos (retas e curvas de Bézier).
//! As curvas viram trechos retos, os contornos viram laços no plano do sketch e a face sai pela mesma
//! regra do perfil comum: laço dentro de laço é vazio (o miolo do "O"). Daí em diante é uma extrusão
//! qualquer. As fontes são as que acompanham o programa (licença SIL OFL, em `assets/fonts`).

use super::*;
use fenkra_core::TextoPerfil;
use fenkra_kernel::{Loop2, Seg2};
use ttf_parser::{Face, OutlineBuilder};

/// Fontes oferecidas: identificador gravado e nome na tela.
pub const FONTES: [(&str, &str); 4] = [("plex", "IBM Plex Sans"), ("plex_negrito", "IBM Plex Sans negrito"), ("barlow", "Barlow"), ("mono", "JetBrains Mono")];

fn dados(fonte: &str) -> Option<&'static [u8]> {
    Some(match fonte {
        "plex" => include_bytes!("../../../assets/fonts/IBMPlexSans-Regular.ttf"),
        "plex_negrito" => include_bytes!("../../../assets/fonts/IBMPlexSans-SemiBold.ttf"),
        "barlow" => include_bytes!("../../../assets/fonts/Barlow-Regular.ttf"),
        "mono" => include_bytes!("../../../assets/fonts/JetBrainsMono-Medium.ttf"),
        _ => return None,
    })
}

/// Trechos retos por curva: basta para letra de até alguns centímetros.
const PASSOS: usize = 8;
const MAX_LETRAS: usize = 120;

#[derive(Default)]
struct Contornos {
    prontos: Vec<Vec<[f64; 2]>>,
    atual: Vec<[f64; 2]>,
    x: f64,
}

impl Contornos {
    fn ultimo(&self) -> [f64; 2] {
        self.atual.last().copied().unwrap_or_default()
    }
    fn ponto(&mut self, x: f32, y: f32) -> [f64; 2] {
        [self.x + x as f64, y as f64]
    }
}

impl OutlineBuilder for Contornos {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        let p = self.ponto(x, y);
        self.atual.push(p);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.ponto(x, y);
        self.atual.push(p);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b, c) = (self.ultimo(), self.ponto(x1, y1), self.ponto(x, y));
        for i in 1..=PASSOS {
            let t = i as f64 / PASSOS as f64;
            self.atual.push([0, 1].map(|k| (1. - t) * (1. - t) * a[k] + 2. * (1. - t) * t * b[k] + t * t * c[k]));
        }
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, c, d) = (self.ultimo(), self.ponto(x1, y1), self.ponto(x2, y2), self.ponto(x, y));
        for i in 1..=PASSOS {
            let t = i as f64 / PASSOS as f64;
            let u = 1. - t;
            self.atual.push([0, 1].map(|k| u * u * u * a[k] + 3. * u * u * t * b[k] + 3. * u * t * t * c[k] + t * t * t * d[k]));
        }
    }
    fn close(&mut self) {
        let mut c = std::mem::take(&mut self.atual);
        c.dedup_by(|a, b| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 1e-6);
        if c.len() > 1 && (c[0][0] - c[c.len() - 1][0]).abs() + (c[0][1] - c[c.len() - 1][1]).abs() < 1e-6 {
            c.pop();
        }
        if c.len() > 2 {
            self.prontos.push(c);
        }
    }
}

/// Contornos das letras no plano do sketch: a altura é a da maiúscula, o centro do texto fica em
/// `centro` e o giro é anti-horário.
pub fn contornos(texto: &str, fonte: &str, altura: f64, centro: [f64; 2], graus: f64) -> Result<Vec<Vec<[f64; 2]>>, String> {
    if texto.trim().is_empty() {
        return Err("escreva o texto".into());
    }
    if texto.chars().count() > MAX_LETRAS {
        return Err(format!("o texto passa de {MAX_LETRAS} letras: divida em duas extrusões"));
    }
    if altura <= 0. {
        return Err("a altura da letra precisa ser positiva".into());
    }
    let face = dados(fonte).and_then(|d| Face::parse(d, 0).ok()).ok_or_else(|| format!("fonte desconhecida: {fonte}"))?;
    let maiuscula = face.capital_height().filter(|h| *h > 0).ok_or("a fonte não diz a altura da maiúscula")? as f64;
    let mut c = Contornos::default();
    for ch in texto.chars() {
        let g = face.glyph_index(ch).ok_or_else(|| format!("a fonte não tem o caractere '{ch}'"))?;
        face.outline_glyph(g, &mut c);
        c.close();
        c.x += face.glyph_hor_advance(g).unwrap_or(0) as f64;
    }
    if c.prontos.is_empty() {
        return Err("o texto não desenha nada".into());
    }
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in c.prontos.iter().flatten() {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let esc = altura / maiuscula;
    let (seno, cosseno) = graus.to_radians().sin_cos();
    for p in c.prontos.iter_mut().flatten() {
        let q = [(p[0] - (lo[0] + hi[0]) / 2.) * esc, (p[1] - (lo[1] + hi[1]) / 2.) * esc];
        *p = [centro[0] + q[0] * cosseno - q[1] * seno, centro[1] + q[0] * seno + q[1] * cosseno];
    }
    Ok(c.prontos)
}

impl Ctx<'_> {
    pub(crate) fn face_do_texto(&self, frame: &Frame, t: &TextoPerfil, thin: Option<&String>) -> Result<Shape, String> {
        let k = |e: KernelError| e.0;
        let altura = ev(&t.altura, &self.vars, "altura da letra")?;
        let centro = [ev(&t.u, &self.vars, "posição u do texto")?, ev(&t.v, &self.vars, "posição v do texto")?];
        let graus = ev(&t.angulo, &self.vars, "ângulo do texto")?;
        let lacos: Vec<Loop2> = contornos(&t.texto, &t.fonte, altura, centro, graus)?.iter().map(|c| (0..c.len()).map(|i| Seg2::Line(c[i], c[(i + 1) % c.len()])).collect()).collect();
        let face = Shape::face(frame, &lacos).map_err(k)?;
        match thin {
            Some(t) => face.thin(ev(t, &self.vars, "espessura da parede")?).map_err(k),
            None => Ok(face),
        }
    }
}
