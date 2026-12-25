// SPDX-License-Identifier: LGPL-2.1-or-later
//! Acumulador de amostras, redução de ruído, exposição, balanço de branco e tom.

use crate::amostra::{kelvin, luminancia, para_tela, Sorteio};
use crate::tracador::{Ajustes, Preparada};
use crate::Fundo;
use glam::{Vec2, Vec3};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Alcance, em pontos, da redução de ruído: quatro passadas de 1, 2, 4 e 8. Um ladrilho calculado com
/// essa margem sai igual ao pedaço da imagem inteira.
pub const MARGEM_RUIDO: u32 = 30;
const PASSADAS: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tom {
    #[default]
    Filme,
    Suave,
    Linear,
}

/// O que se faz com a luz calculada; muda sem traçar de novo.
#[derive(Clone, Copy, Debug)]
pub struct Revelacao {
    /// pontos de exposição
    pub exposicao: f32,
    /// temperatura que deve sair branca
    pub branco: f32,
    pub tom: Tom,
    pub reducao_ruido: bool,
}

impl Default for Revelacao {
    fn default() -> Self {
        Revelacao { exposicao: 0., branco: 6500., tom: Tom::Filme, reducao_ruido: true }
    }
}

#[derive(Clone, Copy, Default)]
struct Ponto {
    cor: Vec3,
    lum2: f32,
    cobre: f32,
    total: f32,
    chega: f32,
    chao: f32,
    albedo: Vec3,
    normal: Vec3,
    dist: f32,
}

/// Região `(x0, y0, l, a)` de uma imagem `largura`×`altura`.
pub struct Acumulador {
    pub largura: u32,
    pub altura: u32,
    pub x0: u32,
    pub y0: u32,
    pub l: u32,
    pub a: u32,
    pub amostras: u32,
    pontos: Vec<Ponto>,
}

/// Imagem pronta: RGBA de 8 bits.
#[derive(Clone, PartialEq)]
pub struct Imagem {
    pub l: u32,
    pub a: u32,
    pub rgba: Vec<u8>,
}

/// Filtro de tenda de um ponto e meio: serrilhado menor que a média quadrada.
fn tenda(u: f32) -> f32 {
    let t = 2. * u;
    if t < 1. { t.sqrt() - 1. } else { 1. - (2. - t).sqrt() }
}

impl Acumulador {
    pub fn novo(largura: u32, altura: u32) -> Acumulador {
        Acumulador::regiao(largura, altura, 0, 0, largura, altura)
    }

    pub fn regiao(largura: u32, altura: u32, x0: u32, y0: u32, l: u32, a: u32) -> Acumulador {
        Acumulador { largura, altura, x0, y0, l, a, amostras: 0, pontos: vec![Ponto::default(); (l * a) as usize] }
    }

    /// Mais `n` amostras por ponto, em `fios` fios. `parar` é consultado a cada linha; parada no meio
    /// deixa o acumulador inconsistente, então quem cancela o descarta.
    pub fn somar(&mut self, p: &Preparada, aj: &Ajustes, n: u32, fios: usize, parar: &(dyn Fn() -> bool + Sync)) {
        let (largura, altura, x0, y0, l, ja) = (self.largura, self.altura, self.x0, self.y0, self.l as usize, self.amostras);
        let proxima = AtomicUsize::new(0);
        let linhas: Vec<Mutex<(usize, &mut [Ponto])>> = self.pontos.chunks_mut(l).enumerate().map(Mutex::new).collect();
        std::thread::scope(|escopo| {
            for _ in 0..fios.max(1) {
                escopo.spawn(|| loop {
                    let i = proxima.fetch_add(1, Ordering::Relaxed);
                    let Some(linha) = linhas.get(i) else { break };
                    if parar() {
                        break;
                    }
                    let mut g = linha.lock().unwrap();
                    let y = y0 + g.0 as u32;
                    for (k, q) in g.1.iter_mut().enumerate() {
                        let x = x0 + k as u32;
                        for s in ja..ja + n {
                            let mut r = Sorteio::novo(aj.semente, x, y, s);
                            let (jx, jy) = (tenda(r.f()), tenda(r.f()));
                            let lente = r.v2();
                            let (o, d) = p.cena.camera.raio(x as f32 + 0.5 + jx, y as f32 + 0.5 + jy, largura, altura, Vec2::new(lente.x, lente.y));
                            let a = p.tracar(o, d, aj, &mut r);
                            q.cor += a.cor;
                            let v = luminancia(a.cor);
                            q.lum2 += v * v;
                            q.cobre += a.cobre;
                            if a.sombra_total > 0. {
                                q.chao += 1.;
                                q.total += a.sombra_total;
                                q.chega += a.sombra_chega;
                            }
                            q.albedo += a.albedo;
                            q.normal += a.normal;
                            q.dist += a.distancia.min(1e9);
                        }
                    }
                });
            }
        });
        self.amostras += n;
    }

    /// Imagem final da região.
    pub fn revelar(&self, p: &Preparada, r: &Revelacao) -> Imagem {
        let n = self.amostras.max(1) as f32;
        let (l, a) = (self.l as usize, self.a as usize);
        let guias: Vec<Guia> = self.pontos.iter().map(|q| Guia { normal: q.normal.normalize_or_zero(), dist: q.dist / n, albedo: (q.albedo / n).max(Vec3::splat(0.02)) }).collect();
        // luz sem a cor da superfície, para o filtro não borrar textura
        let mut luz: Vec<Vec3> = self.pontos.iter().zip(&guias).map(|(q, g)| q.cor / n / g.albedo).collect();
        let mut sombra: Vec<f32> = self.pontos.iter().map(|q| if q.total > 0. { (q.chao / n) * (1. - q.chega / q.total) } else { 0. }).collect();
        if r.reducao_ruido {
            let mut var: Vec<f32> = self
                .pontos
                .iter()
                .zip(&guias)
                .map(|(q, g)| {
                    let m = luminancia(q.cor / n);
                    ((q.lum2 / n - m * m).max(0.) / n) / luminancia(g.albedo).powi(2).max(1e-3)
                })
                .collect();
            for k in 0..PASSADAS {
                filtrar(l, a, 1 << k, &guias, &mut luz, &mut var, &mut sombra);
            }
        }
        let ganho = 2f32.powf(r.exposicao);
        let branco = kelvin(6500.) / kelvin(r.branco);
        let mut rgba = vec![0u8; l * a * 4];
        for (i, q) in self.pontos.iter().enumerate() {
            let alfa = (q.cobre / n).clamp(0., 1.);
            let cor = if alfa > 0. { luz[i] * guias[i].albedo / alfa * ganho * branco } else { Vec3::ZERO };
            let t = tom(cor, r.tom).to_array().map(para_tela);
            let y = (self.y0 as usize + i / l) as f32 / (self.altura.max(2) - 1) as f32;
            let escuro = sombra[i].clamp(0., (1. - alfa).max(0.));
            // ruído de meio nível desfaz as faixas dos degradês
            let mut s = Sorteio::novo(3, (self.x0 as usize + i % l) as u32, (self.y0 as usize + i / l) as u32, 0);
            let serrar = |v: f32, s: &mut Sorteio| (v * 255. + s.f()).floor().clamp(0., 255.) as u8;
            let px = &mut rgba[i * 4..i * 4 + 4];
            match p.cena.fundo {
                Fundo::Degrade(baixo, cima) => {
                    let livre = (1. - alfa - escuro).max(0.);
                    for c in 0..3 {
                        let fundo = cima[c] + (baixo[c] - cima[c]) * y;
                        px[c] = serrar(t[c] * alfa + fundo * livre, &mut s);
                    }
                    px[3] = 255;
                }
                Fundo::Ambiente => {
                    let livre = (1. - alfa - escuro).max(0.);
                    let fundo = tom(p.cena.ambiente.radiancia(p.cena.camera.frente) * ganho * branco, r.tom).to_array().map(para_tela);
                    for c in 0..3 {
                        px[c] = serrar(t[c] * alfa + fundo[c] * livre, &mut s);
                    }
                    px[3] = 255;
                }
                Fundo::Transparente => {
                    let af = (alfa + escuro).clamp(0., 1.);
                    for c in 0..3 {
                        px[c] = if af > 0. { serrar(t[c] * alfa / af, &mut s) } else { 0 };
                    }
                    px[3] = (af * 255. + 0.5) as u8;
                }
            }
        }
        Imagem { l: self.l, a: self.a, rgba }
    }

    /// Média linear (sem revelar) de um ponto da região, para os testes.
    pub fn media(&self, x: u32, y: u32) -> Vec3 {
        self.pontos[(y * self.l + x) as usize].cor / self.amostras.max(1) as f32
    }

    /// Fração sombreada do chão invisível num ponto.
    pub fn sombra(&self, x: u32, y: u32) -> f32 {
        let q = &self.pontos[(y * self.l + x) as usize];
        if q.total > 0. { 1. - q.chega / q.total } else { 0. }
    }
}

struct Guia {
    normal: Vec3,
    dist: f32,
    albedo: Vec3,
}

/// Uma passada do filtro à-trous com paradas de borda por normal, distância e brilho, guiado pela
/// variância (Dammertz e outros, 2010; Schied e outros, 2017), reescrito para imagem parada.
fn filtrar(l: usize, a: usize, passo: usize, guias: &[Guia], luz: &mut [Vec3], var: &mut [f32], sombra: &mut [f32]) {
    const H: [f32; 3] = [0.375, 0.25, 0.0625];
    let (c0, v0, s0) = (luz.to_vec(), var.to_vec(), sombra.to_vec());
    for y in 0..a {
        for x in 0..l {
            let i = y * l + x;
            let g = &guias[i];
            let lum = luminancia(c0[i]);
            let sigma = 4. * v0[i].sqrt() + 1e-3;
            let (mut c, mut v, mut s, mut wt, mut ws) = (c0[i] * H[0] * H[0], v0[i] * (H[0] * H[0]).powi(2), s0[i] * H[0] * H[0], H[0] * H[0], H[0] * H[0]);
            for dy in -2i32..=2 {
                for dx in -2i32..=2 {
                    let (qx, qy) = (x as i32 + dx * passo as i32, y as i32 + dy * passo as i32);
                    if (dx == 0 && dy == 0) || qx < 0 || qy < 0 || qx >= l as i32 || qy >= a as i32 {
                        continue;
                    }
                    let j = qy as usize * l + qx as usize;
                    let o = &guias[j];
                    let k = H[dx.unsigned_abs() as usize] * H[dy.unsigned_abs() as usize];
                    let geo = g.normal.dot(o.normal).max(0.).powi(64) * (-(g.dist - o.dist).abs() / (g.dist * 0.01 * passo as f32 + 1e-3)).exp();
                    // fundo com fundo não tem normal
                    let geo = if g.normal == Vec3::ZERO && o.normal == Vec3::ZERO { 1. } else { geo };
                    let w = k * geo * (-(lum - luminancia(c0[j])).abs() / sigma).exp();
                    c += c0[j] * w;
                    v += v0[j] * w * w;
                    wt += w;
                    let w2 = k * geo;
                    s += s0[j] * w2;
                    ws += w2;
                }
            }
            luz[i] = c / wt;
            var[i] = v / (wt * wt);
            sombra[i] = s / ws;
        }
    }
}

/// Curva de tom. "Filme" é o ajuste racional de Narkowicz (2015) à curva ACES.
pub fn tom(c: Vec3, t: Tom) -> Vec3 {
    match t {
        Tom::Linear => c,
        Tom::Suave => c / (Vec3::ONE + c * 0.35) * 1.3,
        Tom::Filme => {
            let x = c * 0.8;
            (x * (2.51 * x + Vec3::splat(0.03))) / (x * (2.43 * x + Vec3::splat(0.59)) + Vec3::splat(0.14))
        }
    }
    .clamp(Vec3::ZERO, Vec3::ONE)
}

/// Calcula a imagem inteira de uma vez (testes e filme).
pub fn imagem(p: &Preparada, aj: &Ajustes, rev: &Revelacao, l: u32, a: u32, amostras: u32, fios: usize) -> Imagem {
    let mut ac = Acumulador::novo(l, a);
    ac.somar(p, aj, amostras, fios, &|| false);
    ac.revelar(p, rev)
}

/// Um ladrilho `(x0, y0, w, h)` de uma imagem `l`×`a`, calculado com margem para o filtro.
#[allow(clippy::too_many_arguments)]
pub fn ladrilho(p: &Preparada, aj: &Ajustes, rev: &Revelacao, l: u32, a: u32, r: [u32; 4], amostras: u32, fios: usize, parar: &(dyn Fn() -> bool + Sync)) -> Imagem {
    let [x0, y0, w, h] = r;
    let m = if rev.reducao_ruido { MARGEM_RUIDO } else { 0 };
    let (mx, my) = (x0.saturating_sub(m), y0.saturating_sub(m));
    let mut ac = Acumulador::regiao(l, a, mx, my, (x0 + w + m).min(l) - mx, (y0 + h + m).min(a) - my);
    ac.somar(p, aj, amostras, fios, parar);
    let t = ac.revelar(p, rev);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in y0 - my..y0 - my + h {
        let i = ((y * ac.l + x0 - mx) * 4) as usize;
        rgba.extend_from_slice(&t.rgba[i..i + (w * 4) as usize]);
    }
    Imagem { l: w, a: h, rgba }
}

/// Fios para o cálculo: deixa dois livres para a interface e o sistema.
pub fn fios() -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get()).saturating_sub(2).max(1)
}
