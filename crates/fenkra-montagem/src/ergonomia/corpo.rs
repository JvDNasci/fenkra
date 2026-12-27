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
    /// giro do quadril para dentro e sola virada para dentro, em graus, de cada perna (ver [`PERNA_GIRO`]).
    /// Ficam fora de `g` porque a ordem dela já está gravada em arquivos; zerados, não vão para o arquivo.
    #[serde(default, skip_serializing_if = "sem_giro")]
    pub giro_perna: [[f64; 2]; 2],
    /// altura do quadril acima do lugar do manequim. Ausente, o corpo encosta no piso pelo ponto mais baixo,
    /// que é o certo para quem está parado; no movimento, com um pé no ar, quem gera a sequência diz a altura.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quadril: Option<f64>,
}

fn sem_giro(g: &[[f64; 2]; 2]) -> bool {
    g.iter().flatten().all(|x| *x == 0.)
}

/// Limites do giro do quadril e da inclinação do pé, usados só por quem calcula a perna pelo pé plantado
/// (fontes em `procedencia.md`).
pub const PERNA_GIRO: [(f64, f64); 2] = [(-50., 40.), (-15., 35.)];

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
        p.giro_perna = [self.giro_perna[1], self.giro_perna[0]];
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
        for l in [ESQ, DIR] {
            for i in 0..2 {
                p.giro_perna[l][i] = self.giro_perna[l][i] + (b.giro_perna[l][i] - self.giro_perna[l][i]) * t;
            }
        }
        if let (Some(x), Some(y)) = (self.quadril, b.quadril) {
            p.quadril = Some(x + (y - x) * t);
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

pub(super) fn giro(eixo: usize, graus: f64) -> Placement {
    let (s, c) = graus.to_radians().sin_cos();
    let rot = match eixo {
        0 => [[1., 0., 0.], [0., c, s], [0., -s, c]],
        1 => [[c, 0., -s], [0., 1., 0.], [s, 0., c]],
        _ => [[c, s, 0.], [-s, c, 0.], [0., 0., 1.]],
    };
    Placement { origin: [0.; 3], rot }
}

pub(super) fn em(o: V3) -> Placement {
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

/// Monta o corpo no sistema do manequim. Sem altura de quadril na postura, encosta no piso pelo ponto mais
/// baixo (sola ou joelho).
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
        e.coxa[l] = quadril.then(&em([0., s * m.largura_quadril / 4., 0.])).then(&giro(1, -a[q])).then(&giro(0, s * a[q + 1])).then(&giro(2, -s * p.giro_perna[l][0]));
        e.perna[l] = e.coxa[l].then(&em([0., 0., -(m.altura_quadril - m.altura_joelho)])).then(&giro(1, a[q + 2]));
        e.pe[l] = e.perna[l].then(&em([0., 0., -(m.altura_joelho - m.altura_tornozelo)])).then(&giro(1, -a[q + 3])).then(&giro(0, -s * p.giro_perna[l][1]));
    }
    // olhos na frente da cabeça, na altura medida
    e.olhos = cabeca.point([m.fundo_cabeca * 0.45, 0., m.altura_olhos - m.altura_pescoco]);
    let z = p.quadril.map_or_else(|| mais_baixo(m, &e), |h| -h);
    e.mover([0., 0., -z]);
    e
}

/// Ponto mais baixo do corpo, no sistema em que o esqueleto está.
fn mais_baixo(m: &Medidas, e: &Esqueleto) -> f64 {
    let baixo = [ESQ, DIR].into_iter().flat_map(|l| {
        let (calcanhar, ponta) = pe_no_chao(m);
        [e.pe[l].point(calcanhar)[2], e.pe[l].point(ponta)[2], e.perna[l].origin[2] - raio_joelho(m)]
    });
    baixo.fold(f64::INFINITY, f64::min)
}

/// Calcanhar e ponta do pé na sola, no sistema do pé (tornozelo na origem).
pub(super) fn pe_no_chao(m: &Medidas) -> (V3, V3) {
    ([-0.25 * m.pe, 0., -m.altura_tornozelo], [0.75 * m.pe, 0., -m.altura_tornozelo])
}

const RAIO_JOELHO: f64 = 55.;

/// Distância do centro do joelho até o chão quando ele encosta.
pub(super) fn raio_joelho(m: &Medidas) -> f64 {
    RAIO_JOELHO * largura(m)
}

/// Quanto o corpo é mais largo ou mais fino que o P50 de homem, pelo peso para a altura. Só aparência.
pub(super) fn largura(m: &Medidas) -> f64 {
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

/// Superfície de uma parte: anéis ao longo de Z local, de uma ponta à outra.
/// Cada anel é `[z, x do centro, raio em x, raio em y]`.
pub struct Forma {
    pub seg: Seg,
    pub lugar: Placement,
    pub aneis: Vec<[f64; 4]>,
    /// expoente do contorno: 2 é elipse; maior fica mais quadrado, como o tronco e a sola
    pub canto: f64,
}

/// Volumes do corpo no sistema do manequim; uma parte pode ter mais de um. Tronco, cabeça, mãos e pés seguem
/// as medidas; a grossura dos membros, os dedos e o rosto são figura.
pub fn formas(m: &Medidas, e: &Esqueleto) -> Vec<Forma> {
    let k = largura(m);
    let ombro = m.altura_ombro - m.altura_quadril;
    let nuca = m.altura_pescoco - m.altura_quadril;
    let topo = m.estatura - m.altura_pescoco;
    let (fx, fy) = (0.5 * m.fundo_cabeca, 0.5 * m.largura_cabeca);
    let nova = |seg: Seg, lugar: Placement, canto: f64, aneis: Vec<[f64; 4]>| Forma { seg, lugar, aneis, canto };
    let mut v = vec![
        nova(
            Seg::Tronco,
            e.tronco,
            2.5,
            vec![
                [-95. * k, 0., 0.16 * m.fundo_quadril, 0.16 * m.largura_quadril],
                [-70. * k, -4., 0.38 * m.fundo_quadril, 0.38 * m.largura_quadril],
                [-30. * k, -8., 0.49 * m.fundo_quadril, 0.48 * m.largura_quadril],
                [0.06 * ombro, -6., 0.5 * m.fundo_quadril, 0.5 * m.largura_quadril],
                [0.36 * ombro, 0., 0.48 * m.fundo_cintura, 0.48 * m.largura_cintura],
                [0.56 * ombro, 4., 0.48 * m.fundo_torax, 0.48 * m.largura_torax],
                [0.76 * ombro, 6., 0.5 * m.fundo_torax, 0.52 * m.largura_torax],
                [0.92 * ombro, 0., 0.42 * m.fundo_torax, 0.46 * m.largura_ombros],
                [ombro + 14., -8., 0.3 * m.fundo_torax, 0.36 * m.largura_ombros],
                [ombro + 0.55 * (nuca - ombro), -10., 66. * k, 0.2 * m.largura_ombros],
                [nuca - 6., -8., 56. * k, 58. * k],
            ],
        ),
        nova(Seg::Cabeca, e.cabeca, 2., vec![[-34., -10., 54. * k, 56. * k], [0.1 * topo, -4., 52. * k, 51. * k], [0.3 * topo, 0., 50. * k, 48. * k], [0.45 * topo, 0., 30. * k, 30. * k]]),
        nova(
            Seg::Cabeca,
            e.cabeca,
            2.2,
            vec![
                [0.17 * topo, 34., 0.28 * fx, 0.3 * fy],
                [0.23 * topo, 26., 0.62 * fx, 0.62 * fy],
                [0.36 * topo, 14., 0.86 * fx, 0.82 * fy],
                [0.52 * topo, 7., 0.97 * fx, 0.94 * fy],
                [0.66 * topo, 3., fx, fy],
                [0.82 * topo, 0., 0.92 * fx, 0.92 * fy],
                [0.93 * topo, -2., 0.66 * fx, 0.68 * fy],
                [topo, -2., 0.1 * fx, 0.1 * fy],
            ],
        ),
        // o nariz diz para que lado o rosto está virado
        nova(Seg::Cabeca, e.cabeca, 2., vec![[0.4 * topo, 0.93 * fx + 10., 4., 5.], [0.43 * topo, 0.93 * fx + 12., 13., 12.], [0.5 * topo, 0.95 * fx + 5., 9., 8.], [0.58 * topo, 0.96 * fx, 4., 5.]]),
    ];
    let segs = [[Seg::BracoE, Seg::AntebracoE, Seg::MaoE, Seg::CoxaE, Seg::PernaE, Seg::PeE], [Seg::BracoD, Seg::AntebracoD, Seg::MaoD, Seg::CoxaD, Seg::PernaD, Seg::PeD]];
    let coxa = m.altura_quadril - m.altura_joelho;
    let perna = m.altura_joelho - m.altura_tornozelo;
    for l in [ESQ, DIR] {
        let s = segs[l];
        v.push(nova(
            s[0],
            e.braco[l],
            2.,
            vec![[58. * k, 0., 10., 10.], [44. * k, 0., 38. * k, 36. * k], [8., 0., 62. * k, 56. * k], [-0.16 * m.braco, 0., 59. * k, 52. * k], [-0.45 * m.braco, 3., 52. * k, 45. * k], [-0.82 * m.braco, 0., 42. * k, 38. * k], [-m.braco, 0., 41. * k, 40. * k], [-m.braco - 28. * k, 0., 24. * k, 24. * k], [-m.braco - 38. * k, 0., 6., 6.]],
        ));
        v.push(nova(s[1], e.antebraco[l], 2., vec![[36. * k, 0., 8., 8.], [24. * k, 0., 28. * k, 28. * k], [0., 0., 42. * k, 41. * k], [-0.24 * m.antebraco, 2., 47. * k, 43. * k], [-0.7 * m.antebraco, 0., 34. * k, 30. * k], [-0.95 * m.antebraco, 0., 30. * k, 23. * k], [-m.antebraco - 10., 0., 28. * k, 20. * k]]));
        mao(&mut v, m, s[2], &e.mao[l], k);
        v.push(nova(
            s[3],
            e.coxa[l],
            2.,
            vec![[70. * k, -4., 20. * k, 20. * k], [48. * k, -4., 72. * k, 62. * k], [8. * k, -2., 97. * k, 84. * k], [-0.2 * coxa, 3., 97. * k, 85. * k], [-0.6 * coxa, 6., 78. * k, 70. * k], [-0.9 * coxa, 3., 61. * k, 57. * k], [-coxa, 2., 60. * k, 56. * k], [-coxa - 36. * k, 0., 38. * k, 38. * k], [-coxa - 50. * k, 0., 8., 8.]],
        ));
        v.push(nova(
            s[4],
            e.perna[l],
            2.,
            vec![[48. * k, 0., 10., 10.], [34. * k, 2., 38. * k, 38. * k], [0., 5., (RAIO_JOELHO - 1.) * k, 53. * k], [-0.12 * perna, 0., 54. * k, 50. * k], [-0.32 * perna, -12., 62. * k, 56. * k], [-0.62 * perna, -8., 47. * k, 43. * k], [-0.86 * perna, -2., 37. * k, 33. * k], [-perna, 0., 38. * k, 33. * k], [-perna - 20., 0., 30. * k, 28. * k]],
        ));
        // o pé cresce para a frente: Z local do pé deitado vira a direção calcanhar → ponta e X local, a altura
        let deitado = e.pe[l].then(&Placement { origin: [-0.25 * m.pe, 0., -m.altura_tornozelo], rot: [[0., 0., 1.], [0., -1., 0.], [1., 0., 0.]] });
        let h = m.altura_tornozelo;
        let meia = 0.5 * m.largura_pe;
        let ao = |f: f64| f * m.pe;
        v.push(nova(
            s[5],
            deitado,
            2.3,
            vec![[ao(0.015), 0.5 * h, 0.2 * h, 0.3 * meia], [ao(0.05), 0.62 * h, 0.5 * h, 0.62 * meia], [ao(0.22), 0.72 * h, 0.64 * h, 0.74 * meia], [ao(0.38), 0.62 * h, 0.56 * h, 0.76 * meia], [ao(0.58), 0.44 * h, 0.4 * h, 0.86 * meia], [ao(0.75), 0.32 * h, 0.3 * h, 0.94 * meia], [ao(0.92), 0.26 * h, 0.22 * h, 0.72 * meia], [ao(0.985), 0.22 * h, 0.1 * h, 0.3 * meia]],
        ));
        // sola: uma placa fina que mostra onde o pé encosta e para onde aponta
        v.push(nova(s[5], deitado, 3., vec![[0., 9., 5., 0.3 * meia], [ao(0.03), 9., 9., 0.62 * meia], [ao(0.2), 9., 9., 0.74 * meia], [ao(0.42), 9., 9., 0.72 * meia], [ao(0.72), 9., 9., meia], [ao(0.9), 9., 9., 0.84 * meia], [ao(0.98), 9., 9., 0.5 * meia], [m.pe, 9., 5., 0.24 * meia]]));
    }
    v
}

/// Palma, quatro dedos e polegar. A mão desce em −Z, com o polegar para a frente (+X) e a palma para o corpo.
fn mao(v: &mut Vec<Forma>, m: &Medidas, seg: Seg, lugar: &Placement, k: f64) {
    let (c, w) = (m.mao, m.largura_mao);
    let palma = vec![[12., 0., 24. * k, 17. * k], [0., 0., 27. * k, 18. * k], [-0.12 * c, 0., 0.42 * w, 17.], [-0.34 * c, 0., 0.5 * w, 16.], [-0.5 * c, 0., 0.49 * w, 13.], [-0.57 * c, 0., 0.42 * w, 9.]];
    v.push(Forma { seg, lugar: *lugar, aneis: palma, canto: 2.8 });
    let dedo = |lugar: Placement, de: f64, ate: f64, r: f64| Forma { seg, lugar, aneis: vec![[-de, 0., 0.9 * r, 0.9 * r], [-de - 0.45 * (ate - de), 0., r, r], [-ate + 0.7 * r, 0., 0.86 * r, 0.8 * r], [-ate, 0., 0.25 * r, 0.25 * r]], canto: 2. };
    // do mínimo ao indicador
    for (x, fim) in [(-0.37, 0.84), (-0.125, 0.96), (0.12, 1.), (0.36, 0.93)] {
        v.push(dedo(lugar.then(&em([x * w, 0., 0.])), 0.5 * c, fim * c, 0.105 * w));
    }
    v.push(dedo(lugar.then(&em([0.3 * w, 0., -0.14 * c])).then(&giro(1, -34.)), 0., 0.4 * c, 0.13 * w));
}

/// Triângulo com a normal de cada ponto.
pub type Tri = [([f64; 3], [f64; 3]); 3];

const VOLTAS: usize = 24;
const PASSOS: usize = 5;

impl Forma {
    /// Ponto do contorno de um anel, com `volta` de 0 a 1.
    pub(super) fn no_anel(&self, [z, cx, rx, ry]: &[f64; 4], volta: f64) -> V3 {
        let (sen, cos) = (volta * std::f64::consts::TAU).sin_cos();
        let q = |x: f64| x.signum() * x.abs().powf(2. / self.canto);
        [cx + rx * q(cos), ry * q(sen), *z]
    }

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
        let ponto = |i: usize, j: usize| self.no_anel(&s[i], j as f64 / VOLTAS as f64);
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
        assert!(Seg::TODOS.iter().all(|s| fs.iter().any(|f| f.seg == *s)), "toda parte tem forma");
        let (mut a, mut b) = (f64::INFINITY, f64::NEG_INFINITY);
        for (p, n) in fs.iter().flat_map(|f| f.malha()).flatten() {
            assert!((crate::norm(n) - 1.).abs() < 1e-6);
            a = a.min(p[2]);
            b = b.max(p[2]);
        }
        assert!(a.abs() < 6. && (b - 1755.).abs() < 1e-6, "{a} a {b}");
    }
}
