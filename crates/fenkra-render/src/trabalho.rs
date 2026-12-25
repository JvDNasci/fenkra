// SPDX-License-Identifier: LGPL-2.1-or-later
//! Imagem calculada fora do fio da interface: prévia que vai limpando, progresso, tempo restante,
//! pausa e cancelamento. Imagem grande sai por ladrilhos, para a memória não crescer com o tamanho.

use crate::imagem::{fios, ladrilho, Acumulador, Imagem, Revelacao};
use crate::tracador::{Ajustes, Preparada};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Acima disto a imagem sai por ladrilhos (cada ponto do acumulador gasta perto de 60 bytes).
const TETO_INTEIRA: u64 = 4_200_000;
const LADRILHO: u32 = 384;
/// Lado maior da prévia de uma imagem por ladrilhos.
const PREVIA: u32 = 1280;

#[derive(Clone, Copy, Debug)]
pub struct Pedido {
    pub largura: u32,
    pub altura: u32,
    pub amostras: u32,
    pub ajustes: Ajustes,
    pub revelacao: Revelacao,
}

#[derive(Default)]
struct Comum {
    cancelar: AtomicBool,
    pausar: AtomicBool,
    feito: AtomicBool,
    /// progresso em milionésimos
    progresso: AtomicU32,
    /// tempo parado em pausa, ms
    parado: AtomicU64,
    versao: AtomicU32,
    previa: Mutex<Option<Imagem>>,
    fim: Mutex<Option<Imagem>>,
}

impl Comum {
    fn esperar(&self) {
        let t = Instant::now();
        while self.pausar.load(Ordering::Relaxed) && !self.cancelar.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(40));
        }
        self.parado.fetch_add(t.elapsed().as_millis() as u64, Ordering::Relaxed);
    }
    fn mostrar(&self, i: Imagem) {
        *self.previa.lock().unwrap() = Some(i);
        self.versao.fetch_add(1, Ordering::Release);
    }
}

pub struct Trabalho {
    comum: Arc<Comum>,
    inicio: Instant,
    pub pedido: Pedido,
}

impl Trabalho {
    pub fn iniciar(p: Arc<Preparada>, pedido: Pedido) -> Trabalho {
        let comum = Arc::new(Comum::default());
        let c = comum.clone();
        std::thread::spawn(move || {
            if pedido.largura as u64 * pedido.altura as u64 <= TETO_INTEIRA {
                inteira(&p, pedido, &c);
            } else {
                por_ladrilhos(&p, pedido, &c);
            }
            c.feito.store(true, Ordering::Release);
        });
        Trabalho { comum, inicio: Instant::now(), pedido }
    }

    pub fn progresso(&self) -> f32 {
        self.comum.progresso.load(Ordering::Relaxed) as f32 / 1e6
    }
    pub fn terminou(&self) -> bool {
        self.comum.feito.load(Ordering::Acquire)
    }
    pub fn pausado(&self) -> bool {
        self.comum.pausar.load(Ordering::Relaxed)
    }
    pub fn pausar(&self, v: bool) {
        self.comum.pausar.store(v, Ordering::Relaxed);
    }
    pub fn cancelar(&self) {
        self.comum.cancelar.store(true, Ordering::Relaxed);
    }
    pub fn decorrido(&self) -> f32 {
        (self.inicio.elapsed().as_secs_f32() - self.comum.parado.load(Ordering::Relaxed) as f32 / 1000.).max(0.)
    }
    /// Segundos que faltam pelo ritmo até aqui.
    pub fn restante(&self) -> Option<f32> {
        let p = self.progresso();
        (p > 0.005).then(|| self.decorrido() * (1. - p) / p)
    }
    /// Número da prévia (muda quando há uma nova).
    pub fn versao(&self) -> u32 {
        self.comum.versao.load(Ordering::Acquire)
    }
    pub fn previa(&self) -> Option<Imagem> {
        self.comum.previa.lock().unwrap().clone()
    }
    /// Imagem pronta; `None` enquanto calcula ou se foi cancelado.
    pub fn resultado(&self) -> Option<Imagem> {
        self.comum.fim.lock().unwrap().take()
    }
}

impl Drop for Trabalho {
    fn drop(&mut self) {
        self.cancelar();
    }
}

fn inteira(p: &Preparada, q: Pedido, c: &Comum) {
    let mut ac = Acumulador::novo(q.largura, q.altura);
    let parar = || c.cancelar.load(Ordering::Relaxed);
    let mut lote = 1;
    let mut mostrado = Instant::now();
    while ac.amostras < q.amostras {
        c.esperar();
        if parar() {
            return;
        }
        let n = lote.min(q.amostras - ac.amostras);
        let t = Instant::now();
        ac.somar(p, &q.ajustes, n, fios(), &parar);
        if parar() {
            return;
        }
        // lotes de cerca de um segundo: a prévia anda e a pausa responde
        let por_amostra = t.elapsed().as_secs_f32() / n as f32;
        lote = ((1. / por_amostra.max(1e-4)) as u32).clamp(1, (lote * 2).max(2));
        c.progresso.store((ac.amostras as f64 / q.amostras as f64 * 1e6) as u32, Ordering::Relaxed);
        // revelar com filtro custa; não a cada lote curto
        if ac.amostras >= q.amostras || ac.amostras <= 2 || mostrado.elapsed() > Duration::from_millis(900) {
            let i = ac.revelar(p, &q.revelacao);
            c.mostrar(i);
            mostrado = Instant::now();
        }
    }
    *c.fim.lock().unwrap() = c.previa.lock().unwrap().clone();
}

fn por_ladrilhos(p: &Preparada, q: Pedido, c: &Comum) {
    let (l, a) = (q.largura, q.altura);
    let passo = l.max(a).div_ceil(PREVIA).max(1);
    let (pl, pa) = (l.div_ceil(passo), a.div_ceil(passo));
    let mut previa = Imagem { l: pl, a: pa, rgba: vec![0; (pl * pa * 4) as usize] };
    let mut tudo = vec![0u8; l as usize * a as usize * 4];
    let parar = || c.cancelar.load(Ordering::Relaxed);
    let mut feitos = 0u64;
    for y0 in (0..a).step_by(LADRILHO as usize) {
        for x0 in (0..l).step_by(LADRILHO as usize) {
            c.esperar();
            if parar() {
                return;
            }
            let (w, h) = (LADRILHO.min(l - x0), LADRILHO.min(a - y0));
            let t = ladrilho(p, &q.ajustes, &q.revelacao, l, a, [x0, y0, w, h], q.amostras, fios(), &parar);
            if parar() {
                return;
            }
            for y in 0..h {
                let d = ((y0 + y) as usize * l as usize + x0 as usize) * 4;
                let o = (y * w * 4) as usize;
                tudo[d..d + w as usize * 4].copy_from_slice(&t.rgba[o..o + w as usize * 4]);
            }
            for y in (y0..y0 + h).filter(|y| y % passo == 0) {
                for x in (x0..x0 + w).filter(|x| x % passo == 0) {
                    let o = ((y - y0) * w + x - x0) as usize * 4;
                    let d = ((y / passo) * pl + x / passo) as usize * 4;
                    previa.rgba[d..d + 4].copy_from_slice(&t.rgba[o..o + 4]);
                }
            }
            feitos += w as u64 * h as u64;
            c.progresso.store((feitos as f64 / (l as u64 * a as u64) as f64 * 1e6) as u32, Ordering::Relaxed);
            c.mostrar(previa.clone());
        }
    }
    *c.fim.lock().unwrap() = Some(Imagem { l, a, rgba: tudo });
}

/// Pontos com amostra por segundo nesta cena e neste computador, medidos num quadro pequeno.
/// O tempo de uma imagem é `pontos × amostras / ritmo`.
pub fn medir_ritmo(p: &Preparada, rebatidas: u32) -> f64 {
    let (l, a) = (128, 72);
    let aj = Ajustes { rebatidas, ..Default::default() };
    let mut ac = Acumulador::novo(l, a);
    let t = Instant::now();
    while ac.amostras < 2 || (t.elapsed().as_secs_f32() < 0.15 && ac.amostras < 64) {
        ac.somar(p, &aj, 2, fios(), &|| false);
    }
    (l * a * ac.amostras) as f64 / t.elapsed().as_secs_f64().max(1e-4)
}
