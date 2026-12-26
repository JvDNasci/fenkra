// SPDX-License-Identifier: LGPL-2.1-or-later
//! Traçado de caminhos progressivo em processador (ADR 0115). Recebe malhas, materiais, luzes e
//! câmera; não conhece a interface nem o kernel. Unidade: milímetro, Z para cima.

pub mod amostra;
pub mod bsdf;
pub mod bvh;
pub mod filme;
pub mod gif;
pub mod imagem;
pub mod linha;
pub mod luz;
pub mod saida;
pub mod tracador;
pub mod trabalho;

pub use glam::{Affine3A, Vec2, Vec3};
use std::sync::Arc;

/// Malha de triângulos no sistema do corpo.
#[derive(Debug)]
pub struct Malha {
    pub pos: Vec<Vec3>,
    /// normal por vértice; vazia = facetado
    pub nrm: Vec<Vec3>,
    pub tris: Vec<[u32; 3]>,
    pub(crate) bvh: bvh::Bvh,
}

impl Malha {
    pub fn nova(pos: Vec<Vec3>, nrm: Vec<Vec3>, tris: Vec<[u32; 3]>) -> Arc<Malha> {
        let bvh = bvh::Bvh::nova(&pos, &tris);
        Arc::new(Malha { pos, nrm, tris, bvh })
    }
}

/// Imagem repetida nas três direções (triplanar), em cor linear.
#[derive(Debug)]
pub struct Textura {
    pub largura: usize,
    pub altura: usize,
    pub rgb: Vec<[f32; 3]>,
}

impl Textura {
    pub fn de_rgba(largura: usize, altura: usize, rgba: &[u8]) -> Arc<Textura> {
        let rgb = rgba.chunks_exact(4).map(|p| [0, 1, 2].map(|i| amostra::para_linear(p[i] as f32 / 255.))).collect();
        Arc::new(Textura { largura, altura, rgb })
    }
    fn ler(&self, u: f32, v: f32) -> Vec3 {
        let x = ((u.rem_euclid(1.)) * self.largura as f32) as usize % self.largura;
        let y = ((v.rem_euclid(1.)) * self.altura as f32) as usize % self.altura;
        Vec3::from(self.rgb[y * self.largura + x])
    }
    /// Média das três projeções, com peso pela normal.
    pub fn triplanar(&self, p: Vec3, n: Vec3, escala: f32) -> Vec3 {
        let w = n.abs().powf(4.);
        let w = w / (w.x + w.y + w.z).max(1e-6);
        let q = p / escala.max(1e-3);
        self.ler(q.y, q.z) * w.x + self.ler(q.x, q.z) * w.y + self.ler(q.x, q.y) * w.z
    }
}

/// Material físico. Cores em espaço linear.
#[derive(Clone, Debug)]
pub struct Material {
    pub cor: Vec3,
    pub metal: f32,
    pub rugosidade: f32,
    /// brilho da superfície de dielétrico; 0 deixa só o difuso
    pub especular: f32,
    pub transparencia: f32,
    pub ior: f32,
    pub verniz: f32,
    pub emissao: Vec3,
    pub textura: Option<Arc<Textura>>,
    pub escala_textura: f32,
}

impl Default for Material {
    fn default() -> Self {
        Material { cor: Vec3::splat(0.5), metal: 0., rugosidade: 0.5, especular: 1., transparencia: 0., ior: 1.5, verniz: 0., emissao: Vec3::ZERO, textura: None, escala_textura: 100. }
    }
}

/// Corpo posto na cena. A malha é compartilhada entre cópias.
#[derive(Clone)]
pub struct Objeto {
    pub malha: Arc<Malha>,
    pub posicao: Affine3A,
    pub material: usize,
    /// quem é (corpo ou componente), para a filmagem mover
    pub chave: u64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Piso {
    Nenhum,
    /// invisível, só recebe sombra
    Sombra { z: f32 },
    Liso { z: f32, cor: Vec3, rugosidade: f32 },
}

/// O que aparece atrás da peça (não ilumina).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fundo {
    /// o próprio ambiente
    Ambiente,
    /// degradê da base ao topo da imagem, cores de tela (0 a 1), sem exposição nem tom
    Degrade([f32; 3], [f32; 3]),
    Transparente,
}

/// Câmera de pinhole com lente fina opcional.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub olho: Vec3,
    pub frente: Vec3,
    pub direita: Vec3,
    pub cima: Vec3,
    /// metade da altura do quadro a 1 mm de distância (perspectiva) ou em mm (ortográfica)
    pub meia_altura: f32,
    pub orto: bool,
    /// raio da lente em mm; 0 = tudo nítido
    pub lente: f32,
    /// distância do plano em foco ao longo de `frente`
    pub foco: f32,
    /// deslocamento vertical da lente, em frações de meia altura (corrige verticais)
    pub desvio_vertical: f32,
}

impl Camera {
    pub fn olhando(olho: Vec3, alvo: Vec3, cima: Vec3, fov_vertical: f32) -> Camera {
        let frente = (alvo - olho).normalize_or(Vec3::X);
        let direita = frente.cross(cima).normalize_or(Vec3::Y);
        Camera { olho, frente, direita, cima: direita.cross(frente), meia_altura: (fov_vertical * 0.5).tan(), orto: false, lente: 0., foco: (alvo - olho).length(), desvio_vertical: 0. }
    }

    /// Endireita as verticais: a câmera passa a olhar na horizontal e a lente desce (ou sobe) até o
    /// ponto `alvo` continuar no centro, como numa câmera de arquitetura.
    pub fn endireitar(mut self, alvo: Vec3) -> Camera {
        let h = Vec3::new(self.frente.x, self.frente.y, 0.);
        if self.orto || h.length() < 0.2 {
            return self;
        }
        let d = alvo - self.olho;
        self.frente = h.normalize();
        self.direita = self.frente.cross(Vec3::Z).normalize();
        self.cima = Vec3::Z;
        let prof = d.dot(self.frente).max(1e-3);
        self.desvio_vertical = d.z / prof / self.meia_altura;
        self.foco = prof;
        self
    }

    /// Raio pelo ponto `(x, y)` da imagem `l` por `a` (y para baixo), com a lente sorteada em `u`.
    pub fn raio(&self, x: f32, y: f32, l: u32, a: u32, u: Vec2) -> (Vec3, Vec3) {
        let sx = (2. * x / l as f32 - 1.) * self.meia_altura * l as f32 / a as f32;
        let sy = (1. - 2. * y / a as f32 + self.desvio_vertical) * self.meia_altura;
        if self.orto {
            return (self.olho + self.direita * sx + self.cima * sy, self.frente);
        }
        let d = self.frente + self.direita * sx + self.cima * sy;
        if self.lente <= 0. {
            return (self.olho, d.normalize());
        }
        // lente fina: os raios do disco se encontram no plano em foco
        let alvo = self.olho + d * self.foco;
        let disco = amostra::disco(u) * self.lente;
        let o = self.olho + self.direita * disco.x + self.cima * disco.y;
        (o, (alvo - o).normalize())
    }
}

/// Tudo que o traçador precisa.
#[derive(Clone)]
pub struct Cena {
    pub objetos: Vec<Objeto>,
    pub materiais: Vec<Material>,
    pub luzes: Vec<luz::Luz>,
    pub ambiente: Arc<luz::Ambiente>,
    pub piso: Piso,
    pub fundo: Fundo,
    pub camera: Camera,
}

impl Default for Cena {
    fn default() -> Self {
        Cena { objetos: vec![], materiais: vec![Material::default()], luzes: vec![], ambiente: Arc::new(luz::Ambiente::preto()), piso: Piso::Nenhum, fundo: Fundo::Ambiente, camera: Camera::olhando(Vec3::new(0., -10., 0.), Vec3::ZERO, Vec3::Z, 0.6) }
    }
}

impl Cena {
    /// Caixa envolvente de todos os corpos.
    pub fn caixa(&self) -> Option<(Vec3, Vec3)> {
        let mut r: Option<(Vec3, Vec3)> = None;
        for o in &self.objetos {
            let (lo, hi) = o.malha.bvh.caixa();
            for i in 0..8 {
                let p = Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z });
                let p = o.posicao.transform_point3(p);
                r = Some(r.map_or((p, p), |(a, b)| (a.min(p), b.max(p))));
            }
        }
        r
    }
}
