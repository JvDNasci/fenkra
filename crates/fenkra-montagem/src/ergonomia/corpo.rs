// SPDX-License-Identifier: LGPL-2.1-or-later
//! Corpo articulado do manequim (B152): juntas com limite, posição de cada parte e forma no 3D.
//!
//! No sistema do manequim, +X é a frente, +Y a esquerda, +Z para cima e o piso fica em z = 0. A postura é
//! uma lista de ângulos em graus na ordem de [`GDL`], que é a ordem gravada no arquivo: não reordenar.

use super::medidas::Medidas;
use crate::{Placement, V3};
use serde::{Deserialize, Serialize};

pub const N: usize = 28;
pub const TRONCO: usize = 0;
pub const PESCOCO: usize = 3;
/// Dentro do braço: flexão, abdução e giro do ombro, cotovelo, pronação, flexão e desvio do punho.
pub const BRACO: [usize; 2] = [6, 13];
/// Dentro da perna: flexão e abdução do quadril, joelho, tornozelo.
pub const PERNA: [usize; 2] = [20, 24];

/// Lado do corpo, usado como índice: 0 esquerdo, 1 direito.
pub const ESQ: usize = 0;
pub const DIR: usize = 1;

pub fn sinal(lado: usize) -> f64 {
    if lado == ESQ {
        1.
    } else {
        -1.
    }
}

/// Partes do corpo que recebem cor.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Seg {
    Cabeca,
    Tronco,
    BracoE,
    AntebracoE,
    MaoE,
    BracoD,
    AntebracoD,
    MaoD,
    CoxaE,
    PernaE,
    PeE,
    CoxaD,
    PernaD,
    PeD,
}

pub const N_SEG: usize = 14;

impl Seg {
    pub const TODOS: [Seg; N_SEG] = [Seg::Cabeca, Seg::Tronco, Seg::BracoE, Seg::AntebracoE, Seg::MaoE, Seg::BracoD, Seg::AntebracoD, Seg::MaoD, Seg::CoxaE, Seg::PernaE, Seg::PeE, Seg::CoxaD, Seg::PernaD, Seg::PeD];

    pub fn nome(self) -> &'static str {
        match self {
            Seg::Cabeca => "Pescoço e cabeça",
            Seg::Tronco => "Tronco",
            Seg::BracoE => "Braço esquerdo",
            Seg::AntebracoE => "Antebraço esquerdo",
            Seg::MaoE => "Mão esquerda",
            Seg::BracoD => "Braço direito",
            Seg::AntebracoD => "Antebraço direito",
            Seg::MaoD => "Mão direita",
            Seg::CoxaE => "Coxa esquerda",
            Seg::PernaE => "Perna esquerda",
            Seg::PeE => "Pé esquerdo",
            Seg::CoxaD => "Coxa direita",
            Seg::PernaD => "Perna direita",
            Seg::PeD => "Pé direito",
        }
    }
}

/// Faixas de cor de uma junta: verde por dentro, amarela por fora dela, vermelha no resto.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Faixa {
    pub verde: [f64; 2],
    pub amarela: [f64; 2],
}

pub struct Gdl {
    pub nome: &'static str,
    pub seg: Seg,
    pub min: f64,
    pub max: f64,
    /// sem faixa publicada, a junta não ganha cor
    pub faixa: Option<Faixa>,
}

const fn f(v0: f64, v1: f64, a0: f64, a1: f64) -> Option<Faixa> {
    Some(Faixa { verde: [v0, v1], amarela: [a0, a1] })
}

const fn g(nome: &'static str, seg: Seg, min: f64, max: f64, faixa: Option<Faixa>) -> Gdl {
    Gdl { nome, seg, min, max, faixa }
}

/// Giro, inclinação lateral e abertura só dizem "tem ou não tem" nos métodos; os 10° e 20° são critério do Fenkra.
const DE_LADO: Option<Faixa> = f(-10., 10., -20., 20.);

/// Limites: amplitude medida em adultos (fontes em `procedencia.md`); os 90° de flexão do tronco são
/// sugestão. Faixas de cor: seguem as divisões de ângulo que o RULA e o REBA usam para pontuar; a escolha
/// do que é verde, amarelo e vermelho, e os poucos graus de tolerância, são critério do Fenkra.
pub static GDL: [Gdl; N] = [
    g("Inclinar para a frente", Seg::Tronco, -25., 90., f(-5., 20., -20., 60.)),
    g("Inclinar para a esquerda", Seg::Tronco, -25., 25., DE_LADO),
    g("Girar para a esquerda", Seg::Tronco, -30., 30., DE_LADO),
    g("Baixar a cabeça", Seg::Cabeca, -75., 60., f(-5., 10., -10., 20.)),
    g("Inclinar para a esquerda", Seg::Cabeca, -45., 45., DE_LADO),
    g("Girar para a esquerda", Seg::Cabeca, -80., 80., DE_LADO),
    g("Levantar para a frente", Seg::BracoE, -50., 168.8, f(-20., 20., -50., 90.)),
    g("Abrir para o lado", Seg::BracoE, -50., 180., f(-20., 20., -50., 90.)),
    g("Girar para dentro", Seg::BracoE, -90., 90., None),
    g("Dobrar o cotovelo", Seg::AntebracoE, 0., 144.6, f(60., 100., 0., 144.6)),
    g("Virar a palma para baixo", Seg::AntebracoE, -85., 76.9, None),
    g("Dobrar o punho", Seg::MaoE, -60., 60., f(-5., 5., -15., 15.)),
    g("Desviar para o polegar", Seg::MaoE, -30., 20., f(-5., 5., -15., 15.)),
    g("Levantar para a frente", Seg::BracoD, -50., 168.8, f(-20., 20., -50., 90.)),
    g("Abrir para o lado", Seg::BracoD, -50., 180., f(-20., 20., -50., 90.)),
    g("Girar para dentro", Seg::BracoD, -90., 90., None),
    g("Dobrar o cotovelo", Seg::AntebracoD, 0., 144.6, f(60., 100., 0., 144.6)),
    g("Virar a palma para baixo", Seg::AntebracoD, -85., 76.9, None),
    g("Dobrar o punho", Seg::MaoD, -60., 60., f(-5., 5., -15., 15.)),
    g("Desviar para o polegar", Seg::MaoD, -30., 20., f(-5., 5., -15., 15.)),
    g("Levantar para a frente", Seg::CoxaE, -17.4, 130.4, None),
    g("Abrir para o lado", Seg::CoxaE, -20., 40., None),
    g("Dobrar o joelho", Seg::PernaE, 0., 137.7, f(0., 30., 0., 60.)),
    g("Levantar a ponta do pé", Seg::PeE, -54.6, 12.7, None),
    g("Levantar para a frente", Seg::CoxaD, -17.4, 130.4, None),
    g("Abrir para o lado", Seg::CoxaD, -20., 40., None),
    g("Dobrar o joelho", Seg::PernaD, 0., 137.7, f(0., 30., 0., 60.)),
    g("Levantar a ponta do pé", Seg::PeD, -54.6, 12.7, None),
];

/// Joelho de cada perna, para a exceção de quem está sentado.
pub fn e_joelho(i: usize) -> bool {
    i == PERNA[0] + 2 || i == PERNA[1] + 2
}

/// Como o corpo se apoia: os métodos pedem isto, e o ângulo das juntas sozinho não diz.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Apoio {
    #[default]
    DoisPes,
    UmPe,
    Sentado,
    Ajoelhado,
    Andando,
}

impl Apoio {
    pub const TODOS: [Apoio; 5] = [Apoio::DoisPes, Apoio::UmPe, Apoio::Sentado, Apoio::Ajoelhado, Apoio::Andando];

    pub fn nome(self) -> &'static str {
        match self {
            Apoio::DoisPes => "De pé nos dois pés",
            Apoio::UmPe => "De pé num pé só",
            Apoio::Sentado => "Sentado",
            Apoio::Ajoelhado => "Ajoelhado",
            Apoio::Andando => "Andando",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Postura {
    /// ângulos em graus, na ordem de [`GDL`]
    pub g: [f64; N],
    #[serde(default)]
    pub apoio: Apoio,
}

impl Postura {
    /// Troca o lado esquerdo pelo direito, com o tronco e o pescoço para o outro lado.
    pub fn espelhada(&self) -> Postura {
        let mut p = *self;
        for i in 0..7 {
            p.g[BRACO[0] + i] = self.g[BRACO[1] + i];
            p.g[BRACO[1] + i] = self.g[BRACO[0] + i];
        }
        for i in 0..4 {
            p.g[PERNA[0] + i] = self.g[PERNA[1] + i];
            p.g[PERNA[1] + i] = self.g[PERNA[0] + i];
        }
        for i in [TRONCO + 1, TRONCO + 2, PESCOCO + 1, PESCOCO + 2] {
            p.g[i] = -self.g[i];
        }
        p
    }

    /// Entre `self` e `b`; o apoio muda no meio do caminho.
    pub fn entre(&self, b: &Postura, t: f64) -> Postura {
        let mut p = if t < 0.5 { *self } else { *b };
        for i in 0..N {
            p.g[i] = self.g[i] + (b.g[i] - self.g[i]) * t;
        }
        p
    }

    /// Posturas prontas, com o nome mostrado. São pontos de partida, sem valor de norma.
    pub fn prontas() -> Vec<(&'static str, Postura)> {
        let mut em_pe = Postura::default();
        for l in [ESQ, DIR] {
            em_pe.g[BRACO[l] + 1] = 6.;
            em_pe.g[BRACO[l] + 3] = 10.;
        }
        let bracos = |p: &mut Postura, ombro: f64, cotovelo: f64| {
            for l in [ESQ, DIR] {
                p.g[BRACO[l]] = ombro;
                p.g[BRACO[l] + 3] = cotovelo;
            }
        };
        let pernas = |p: &mut Postura, quadril: f64, joelho: f64, tornozelo: f64| {
            for l in [ESQ, DIR] {
                p.g[PERNA[l]] = quadril;
                p.g[PERNA[l] + 2] = joelho;
                p.g[PERNA[l] + 3] = tornozelo;
            }
        };
        let mut bancada = em_pe;
        bracos(&mut bancada, 15., 80.);
        bancada.g[PESCOCO] = 10.;
        let mut sentado = em_pe;
        sentado.apoio = Apoio::Sentado;
        pernas(&mut sentado, 90., 90., 0.);
        bracos(&mut sentado, 15., 80.);
        let mut agachado = em_pe;
        agachado.g[TRONCO] = 30.;
        pernas(&mut agachado, 95., 107., 12.);
        bracos(&mut agachado, 60., 20.);
        let mut curvado = em_pe;
        curvado.g[TRONCO] = 70.;
        bracos(&mut curvado, 70., 5.);
        let mut acima = em_pe;
        bracos(&mut acima, 140., 30.);
        acima.g[PESCOCO] = -25.;
        let mut ajoelhado = em_pe;
        ajoelhado.apoio = Apoio::Ajoelhado;
        pernas(&mut ajoelhado, 0., 90., -54.5);
        bracos(&mut ajoelhado, 30., 70.);
        vec![
            ("De pé", em_pe),
            ("Na bancada", bancada),
            ("Sentado", sentado),
            ("Agachado", agachado),
            ("Curvado", curvado),
            ("Braços acima da cabeça", acima),
            ("Ajoelhado", ajoelhado),
        ]
    }
}

fn giro(eixo: usize, graus: f64) -> Placement {
    let (s, c) = graus.to_radians().sin_cos();
    let rot = match eixo {
        0 => [[1., 0., 0.], [0., c, s], [0., -s, c]],
        1 => [[c, 0., -s], [0., 1., 0.], [s, 0., c]],
        _ => [[c, s, 0.], [-s, c, 0.], [0., 0., 1.]],
    };
    Placement { origin: [0.; 3], rot }
}

fn em(o: V3) -> Placement {
    Placement { origin: o, ..Default::default() }
}

/// Posição de cada parte. Tronco e cabeça crescem em +Z; os membros descem em −Z a partir da junta.
#[derive(Clone, Copy, Debug)]
pub struct Esqueleto {
    pub quadril: Placement,
    pub tronco: Placement,
    pub cabeca: Placement,
    pub braco: [Placement; 2],
    pub antebraco: [Placement; 2],
    pub mao: [Placement; 2],
    pub coxa: [Placement; 2],
    pub perna: [Placement; 2],
    pub pe: [Placement; 2],
    pub olhos: V3,
    /// centro da pegada, na metade do comprimento da mão
    pub pega: [V3; 2],
}

/// Monta o corpo no sistema do manequim e o encosta no piso pelo ponto mais baixo (sola ou joelho).
pub fn esqueleto(m: &Medidas, p: &Postura) -> Esqueleto {
    let a = &p.g;
    let quadril = em([0., 0., 0.]);
    // o tronco dobra na altura do quadril, a mesma linha usada para medir a inclinação nos métodos
    let tronco = quadril.then(&giro(1, a[TRONCO])).then(&giro(0, -a[TRONCO + 1])).then(&giro(2, a[TRONCO + 2]));
    let cabeca = tronco.then(&em([0., 0., m.altura_pescoco - m.altura_quadril])).then(&giro(1, a[PESCOCO])).then(&giro(0, -a[PESCOCO + 1])).then(&giro(2, a[PESCOCO + 2]));
    let mut e = Esqueleto { quadril, tronco, cabeca, braco: [quadril; 2], antebraco: [quadril; 2], mao: [quadril; 2], coxa: [quadril; 2], perna: [quadril; 2], pe: [quadril; 2], olhos: [0.; 3], pega: [[0.; 3]; 2] };
    for l in [ESQ, DIR] {
        let s = sinal(l);
        let b = BRACO[l];
        e.braco[l] = tronco.then(&em([0., s * m.largura_ombros / 2., m.altura_ombro - m.altura_quadril])).then(&giro(1, -a[b])).then(&giro(0, s * a[b + 1])).then(&giro(2, -s * a[b + 2]));
        e.antebraco[l] = e.braco[l].then(&em([0., 0., -m.braco])).then(&giro(1, -a[b + 3])).then(&giro(2, -s * a[b + 4]));
        // palma para dentro com o braço caído: dobrar o punho leva a mão para o corpo
        e.mao[l] = e.antebraco[l].then(&em([0., 0., -m.antebraco])).then(&giro(0, -s * a[b + 5])).then(&giro(1, -a[b + 6]));
        e.pega[l] = e.mao[l].point([0., 0., -m.mao / 2.]);
        let q = PERNA[l];
        e.coxa[l] = quadril.then(&em([0., s * m.largura_quadril / 4., 0.])).then(&giro(1, -a[q])).then(&giro(0, s * a[q + 1]));
        e.perna[l] = e.coxa[l].then(&em([0., 0., -(m.altura_quadril - m.altura_joelho)])).then(&giro(1, a[q + 2]));
        e.pe[l] = e.perna[l].then(&em([0., 0., -(m.altura_joelho - m.altura_tornozelo)])).then(&giro(1, -a[q + 3]));
    }
    // olhos na frente da cabeça, na altura medida
    e.olhos = cabeca.point([m.fundo_cabeca * 0.45, 0., m.altura_olhos - m.altura_pescoco]);
    let baixo = [ESQ, DIR].iter().flat_map(|&l| {
        let (calcanhar, ponta) = pe_no_chao(m);
        [e.pe[l].point(calcanhar)[2], e.pe[l].point(ponta)[2], e.perna[l].origin[2] - RAIO_JOELHO * largura(m)]
    });
    let z = baixo.fold(f64::INFINITY, f64::min);
    e.mover([0., 0., -z]);
    e
}

/// Calcanhar e ponta do pé na sola, no sistema do pé (tornozelo na origem).
fn pe_no_chao(m: &Medidas) -> (V3, V3) {
    ([-0.25 * m.pe, 0., -m.altura_tornozelo], [0.75 * m.pe, 0., -m.altura_tornozelo])
}

const RAIO_JOELHO: f64 = 55.;

/// Quanto o corpo é mais largo ou mais fino que o P50 de homem, pelo peso para a altura. Só aparência.
fn largura(m: &Medidas) -> f64 {
    ((m.peso / 84.6) / (m.estatura / 1755.)).max(0.05).sqrt()
}

impl Esqueleto {
    fn mover(&mut self, t: V3) {
        let soma = |v: &mut V3| (0..3).for_each(|i| v[i] += t[i]);
        for p in [&mut self.quadril, &mut self.tronco, &mut self.cabeca] {
            soma(&mut p.origin);
        }
        for v in [&mut self.braco, &mut self.antebraco, &mut self.mao, &mut self.coxa, &mut self.perna, &mut self.pe] {
            v.iter_mut().for_each(|p| soma(&mut p.origin));
        }
        soma(&mut self.olhos);
        self.pega.iter_mut().for_each(soma);
    }

    /// O mesmo corpo no sistema de fora.
    pub fn no_mundo(&self, l: &Placement) -> Esqueleto {
        let p = |a: &Placement| l.then(a);
        let d = |a: &[Placement; 2]| [l.then(&a[0]), l.then(&a[1])];
        Esqueleto {
            quadril: p(&self.quadril),
            tronco: p(&self.tronco),
            cabeca: p(&self.cabeca),
            braco: d(&self.braco),
            antebraco: d(&self.antebraco),
            mao: d(&self.mao),
            coxa: d(&self.coxa),
            perna: d(&self.perna),
            pe: d(&self.pe),
            olhos: l.point(self.olhos),
            pega: self.pega.map(|q| l.point(q)),
        }
    }

    /// Direção do olhar.
    pub fn olhar(&self) -> V3 {
        self.cabeca.dir([1., 0., 0.])
    }
}

// ------------------------------------------------------------------ forma

/// Superfície de uma parte: anéis elípticos ao longo de Z local, de uma ponta à outra.
/// Cada anel é `[z, x do centro, raio em x, raio em y]`.
pub struct Forma {
    pub seg: Seg,
    pub lugar: Placement,
    pub aneis: Vec<[f64; 4]>,
}

/// Volumes do corpo no sistema do manequim. Tronco, cabeça, mãos e pés seguem as medidas; a grossura dos
/// membros é figura, proporcional ao peso.
pub fn formas(m: &Medidas, e: &Esqueleto) -> Vec<Forma> {
    let k = largura(m);
    let ombro = m.altura_ombro - m.altura_quadril;
    let nuca = m.altura_pescoco - m.altura_quadril;
    let topo = m.estatura - m.altura_pescoco;
    let mut v = vec![
        Forma {
            seg: Seg::Tronco,
            lugar: e.tronco,
            aneis: vec![
                [-90. * k, 0., 0.2 * m.fundo_quadril, 0.22 * m.largura_quadril],
                [-60. * k, -4., 0.42 * m.fundo_quadril, 0.42 * m.largura_quadril],
                [0., -6., 0.5 * m.fundo_quadril, 0.5 * m.largura_quadril],
                [0.36 * ombro, 0., 0.5 * m.fundo_cintura, 0.5 * m.largura_cintura],
                [0.72 * ombro, 4., 0.5 * m.fundo_torax, 0.5 * m.largura_torax],
                [0.92 * ombro, 0., 0.42 * m.fundo_torax, 0.47 * m.largura_ombros],
                [ombro + 12., -6., 0.27 * m.fundo_torax, 0.36 * m.largura_ombros],
                [nuca - 8., -8., 62. * k, 62. * k],
            ],
        },
        Forma {
            seg: Seg::Cabeca,
            lugar: e.cabeca,
            aneis: {
                let (fx, fy) = (0.5 * m.fundo_cabeca, 0.5 * m.largura_cabeca);
                vec![
                    [-20., -8., 60. * k, 60. * k],
                    [0.16 * topo, 4., 56. * k, 54. * k],
                    [0.28 * topo, 14., 0.72 * fx, 0.66 * fy],
                    [0.42 * topo, 12., 0.9 * fx, 0.86 * fy],
                    [0.62 * topo, 6., fx, fy],
                    [0.8 * topo, 2., 0.94 * fx, 0.94 * fy],
                    [0.93 * topo, 0., 0.66 * fx, 0.66 * fy],
                    [topo, 0., 0.08 * fx, 0.08 * fy],
                ]
            },
        },
    ];
    let segs = [[Seg::BracoE, Seg::AntebracoE, Seg::MaoE, Seg::CoxaE, Seg::PernaE, Seg::PeE], [Seg::BracoD, Seg::AntebracoD, Seg::MaoD, Seg::CoxaD, Seg::PernaD, Seg::PeD]];
    let coxa = m.altura_quadril - m.altura_joelho;
    let perna = m.altura_joelho - m.altura_tornozelo;
    for l in [ESQ, DIR] {
        let s = segs[l];
        v.push(Forma { seg: s[0], lugar: e.braco[l], aneis: vec![[46. * k, 0., 8., 8.], [34. * k, 0., 40. * k, 36. * k], [0., 0., 56. * k, 50. * k], [-0.4 * m.braco, 0., 52. * k, 45. * k], [-0.85 * m.braco, 0., 42. * k, 39. * k], [-m.braco, 0., 40. * k, 38. * k], [-m.braco - 26. * k, 0., 8., 8.]] });
        v.push(Forma { seg: s[1], lugar: e.antebraco[l], aneis: vec![[24. * k, 0., 10., 10.], [0., 0., 41. * k, 39. * k], [-0.28 * m.antebraco, 0., 46. * k, 42. * k], [-0.75 * m.antebraco, 0., 33. * k, 29. * k], [-m.antebraco, 0., 30. * k, 23. * k], [-m.antebraco - 12., 0., 8., 6.]] });
        v.push(Forma { seg: s[2], lugar: e.mao[l], aneis: vec![[10., 0., 8., 6.], [0., 0., 28. * k, 20. * k], [-0.3 * m.mao, 0., 0.5 * m.largura_mao, 17.], [-0.55 * m.mao, 0., 0.48 * m.largura_mao, 14.], [-0.9 * m.mao, 0., 0.3 * m.largura_mao, 9.], [-m.mao, 0., 4., 3.]] });
        v.push(Forma { seg: s[3], lugar: e.coxa[l], aneis: vec![[60. * k, 0., 30. * k, 30. * k], [20. * k, 0., 92. * k, 82. * k], [-0.15 * coxa, 2., 98. * k, 86. * k], [-0.6 * coxa, 4., 78. * k, 70. * k], [-0.95 * coxa, 2., 60. * k, 56. * k], [-coxa, 0., 58. * k, 55. * k], [-coxa - 38. * k, 0., 12., 12.]] });
        v.push(Forma { seg: s[4], lugar: e.perna[l], aneis: vec![[34. * k, 0., 12., 12.], [0., 2., RAIO_JOELHO * k, 53. * k], [-0.3 * perna, -12., 62. * k, 56. * k], [-0.75 * perna, -4., 42. * k, 38. * k], [-perna, 0., 38. * k, 32. * k], [-perna - 16., 0., 10., 10.]] });
        // o pé cresce para a frente: Z local do pé deitado vira a direção calcanhar → ponta
        let deitado = Placement { origin: [-0.25 * m.pe, 0., -m.altura_tornozelo], rot: [[0., 0., 1.], [0., -1., 0.], [1., 0., 0.]] };
        let h = m.altura_tornozelo;
        let meia = 0.5 * m.largura_pe;
        v.push(Forma {
            seg: s[5],
            lugar: e.pe[l].then(&deitado),
            aneis: vec![[0., 0.35 * h, 0.12 * h, 0.2 * meia], [0.06 * m.pe, 0.45 * h, 0.45 * h, 0.6 * meia], [0.25 * m.pe, 0.56 * h, 0.56 * h, 0.68 * meia], [0.5 * m.pe, 0.42 * h, 0.42 * h, 0.82 * meia], [0.75 * m.pe, 0.27 * h, 0.27 * h, meia], [0.93 * m.pe, 0.2 * h, 0.2 * h, 0.75 * meia], [m.pe, 0.16 * h, 0.05 * h, 0.2 * meia]],
        });
    }
    v
}

/// Triângulo com a normal de cada ponto.
pub type Tri = [([f64; 3], [f64; 3]); 3];

const VOLTAS: usize = 24;
const PASSOS: usize = 5;

impl Forma {
    /// Anéis intermediários por curva suave que passa pelos anéis dados.
    fn suaves(&self) -> Vec<[f64; 4]> {
        let a = &self.aneis;
        let n = a.len();
        let mut v = vec![];
        for i in 0..n - 1 {
            let (p0, p1, p2, p3) = (a[i.saturating_sub(1)], a[i], a[i + 1], a[(i + 2).min(n - 1)]);
            for j in 0..PASSOS {
                let t = j as f64 / PASSOS as f64;
                v.push([0, 1, 2, 3].map(|c| {
                    let x = 0.5 * (2. * p1[c] + (p2[c] - p0[c]) * t + (2. * p0[c] - 5. * p1[c] + 4. * p2[c] - p3[c]) * t * t + (3. * p1[c] - p0[c] - 3. * p2[c] + p3[c]) * t * t * t);
                    // a altura não passa dos anéis vizinhos e o raio não some
                    match c {
                        0 => x.clamp(p1[0].min(p2[0]), p1[0].max(p2[0])),
                        1 => x,
                        _ => x.max(1.),
                    }
                }));
            }
        }
        v.push(a[n - 1]);
        v
    }

    /// Malha com normais suaves, no sistema em que `lugar` está.
    pub fn malha(&self) -> Vec<Tri> {
        let s = self.suaves();
        let n = s.len();
        let ponto = |i: usize, j: usize| {
            let (sen, cos) = (j as f64 / VOLTAS as f64 * std::f64::consts::TAU).sin_cos();
            let [z, cx, rx, ry] = s[i];
            [cx + rx * cos, ry * sen, z]
        };
        let normal = |i: usize, j: usize| {
            let (a, b) = (ponto(i.saturating_sub(1), j), ponto((i + 1).min(n - 1), j));
            let (c, d) = (ponto(i, (j + VOLTAS - 1) % VOLTAS), ponto(i, (j + 1) % VOLTAS));
            let nn = crate::cross(crate::sub(b, a), crate::sub(d, c));
            // para fora do eixo, qualquer que seja o sentido dos anéis
            let (sen, cos) = (j as f64 / VOLTAS as f64 * std::f64::consts::TAU).sin_cos();
            let k = crate::norm(nn).max(1e-12) * if nn[0] * cos + nn[1] * sen < 0. { -1. } else { 1. };
            nn.map(|x| x / k)
        };
        let v = |i: usize, j: usize| (self.lugar.point(ponto(i, j)), self.lugar.dir(normal(i, j)));
        let mut t = Vec::with_capacity(n * VOLTAS * 2);
        for i in 0..n - 1 {
            for j in 0..VOLTAS {
                let k = (j + 1) % VOLTAS;
                let (a, b, c, d) = (v(i, j), v(i, k), v(i + 1, k), v(i + 1, j));
                t.push([a, b, c]);
                t.push([a, c, d]);
            }
        }
        // as pontas fecham com um leque chato
        for i in [0, n - 1] {
            let [z, cx, ..] = s[i];
            let fora = self.lugar.dir([0., 0., if (s[0][0] < s[n - 1][0]) == (i == 0) { -1. } else { 1. }]);
            let meio = (self.lugar.point([cx, 0., z]), fora);
            for j in 0..VOLTAS {
                t.push([meio, (v(i, j).0, fora), (v(i, (j + 1) % VOLTAS).0, fora)]);
            }
        }
        t
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn perto(a: V3, b: V3) {
        assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-6), "{a:?} != {b:?}");
    }

    /// Homem P50 de pé, tudo em zero: quadril a 899 mm; ombro a 1439, a 207,5 do meio; a pegada desce
    /// 335 + 267 + 193/2 = 698,5 do ombro e fica a 740,5 do piso.
    #[test]
    fn de_pe_bate_com_as_medidas() {
        let e = esqueleto(&Medidas::default(), &Postura::default());
        perto(e.quadril.origin, [0., 0., 899.]);
        perto(e.braco[ESQ].origin, [0., 207.5, 1439.]);
        perto(e.pega[ESQ], [0., 207.5, 740.5]);
        perto(e.pega[DIR], [0., -207.5, 740.5]);
        assert!((e.olhos[2] - 1640.).abs() < 1e-6);
    }

    /// Braço 90° à frente com o cotovelo reto: a pegada fica 698,5 à frente, na altura do ombro. Com o
    /// braço caído e o cotovelo a 90°, 363,5 à frente e 335 abaixo do ombro.
    #[test]
    fn ombro_e_cotovelo_levam_a_mao_para_a_frente() {
        let m = Medidas::default();
        let mut p = Postura::default();
        p.g[BRACO[DIR]] = 90.;
        perto(esqueleto(&m, &p).pega[DIR], [698.5, -207.5, 1439.]);
        p.g[BRACO[DIR]] = 0.;
        p.g[BRACO[DIR] + 3] = 90.;
        perto(esqueleto(&m, &p).pega[DIR], [363.5, -207.5, 1104.]);
        // abrir 90° leva cada mão para o seu lado: 207,5 + 698,5 = 906
        let mut p = Postura::default();
        p.g[BRACO[ESQ] + 1] = 90.;
        p.g[BRACO[DIR] + 1] = 90.;
        let e = esqueleto(&m, &p);
        perto(e.pega[ESQ], [0., 906., 1439.]);
        perto(e.pega[DIR], [0., -906., 1439.]);
    }

    /// Tronco 90° à frente: o ombro, 540 acima do quadril, vai para 540 à frente na altura do quadril.
    /// Inclinar ou girar para a esquerda leva o corpo para +Y.
    #[test]
    fn tronco_dobra_no_quadril() {
        let m = Medidas::default();
        let mut p = Postura::default();
        p.g[TRONCO] = 90.;
        perto(esqueleto(&m, &p).braco[ESQ].origin, [540., 207.5, 899.]);
        let mut p = Postura::default();
        p.g[TRONCO + 1] = 20.;
        assert!(esqueleto(&m, &p).cabeca.origin[1] > 100.);
        let mut p = Postura::default();
        p.g[TRONCO + 2] = 20.;
        assert!(esqueleto(&m, &p).olhar()[1] > 0.3);
    }

    /// Sentado (quadril e joelho a 90°): o quadril desce para a altura do joelho, 491 mm, e a sola fica no piso.
    #[test]
    fn sentado_assenta_os_pes_no_piso() {
        let p = Postura::prontas().into_iter().find(|(n, _)| *n == "Sentado").unwrap().1;
        let e = esqueleto(&Medidas::default(), &p);
        assert!((e.quadril.origin[2] - 491.).abs() < 1e-6);
        assert!((e.pe[ESQ].origin[2] - 73.).abs() < 1e-6);
    }

    #[test]
    fn postura_pronta_respeita_os_limites_e_espelha_duas_vezes_igual() {
        for (nome, p) in Postura::prontas() {
            for (i, g) in GDL.iter().enumerate() {
                assert!(p.g[i] >= g.min && p.g[i] <= g.max, "{nome}: {} = {}", g.nome, p.g[i]);
            }
            assert_eq!(p.espelhada().espelhada(), p);
        }
        let mut p = Postura::default();
        p.g[BRACO[ESQ]] = 40.;
        p.g[TRONCO + 2] = 15.;
        let e = p.espelhada();
        assert_eq!((e.g[BRACO[DIR]], e.g[BRACO[ESQ]], e.g[TRONCO + 2]), (40., 0., -15.));
    }

    /// De pé, o corpo vai do piso até a estatura, com todas as normais unitárias.
    #[test]
    fn malha_vai_do_piso_ate_a_estatura() {
        let m = Medidas::default();
        let fs = formas(&m, &esqueleto(&m, &Postura::default()));
        assert_eq!(fs.len(), N_SEG);
        let (mut a, mut b) = (f64::INFINITY, f64::NEG_INFINITY);
        for (p, n) in fs.iter().flat_map(|f| f.malha()).flatten() {
            assert!((crate::norm(n) - 1.).abs() < 1e-6);
            a = a.min(p[2]);
            b = b.max(p[2]);
        }
        assert!(a.abs() < 6. && (b - 1755.).abs() < 1e-6, "{a} a {b}");
    }
}
