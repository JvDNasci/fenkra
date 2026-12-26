// SPDX-License-Identifier: LGPL-2.1-or-later
//! Linha do tempo da filmagem: quantos quadros, o instante de cada um e onde fica a câmera.

use glam::Vec3;
use std::f32::consts::{PI, TAU};

/// Quantos quadros tem um filme.
pub fn quadros(duracao: f32, por_segundo: u32) -> u32 {
    ((duracao.max(0.) * por_segundo.max(1) as f32).round() as u32).max(1)
}

pub(crate) fn suavizar(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}

/// Instante (0 a 1) do quadro `i` de `n`. Com `ciclico` (volta completa, explodir e montar) o último
/// quadro para um passo antes do fim, para o laço não repetir o primeiro.
pub fn instante(i: u32, n: u32, ciclico: bool, suave: bool) -> f32 {
    let d = if ciclico { n } else { n.saturating_sub(1) };
    let t = if d == 0 { 0. } else { i.min(d) as f32 / d as f32 };
    if suave { suavizar(t) } else { t }
}

/// Câmera em órbita: alvo, giro e inclinação em radianos, distância.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pose {
    pub alvo: Vec3,
    pub giro: f32,
    pub inclinacao: f32,
    pub distancia: f32,
}

impl Pose {
    pub fn olho(&self) -> Vec3 {
        let (cp, sp) = (self.inclinacao.cos(), self.inclinacao.sin());
        self.alvo + self.distancia * Vec3::new(cp * self.giro.cos(), cp * self.giro.sin(), sp)
    }
    pub fn cima(&self) -> Vec3 {
        let (cp, sp) = (self.inclinacao.cos(), self.inclinacao.sin());
        Vec3::new(-sp * self.giro.cos(), -sp * self.giro.sin(), cp)
    }
}

/// Volta em torno da peça.
pub fn giro(base: Pose, graus: f32, t: f32) -> Pose {
    Pose { giro: base.giro + graus.to_radians() * t, ..base }
}

/// Voo pelas câmeras, em trechos de mesma duração, sempre pelo giro mais curto; cada trecho começa e
/// termina devagar.
pub fn voo(cameras: &[Pose], t: f32) -> Option<Pose> {
    let n = cameras.len();
    if n < 2 {
        return cameras.first().copied();
    }
    let x = t.clamp(0., 1.) * (n - 1) as f32;
    let i = (x as usize).min(n - 2);
    let s = suavizar(x - i as f32);
    let (a, b) = (cameras[i], cameras[i + 1]);
    let d = (b.giro - a.giro + PI).rem_euclid(TAU) - PI;
    let l = |a: f32, b: f32| a + (b - a) * s;
    Some(Pose { alvo: a.alvo.lerp(b.alvo, s), giro: a.giro + d * s, inclinacao: l(a.inclinacao, b.inclinacao), distancia: l(a.distancia, b.distancia) })
}

/// Quanto a vista está explodida no instante `t`: abre até a metade, segura um pouco e monta de novo.
pub fn explosao(t: f32) -> f32 {
    let x = (1. - (2. * t.rem_euclid(1.) - 1.).abs()) * 1.25;
    suavizar(x.min(1.))
}

use crate::imagem::{fios, ladrilho, Revelacao};
use crate::saida::Sequencia;
use crate::tracador::{Ajustes, Preparada};
use crate::{Camera, Cena};
use glam::Affine3A;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

/// O que muda num quadro: a câmera e a posição de quem se move.
#[derive(Clone)]
pub struct Quadro {
    pub camera: Camera,
    /// (chave do corpo, movimento no mundo aplicado sobre a posição base)
    pub movimentos: Vec<(u64, Affine3A)>,
}

/// A cena do quadro. As malhas e as árvores de busca são as mesmas: só as posições mudam.
pub fn cena_do_quadro(base: &Cena, q: &Quadro) -> Cena {
    let mut c = base.clone();
    c.camera = q.camera;
    for o in &mut c.objetos {
        if let Some((_, m)) = q.movimentos.iter().find(|m| m.0 == o.chave) {
            o.posicao = *m * o.posicao;
        }
    }
    c
}

/// Gravação em andamento, fora do fio de quem pediu.
#[derive(Default)]
pub struct Andamento {
    pub feitos: AtomicU32,
    pub cancelar: AtomicBool,
    pub fim: Mutex<Option<Result<(), String>>>,
}

#[derive(Clone, Copy)]
pub struct Formato {
    pub largura: u32,
    pub altura: u32,
    pub amostras: u32,
    pub ajustes: Ajustes,
    pub revelacao: Revelacao,
}

/// Calcula os quadros que faltam na sequência. Quadro pronto em disco é mantido.
pub fn gravar(base: &Cena, quadros: &[Quadro], f: Formato, seq: &Sequencia, a: &Andamento) -> Result<(), String> {
    for i in seq.proximo()..quadros.len() as u32 {
        a.feitos.store(i, Ordering::Relaxed);
        let parar = || a.cancelar.load(Ordering::Relaxed);
        let p = Preparada::nova(cena_do_quadro(base, &quadros[i as usize]));
        let im = ladrilho(&p, &f.ajustes, &f.revelacao, f.largura, f.altura, [0, 0, f.largura, f.altura], f.amostras, fios(), &parar);
        if parar() {
            return Err("cancelado".into());
        }
        seq.gravar_quadro(i, &im)?;
    }
    a.feitos.store(quadros.len() as u32, Ordering::Relaxed);
    Ok(())
}

/// [`gravar`] em outro fio; `depois` roda no fim (montar GIF ou MP4).
pub fn iniciar(base: Cena, quadros: Vec<Quadro>, f: Formato, seq: Sequencia, depois: impl FnOnce(&Sequencia) -> Result<(), String> + Send + 'static) -> Arc<Andamento> {
    let a = Arc::new(Andamento::default());
    let b = a.clone();
    std::thread::spawn(move || {
        let r = gravar(&base, &quadros, f, &seq, &b).and_then(|()| depois(&seq));
        *b.fim.lock().unwrap() = Some(r);
    });
    a
}
