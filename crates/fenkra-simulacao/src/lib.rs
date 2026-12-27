// SPDX-License-Identifier: LGPL-2.1-or-later
//! Análise estática linear de uma peça sólida (B132, B159, B193, B195), modos de vibração e calor (B194).
//!
//! Recebe a malha fechada da superfície com o número da face de cada triângulo, o material, as fixações e
//! as cargas; devolve deslocamento, tensão de von Mises e reações. Não conhece documento, interface nem
//! kernel. O método está no ADR 0116: hexaedros quadráticos numa grade alinhada às faces planas, com
//! integração só no material das células cortadas.
//!
//! Unidades: mm, N, MPa e g/cm³.
//!
//! Outro motor (como o CalculiX, em processo à parte) entra implementando [`Resolvedor`].

pub mod elemento;
pub mod grade;
pub mod leitura;
mod calculo;
mod cargas;
pub mod fadiga;
pub mod materiais;
pub mod medidas;
pub mod sistema;
pub mod validacao;
mod validacao_fisica;
pub mod verificar;

pub use calculo::{contato, externo, flambagem, modal, termica, topologia, Apoio, Interno};
pub use materiais::{mecanica, ruptura, Mecanica};
pub use verificar::{verificar, Aviso, Problema};

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

/// Gravidade padrão, em mm/s².
pub const G: f64 = 9806.65;

/// Superfície fechada da peça: triângulos com a normal para fora e a face de cada um.
#[derive(Clone, Debug, Default)]
pub struct MalhaFechada {
    pub pos: Vec<[f64; 3]>,
    pub tri: Vec<[u32; 3]>,
    pub face: Vec<u32>,
}

impl MalhaFechada {
    pub fn pontos(&self, t: usize) -> [[f64; 3]; 3] {
        self.tri[t].map(|i| self.pos[i as usize])
    }
    pub fn volume(&self) -> f64 {
        (0..self.tri.len()).map(|t| grade::dot(self.pontos(t)[0], grade::area_vet(&self.pontos(t))) / 3.).sum()
    }
    /// Área das faces pedidas.
    pub fn area(&self, faces: &[u32]) -> f64 {
        (0..self.tri.len()).filter(|t| faces.contains(&self.face[*t])).map(|t| grade::norma(grade::area_vet(&self.pontos(t)))).sum()
    }
    /// Normal média das faces (não unitária em face curva; zero em face fechada).
    pub fn normal(&self, faces: &[u32]) -> [f64; 3] {
        let mut n = [0.; 3];
        for t in (0..self.tri.len()).filter(|t| faces.contains(&self.face[*t])) {
            let a = grade::area_vet(&self.pontos(t));
            n = [n[0] + a[0], n[1] + a[1], n[2] + a[2]];
        }
        let a = self.area(faces).max(1e-300);
        n.map(|v| v / a)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Carga {
    /// força total, espalhada por igual na área das faces (N)
    Forca { faces: Vec<u32>, vetor: [f64; 3] },
    /// pressão contra as faces (MPa); negativa puxa
    Pressao { faces: Vec<u32>, valor: f64 },
    /// aceleração em toda a peça (mm/s²): o peso próprio é a gravidade
    Volume { aceleracao: [f64; 3] },
    /// pino que empurra um furo (N): a pressão fica só no lado encostado e cai com o cosseno
    Mancal { faces: Vec<u32>, vetor: [f64; 3] },
    /// torque ou momento puro nas faces (N·mm)
    Momento { faces: Vec<u32>, vetor: [f64; 3] },
    /// inércia da peça que gira: o corpo inteiro sente −ρ(α×r + ω×(ω×r)), em rad/s² e rad/s
    Rotacao { centro: [f64; 3], velocidade: [f64; 3], aceleracao: [f64; 3] },
}

impl Carga {
    /// Faces em que a carga age; `None` se ela pega o corpo inteiro.
    pub fn faces(&self) -> Option<&[u32]> {
        match self {
            Carga::Forca { faces, .. } | Carga::Pressao { faces, .. } | Carga::Mancal { faces, .. } | Carga::Momento { faces, .. } => Some(faces),
            Carga::Volume { .. } | Carga::Rotacao { .. } => None,
        }
    }
    /// Os números da carga, na ordem em que foram escritos.
    pub fn numeros(&self) -> Vec<f64> {
        match self {
            Carga::Forca { vetor, .. } | Carga::Mancal { vetor, .. } | Carga::Momento { vetor, .. } => vetor.to_vec(),
            Carga::Pressao { valor, .. } => vec![*valor],
            Carga::Volume { aceleracao } => aceleracao.to_vec(),
            Carga::Rotacao { centro, velocidade, aceleracao } => [*centro, *velocidade, *aceleracao].concat(),
        }
    }
}

/// Material isotrópico; o que falta fica em `None`, e o verificador explica.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Material {
    /// módulo de elasticidade (MPa)
    pub e: Option<f64>,
    pub nu: f64,
    /// tensão de escoamento (MPa)
    pub escoamento: Option<f64>,
    /// g/cm³
    pub densidade: f64,
}

#[derive(Clone, Debug)]
pub struct Modelo {
    pub malha: MalhaFechada,
    pub material: Material,
    pub fixas: Vec<u32>,
    pub cargas: Vec<Carga>,
    /// lado máximo do elemento (mm)
    pub tamanho: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Resultado {
    /// superfície cortada pela grade, para pintar: posição original, normal, deslocamento e tensão
    pub pos: Vec<[f32; 3]>,
    pub nrm: Vec<[f32; 3]>,
    pub desloc: Vec<[f32; 3]>,
    pub vm: Vec<f32>,
    pub tri: Vec<[u32; 3]>,
    pub desloc_max: f64,
    pub onde_desloc: [f64; 3],
    pub vm_max: f64,
    pub onde_vm: [f64; 3],
    /// a maior tensão fica a menos de um elemento de uma face fixa (pico que cresce ao refinar)
    pub pico_na_fixacao: bool,
    /// maior tensão a mais de um elemento e meio das faces fixas (0 se não sobra peça)
    pub vm_longe: f64,
    /// soma das cargas, soma das reações e a diferença relativa
    pub carga_total: [f64; 3],
    pub reacao_total: [f64; 3],
    /// maior diferença relativa entre cargas e reações, em força e em momento
    pub desequilibrio: f64,
    pub lado_max: f64,
    pub lado_min: f64,
    pub elementos: usize,
    pub nos: usize,
    pub passos: usize,
    pub residuo: f64,
    /// volume integrado pelos elementos contra o volume da superfície (diferença relativa)
    pub erro_volume: f64,
    /// energia elástica guardada na peça (N·mm)
    pub energia: f64,
    pub segundos: f64,
}

impl Resultado {
    /// Menor fator de segurança contra o escoamento.
    pub fn fator(&self, escoamento: f64) -> f64 {
        escoamento / self.vm_max.max(1e-12)
    }
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum ErroSim {
    #[error("a superfície da peça não está fechada")]
    MalhaAberta,
    #[error("malha grande demais: {nos} contra o limite de {maximo}; aumente o elemento")]
    MalhaGrande { nos: usize, maximo: usize },
    #[error("faltam dados: {0}")]
    Incompleto(String),
    #[error("uma parte da peça está solta: sem fixação, ela não tem resposta estática")]
    ParteSolta,
    #[error("o elemento é grande demais para a peça: nenhum ficou com material suficiente")]
    ElementoGrande,
    #[error("o cálculo não convergiu ({passos} passos, resíduo {residuo:.1e})")]
    NaoConvergiu { passos: usize, residuo: f64 },
    #[error("cancelado")]
    Cancelado,
}

/// Cancelar e progresso, divididos entre a interface e o fio do cálculo.
#[derive(Clone, Debug, Default)]
pub struct Controle {
    parar: Arc<AtomicBool>,
    feito: Arc<AtomicU32>,
}

impl Controle {
    pub fn cancelar(&self) {
        self.parar.store(true, Ordering::Relaxed);
    }
    pub fn cancelado(&self) -> bool {
        self.parar.load(Ordering::Relaxed)
    }
    pub(crate) fn progresso(&self, f: f32) {
        self.feito.store((f.clamp(0., 1.) * 1000.) as u32, Ordering::Relaxed);
    }
    /// Fração feita, de 0 a 1.
    pub fn fracao(&self) -> f32 {
        self.feito.load(Ordering::Relaxed) as f32 / 1000.
    }
}

/// Um motor de cálculo. O interno é [`Interno`]; um solver externo escreve o arquivo dele a partir do
/// mesmo [`Modelo`] e devolve o mesmo [`Resultado`].
pub trait Resolvedor {
    fn nome(&self) -> &'static str;
    fn resolver(&self, m: &Modelo, c: &Controle) -> Result<Resultado, ErroSim>;
}
